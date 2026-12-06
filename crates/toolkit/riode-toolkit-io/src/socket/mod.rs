// Responsibility: Unix stream client hook — one connection's line feed as reactive state.

use parking_lot::Mutex;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge, BridgeSender};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;

mod server;

pub use server::SocketServer;

/// How many received lines a feed keeps. Older lines are dropped, because a peer
/// streaming for hours must not grow a signal — and re-cloning that vector per line
/// was quadratic work on the reactive thread.
const MAX_RECEIVED_LINES: usize = 256;

/// Appends to the feed, dropping the oldest lines past the cap. The cap is the
/// contract for every line feed in this module, so neither one states it twice.
fn push_capped<T>(feed: &mut Vec<T>, item: T) {
    feed.push(item);
    let excess = feed.len().saturating_sub(MAX_RECEIVED_LINES);
    if excess > 0 {
        feed.drain(..excess);
    }
}

/// A connected unix stream client as reactive state.
#[derive(Clone)]
pub struct Socket {
    /// Received lines, in order (split on `\n`).
    lines: Signal<Vec<String>>,
    /// Whether the stream is connected.
    connected: Signal<bool>,
    writer: Arc<Mutex<Option<UnixStream>>>,
    availability: Availability,
    /// Kept alive: the bridge is the pipe between backend threads and these signals.
    bridge: Bridge<SocketEvent>,
}

enum SocketEvent {
    Line(String),
    Connected,
    Failed,
    Closed,
}

impl Socket {
    /// Connects to `path` on a backend thread; received lines land live.
    ///
    /// The connect itself never touches the reactive thread: a stalled peer
    /// must not freeze the shell. Until the `Connected` event is pumped, `send`
    /// silently drops (the same no-while-unavailable contract as every hook).
    pub fn connect(runtime: Rc<RefCell<ReactiveRuntime>>, path: impl Into<String>) -> Self {
        let path = path.into();
        let (bridge, sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let lines = Signal::new(Rc::clone(&runtime), Vec::new());
        let connected = Signal::new(Rc::clone(&runtime), false);
        let writer: Arc<Mutex<Option<UnixStream>>> = Arc::new(Mutex::new(None));

        let apply = {
            let (lines, connected, availability) = (lines, connected, availability.clone());
            move |event: &SocketEvent| match event {
                SocketEvent::Line(line) => {
                    let mut received = lines.get();
                    push_capped(&mut received, line.clone());
                    lines.set(received);
                }
                SocketEvent::Connected => {
                    connected.set(true);
                    availability.set_available(true);
                    availability.set_ready(true);
                }
                SocketEvent::Failed | SocketEvent::Closed => {
                    connected.set(false);
                    availability.set_available(false);
                }
            }
        };
        bridge.on_event(apply);

        let connect_path = path.clone();
        let connect_writer = Arc::clone(&writer);
        thread::spawn(move || {
            let stream = match UnixStream::connect(&connect_path) {
                Ok(stream) => stream,
                Err(error) => {
                    tracing::warn!(target: "riode::toolkit", "connect {connect_path}: {error}");
                    sender.emit(SocketEvent::Failed);
                    return;
                }
            };
            match stream.try_clone() {
                Ok(write_half) => {
                    *connect_writer.lock() = Some(write_half);
                }
                Err(error) => {
                    tracing::warn!(target: "riode::toolkit", "clone stream: {error}");
                }
            }
            // The reader is spawned after the connect lands, so the bridge
            // delivers `Connected` before any line it reads.
            sender.emit(SocketEvent::Connected);
            spawn_reader(sender, stream);
        });
        Self {
            lines,
            connected,
            writer,
            availability,
            bridge,
        }
    }

    /// Sends one line (newline appended).
    pub fn send(&self, line: &str) {
        if let Some(writer) = self.writer.lock().as_mut() {
            if let Err(error) = writeln!(writer, "{line}") {
                tracing::warn!(target: "riode::toolkit", "send: {error}");
            }
        }
    }

    /// Every line received, in arrival order.
    pub fn lines(&self) -> Signal<Vec<String>> {
        self.lines
    }

    /// Whether the socket is currently connected.
    pub fn connected(&self) -> Signal<bool> {
        self.connected
    }

    /// Drains backend events into the signals (host-paced; see `Process::pump`).
    pub fn pump(&self) -> usize {
        self.bridge.pump()
    }

    /// The availability head: connect succeeded + stream alive.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }
}

fn spawn_reader(sender: BridgeSender<SocketEvent>, stream: UnixStream) {
    thread::spawn(move || {
        for line in BufReader::new(stream).lines() { // riode-lint: allow(unbounded-read): roadmap/hardening.md — the bounded reader replaces this
            match line {
                Ok(line) => sender.emit(SocketEvent::Line(line)),
                Err(_) => break,
            }
        }
        sender.emit(SocketEvent::Closed);
    });
}
