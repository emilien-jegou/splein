// Responsibility: Proof that a drag's payload reaches the receiver's pipe, and that an unoffered type writes nothing.

use std::io::Read;
use std::os::fd::FromRawFd;

use smithay_client_toolkit::data_device_manager::WritePipe;

use riode_shared::input::DragPayload;

use super::serve;

/// A pipe whose write end is wrapped the way the compositor hands one over, and whose read end is
/// what a receiving application would hold.
fn pipe() -> (WritePipe, std::fs::File) {
    let mut fds = [0i32; 2];
    // `libc::pipe` is the honest way to get a socket-grade pipe here: both ends must outlive the
    // `WritePipe` conversion, and only the raw pair gives that.
    // SAFETY: two `c_int`s of room, which is what `pipe(2)` writes and all it writes.
    let created = unsafe { libc::pipe(fds.as_mut_ptr()) };
    assert_eq!(created, 0, "pipe(2) failed");
    // SAFETY: `pipe(2)` returned 0, so both descriptors are open and neither is owned by anything
    // else — this takes the only copy of each.
    let write = unsafe { std::os::fd::OwnedFd::from_raw_fd(fds[1]) };
    // SAFETY: the same pair, the other end.
    let read = unsafe { std::fs::File::from_raw_fd(fds[0]) };
    (WritePipe::from(write), read)
}

/// A file drag answers a URI-list request with the list the receiver can parse.
#[test]
fn a_file_drag_writes_its_uri_list() {
    let payload = DragPayload::Files(vec![std::path::PathBuf::from("/home/you/My Notes.txt")]);
    let (write, mut read) = pipe();
    serve(&payload, "text/uri-list", write);
    let mut body = String::new();
    read.read_to_string(&mut body).expect("readable");
    assert_eq!(body, "file:///home/you/My%20Notes.txt\r\n");
}

/// A text drag answers a plain-text request with the text itself.
#[test]
fn a_text_drag_writes_its_text() {
    let payload = DragPayload::Text("hello".into());
    let (write, mut read) = pipe();
    serve(&payload, "text/plain;charset=utf-8", write);
    let mut body = String::new();
    read.read_to_string(&mut body).expect("readable");
    assert_eq!(body, "hello");
}

/// A type the drag never offered closes the pipe with nothing in it rather than substituting
/// something plausible.
#[test]
fn an_unoffered_type_writes_nothing() {
    let payload = DragPayload::Text("hello".into());
    let (write, mut read) = pipe();
    serve(&payload, "text/uri-list", write);
    let mut body = String::new();
    read.read_to_string(&mut body).expect("readable");
    assert!(body.is_empty(), "wrote {body:?} for a type it never offered");
}
