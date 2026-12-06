// Responsibility: Unix stream listener hook — bind, accept, and one line feed per connection.

use super::SOCKET_LIMITS;
use parking_lot::Mutex;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{read_record, Availability, Bridge, BridgeSender, Feed, Record};
use std::cell::RefCell;
use std::io::BufReader;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// A unix stream listener; each connection's lines land as events.
///
/// The listener thread accepts until the server handle drops; the socket file
/// is removed on drop (quickshell's `SocketServer` contract). Per-connection
/// handlers come with the IPC protocol work; this hook exposes the raw line
/// feed.
pub struct SocketServer {
    /// Received lines with their connection id, in a window that cannot grow
    /// past its cap.
    lines: Signal<Feed<(u64, String)>>,
    availability: Availability,
    listener: Arc<Mutex<Option<UnixListener>>>,
    path: PathBuf,
    /// Kept alive: the bridge is the pipe between backend threads and these signals.
    bridge: Bridge<ServerEvent>,
}

#[derive(Clone)]
enum ServerEvent {
    /// A record the reader already bounded.
    Line { conn: u64, record: Record },
    Closed,
}

impl SocketServer {
    /// Binds `path` and starts accepting.
    pub fn bind(runtime: Rc<RefCell<ReactiveRuntime>>, path: impl Into<String>) -> Self {
        let path = path.into();
        let (bridge, sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let lines = Signal::new(Rc::clone(&runtime), Feed::with_limits(SOCKET_LIMITS));
        let apply = move |event: &ServerEvent| match event {
            ServerEvent::Line { conn, record } => {
                // A peer streaming for an hour used to keep every line and re-clone the
                // whole vector per line (O(n²) on the reactive thread). The feed is a
                // window on recent traffic, and its type is what keeps it one.
                let mut received = lines.get();
                received.push((*conn, record.as_str().to_string()));
                lines.set(received);
            }
            // A `Closed` is one connection ending, never the server: the
            // listener stays available until its own handle is dropped.
            ServerEvent::Closed => {}
        };
        bridge.on_event(apply);

        // A *stale* socket file from a previous run must not block the bind — but a
        // live one belongs to another instance, and unlinking it took that instance's
        // clients away (its own drop then removed ours). Probe first.
        if UnixStream::connect(&path).is_ok() {
            tracing::warn!(
                target: "riode::toolkit",
                path = %path,
                "io: another server already holds this socket path; not binding"
            );
            availability.set_available(false);
            return Self {
                lines,
                availability,
                listener: Arc::new(Mutex::new(None)),
                path: PathBuf::from(&path),
                bridge,
            };
        }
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
    pub fn lines(&self) -> Signal<Feed<(u64, String)>> {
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
        if let Some(listener) = self.listener.lock().take() {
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
        .as_ref()
        .map(|l| l.set_nonblocking(true).is_ok())
        .unwrap_or(false);
    if !ok {
        return;
    }
    static NEXT_CONN: AtomicU64 = AtomicU64::new(0);
    loop {
        let stream = {
            let mut guard = listener.lock();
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
                    // Same bound as the client feed: an overrun closes this one
                    // connection, never the listener.
                    let mut reader = BufReader::new(stream);
                    while let Ok(record) = read_record(&mut reader, SOCKET_LIMITS) {
                        sender.emit(ServerEvent::Line {
                            conn: conn_id,
                            record,
                        });
                    }
                    sender.emit(ServerEvent::Closed);
                });
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
    }
}
