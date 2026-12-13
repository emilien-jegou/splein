// Responsibility: Proof that a dragged payload offers the right MIME types and encodes them the way receivers read.

use super::{file_uri, DragPayload};
use std::path::{Path, PathBuf};

/// A file drag offers the URI list and the GNOME spelling, in that order, and nothing else.
#[test]
fn a_file_drag_offers_the_two_uri_spellings() {
    let drag = DragPayload::Files(vec![PathBuf::from("/home/you/a.txt")]);
    assert_eq!(
        drag.mime_types(),
        &["text/uri-list", "x-special/gnome-copied-files"]
    );
    assert!(drag.bytes_for("text/html").is_none());
    assert!(drag.bytes_for("text/plain").is_none(), "a path is not text");
}

/// The URI list is one CRLF-terminated absolute URI per file, decoded by any file manager.
#[test]
fn the_uri_list_is_one_uri_per_line() {
    let drag = DragPayload::Files(vec![
        PathBuf::from("/home/you/a.txt"),
        PathBuf::from("/home/you/My Notes.txt"),
    ]);
    let bytes = drag.bytes_for("text/uri-list").expect("offered");
    assert_eq!(
        String::from_utf8(bytes).expect("utf-8"),
        "file:///home/you/a.txt\r\nfile:///home/you/My%20Notes.txt\r\n"
    );
}

/// The GNOME spelling states the action first, so a target that checks it accepts the drop.
#[test]
fn the_gnome_spelling_states_the_action() {
    let drag = DragPayload::Files(vec![PathBuf::from("/tmp/x.png")]);
    let bytes = drag
        .bytes_for("x-special/gnome-copied-files")
        .expect("offered");
    assert_eq!(
        String::from_utf8(bytes).expect("utf-8"),
        "copy\nfile:///tmp/x.png\n"
    );
}

/// A text drag answers every text spelling a target might ask for, and no other type.
#[test]
fn a_text_drag_answers_every_text_spelling() {
    let drag = DragPayload::Text("hello".into());
    assert_eq!(drag.bytes_for("text/plain"), Some(b"hello".to_vec()));
    assert_eq!(drag.bytes_for("text/plain;charset=utf-8"), Some(b"hello".to_vec()));
    assert_eq!(drag.bytes_for("UTF8_STRING"), Some(b"hello".to_vec()));
    assert!(drag.bytes_for("text/uri-list").is_none());
    assert!(drag.bytes_for("image/png").is_none());
}

/// The shortcuts read the payload the way a caller built it.
#[test]
fn the_payload_reads_back() {
    let files = DragPayload::Files(vec![PathBuf::from("/a")]);
    assert_eq!(files.paths(), &[PathBuf::from("/a")]);
    assert_eq!(files.text(), "");

    let text = DragPayload::Text("hello".into());
    assert!(text.paths().is_empty());
    assert_eq!(text.text(), "hello");
}

/// A space, a hash and a percent are escaped; a relative path is refused rather than guessed at.
#[test]
fn a_path_is_escaped_where_it_is_not_uri_safe() {
    assert_eq!(
        file_uri(Path::new("/home/you/a b#c%d.txt")).as_deref(),
        Some("file:///home/you/a%20b%23c%25d.txt")
    );
    assert_eq!(file_uri(Path::new("a.txt")), None);
    assert_eq!(file_uri(Path::new("../up")), None);
    assert_eq!(
        file_uri(Path::new("/café/x.txt")).as_deref(),
        Some("file:///caf%C3%A9/x.txt")
    );
}

/// A relative path silently drops out of the list instead of becoming a wrong URI.
#[test]
fn a_relative_path_is_left_out_of_the_list() {
    let drag = DragPayload::Files(vec![PathBuf::from("/ok/a"), PathBuf::from("relative")]);
    let bytes = drag.bytes_for("text/uri-list").expect("offered");
    assert_eq!(String::from_utf8(bytes).expect("utf-8"), "file:///ok/a\r\n");
}
