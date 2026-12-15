// Responsibility: The kernel's own performance counters, opened in-process, and the sentence a run
// stores when the kernel refuses them.

#![cfg(target_os = "linux")]

//! Why these and not a timer, in one paragraph: retired instructions, taken branches, elapsed cycles
//! and cache misses are properties of *the code that ran*. A busy host and an idle one report nearly
//! the same numbers, where a wall-clock phase can move twenty percent between two identical runs on
//! a laptop under a compositor. That is why they are worth more than a frame time even though they
//! say less about the frame.
//!
//! **In-process, not through the `perf` tool.** `perf stat -p <pid>` cannot measure a benchmark that
//! runs inside its own process: the tool would have to be the *parent* of what it measures, and a
//! child process attaching to its parent is refused by the kernel's ptrace rule (`yama/ptrace_scope`)
//! even after `perf_event_paranoid` is loosened. Opening the counters directly through
//! `perf_event_open` has no such direction — a process measuring itself is always permitted — so the
//! whole requirement is one sysctl, and the measurement costs no process launch, no temp file and no
//! signal.

use std::collections::BTreeMap;

/// The hardware counters the suite asks for, in the order it opens them, keyed by the name a
/// `perf stat` report would use for the same event.
pub(crate) const WANTED_EVENTS: [&str; 4] = ["instructions", "branches", "cycles", "cache-misses"];

/// `PERF_TYPE_HARDWARE`: the architecture's own counters rather than a raw event id.
const PERF_TYPE_HARDWARE: u32 = 0;
/// `PERF_COUNT_HW_INSTRUCTIONS`: retired instructions, which do not depend on frequency or DVFS.
const HW_INSTRUCTIONS: u64 = 1;
/// `PERF_COUNT_HW_CYCLES`: elapsed core cycles, absent when the PMU is not wired to the clock.
const HW_CYCLES: u64 = 0;
/// `PERF_COUNT_HW_CACHE_MISSES`: last-level misses, the one counter a strided walk moves.
const HW_CACHE_MISSES: u64 = 3;
/// `PERF_COUNT_HW_BRANCH_INSTRUCTIONS`: taken branches, the shape of the control flow.
const HW_BRANCH_INSTRUCTIONS: u64 = 4;

/// The ioctl codes from `linux/perf_event.h`, all `_IO('$', n)`.
const IOC_ENABLE: libc::c_ulong = 0x2400;
const IOC_DISABLE: libc::c_ulong = 0x2401;
const IOC_RESET: libc::c_ulong = 0x2403;

/// The attribute block `perf_event_open` reads, up to `PERF_ATTR_SIZE_VER0` (64 bytes).
///
/// The kernel takes a size and reads only that many bytes, which is what lets this struct stop where
/// it does: every field past `config1` belongs to a later revision and none of them matter for a
/// plain count. `size` is `size_of`, checked by the test below rather than trusted.
#[repr(C)]
#[derive(Clone, Copy)]
struct PerfEventAttr {
    kind: u32,
    size: u32,
    config: u64,
    sample_period: u64,
    sample_type: u64,
    read_format: u64,
    flags: u64,
    wakeup_events: u32,
    bp_type: u32,
    config1: u64,
}

/// Bit 0 of the flag word: start disabled, so the window is opened and reset before it counts.
const FLAG_DISABLED: u64 = 1 << 0;
/// Bit 5: count user space only.
///
/// Not a preference — `perf_event_paranoid` above 1 refuses a counter that includes the kernel, so a
/// group opened with kernel time included fails outright on the default desktop setting. Excluding it
/// also gives the steadier number: a frame's syscalls are the host's business, not the frame's work.
const FLAG_EXCLUDE_KERNEL: u64 = 1 << 5;
/// Bit 6, for the same reason on a hypervisor.
const FLAG_EXCLUDE_HV: u64 = 1 << 6;

const FLAGS: u64 = FLAG_DISABLED | FLAG_EXCLUDE_KERNEL | FLAG_EXCLUDE_HV;

/// How many bytes one count is, which is the `u64` the kernel writes and the length we ask for.
const COUNT_BYTES: usize = size_of::<u64>();

/// Whether the counters can be read here, and the sentence a run stores either way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PmuAvailability {
    /// The kernel let this process open a counter.
    Readable,
    /// It did not, for this reason.
    Denied(String),
}

impl PmuAvailability {
    /// The one line a run records as `pmu_status` — the *host's* answer, recorded once per run.
    ///
    /// Absence is a sentence, never a zero: a counter that could not be read and a counter that
    /// measured nothing are different facts, and a report that cannot tell them apart reads like an
    /// optimization win.
    pub(crate) fn status(&self) -> String {
        match self {
            Self::Readable => format!("available: hardware counters ({})", WANTED_EVENTS.join(",")),
            Self::Denied(reason) => format!("unavailable: {reason}"),
        }
    }
}

/// The advice for one refusal, as a pure function of the errno and the sysctl's level.
///
/// Pure because the interesting cases are precisely the ones this machine cannot produce: every test
/// host either allows the counters or refuses them for one reason, and the mapping from errno to
/// something a reader can *do* is the part worth pinning.
pub(crate) fn refusal(errno: i32, paranoid: Option<u32>) -> String {
    let level = paranoid.map_or_else(
        || "unreadable".to_owned(),
        |level| level.to_string(),
    );
    match errno {
        libc::EACCES | libc::EPERM => format!(
            "the kernel refuses unprivileged counters (kernel.perf_event_paranoid is {level}): set \
             it to 2 (sysctl kernel.perf_event_paranoid=2) or run the measurement as root. The \
             counters are opened in-process, so this is the only knob that matters"
        ),
        libc::ENOENT | libc::EOPNOTSUPP | libc::ENODEV => format!(
            "this kernel exposes no hardware counter for the event (errno {errno}); a virtual \
             machine without a vPMU reports this, and nothing on the read side can fix it"
        ),
        libc::ENOSYS => "perf_event_open is not implemented on this kernel".to_owned(),
        libc::EMFILE | libc::ENFILE => format!(
            "no file descriptor was left for a counter (errno {errno}): raise the ulimit, or ask for \
             fewer events"
        ),
        other => format!("perf_event_open was refused with errno {other}"),
    }
}

/// Reads one refused open as the sentence a report shows.
pub(crate) fn refusal_of(errno: i32) -> String {
    refusal(errno, paranoid_level())
}

/// Probes this machine by opening the cheapest counter and closing it again.
///
/// An attempt rather than a classification: whether `perf` is installed and what the sysctl says are
/// both proxies, and the only fact that decides a run is whether the kernel hands this process a
/// counter. One open is cheap, happens once per run, and cannot lie.
pub(crate) fn probe() -> PmuAvailability {
    match open_counter(HW_INSTRUCTIONS) {
        Ok(fd) => {
            // SAFETY: `fd` is a counter this process opened and has not closed; closing it releases
            // the kernel's reference and touches no memory of ours.
            let _ = unsafe { libc::close(fd) };
            PmuAvailability::Readable
        }
        Err(errno) => PmuAvailability::Denied(refusal_of(errno)),
    }
}

/// The kernel's `perf_event_paranoid` level, absent when the file does not exist.
fn paranoid_level() -> Option<u32> {
    std::fs::read_to_string("/proc/sys/kernel/perf_event_paranoid")
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// One live measurement: four counters counting this process until [`Self::finish`].
///
/// Opened once per window rather than sampled: a counter group's own setup is real work, and a
/// sampler would repeat it per tick and count the repetition.
pub(crate) struct PmuSampler {
    /// The open descriptors, each paired with the event name a report calls it by.
    open: Vec<(&'static str, libc::c_int)>,
}

impl PmuSampler {
    /// Opens the counter group for this process, or says what the kernel refused.
    ///
    /// A partial group is finished rather than abandoned: an event this CPU does not implement (a
    /// VM without a vPMU exposes none) should cost that one counter, not the measurement.
    pub(crate) fn start() -> Result<Self, String> {
        let mut open = Vec::with_capacity(WANTED_EVENTS.len());
        let mut first_refusal = None;
        for (name, config) in [
            ("instructions", HW_INSTRUCTIONS),
            ("branches", HW_BRANCH_INSTRUCTIONS),
            ("cycles", HW_CYCLES),
            ("cache-misses", HW_CACHE_MISSES),
        ] {
            match open_counter(config) {
                Ok(fd) => {
                    // SAFETY: `fd` is a counter, and both ioctls take it as their only argument.
                    // RESET zeroes the counters, ENABLE starts them counting this process.
                    let _ = unsafe { libc::ioctl(fd, IOC_RESET) };
                    let _ = unsafe { libc::ioctl(fd, IOC_ENABLE) };
                    open.push((name, fd));
                }
                Err(errno) => {
                    first_refusal.get_or_insert(errno);
                }
            }
        }
        if open.is_empty() {
            return Err(refusal_of(first_refusal.unwrap_or(libc::EACCES)));
        }
        Ok(Self { open })
    }

    /// Stops the counters and reads what they counted.
    pub(crate) fn finish(self) -> PmuReading {
        let mut counters = BTreeMap::new();
        for (name, fd) in self.open {
            let mut value: u64 = 0;
            // SAFETY: `fd` is a counter this process opened and has not closed, and the buffer is a
            // live `u64` of the length stated. A count with `read_format = 0` is one `u64`.
            let read = unsafe {
                let _ = libc::ioctl(fd, IOC_DISABLE);
                libc::read(fd, (&raw mut value).cast::<libc::c_void>(), COUNT_BYTES)
            };
            // SAFETY: closing the descriptor this loop owns, once, before it leaves scope.
            let _ = unsafe { libc::close(fd) };
            if usize::try_from(read).is_ok_and(|read| read == COUNT_BYTES) {
                counters.insert(name.to_owned(), value);
            }
        }
        PmuReading { counters }
    }
}

/// What one window counted, and what to say when it counted nothing.
pub(crate) struct PmuReading {
    pub(crate) counters: BTreeMap<String, u64>,
}

impl PmuReading {
    /// The one line a run records as `pmu_measurement` — the *window's* answer.
    ///
    /// `pmu_status` says whether the host allows counters at all, once, before any window runs. This
    /// says what came back from this one, over how many frames, and it is the sentence a report reads
    /// before it trusts a number of zero.
    pub(crate) fn status(&self, frames: u64) -> String {
        if self.counters.is_empty() {
            return "unavailable: the counters were opened and no event came back".to_owned();
        }
        format!(
            "available: {} of {} counters over {frames} frames",
            self.counters.len(),
            WANTED_EVENTS.len()
        )
    }
}

/// Opens one counter for this process, or returns the errno that stopped it.
///
/// `pid` is this process rather than `0`: with a process id the kernel attaches the counter to every
/// thread of the task, which is what "the frame's CPU work" means on a renderer with workers. It is
/// still the caller's *own* task, and a process measuring itself is not subject to the ptrace rule.
fn open_counter(config: u64) -> Result<libc::c_int, i32> {
    let attr = PerfEventAttr {
        kind: PERF_TYPE_HARDWARE,
        size: size_of::<PerfEventAttr>() as u32,
        config,
        sample_period: 0,
        sample_type: 0,
        read_format: 0,
        flags: FLAGS,
        wakeup_events: 0,
        bp_type: 0,
        config1: 0,
    };
    // The fact of the measurement: the *calling* process, wherever it is scheduled, as a standalone
    // counter with no group and no flags. Named locals rather than casts in the call, because a
    // variadic argument list infers nothing and a cast there would be the only reading of it.
    let pid: libc::pid_t = libc::pid_t::try_from(std::process::id()).unwrap_or(0);
    let any_cpu: libc::c_int = -1;
    let no_group: libc::c_int = -1;
    let no_flags: libc::c_ulong = 0;
    // SAFETY: `perf_event_open` takes the attribute block by pointer and reads exactly the `size`
    // bytes the block declares, which is `size_of::<PerfEventAttr>` here.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_perf_event_open,
            &raw const attr,
            pid,
            any_cpu,
            no_group,
            no_flags,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0));
    }
    libc::c_int::try_from(fd).map_err(|_| libc::EMFILE)
}

#[cfg(test)]
#[path = "counters_tests.rs"]
mod tests;
