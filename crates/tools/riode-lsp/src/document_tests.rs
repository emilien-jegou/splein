// Responsibility: Proof that an editor's UTF-16 position lands on the byte the cursor is at.

use super::Document;

/// The first line and the line after it, by bytes.
#[test]
fn a_position_maps_to_the_byte_it_names() {
    let document = Document::new("use riode::prelude::*;\n\nview! {\n    <row gap=8 />\n}\n");
    assert_eq!(document.offset_at(0, 0), 0);
    assert_eq!(document.offset_at(0, 4), 4);
    assert_eq!(document.offset_at(1, 0), 23);
    assert_eq!(document.offset_at(3, 4), 36);
}

/// `character` is UTF-16 code units: an accent is one unit and two bytes, and 🎉 is a surrogate pair —
/// two units and four bytes. A byte-counting server would be off by one per accent and three per such
/// emoji, which is the difference between a menu under the cursor and a menu three characters away.
#[test]
fn a_position_counts_utf16_units_not_bytes() {
    let document = Document::new("// café 🎉 x\n<row />\n");
    // Units: `/`0 `/`1 ` `2 `c`3 `a`4 `f`5 `é`6 ` `7 🎉8-9 ` `10 `x`11.
    // Bytes: the accent takes 6..8, the emoji 9..13.
    assert_eq!(document.offset_at(0, 7), 8, "the space before the emoji");
    assert_eq!(document.offset_at(0, 10), 13, "the space after the emoji");
    assert_eq!(document.offset_at(0, 11), 14, "the x");
}

/// A position past the end of a line clamps to the end of it: the client asked, so an answer exists.
#[test]
fn a_position_past_the_line_clamps() {
    let document = Document::new("<row />\n<col />\n");
    assert_eq!(document.offset_at(0, 400), 7);
    assert_eq!(document.offset_at(9, 0), document.text().len());
}

/// A full-sync change replaces the text, and a change to a document nobody opened is ignored.
#[test]
fn changes_replace_and_unknown_uris_are_ignored() {
    let mut documents = super::Documents::default();
    documents.open("file:///a.rs", "<row />");
    documents.replace("file:///a.rs", "<col />");
    assert_eq!(documents.get("file:///a.rs").map(Document::text), Some("<col />"));
    documents.replace("file:///b.rs", "<g />");
    assert!(documents.get("file:///b.rs").is_none());
    documents.close("file:///a.rs");
    assert!(documents.get("file:///a.rs").is_none());
}
