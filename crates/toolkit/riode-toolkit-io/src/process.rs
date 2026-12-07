// Responsibility: Child-process hooks — spawn, line streams, exit events, kill.

use parking_lot::Mutex;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Backlog,
    read_record, spawner_of, Availability, Bridge, BridgeSender, ChildProcess, Feed, ReadError,
    ReadLimits, Record,
};
use std::cell::RefCell;
use std::io::BufReader;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// What one child may cost: a record cap, a payload cap, and how many lines of
/// scrollback a feed keeps.
///
/// Both pipes take it, so neither stream can drift from the other, and the
/// record cap is the one an unterminated line used to defeat.
const PIPE_LIMITS: ReadLimits = ReadLimits {
    max_record: 64 * 1024,
    max_total: 8 * 1024 * 1024,
    max_records: 512,
};

/// How a `Process` ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessExit {
    /// Exit code, when the process exited on its own; `None` on a signal.
    pub code: Option<i32>,
}

/// A spawned child process as reactive state.
#[derive(Clone)]
pub struct Process {
    running: Signal<bool>,
    /// Completed stdout lines, in a window that cannot grow past its cap.
    stdout: Signal<Feed<String>>,
    /// Completed stderr lines, in the same window.
    stderr: Signal<Feed<String>>,
    exit: Signal<Option<ProcessExit>>,
    child: Arc<Mutex<Option<Box<dyn ChildProcess>>>>,
    availability: Availability,
    /// Kept alive: the bridge is the pipe between backend threads and these signals.
    bridge: Bridge<ProcessEvent>,
    /// The lines the reader threads have produced and the pump has not yet
    /// taken. Bounded by the same record cap as the windows, so a child that
    /// prints faster than the frame rate costs a capped queue and a drop count
    /// instead of a growing one.
    lines: Backlog<(bool, Record)>,
    /// Kept alive: every `Copy` handle resolves through the ambient last-active
    /// record, which only holds a weak reference to this runtime.
    _runtime: Rc<RefCell<ReactiveRuntime>>,
}

enum ProcessEvent {
    /// New records are waiting in the backlog. One event per burst, not per
    /// line: the reader announces the transition from empty, and the drain takes
    /// everything it has.
    Lines,
    Exited(ProcessExit),
}

impl Process {
    /// Spawns `command` (argv — never a shell) and streams its output.
    ///
    /// Output lines and the exit land as reactive state via the bridge. An
    /// empty argv degrades the hook (unavailable), it never panics. The
    /// quickshell contract carries over: the child dies with the shell unless
    /// detached spawning is used (not yet exposed).
    ///
    /// The process comes from the runtime's [`Spawner`](riode_toolkit_common::Spawner) — the
    /// system's by default, a scripted one in a test that installed it with
    /// [`set_spawner`](riode_toolkit_common::set_spawner). Without that seam this hook could only
    /// be tested against binaries the machine happens to have.
    pub fn spawn(runtime: Rc<RefCell<ReactiveRuntime>>, command: &[&str]) -> Self {
        let availability = Availability::new(Rc::clone(&runtime));
        let running = Signal::new(Rc::clone(&runtime), true);
        let stdout = Signal::new(Rc::clone(&runtime), Feed::with_limits(PIPE_LIMITS));
        let stderr = Signal::new(Rc::clone(&runtime), Feed::with_limits(PIPE_LIMITS));
        let exit = Signal::new(Rc::clone(&runtime), None);
        let child: Arc<Mutex<Option<Box<dyn ChildProcess>>>> = Arc::new(Mutex::new(None));

        let (bridge, sender) = Bridge::channel();
        let lines: Backlog<(bool, Record)> = Backlog::with_capacity(PIPE_LIMITS.max_records);
        // An empty argv is malformed input, not a panic: the spawner takes the
        // same degraded path as any other spawn failure.
        let spawn = spawner_of(&runtime).spawn(command);

        match spawn {
            Ok(spawned) => {
                *child.lock() = Some(spawned);
                let apply = {
                    let (running, stdout, stderr, exit) = (running, stdout, stderr, exit);
                    let lines = lines.clone();
                    move |event: &ProcessEvent| match event {
                        ProcessEvent::Lines => {
                            let (fresh, dropped) = lines.drain();
                            if dropped > 0 {
                                tracing::warn!(
                                    target: "riode::toolkit",
                                    dropped,
                                    "process output outran the pump; the oldest records are gone"
                                );
                            }
                            let (mut out, mut errs) = (stdout.get(), stderr.get());
                            // A flag per window, not a length comparison: a
                            // saturated window keeps its length while every new
                            // record replaces an old one, so "did it grow" is the
                            // wrong question and would drop the last batch.
                            let (mut out_moved, mut err_moved) = (false, false);
                            for (err, record) in fresh {
                                if err {
                                    errs.push(record.into_string());
                                    err_moved = true;
                                } else {
                                    out.push(record.into_string());
                                    out_moved = true;
                                }
                            }
                            // Only touch a signal whose window actually moved: a
                            // wake-up that carried nothing must not re-render.
                            if out_moved {
                                stdout.set(out);
                            }
                            if err_moved {
                                stderr.set(errs);
                            }
                        }
                        ProcessEvent::Exited(status) => {
                            running.set(false);
                            exit.set(Some(*status));
                        }
                    }
                };
                bridge.on_event(apply);
                stream_pipes(&bridge, &lines, &child);
                reap(sender, child.clone());
                availability.set_available(true);
                availability.set_ready(true);
            }
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "spawn {command:?}: {error}");
                running.set(false);
                availability.set_available(false);
            }
        }
        Self {
            running,
            stdout,
            stderr,
            exit,
            child,
            availability,
            bridge,
            lines,
            _runtime: runtime,
        }
    }

    /// Whether the child process is alive.
    pub fn running(&self) -> Signal<bool> {
        self.running
    }

    /// How many output records this child produced faster than the pump could
    /// take, in its lifetime. Zero on a well-behaved child; a number a UI can
    /// show rather than a fact only the log knows.
    pub fn lost(&self) -> u64 {
        self.lines.lost()
    }

    /// The child's stdout, split into lines as they arrive.
    ///
    /// A [`Feed`] and not a `Vec`: the scrollback is a window by type, so a
    /// chatty child cannot grow the state a view holds.
    pub fn stdout(&self) -> Signal<Feed<String>> {
        self.stdout
    }

    /// The child's stderr, split into lines as they arrive.
    pub fn stderr(&self) -> Signal<Feed<String>> {
        self.stderr
    }

    /// The exit status, once the child has exited.
    pub fn exit(&self) -> Signal<Option<ProcessExit>> {
        self.exit
    }

    /// The availability head: spawn succeeded + exit observed.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Drains backend events into the signals. The host calls this — the
    /// engine at frame seams; a test or daemon in its own loop.
    pub fn pump(&self) -> usize {
        self.bridge.pump()
    }

    /// Kills the process (SIGKILL semantics; signal choices come later).
    pub fn kill(&self) {
        if let Some(child) = self.child.lock().as_mut() {
            child.kill();
        }
    }
}

fn stream_pipes(
    bridge: &Bridge<ProcessEvent>,
    lines: &Backlog<(bool, Record)>,
    child: &Arc<Mutex<Option<Box<dyn ChildProcess>>>>,
) {
    // Stdout and stderr each get a reader thread; records land in the bounded
    // backlog and one wake-up is posted per burst. `read_record` is the bound on
    // one record, the backlog's capacity the bound on the queue, and the Feed
    // windows behind it the bound on what a view holds — three caps, each at the
    // layer that can enforce it.
    for (err, reader) in take_pipes(child) {
        let sender = bridge.sender();
        let lines = lines.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(reader);
            loop {
                match read_record(&mut reader, PIPE_LIMITS) {
                    Ok(record) => {
                        if lines.push((err, record)) {
                            sender.emit(ProcessEvent::Lines);
                        }
                    }
                    // One over-long record is dropped and the reader carries on
                    // with the rest of the stream: a chatty child is not an
                    // error the shell can act on.
                    Err(ReadError::Overrun { limit }) => {
                        tracing::warn!(target: "riode::toolkit", "pipe record over {limit} bytes");
                    }
                    Err(ReadError::NotUtf8) => {
                        tracing::warn!(target: "riode::toolkit", "pipe record is not utf-8");
                    }
                    Err(ReadError::Io(_)) => break,
                }
            }
        });
    }
}

fn take_pipes(
    child: &Arc<Mutex<Option<Box<dyn ChildProcess>>>>,
) -> Vec<(bool, Box<dyn std::io::Read + Send>)> {
    let mut guard = child.lock();
    let child = guard.as_mut().expect("spawned before pipes");
    let stdout = child.take_stdout().map(|r| (false, r));
    let stderr = child.take_stderr().map(|r| (true, r));
    [stdout, stderr].into_iter().flatten().collect()
}

/// The reaper: polls for exit on a backend thread, reports through the bridge.
///
/// Polling (20 ms) instead of blocking `wait()`: the child sits behind a mutex
/// shared with `kill()` and the pipe takers, and a blocked `wait` would hold it.
fn reap(sender: BridgeSender<ProcessEvent>, child: Arc<Mutex<Option<Box<dyn ChildProcess>>>>) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(20));
        let mut guard = child.lock();
        let status = match guard.as_mut().map(|child| child.try_wait()) {
            Some(Ok(Some(code))) => ProcessExit { code },
            Some(Ok(None)) | None => continue,
            Some(Err(error)) => {
                tracing::warn!(target: "riode::toolkit", "wait: {error}");
                ProcessExit { code: None }
            }
        };
        sender.emit(ProcessEvent::Exited(status));
        break;
    });
}
