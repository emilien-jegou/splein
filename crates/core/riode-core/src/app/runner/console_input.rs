// Responsibility: Interactive dev-console key input from the launching terminal.

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use std::collections::VecDeque;
use std::io::{self, IsTerminal};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use winit::event_loop::EventLoopProxy;

#[derive(Clone, Copy, Debug)]
pub(super) enum ConsoleKey {
    Reload,
    ToggleSummary,
    Quit,
}

pub(super) struct ConsoleInput {
    keys: Arc<Mutex<VecDeque<ConsoleKey>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl ConsoleInput {
    pub(super) fn start(proxy: EventLoopProxy<()>, enabled: bool, reload_enabled: bool) -> Self {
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
                if enable_raw_mode().is_err() {
                    return;
                }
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
                        KeyCode::Char('c') | KeyCode::Char('C')
                            if key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            ConsoleKey::Quit
                        }
                        KeyCode::Char('r') | KeyCode::Char('R') if reload_enabled => {
                            ConsoleKey::Reload
                        }
                        KeyCode::Char('s') | KeyCode::Char('S') => ConsoleKey::ToggleSummary,
                        KeyCode::Char('q') | KeyCode::Char('Q') => ConsoleKey::Quit,
                        _ => continue,
                    };
                    keys.lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .push_back(command);
                    let _ = proxy.send_event(());
                }
                let _ = disable_raw_mode();
            }))
        } else {
            None
        };
        Self { keys, stop, worker }
    }

    pub(super) fn drain(&self) -> Vec<ConsoleKey> {
        self.keys
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .drain(..)
            .collect()
    }
}

impl Drop for ConsoleInput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
