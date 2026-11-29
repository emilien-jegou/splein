// Responsibility: Guards the protocol copy the scanner reads against the one the plugin ships.

//! `item_hints.rs` generates its client bindings from `protocols/riode-item-v1.xml`, which is a
//! copy of the file the plugin ships and a hand-written server header mirrors. Two copies of a
//! wire format is exactly the kind of drift no compiler catches: the scanner happily generates
//! bindings for a request the peer never declared, and the failure shows up as a hint that
//! silently does nothing.
//!
//! So the copies are compared, not promised. This is the test the comment in `item_hints.rs` used
//! to be.

/// The bridge crate's copy, and the plugin's, both relative to this crate.
const THEIRS: &str = "../../../plugins/hyprland-plugin-riode/protocols/riode-item-v1.xml";

fn protocol_copy() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/riode-item-v1.xml");
    std::fs::read_to_string(path).expect("the crate's own protocol copy")
}

#[test]
fn the_protocol_copy_matches_the_one_the_plugin_ships() {
    let theirs_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../plugins/hyprland-plugin-riode/protocols/riode-item-v1.xml"
    );
    let theirs = std::fs::read_to_string(theirs_path)
        .unwrap_or_else(|error| panic!("{THEIRS} is missing or unreadable: {error}"));
    assert!(
        protocol_copy() == theirs,
        "the bridge crate's protocol copy and the plugin's at {THEIRS} differ: regenerate one from \
         the other, then regenerate the helper's hand-written server header to match"
    );
}

/// The interface version the crate binds and the version the XML declares have to agree, because
/// binding above what the peer advertises is a loop of failed `bind` calls.
#[test]
fn the_bound_version_is_the_version_the_protocol_declares() {
    let xml = protocol_copy();
    let declared: u32 = xml
        .split("<interface name=\"riode_item_v1\" version=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .and_then(|version| version.parse().ok())
        .expect("riode_item_v1 declares a version");
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/item_hints.rs"))
        .expect("the client module");
    let bound: u32 = source
        .split("globals.bind(qh, ")
        .nth(1)
        .and_then(|rest| rest.split("..=").nth(1))
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|version| version.parse().ok())
        .expect("the manager bind names an upper version");
    assert_eq!(
        bound, declared,
        "bind_item_manager must accept exactly the version the protocol declares"
    );
}
