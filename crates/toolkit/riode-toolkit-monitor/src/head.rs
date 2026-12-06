// Responsibility: The monitor head — cpu/memory/network/load as reactive state.

use crate::proc::{CpuSample, MemSample, NetSample};
use riode_core::reactive::{Computed, ReactiveRuntime, Signal};
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::rc::Rc;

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
                self.availability.set_available(true);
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
            MonitorEvent::Gone => self.availability.set_available(false),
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

/// Computes rates between two net samples of the same tick interval.
pub fn net_rates(earlier: &[NetSample], later: &[NetSample], interval_secs: f64) -> Vec<NetRate> {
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
        let rates = net_rates(&earlier, &later, 2.0);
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
