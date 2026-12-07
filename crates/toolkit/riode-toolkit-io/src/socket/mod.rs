// Responsibility: Unix stream client hook — one connection's line feed as reactive state.

use parking_lot::Mutex;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{read_record, Availability, Bridge, BridgeSender, Feed, ReadLimits, Record};
use std::cell::RefCell;
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;

mod server;

pub use server::SocketServer;

/// What one connection may cost: a record cap, a payload cap, and how many
/// received lines a feed keeps.
///
/// Both reader threads take it, so the two feeds cannot drift apart, and the
/// record cap is the one that a newline-free stream used to defeat.
const SOCKET_LIMITS: ReadLimits = ReadLimits {
    max_record: 64 * 1024,
    max_total: 8 * 1024 * 1024,
    max_records: 256,
};

/// A connected unix stream client as reactive state.
#[derive(Clone)]
pub struct Socket {
    /// Received lines, in a window that cannot grow past its cap.
    lines: Signal<Feed<String>>,
    /// Whether the stream is connected — the reactive projection of [`Self::writer`].
    ///
    /// Two fields, one fact: `send` needs the stream, a view reads the signal, and the only thing
    /// that may flip one is the event that flips the other. [`SocketEvent::Failed`] and
    /// [`SocketEvent::Closed`] therefore clear the writer as well, so a `send` after the peer hung
    /// up cannot write into a dead stream and report nothing — the bug the two independent facts
    /// allowed.
    connected: Signal<bool>,
    writer: Arc<Mutex<Option<UnixStream>>>,
    availability: Availability,
    /// Kept alive: the bridge is the pipe between backend threads and these signals.
    bridge: Bridge<SocketEvent>,
}

enum SocketEvent {
    /// A record the reader already bounded.
    Line(Record),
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
        let lines = Signal::new(Rc::clone(&runtime), Feed::with_limits(SOCKET_LIMITS));
        let connected = Signal::new(Rc::clone(&runtime), false);
        let writer: Arc<Mutex<Option<UnixStream>>> = Arc::new(Mutex::new(None));

        let apply = {
            let (lines, connected, availability) = (lines, connected, availability.clone());
            // The one door for the transport fact: every event that moves `connected` also moves the
            // writer, so the signal a view reads and the stream `send` writes are never two answers.
            let writer = Arc::clone(&writer);
            move |event: &SocketEvent| match event {
                SocketEvent::Line(record) => {
                    let mut received = lines.get();
                    received.push(record.as_str().to_string());
                    lines.set(received);
                }
                SocketEvent::Connected => {
                    connected.set(true);
                    availability.set_available(true);
                    availability.set_ready(true);
                }
                SocketEvent::Failed | SocketEvent::Closed => {
                    connected.set(false);
                    *writer.lock() = None;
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
    ///
    /// Silently drops while the transport is offline, like every other hook's no-while-unavailable
    /// contract. The check reads the same fact the view reads: the writer is cleared by the event
    /// that clears `connected`, so "offline" and "no stream" cannot disagree.
    pub fn send(&self, line: &str) {
        if !self.connected.get() {
            return;
        }
        if let Some(writer) = self.writer.lock().as_mut() {
            if let Err(error) = writeln!(writer, "{line}") {
                tracing::warn!(target: "riode::toolkit", "send: {error}");
            }
        }
    }

    /// Every line received, in arrival order.
    ///
    /// A [`Feed`] and not a `Vec`: the history is a window by type, so a peer
    /// that keeps talking cannot grow the state a view holds.
    pub fn lines(&self) -> Signal<Feed<String>> {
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
        let mut reader = BufReader::new(stream);
        // `read_record` is the bound: a peer that sends more than one record's
        // worth without a terminator ends the connection instead of growing it.
        while let Ok(record) = read_record(&mut reader, SOCKET_LIMITS) {
            sender.emit(SocketEvent::Line(record));
        }
        sender.emit(SocketEvent::Closed);
    });
}
