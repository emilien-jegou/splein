// Responsibility: Facade of riode-toolkit-monitor — the use_monitor hook.

mod head;
mod proc;

pub use head::{net_rates, mem_usage_fraction, Monitor, MonitorEvent, NetRate};
pub use proc::{parse_loadavg, parse_net_dev, CpuSample, MemSample, NetSample};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{Bridge, BridgeSender, Cancel};
use std::cell::RefCell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

/// How often /proc is re-read.
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// System statistics as reactive state: cpu/memory usage, per-interface
/// counters, load averages. Read from `/proc`; a source-path override keeps
/// the hook testable (and usable in sandboxes).
/// System statistics, as a status widget would read them:
///
/// ```rust,no_run
/// use riode_toolkit_monitor::{use_monitor, mem_usage_fraction};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let monitor = use_monitor(Rc::clone(&runtime));
///
/// monitor.cpu_usage().get();     // Option<f32>, 0..=1, from sample deltas
/// monitor.load().get();          // the 1/5/15 load averages
/// let _mem = mem_usage_fraction(&monitor, Rc::clone(&runtime));
/// ```
pub fn use_monitor(runtime: Rc<RefCell<ReactiveRuntime>>) -> Monitor {
    use_monitor_at(
        runtime,
        Source {
            stat: "/proc/stat".into(),
            meminfo: "/proc/meminfo".into(),
            net_dev: "/proc/net/dev".into(),
            loadavg: "/proc/loadavg".into(),
        },
    )
}

/// The /proc file paths the hook reads.
#[derive(Clone, Debug)]
pub struct Source {
    pub stat: String,
    pub meminfo: String,
    pub net_dev: String,
    pub loadavg: String,
}

/// [`use_monitor`] with explicit source paths (tests, sandboxes).
pub fn use_monitor_at(runtime: Rc<RefCell<ReactiveRuntime>>, source: Source) -> Monitor {
    let monitor = Monitor::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::channel();
    let monitor_pump = monitor.clone();
    bridge.on_event(move |event: &MonitorEvent| monitor_pump.handle(event));
    let (lease, cancel) =
        riode_toolkit_common::Subscription::cancellable(&runtime, Rc::new(move || bridge.pump()));
    // A thread the process refuses to start is an environment condition, not a
    // panic: the head degrades like it does when /proc is unreadable.
    let spawned = thread::Builder::new()
        .name("riode-monitor".into())
        .spawn(move || run_backend(source, sender, cancel));
    if let Err(error) = spawned {
        tracing::warn!(target: "riode::toolkit", "monitor: cannot start the sampler: {error}");
        monitor.handle(&MonitorEvent::Gone);
    }
    monitor.with_lease(lease)
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// The sampling loop: one read per file per tick, marshalled through the
/// bridge. Exits (emitting `Gone`) when /proc disappears — and exits without
/// emitting anything when the head that owns it is dropped, because a head
/// nobody holds has no one to tell.
fn run_backend(source: Source, sender: BridgeSender<MonitorEvent>, cancel: Cancel) {
    let waiter = cancel.waiter();
    loop {
        let cpu = read(&source.stat).and_then(|text| CpuSample::parse(&text));
        let mem = read(&source.meminfo).and_then(|text| MemSample::parse(&text));
        let net = read(&source.net_dev).map(|text| parse_net_dev(&text)).unwrap_or_default();
        let load = read(&source.loadavg).and_then(|text| parse_loadavg(&text));
        if cpu.is_none() && mem.is_none() {
            sender.emit(MonitorEvent::Gone);
            return;
        }
        sender.emit(MonitorEvent::Sample {
            cpu,
            mem,
            net,
            load,
        });
        if waiter.wait(POLL_INTERVAL) {
            return;
        }
    }
}

