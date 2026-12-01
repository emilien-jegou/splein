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
    pub fn parse(stat: &str) -> Option<CpuSample> {
        let line = stat.lines().find(|line| line.starts_with("cpu "))?;
        let values: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|value| value.parse().ok())
            .collect();
        Some(CpuSample {
            user: *values.first().unwrap_or(&0),
            nice: *values.get(1).unwrap_or(&0),
            system: *values.get(2).unwrap_or(&0),
            idle: *values.get(3).unwrap_or(&0),
            iowait: *values.get(4).unwrap_or(&0),
            irq: *values.get(5).unwrap_or(&0),
            softirq: *values.get(6).unwrap_or(&0),
            steal: *values.get(7).unwrap_or(&0),
        })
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
        self.user + self.nice + self.system + self.idle + self.iowait + self.irq + self.softirq + self.steal
    }
}

/// Memory in kibibytes, straight from `/proc/meminfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemSample {
    pub total_kib: u64,
    pub available_kib: u64,
}

impl MemSample {
    /// The value, if present.
    pub fn parse(meminfo: &str) -> Option<MemSample> {
        let total = field(meminfo, "MemTotal:")?;
        let available = field(meminfo, "MemAvailable:").unwrap_or(0);
        Some(MemSample {
            total_kib: total,
            available_kib: available,
        })
    }

    /// Used fraction 0..1.
    pub fn usage(&self) -> f32 {
        if self.total_kib == 0 {
            return 0.0;
        }
        1.0 - (self.available_kib as f32 / self.total_kib as f32)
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

/// Parses `/proc/net/dev`, skipping the two header lines.
pub fn parse_net_dev(net_dev: &str) -> Vec<NetSample> {
    net_dev
        .lines()
        .skip(2) // the two header rows
        .filter_map(|line| {
            let (iface, counters) = line.split_once(':')?;
            let values: Vec<u64> = counters
                .split_whitespace()
                .filter_map(|value| value.parse().ok())
                .collect();
            Some(NetSample {
                interface: iface.trim().to_string(),
                rx_bytes: *values.first().unwrap_or(&0),
                tx_bytes: *values.get(8).unwrap_or(&0),
            })
        })
        .collect()
}

/// `/proc/loadavg`'s three averages.
pub fn parse_loadavg(loadavg: &str) -> Option<(f32, f32, f32)> {
    let values: Vec<f32> = loadavg
        .split_whitespace()
        .take(3)
        .filter_map(|value| value.parse().ok())
        .collect();
    Some((
        *values.first().unwrap_or(&0.0),
        *values.get(1).unwrap_or(&0.0),
        *values.get(2).unwrap_or(&0.0),
    ))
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
    fn meminfo_without_available_counts_all_used() {
        let mem = MemSample::parse("MemTotal:  100 kB\n").expect("mem");
        assert_eq!(mem.usage(), 1.0);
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
        assert_eq!(parse_loadavg("junk"), Some((0.0, 0.0, 0.0)));
    }
}
