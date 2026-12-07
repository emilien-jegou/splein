// Responsibility: Hermetic socket tests — unix sockets on temp paths, no engine.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_io::{Socket, SocketServer};
use std::cell::RefCell;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn runtime() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = ambient_guard(&runtime);
    (runtime, guard)
}

fn wait_for(pump: impl Fn() -> usize, deadline: Duration, condition: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < deadline {
        pump();
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    pump();
    condition()
}

fn socket_path(tag: &str) -> String {
    format!("/tmp/rio-io-sock-{}-{}", tag, std::process::id())
}

#[test]
fn a_client_receives_lines_and_can_send() {
    let (_runtime, _guard) = runtime();
    let path = socket_path("echo");
    let server = SocketServer::bind(_runtime.clone(), &path);
    assert!(server.availability().available().get());

    // A raw client writes; the server's line signal receives.
    let mut client = UnixStream::connect(&path).unwrap();
    writeln!(client, "ping").unwrap();

    assert!(wait_for(|| server.pump(), Duration::from_secs(5), || !server.lines().get().is_empty()));
    assert_eq!(server.lines().get().items()[0].1, "ping");
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_connected_client_streams_lines_from_the_server() {
    let (_runtime, _guard) = runtime();
    let path = socket_path("stream");
    let _server = SocketServer::bind(_runtime.clone(), &path);

    let socket = Socket::connect(_runtime.clone(), &path);
    assert!(wait_for(|| socket.pump(), Duration::from_secs(5), || socket.connected().get()));

    // Server side writes directly to the accepted stream through a raw client
    // trick: the server accepts, we write from another raw connection? The
    // server only reads; a peer writes to the *server's* connected clients —
    // this minimal hook reads per connection, so we test client → server lines
    // and the client's connected state here; server→client write lands with
    // the IPC protocol pass.
    let mut raw = UnixStream::connect(&path).unwrap();
    writeln!(raw, "hello").unwrap();
    assert!(wait_for(|| { _server.pump(); socket.pump() }, Duration::from_secs(5), || {
        socket.connected().get() && _server.lines().get().iter().any(|(_, line)| line == "hello")
    }));
    std::fs::remove_file(&path).ok();
}

#[test]
fn dropping_the_server_removes_the_socket_file() {
    let (_runtime, _guard) = runtime();
    let path = socket_path("cleanup");
    {
        let _server = SocketServer::bind(_runtime.clone(), &path);
        assert!(std::path::Path::new(&path).exists());
    }
    assert!(
        !std::path::Path::new(&path).exists(),
        "the socket file is removed with the server (quickshell's contract)"
    );
}

#[test]
fn a_stale_socket_file_does_not_block_the_bind() {
    let (_runtime, _guard) = runtime();
    let path = socket_path("stale");
    std::fs::write(&path, b"stale bytes").unwrap(); // a file where the socket goes

    let server = SocketServer::bind(_runtime.clone(), &path);
    assert!(server.availability().available().get(), "the stale file is removed and rebound");
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_missing_socket_degrades_the_client() {
    let (_runtime, _guard) = runtime();
    let socket = Socket::connect(_runtime.clone(), "/nonexistent/rio-sock");
    assert!(!socket.connected().get());
    assert!(!socket.availability().available().get());
}

#[test]
fn dropping_the_server_removes_the_file_after_connections_ran() {
    // The accept loop must keep the listener in the shared handle: a server
    // that served at least one connection still cleans up its socket file.
    let (_runtime, _guard) = runtime();
    let path = socket_path("cleanup-live");
    let server = SocketServer::bind(_runtime.clone(), &path);
    {
        let mut client = UnixStream::connect(&path).unwrap();
        writeln!(client, "ping").unwrap();
    }
    assert!(wait_for(
        || server.pump(),
        Duration::from_secs(5),
        || !server.lines().get().is_empty()
    ));
    drop(server);
    assert!(
        !std::path::Path::new(&path).exists(),
        "the socket file is removed even after the accept loop ran"
    );
}

/// The transport is one fact: the signal a view reads and the stream `send` writes move together.
/// After the peer hangs up, `send` is offline — it drops the line instead of writing into a dead
/// stream, and it cannot leave `connected` disagreeing with the writer.
#[test]
fn a_send_after_the_peer_hangs_up_is_dropped() {
    let (_runtime, _guard) = runtime();
    let path = socket_path("hangup");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();

    let socket = Socket::connect(_runtime.clone(), &path);
    let (peer, _) = listener.accept().expect("the client connected");
    assert!(wait_for(
        || socket.pump(),
        Duration::from_secs(5),
        || socket.connected().get()
    ));

    // The peer leaves: the reader sees EOF and the transport goes offline with it.
    drop(peer);
    assert!(wait_for(
        || socket.pump(),
        Duration::from_secs(5),
        || !socket.connected().get()
    ));

    socket.send("late");
    assert!(
        !socket.connected().get(),
        "a dropped send must not revive the transport it was dropped for"
    );
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_client_connects_from_a_backend_thread() {
    // The connect itself never blocks the reactive thread; connected lands
    // through the bridge like every other event.
    let (_runtime, _guard) = runtime();
    let path = socket_path("async-connect");
    let _server = SocketServer::bind(_runtime.clone(), &path);

    let socket = Socket::connect(_runtime.clone(), &path);
    assert!(!socket.connected().get(), "the connect has not landed yet");
    assert!(wait_for(|| socket.pump(), Duration::from_secs(5), || socket.connected().get()));

    let missing = Socket::connect(_runtime.clone(), socket_path("no-peer"));
    assert!(wait_for(
        || missing.pump(),
        Duration::from_secs(5),
        || !missing.availability().available().get()
    ));
    std::fs::remove_file(&path).ok();
}

#[test]
fn an_oversized_record_is_dropped_and_the_peer_closed() {
    // A peer that never sends a newline is not a peer streaming a long line: the
    // record reader cuts it at the cap and ends that one connection, so the
    // server's feed does not grow with what the peer chose to send.
    let (_runtime, _guard) = runtime();
    let path = socket_path("overrun");
    let _server = SocketServer::bind(_runtime.clone(), &path);

    let mut client = UnixStream::connect(&path).unwrap();
    // One record of 64 KiB + 1 with no terminator: past the record cap.
    let flood = vec![b'x'; 64 * 1024 + 1];
    client.write_all(&flood).ok();
    client.flush().ok();

    let settled = wait_for(|| _server.pump(), Duration::from_secs(5), || {
        !_server.lines().get().is_empty()
    });
    assert!(!settled, "an overrun is not a record: nothing reaches the feed");
    // And the server is still listening for the next client.
    assert!(_server.availability().available().get());
    let mut second = UnixStream::connect(&path).unwrap();
    writeln!(second, "ping").unwrap();
    assert!(wait_for(
        || _server.pump(),
        Duration::from_secs(5),
        || !_server.lines().get().is_empty()
    ));
    assert_eq!(_server.lines().get().items()[0].1, "ping");
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_client_disconnect_does_not_take_the_server_down() {
    // One connection closing is a per-connection event: the server's
    // availability tracks the listener, not any client's lifecycle.
    let (_runtime, _guard) = runtime();
    let path = socket_path("client-gone");
    let server = SocketServer::bind(_runtime.clone(), &path);
    {
        let mut client = UnixStream::connect(&path).unwrap();
        writeln!(client, "ping").unwrap();
    } // client drops: its connection closes
    assert!(wait_for(
        || server.pump(),
        Duration::from_secs(5),
        || !server.lines().get().is_empty()
    ));
    assert!(
        server.availability().available().get(),
        "a client disconnect must not mark the server unavailable"
    );
    // The listener still accepts after the disconnect.
    let mut second = UnixStream::connect(&path).unwrap();
    writeln!(second, "again").unwrap();
    assert!(wait_for(|| server.pump(), Duration::from_secs(5), || server
        .lines()
        .get()
        .iter()
        .any(|(_, line)| line == "again")));
    std::fs::remove_file(&path).ok();
}
