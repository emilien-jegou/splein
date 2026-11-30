// Responsibility: Unix stream client and listener hooks.

use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge, BridgeSender};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::os::unix::net::UnixListener;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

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
                    received.push(line.clone());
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
                    *connect_writer.lock().expect("socket writer lock") = Some(write_half);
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
        if let Some(writer) = self.writer.lock().expect("socket writer lock").as_mut() {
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
        for line in BufReader::new(stream).lines() {
            match line {
                Ok(line) => sender.emit(SocketEvent::Line(line)),
                Err(_) => break,
            }
        }
        sender.emit(SocketEvent::Closed);
    });
}

/// A unix stream listener; each connection's lines land as events.
///
/// The listener thread accepts until the server handle drops; the socket file
/// is removed on drop (quickshell's `SocketServer` contract). Per-connection
/// handlers come with the IPC protocol work; this hook exposes the raw line
/// feed.
pub struct SocketServer {
    /// Received lines with their connection id, in order.
    lines: Signal<Vec<(u64, String)>>,
    availability: Availability,
    listener: Arc<Mutex<Option<UnixListener>>>,
    path: PathBuf,
    /// Kept alive: the bridge is the pipe between backend threads and these signals.
    bridge: Bridge<ServerEvent>,
}

#[derive(Clone)]
enum ServerEvent {
    Line { conn: u64, line: String },
    Closed,
}

impl SocketServer {
    /// Binds `path` and starts accepting.
    pub fn bind(runtime: Rc<RefCell<ReactiveRuntime>>, path: impl Into<String>) -> Self {
        let path = path.into();
        let (bridge, sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let lines = Signal::new(Rc::clone(&runtime), Vec::new());
        let apply = {
            let (lines, availability) = (lines, availability.clone());
            move |event: &ServerEvent| match event {
                ServerEvent::Line { conn, line } => {
                    let mut received = lines.get();
                    received.push((*conn, line.clone()));
                    lines.set(received);
                }
                // A `Closed` is one connection ending, never the server: the
                // listener stays available until its own handle is dropped.
                ServerEvent::Closed => {}
            }
        };
        bridge.on_event(apply);

        // A stale socket file from a previous run must not block the bind.
        std::fs::remove_file(&path).ok();
        match UnixListener::bind(&path) {
            Ok(listener) => {
                let listener = Arc::new(Mutex::new(Some(listener)));
                let accept_listener = listener.clone();
                thread::spawn(move || {
                    accept_loop(sender, accept_listener);
                });
                availability.set_available(true);
                availability.set_ready(true);
                Self {
                    lines,
                    availability,
                    listener,
                    path: PathBuf::from(&path),
                    bridge,
                }
            }
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "bind {path}: {error}");
                availability.set_available(false);
                Self {
                    lines,
                    availability,
                    listener: Arc::new(Mutex::new(None)),
                    path: PathBuf::from(&path),
                    bridge,
                }
            }
        }
    }

    /// Every line received, in arrival order.
    pub fn lines(&self) -> Signal<Vec<(u64, String)>> {
        self.lines
    }

    /// Drains backend events into the signals (host-paced; see `Process::pump`).
    pub fn pump(&self) -> usize {
        self.bridge.pump()
    }

    /// The availability head: bind succeeded + listener alive.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }
}

impl Drop for SocketServer {
    fn drop(&mut self) {
        // Drop closes the listener; removing the socket file is the contract
        // (quickshell removes its socket file when the server goes away).
        if let Some(listener) = self.listener.lock().expect("listener lock").take() {
            drop(listener);
            std::fs::remove_file(&self.path).ok();
        }
    }
}

fn accept_loop(sender: BridgeSender<ServerEvent>, listener: Arc<Mutex<Option<UnixListener>>>) {
    // Non-blocking + short laps: `Drop` closes the listener through the same
    // shared handle, and this loop notices on its next lap instead of parking
    // in `accept` with the lock held.
    let ok = listener
        .lock()
        .expect("listener lock")
        .as_ref()
        .map(|l| l.set_nonblocking(true).is_ok())
        .unwrap_or(false);
    if !ok {
        return;
    }
    static NEXT_CONN: AtomicU64 = AtomicU64::new(0);
    loop {
        let stream = {
            let mut guard = listener.lock().expect("listener lock");
            match guard.as_mut() {
                Some(l) => match l.accept() {
                    Ok((stream, _)) => Some(stream),
                    // No connection waiting; or the handle is gone (dropped).
                    Err(_) => None,
                },
                None => return, // dropped: the server is closed
            }
        };
        match stream {
            Some(stream) => {
                let sender = sender.clone();
                let conn_id = NEXT_CONN.fetch_add(1, Ordering::Relaxed);
                thread::spawn(move || {
                    for line in BufReader::new(stream).lines() {
                        match line {
                            Ok(line) => sender.emit(ServerEvent::Line { conn: conn_id, line }),
                            Err(_) => break,
                        }
                    }
                    sender.emit(ServerEvent::Closed);
                });
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
    }
}
