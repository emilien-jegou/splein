// Responsibility: Child-process hooks — spawn, line streams, exit events, kill.

use parking_lot::Mutex;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{spawner_of, Availability, Bridge, BridgeSender, ChildProcess};
use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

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
    /// Completed stdout lines, in order.
    stdout: Signal<Vec<String>>,
    /// Completed stderr lines, in order.
    stderr: Signal<Vec<String>>,
    exit: Signal<Option<ProcessExit>>,
    child: Arc<Mutex<Option<Box<dyn ChildProcess>>>>,
    availability: Availability,
    /// Kept alive: the bridge is the pipe between backend threads and these signals.
    bridge: Bridge<ProcessEvent>,
    /// Kept alive: every `Copy` handle resolves through the ambient last-active
    /// record, which only holds a weak reference to this runtime.
    _runtime: Rc<RefCell<ReactiveRuntime>>,
}

enum ProcessEvent {
    Line { err: bool, line: String },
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
        let stdout = Signal::new(Rc::clone(&runtime), Vec::new());
        let stderr = Signal::new(Rc::clone(&runtime), Vec::new());
        let exit = Signal::new(Rc::clone(&runtime), None);
        let child: Arc<Mutex<Option<Box<dyn ChildProcess>>>> = Arc::new(Mutex::new(None));

        let (bridge, sender) = Bridge::channel();
        // An empty argv is malformed input, not a panic: the spawner takes the
        // same degraded path as any other spawn failure.
        let spawn = spawner_of(&runtime).spawn(command);

        match spawn {
            Ok(spawned) => {
                *child.lock() = Some(spawned);
                let apply = {
                    let (running, stdout, stderr, exit) = (running, stdout, stderr, exit);
                    move |event: &ProcessEvent| match event {
                        ProcessEvent::Line { err, line } => {
                            let target = if *err { &stderr } else { &stdout };
                            let mut lines = target.get();
                            lines.push(line.clone());
                            target.set(lines);
                        }
                        ProcessEvent::Exited(status) => {
                            running.set(false);
                            exit.set(Some(*status));
                        }
                    }
                };
                bridge.on_event(apply);
                stream_pipes(&bridge, &child);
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
            _runtime: runtime,
        }
    }

    /// Whether the child process is alive.
    pub fn running(&self) -> Signal<bool> {
        self.running
    }

    /// The child's stdout, split into lines as they arrive.
    pub fn stdout(&self) -> Signal<Vec<String>> {
        self.stdout
    }

    /// The child's stderr, split into lines as they arrive.
    pub fn stderr(&self) -> Signal<Vec<String>> {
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
    child: &Arc<Mutex<Option<Box<dyn ChildProcess>>>>,
) {
    // Stdout and stderr each get a reader thread; lines post through the bridge.
    for (err, reader) in take_pipes(child) {
        let sender = bridge.sender();
        thread::spawn(move || {
            for line in BufReader::new(reader).lines() { // riode-lint: allow(unbounded-read): roadmap/hardening.md — the bounded reader replaces this
                match line {
                    Ok(line) => sender.emit(ProcessEvent::Line { err, line }),
                    Err(error) => {
                        tracing::warn!(target: "riode::toolkit", "read: {error}");
                        break;
                    }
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
