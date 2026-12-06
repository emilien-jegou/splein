// Responsibility: The monitor head — cpu/memory/network/load as reactive state.

use crate::proc::{CpuSample, MemSample, NetSample};
use riode_core::reactive::{Computed, ReactiveRuntime, Signal};
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// Monitor backend events, marshalled to the reactive thread.
#[derive(Clone, Debug)]
pub enum MonitorEvent {
    /// One sampling tick landed.
    Sample {
        /// CPU counters since boot, `None` when `/proc/stat` was unreadable this tick.
        cpu: Option<CpuSample>,
        /// Memory snapshot, `None` when `/proc/meminfo` was unreadable this tick.
        mem: Option<MemSample>,
        /// Per-interface byte counters.
        net: Vec<NetSample>,
        /// The three load averages, `None` when unreadable this tick.
        load: Option<(f32, f32, f32)>,
    },
    /// The backing `/proc` source became unreachable (never on Linux, but tests and sandboxes exist).
    Gone,
}

/// The monitor head: cumulative counters as state, usage rates as computed
/// values (deltas between the last two samples — the shell reads a number,
/// not a counter).
#[derive(Clone)]
pub struct Monitor {
    /// Cpu busy fraction 0..1 since the previous sample.
    cpu_usage: Signal<Option<f32>>,
    /// Memory used fraction 0..1 from the last sample.
    mem_usage: Signal<Option<f32>>,
    /// Per-interface byte counters (rates are the shell's delta job — these
    /// are cumulative since boot).
    net: Signal<Vec<NetSample>>,
    /// The three load averages.
    load: Signal<(f32, f32, f32)>,
    /// Whether the backing source is alive and current.
    availability: Availability,
    /// The previous CPU sample, for rate computation.
    cpu: RefCell<Option<CpuSample>>,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl Monitor {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: no samples yet. Tests feed [`MonitorEvent`]s through [`Monitor::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            cpu_usage: Signal::new(Rc::clone(&runtime), None),
            mem_usage: Signal::new(Rc::clone(&runtime), None),
            net: Signal::new(Rc::clone(&runtime), Vec::new()),
            load: Signal::new(Rc::clone(&runtime), (0.0, 0.0, 0.0)),
            availability: Availability::new(runtime),
            cpu: RefCell::new(None),
        }
    }

    /// Cpu busy fraction 0..1, `None` until two samples have landed.
    pub fn cpu_usage(&self) -> Signal<Option<f32>> {
        self.cpu_usage
    }

    /// Memory used fraction 0..1, `None` until the first sample.
    pub fn mem_usage(&self) -> Signal<Option<f32>> {
        self.mem_usage
    }

    /// Per-interface byte counters (rates are the shell's delta job, or the
    /// counters' own — these are cumulative since boot).
    pub fn net(&self) -> Signal<Vec<NetSample>> {
        self.net
    }

    /// The three load averages.
    pub fn load(&self) -> Signal<(f32, f32, f32)> {
        self.load
    }

    /// Whether the backing source is alive and current.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &MonitorEvent) {
        match event {
            MonitorEvent::Sample { cpu, mem, net, load } => {
                // The first sample is what `ready` means: the source answered.
                self.availability.set_available(true);
                self.availability.set_ready(true);
                if let Some(mem) = mem {
                    self.mem_usage.set(Some(mem.usage()));
                }
                if let Some(cpu) = cpu {
                    let mut earlier = self.cpu.borrow_mut();
                    let usage = earlier.as_ref().and_then(|prev| cpu.usage_since(prev));
                    if usage.is_some() {
                        self.cpu_usage.set(usage);
                    }
                    *earlier = Some(*cpu);
                }
                self.net.set(net.clone());
                if let Some(load) = load {
                    self.load.set(*load);
                }
            }
            MonitorEvent::Gone => {
                // A measurement from before the outage is not a measurement
                // now. Clearing the retention baseline with the readings is
                // what stops the next sample computing a rate across the gap.
                self.availability.lost();
                self.cpu_usage.set(None);
                self.mem_usage.set(None);
                self.net.set(Vec::new());
                self.load.set((0.0, 0.0, 0.0));
                *self.cpu.borrow_mut() = None;
            }
        }
    }
}

/// One interface's rx/tx rate in bytes/s since the previous net sample.
pub struct NetRate {
    /// The interface name, as spelled in `/proc/net/dev`.
    pub interface: String,
    /// Bytes received per second over the interval.
    pub rx_per_sec: f64,
    /// Bytes transmitted per second over the interval.
    pub tx_per_sec: f64,
}

/// Computes rates between two net samples taken one `interval` apart.
///
/// The interval is a `Duration`, not a seconds `f64`, because it is a length of
/// time: a float accepted zero, negatives, `NaN` and infinity, and each of those
/// divided the byte delta into a rate nobody can use — `inf`, `NaN`, or a
/// negative one. A `Duration` can only be zero, and zero is checked once here:
/// no interval, no rates.
pub fn net_rates(earlier: &[NetSample], later: &[NetSample], interval: Duration) -> Vec<NetRate> {
    let interval_secs = interval.as_secs_f64();
    if interval_secs <= 0.0 {
        return Vec::new();
    }
    later
        .iter()
        .filter_map(|later| {
            let before = earlier.iter().find(|e| e.interface == later.interface)?;
            Some(NetRate {
                interface: later.interface.clone(),
                rx_per_sec: (later.rx_bytes.saturating_sub(before.rx_bytes)) as f64 / interval_secs,
                tx_per_sec: (later.tx_bytes.saturating_sub(before.tx_bytes)) as f64 / interval_secs,
            })
        })
        .collect()
}

/// A computed over the current mem usage with a guaranteed default (0.0
/// before the first sample) — convenience for text renderers.
pub fn mem_usage_fraction(monitor: &Monitor, runtime: Rc<RefCell<ReactiveRuntime>>) -> Computed<f32> {
    let usage = monitor.mem_usage();
    Computed::new(runtime, move || usage.get().unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proc::{parse_loadavg, parse_net_dev};

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::new()))
    }

    #[test]
    fn a_zero_interval_yields_no_rates() {
        let earlier = parse_net_dev("h\nh\n eth0: 1000 0 0 0 0 0 0 0 500 0 0 0 0 0 0 0\n");
        let later = parse_net_dev("h\nh\n eth0: 2000 0 0 0 0 0 0 0 900 0 0 0 0 0 0 0\n");
        assert!(
            net_rates(&earlier, &later, Duration::ZERO).is_empty(),
            "no interval is not an infinite rate"
        );
        // A real interval still answers, and the rate is the delta over it.
        let rates = net_rates(&earlier, &later, Duration::from_secs(2));
        assert_eq!(rates.len(), 1);
        assert_eq!(rates[0].rx_per_sec, 500.0);
        assert_eq!(rates[0].tx_per_sec, 200.0);
    }

    /// One sample, so the tests below read as events rather than struct literals.
    fn sample(monitor: &Monitor, stat: &str) {
        monitor.handle(&MonitorEvent::Sample {
            cpu: CpuSample::parse(stat),
            mem: None,
            net: Vec::new(),
            load: None,
        });
    }

    #[test]
    fn gone_clears_every_measurement_and_readiness() {
        let rt = runtime();
        let _ambient = riode_core::reactive::ambient_guard(&rt);
        let monitor = Monitor::new(rt);
        sample(&monitor, "cpu  100 0 50 200 25 5 2 0 0 0");
        assert!(monitor.availability().ready().get(), "a sample is what `ready` means");

        monitor.handle(&MonitorEvent::Gone);

        assert!(!monitor.availability().available().get());
        assert!(!monitor.availability().ready().get(), "a gone source is not ready");
        assert_eq!(monitor.cpu_usage().get(), None);
        assert_eq!(monitor.mem_usage().get(), None);
        assert!(monitor.net().get().is_empty());
        assert_eq!(monitor.load().get(), (0.0, 0.0, 0.0));
    }

    #[test]
    fn no_cpu_rate_spans_an_outage() {
        let rt = runtime();
        let _ambient = riode_core::reactive::ambient_guard(&rt);
        let monitor = Monitor::new(rt);
        sample(&monitor, "cpu  100 0 50 200 25 5 2 0 0 0");
        sample(&monitor, "cpu  200 0 150 300 45 15 4 0 0 0");
        assert!(monitor.cpu_usage().get().is_some(), "two samples make a rate");

        // The source disappears, then comes back: the rate between the two is
        // not a rate, it is the gap.
        monitor.handle(&MonitorEvent::Gone);
        sample(&monitor, "cpu  300 0 250 400 65 25 6 0 0 0");
        assert_eq!(
            monitor.cpu_usage().get(),
            None,
            "a sample after an outage has no baseline, so it reports no rate"
        );
        sample(&monitor, "cpu  400 0 350 500 85 35 8 0 0 0");
        assert!(monitor.cpu_usage().get().is_some(), "the next pair is a rate again");
    }

    #[test]
    fn two_samples_produce_a_cpu_rate() {
        let rt = runtime();
        let _ambient = riode_core::reactive::ambient_guard(&rt);
        let monitor = Monitor::new(rt);
        let cpu = CpuSample::parse("cpu  100 0 50 200 25 5 2 0 0 0").unwrap();
        monitor.handle(&MonitorEvent::Sample {
            cpu: Some(cpu),
            mem: Some(MemSample {
                total_kib: 100,
                available_kib: 50,
            }),
            net: Vec::new(),
            load: Some((1.0, 2.0, 3.0)),
        });
        // first sample: no rate yet, memory usage already known
        assert_eq!(monitor.cpu_usage().get(), None);
        assert_eq!(monitor.mem_usage().get(), Some(0.5));
        let later = CpuSample::parse("cpu  200 0 150 300 45 15 4 0 0 0").unwrap();
        monitor.handle(&MonitorEvent::Sample {
            cpu: Some(later),
            mem: None,
            net: Vec::new(),
            load: None,
        });
        assert!((monitor.cpu_usage().get().unwrap() - 212.0 / 332.0).abs() < 0.001);
        // unchanged head values persist across a partial sample
        assert_eq!(monitor.load().get(), (1.0, 2.0, 3.0));
    }

    #[test]
    fn net_rates_delta_over_the_interval() {
        let earlier = parse_net_dev("h\nh\n eth0: 100 0 0 0 0 0 0 0 10 0 0 0 0 0 0 0\n");
        let later = parse_net_dev("h\nh\n eth0: 300 0 0 0 0 0 0 0 60 0 0 0 0 0 0 0\n");
        let rates = net_rates(&earlier, &later, Duration::from_secs(2));
        assert_eq!(rates.len(), 1);
        assert_eq!(rates[0].rx_per_sec, 100.0);
        assert_eq!(rates[0].tx_per_sec, 25.0);
    }

    #[test]
    fn gone_degrades() {
        let rt = runtime();
        let _ambient = riode_core::reactive::ambient_guard(&rt);
        let monitor = Monitor::new(rt);
        monitor.handle(&MonitorEvent::Sample {
            cpu: None,
            mem: None,
            net: Vec::new(),
            load: parse_loadavg("1 2 3 x"),
        });
        monitor.handle(&MonitorEvent::Gone);
        assert!(!monitor.availability().available().get());
    }
}
