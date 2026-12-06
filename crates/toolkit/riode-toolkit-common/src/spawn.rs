// Responsibility: The injectable process spawner every process-shaped toolkit reads.

// A hook that calls `Command::spawn` directly can only be tested against real binaries: the test
// then depends on what is installed (`/bin/sh`, `sleep`, `echo`), on the machine's PATH, and on a
// deadline long enough for a scheduler to get around to it. So spawning is a trait, and the value
// lives on the runtime the way the clock does — one spawner per runtime, installable by a test
// before it mounts anything.

use std::cell::RefCell;
use std::io::{self, Read};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::shared::{Runtime, Shared};

/// A running child as the toolkit sees it: two pipes, a kill, and a non-blocking exit poll.
///
/// The last one is `try_wait`, not `wait`, for a reason worth keeping: the hook shares the child
/// behind a mutex with `kill`, so a reaper thread that blocked in `wait` would hold the lock and
/// `kill` could never take it. Polling is what lets both exist.
pub trait ChildProcess: Send {
    /// The stdout pipe, taken once. `None` when the spawn asked for no pipe.
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>>;
    /// The stderr pipe, taken once.
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>>;
    /// Kills it — SIGKILL semantics; signal choices come later.
    fn kill(&mut self);
    /// `Ok(None)` while it runs, `Ok(Some(code))` once it has exited, and a `None` code when a
    /// signal ended it.
    fn try_wait(&mut self) -> io::Result<Option<Option<i32>>>;
}

/// Where child processes come from.
///
/// Not `Send`: the toolkit is single-threaded by construction (the reactive graph is
/// `Rc`/`RefCell`), and the child it produces is what reaches a thread.
pub trait Spawner: 'static {
    /// Starts `argv` — a program and its arguments, never a shell.
    fn spawn(&self, argv: &[&str]) -> io::Result<Box<dyn ChildProcess>>;
}

/// The operating system. The default.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemSpawner;

/// A child spawned by [`SystemSpawner`], in the toolkit's terms.
struct SystemChild(std::process::Child);

impl ChildProcess for SystemChild {
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.0.stdout.take().map(|out| Box::new(out) as _)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.0.stderr.take().map(|err| Box::new(err) as _)
    }

    fn kill(&mut self) {
        self.0.kill().ok();
    }

    fn try_wait(&mut self) -> io::Result<Option<Option<i32>>> {
        self.0.try_wait().map(|exited| exited.map(|status| status.code()))
    }
}

impl Spawner for SystemSpawner {
    fn spawn(&self, argv: &[&str]) -> io::Result<Box<dyn ChildProcess>> {
        use std::process::{Command, Stdio};
        let Some((program, args)) = argv.split_first() else {
            // Malformed input, not a panic: the caller degrades like any other
            // spawn failure.
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command"));
        };
        let child = Command::new(program)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null())
            .spawn()?;
        Ok(Box::new(SystemChild(child)))
    }
}

/// The spawner for this runtime, installed on first use.
pub fn spawner_of(runtime: &Runtime) -> Shared<SpawnSlot> {
    Shared::with(runtime, SpawnSlot::default)
}

/// Replaces this runtime's spawner.
///
/// Written *through* the slot, not into a new one: a hook that already cloned the slot keeps
/// reading it, so installing a fake before mounting reaches the hook that mounts after.
pub fn set_spawner(runtime: &Runtime, spawner: impl Spawner) -> Shared<SpawnSlot> {
    let slot = spawner_of(runtime);
    slot.install(spawner);
    slot
}

/// The indirection that lets one runtime hold any spawner.
#[derive(Clone)]
pub struct SpawnSlot {
    spawner: Rc<RefCell<Rc<dyn Spawner>>>,
}

impl SpawnSlot {
    /// Wraps a spawner.
    pub fn new(spawner: impl Spawner) -> Self {
        Self {
            spawner: Rc::new(RefCell::new(Rc::new(spawner))),
        }
    }

    /// Swaps the spawner every clone of this slot reads.
    pub fn install(&self, spawner: impl Spawner) {
        *self.spawner.borrow_mut() = Rc::new(spawner);
    }

    /// Starts `argv` on the installed spawner.
    pub fn spawn(&self, argv: &[&str]) -> io::Result<Box<dyn ChildProcess>> {
        self.spawner.borrow().spawn(argv)
    }
}

impl Default for SpawnSlot {
    fn default() -> Self {
        Self::new(SystemSpawner)
    }
}

/// A child whose output and exit a test states, so no test depends on an installed binary.
///
/// Its pipes are cursors over bytes the test wrote, so "the line arrived" is decided by reading
/// rather than by a scheduler; only the reaper thread still needs a moment, and what it waits on is
/// a thread's next poll, not a program.
#[derive(Clone, Debug, Default)]
pub struct ScriptedChild {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    code: Option<i32>,
    /// `true` for a child that keeps running until killed, then exits on a signal.
    hangs: bool,
    killed: Arc<AtomicBool>,
}

impl ScriptedChild {
    /// A child that prints `stdout`, then `stderr`, then exits with `code`.
    pub fn new(stdout: &str, stderr: &str, code: i32) -> Self {
        Self {
            stdout: stdout.as_bytes().to_vec(),
            stderr: stderr.as_bytes().to_vec(),
            code: Some(code),
            hangs: false,
            killed: Arc::default(),
        }
    }

    /// A child that keeps running until it is killed, then exits on a signal.
    pub fn hanging() -> Self {
        Self {
            hangs: true,
            code: None,
            ..Self::default()
        }
    }
}

impl ChildProcess for ScriptedChild {
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        Some(Box::new(io::Cursor::new(std::mem::take(&mut self.stdout))))
    }

    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        Some(Box::new(io::Cursor::new(std::mem::take(&mut self.stderr))))
    }

    fn kill(&mut self) {
        self.killed.store(true, Ordering::Relaxed);
    }

    fn try_wait(&mut self) -> io::Result<Option<Option<i32>>> {
        let killed = self.killed.load(Ordering::Relaxed);
        if self.hangs && !killed {
            return Ok(None);
        }
        Ok(Some(if killed { None } else { self.code }))
    }
}

/// A spawner that hands out prepared children and records what was asked for.
#[derive(Clone, Default)]
pub struct ScriptedSpawner {
    /// Children handed out per spawn, in order; the last repeats.
    script: Rc<RefCell<Vec<ScriptedChild>>>,
    /// Every argv it was asked for.
    asked: Rc<RefCell<Vec<Vec<String>>>>,
}

impl ScriptedSpawner {
    /// A spawner for one child.
    pub fn new(child: ScriptedChild) -> Self {
        Self {
            script: Rc::new(RefCell::new(vec![child])),
            asked: Rc::default(),
        }
    }

    /// A spawner for several children, one per spawn, the last repeating.
    pub fn sequence(children: Vec<ScriptedChild>) -> Self {
        Self {
            script: Rc::new(RefCell::new(children)),
            asked: Rc::default(),
        }
    }

    /// The argv of every spawn, in order.
    pub fn asked(&self) -> Vec<Vec<String>> {
        self.asked.borrow().clone()
    }
}

impl Spawner for ScriptedSpawner {
    fn spawn(&self, argv: &[&str]) -> io::Result<Box<dyn ChildProcess>> {
        self.asked
            .borrow_mut()
            .push(argv.iter().map(|arg| (*arg).to_string()).collect());
        let mut script = self.script.borrow_mut();
        let next = if script.len() > 1 { script.remove(0) } else { script[0].clone() };
        Ok(Box::new(next))
    }
}
