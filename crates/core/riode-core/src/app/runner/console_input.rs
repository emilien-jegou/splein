// Responsibility: Interactive dev-console key input from the launching terminal.

use super::imports::Waker;
use super::terminal::RawInput;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::io::{self, IsTerminal};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub(super) enum ConsoleKey {
    Reload,
    ToggleSummary,
    /// `y`: put the last panic and the log window before it on the clipboard.
    CopyPanic,
    Quit,
}

pub(super) struct ConsoleInput {
    keys: Arc<Mutex<VecDeque<ConsoleKey>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl ConsoleInput {
    pub(super) fn start(waker: Waker, enabled: bool, reload_enabled: bool) -> Self {
        let keys = Arc::new(Mutex::new(VecDeque::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = if enabled
            && io::stdin().is_terminal()
            && io::stderr().is_terminal()
            && std::env::var("TERM").map_or(true, |term| term != "dumb")
        {
            let keys = Arc::clone(&keys);
            let stop = Arc::clone(&stop);
            Some(thread::spawn(move || {
                // Raw *input* only: output stays cooked, so a `\n` is a newline
                // for the banner and the panic narrator alike. The guard restores
                // the terminal on the way out, and a signal handler does it if
                // this thread never gets to run its destructors.
                let Some(raw) = RawInput::acquire() else {
                    return;
                };
                while !stop.load(Ordering::Relaxed) {
                    if !event::poll(Duration::from_millis(100)).unwrap_or(false) {
                        continue;
                    }
                    let Ok(Event::Key(key)) = event::read() else {
                        continue;
                    };
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }
                    let command = match key.code {
                        // Unreachable where `ISIG` is on, which is everywhere
                        // `RawInput` can keep output cooked — a terminal without
                        // `termios` sends the byte instead.
                        KeyCode::Char('c') | KeyCode::Char('C')
                            if key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            ConsoleKey::Quit
                        }
                        KeyCode::Char('r') | KeyCode::Char('R') if reload_enabled => {
                            ConsoleKey::Reload
                        }
                        KeyCode::Char('s') | KeyCode::Char('S') => ConsoleKey::ToggleSummary,
                        KeyCode::Char('y') | KeyCode::Char('Y') => ConsoleKey::CopyPanic,
                        KeyCode::Char('q') | KeyCode::Char('Q') => ConsoleKey::Quit,
                        _ => continue,
                    };
                    keys.lock()
                        .push_back(command);
                    waker.wake();
                }
                drop(raw);
            }))
        } else {
            None
        };
        Self { keys, stop, worker }
    }

    pub(super) fn drain(&self) -> Vec<ConsoleKey> {
        self.keys
            .lock()
            .drain(..)
            .collect()
    }
}

impl Drop for ConsoleInput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            drop(worker.join());
        }
    }
}
