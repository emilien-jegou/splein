// Responsibility: The keyboard chord that toggles the inspector, as its own testable mapping.

/// Maps a logical key plus modifier state to "toggle the inspector".
///
/// Here rather than in the extension's event arm because this is the
/// inspector's own vocabulary, mirroring `clipboard_chord`: pure, so the
/// mapping is testable without a window — winit's `KeyEvent` carries
/// crate-private platform data and no test can construct one.
#[cfg(feature = "desktop")]
pub fn inspector_toggle(key: &winit::keyboard::Key, command: bool) -> bool {
    use winit::keyboard::{Key, NamedKey};
    if !command {
        return false;
    }
    match key {
        Key::Named(NamedKey::F12) => true,
        Key::Character(character) => character.to_lowercase() == "i",
        _ => false,
    }
}
