// Responsibility: /proc parsing — cpu, memory, network counters, load average.

/// One `/proc/stat` cpu line: cumulative jiffies since boot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CpuSample {
    pub user: u64,
    /// Nice-time jiffies (field 1): real CPU time excluded from `user`.
    pub nice: u64,
    pub system: u64,
    pub idle: u64,
    pub iowait: u64,
    pub irq: u64,
    pub softirq: u64,
    pub steal: u64,
}

impl CpuSample {
    /// Parses the aggregate `cpu  …` line (per-core lines are ignored).
    ///
    /// Every field it reads must be present and must parse, which is what
    /// [`TryFrom`] below states. The old shape collected the numbers it could
    /// parse and indexed the vector, so one unreadable early field shifted every
    /// later counter one place to the left — `system` read as `nice` — and a
    /// missing one read as zero. Both are wrong numbers presented as measurements.
    pub fn parse(stat: &str) -> Option<CpuSample> {
        let line = stat.lines().find(|line| line.starts_with("cpu "))?;
        line.parse().ok()
    }

    /// Busy fraction 0..1 against an earlier sample. `None` when nothing
    /// changed (sampling too fast) or the counters went backwards (wrap,
    /// stale re-read) — a backwards delta is never reported, never wraps.
    pub fn usage_since(&self, earlier: &CpuSample) -> Option<f32> {
        let total = self.total().checked_sub(earlier.total())?;
        let idle = (self.idle + self.iowait).checked_sub(earlier.idle + earlier.iowait)?;
        if total == 0 {
            return None;
        }
        let busy = total.saturating_sub(idle);
        Some((busy as f32 / total as f32).clamp(0.0, 1.0))
    }

    fn total(&self) -> u64 {
        // Saturating, because this is arithmetic over counters a kernel reports:
        // a wrapped total would read as "almost all idle" after an outage.
        [
            self.user,
            self.nice,
            self.system,
            self.idle,
            self.iowait,
            self.irq,
            self.softirq,
            self.steal,
        ]
        .into_iter()
        .fold(0u64, u64::saturating_add)
    }
}

impl std::str::FromStr for CpuSample {
    type Err = &'static str;

    /// `cpu user nice system idle iowait irq softirq steal` — all eight, all
    /// numbers. The trailing guest/guest_nice fields are already included in
    /// `user`/`nice` by the kernel, so they are not read again.
    fn from_str(line: &str) -> Result<Self, Self::Err> {
        let mut fields = line.split_whitespace();
        if fields.next() != Some("cpu") {
            return Err("cpu: not the aggregate line");
        }
        let mut next = |what: &'static str| -> Result<u64, &'static str> {
            fields
                .next()
                .ok_or(what)?
                .parse()
                .map_err(|_| "cpu: a counter is not a number")
        };
        Ok(Self {
            user: next("cpu: no user")?,
            nice: next("cpu: no nice")?,
            system: next("cpu: no system")?,
            idle: next("cpu: no idle")?,
            iowait: next("cpu: no iowait")?,
            irq: next("cpu: no irq")?,
            softirq: next("cpu: no softirq")?,
            steal: next("cpu: no steal")?,
        })
    }
}

/// Memory in kibibytes, straight from `/proc/meminfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemSample {
    pub total_kib: u64,
    pub available_kib: u64,
}

impl MemSample {
    /// The value, if both fields are present.
    pub fn parse(meminfo: &str) -> Option<MemSample> {
        meminfo.parse().ok()
    }

    /// Used fraction 0..1.
    pub fn usage(&self) -> f32 {
        if self.total_kib == 0 {
            return 0.0;
        }
        1.0 - (self.available_kib as f32 / self.total_kib as f32)
    }
}

impl std::str::FromStr for MemSample {
    type Err = &'static str;

    /// Both fields, or no sample.
    ///
    /// Substituting zero for a missing `MemAvailable:` read as 100% used, which
    /// is the loudest possible lie from a panel: a kernel without the field (or a
    /// truncated read) showed a machine out of memory.
    fn from_str(meminfo: &str) -> Result<Self, Self::Err> {
        Ok(Self {
            total_kib: field(meminfo, "MemTotal:").ok_or("meminfo: no MemTotal")?,
            available_kib: field(meminfo, "MemAvailable:").ok_or("meminfo: no MemAvailable")?,
        })
    }
}

fn field(meminfo: &str, key: &str) -> Option<u64> {
    meminfo
        .lines()
        .find(|line| line.starts_with(key))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse().ok())
}

/// Per-interface byte counters from `/proc/net/dev`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetSample {
    pub interface: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

impl std::str::FromStr for NetSample {
    type Err = &'static str;

    /// One interface's row: the receive counter first, the transmit counter
    /// ninth, and every counter in between into numbers.
    ///
    /// A row with an unreadable counter is refused rather than zero-filled: the
    /// rate a zero feeds is a spike the caller would draw and then have to
    /// explain.
    fn from_str(line: &str) -> Result<Self, Self::Err> {
        let (iface, counters) = line.split_once(':').ok_or("net_dev: no interface")?;
        let values: Vec<u64> = counters
            .split_whitespace()
            .map(|value| value.parse::<u64>().map_err(|_| "net_dev: a counter is not a number"))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            interface: iface.trim().to_string(),
            rx_bytes: *values.first().ok_or("net_dev: no rx counter")?,
            tx_bytes: *values.get(8).ok_or("net_dev: no tx counter")?,
        })
    }
}

/// Parses `/proc/net/dev`, skipping the two header lines.
pub fn parse_net_dev(net_dev: &str) -> Vec<NetSample> {
    net_dev
        .lines()
        .skip(2) // the two header rows
        .filter_map(|line| line.parse::<NetSample>().ok())
        .collect()
}

/// `/proc/loadavg`'s three averages, or `None` when the line is not one.
///
/// Three numbers, each read in place: a junk line used to answer
/// `Some((0.0, 0.0, 0.0))`, which rendered as an idle machine rather than as no
/// reading at all.
pub fn parse_loadavg(loadavg: &str) -> Option<(f32, f32, f32)> {
    let mut fields = loadavg.split_whitespace();
    let mut next = || fields.next()?.parse::<f32>().ok();
    Some((next()?, next()?, next()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "cpu  100 0 50 200 25 5 2 0 0 0\ncpu0 60 0 30 100 15 3 1 0 0 0\nintr 1\n";
    const STAT_LATER: &str = "cpu  200 0 150 300 45 15 4 0 0 0\ncpu0 90 0 70 150 25 8 2 0 0 0\nintr 2\n";

    #[test]
    fn the_aggregate_cpu_line_parses() {
        let sample = CpuSample::parse(STAT).expect("cpu line");
        assert_eq!(sample.user, 100);
        assert_eq!(sample.system, 50);
        assert_eq!(sample.idle, 200);
        assert_eq!(sample.iowait, 25);
        assert_eq!(sample.irq, 5);
        assert_eq!(sample.softirq, 2);
        assert_eq!(sample.steal, 0);
    }

    #[test]
    fn usage_measures_busy_fraction_between_samples() {
        let earlier = CpuSample::parse(STAT).expect("earlier");
        let later = CpuSample::parse(STAT_LATER).expect("later");
        let usage = later.usage_since(&earlier).expect("delta");
        // total +332, idle+wait +100, busy +212
        assert!((usage - 212.0 / 332.0).abs() < 0.001);
    }

    #[test]
    fn identical_samples_read_none() {
        let sample = CpuSample::parse(STAT).expect("cpu line");
        assert_eq!(sample.usage_since(&sample), None);
    }

    #[test]
    fn backwards_counters_read_none_never_wrap() {
        let earlier = CpuSample { user: 100, nice: 0, system: 0, idle: 200, iowait: 0, irq: 0, softirq: 0, steal: 0 };
        let later = CpuSample { user: 0, nice: 0, system: 0, idle: 100, iowait: 0, irq: 0, softirq: 0, steal: 0 };
        assert_eq!(later.usage_since(&earlier), None);
        // a backwards idle delta against a growing total is also None
        let later = CpuSample { user: 150, nice: 0, system: 0, idle: 100, iowait: 0, irq: 0, softirq: 0, steal: 0 };
        assert_eq!(later.usage_since(&earlier), None);
    }

    #[test]
    fn meminfo_parses_totals_and_usage() {
        let mem = MemSample::parse("MemTotal:  32693956 kB\nMemFree: 277280 kB\nMemAvailable: 20560476 kB\n").expect("mem");
        assert_eq!(mem.total_kib, 32_693_956);
        assert_eq!(mem.available_kib, 20_560_476);
        assert!((mem.usage() - (1.0 - 20_560_476.0 / 32_693_956.0)).abs() < 0.0001);
    }

    #[test]
    fn a_missing_memavailable_is_not_a_sample() {
        // Substituting zero read as 100% used: the loudest possible lie.
        assert_eq!(MemSample::parse("MemTotal:  100 kB\n"), None);
        assert_eq!(MemSample::parse("MemAvailable: 100 kB\n"), None);
    }

    #[test]
    fn a_short_cpu_line_is_not_a_sample() {
        assert_eq!(CpuSample::parse("cpu  100 0 50\n"), None, "three of eight");
        assert_eq!(
            CpuSample::parse("cpu  100 0 oops 200 25 5 2 0\n"),
            None,
            "a counter that is not a number shifts every field after it"
        );
        assert_eq!(CpuSample::parse("intr 1\n"), None, "no cpu line at all");
    }

    #[test]
    fn net_dev_with_a_malformed_counter_drops_the_interface() {
        let samples = parse_net_dev(
            "h\nh\n  lo: 100 1 0 0 0 0 0 0 50 1 0 0 0 0 0 0\n  eth0: 900 x 0 0 0 0 0 0 800 3 0 0 0 0 0 0\n",
        );
        assert_eq!(samples.len(), 1, "the readable row survives");
        assert_eq!(samples[0].interface, "lo");
        assert!(samples.iter().all(|sample| sample.interface != "eth0"));
    }

    #[test]
    fn a_junk_loadavg_is_no_reading() {
        assert_eq!(parse_loadavg("junk"), None);
        assert_eq!(parse_loadavg("1 2"), None, "three averages, or none");
        assert_eq!(parse_loadavg("1.5 0.75 0.25 2/100 1234"), Some((1.5, 0.75, 0.25)));
    }

    #[test]
    fn net_dev_skips_headers_and_splits_rx_tx() {
        let samples = parse_net_dev(
            "Inter-| header\n face |bytes header\n  lo: 100 1 0 0 0 0 0 0 50 1 0 0 0 0 0 0\n  eth0: 900 2 0 0 0 0 0 0 800 3 0 0 0 0 0 0\n",
        );
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].interface, "lo");
        assert_eq!(samples[0].rx_bytes, 100);
        assert_eq!(samples[0].tx_bytes, 50);
        assert_eq!(samples[1].interface, "eth0");
        assert_eq!(samples[1].tx_bytes, 800);
    }

    #[test]
    fn loadavg_reads_three_averages() {
        assert_eq!(parse_loadavg("12.27 7.26 5.68 18/817 472242"), Some((12.27, 7.26, 5.68)));
        assert_eq!(
            parse_loadavg("junk"),
            None,
            "a line that is not three averages is no reading, not an idle machine"
        );
    }
}
