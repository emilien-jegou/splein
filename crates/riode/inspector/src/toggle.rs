// Responsibility: The keyboard chord that toggles the inspector, as its own testable mapping.

/// Maps a logical key plus modifier state to "toggle the inspector".
///
/// Here rather than in the extension's event arm because this is the
/// inspector's own vocabulary, mirroring `clipboard_chord`: pure, so the
/// mapping is testable without a window, and written against the engine's key
/// vocabulary rather than a platform's.
#[cfg(feature = "desktop")]
pub fn inspector_toggle(key: &riode_core::input::KeyCode, command: bool) -> bool {
    use riode_core::input::KeyCode;
    // F12 carries no text, so it needs no modifier: it is the key a machine with no chord to spare
    // gets.
    if matches!(key, KeyCode::Function(12)) {
        return true;
    }
    if !command {
        return false;
    }
    match key {
        KeyCode::Char(character) => character.eq_ignore_ascii_case(&'i'),
        _ => false,
    }
}
