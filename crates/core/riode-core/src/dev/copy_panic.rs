// Responsibility: The console's `y` — the last panic and the log window before it, onto the clipboard.

use super::console;
use super::journal;
use std::time::Duration;

/// How long the acknowledgement stays on the terminal's last row.
///
/// Long enough to read, short enough that it is gone before it can be mistaken
/// for a log line: `copied!` is feedback, not history.
const ACKNOWLEDGEMENT: Duration = Duration::from_millis(1500);

/// Copies the panic the console last narrated, and says how it went.
///
/// A no-op before any panic: `y` is offered only next to a report, and pressing
/// it in a session that has not failed should not put anything on the clipboard
/// the developer's next paste would surprise them with.
pub(crate) fn copy() {
    let Some(text) = journal::snapshot() else {
        return;
    };
    match push_to_os(&text) {
        Ok(()) => console::notice(
            true,
            &format!("copied! · panic and the log window · {}", size_of(&text)),
            ACKNOWLEDGEMENT,
        ),
        Err(failure) => console::notice(false, &failure, ACKNOWLEDGEMENT),
    }
}

/// Puts `text` on the OS clipboard.
///
/// The handle is built per copy rather than kept: a copy is a human-paced
/// action, so the round trip through the compositor costs nothing, and a stale
/// handle after a display change is the failure this avoids.
#[cfg(feature = "os-clipboard")]
fn push_to_os(text: &str) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| format!("no OS clipboard to copy to · {error}"))?;
    clipboard
        .set_text(text.to_owned())
        .map_err(|error| format!("the clipboard refused the copy · {error}"))
}

/// A build without the clipboard feature can still report that it cannot.
#[cfg(not(feature = "os-clipboard"))]
fn push_to_os(_text: &str) -> Result<(), String> {
    Err("this build has no OS clipboard (`os-clipboard` is off)".to_owned())
}

/// `12.4 KiB` for the acknowledgement: a size a developer can sanity-check
/// against what they expect a stack and five seconds of log to weigh.
fn size_of(text: &str) -> String {
    let bytes = text.len();
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
