// Responsibility: The last seconds of developer output, held in memory so a panic can hand them over
// with itself.

//! # Why keep a copy of what already went to the terminal
//!
//! A developer reporting a panic has a screenshot and nothing else: the lines
//! that led to it scrolled by while the window was what they were looking at.
//! The console's `y` closes that gap by putting the panic *and* the log window
//! before it on the clipboard — which means the lines have to be kept somewhere
//! after they are printed, and the ring here is that somewhere.
//!
//! Two producers write to it: the console's own lifecycle lines and the tracing
//! subscriber's output. Both go through [`record`], which strips styling (a
//! clipboard is not a terminal) and trims by age, so the cost of the ring is
//! paid per printed line rather than per frame.

use parking_lot::Mutex;
use std::io::Write;
use tracing_subscriber::fmt::MakeWriter;
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How much history the ring keeps. Five seconds covers a click, a hot reload's
/// first error, and the frame that panicked in the middle of them.
const WINDOW: Duration = Duration::from_secs(5);

/// The hard cap, for a burst: a five-second window of tracing at full tilt is
/// tens of thousands of lines, and a clipboard of those helps nobody.
const MAX_ROWS: usize = 4000;

/// One printed line, and when it was printed.
struct Row {
    at: Instant,
    stamp: String,
    line: String,
}

#[derive(Default)]
struct Journal {
    rows: VecDeque<Row>,
    /// What the console's `y` would copy: a panic block and the window before
    /// it, frozen at the moment it was narrated.
    snapshot: Option<String>,
}

fn journal() -> &'static Mutex<Journal> {
    static JOURNAL: OnceLock<Mutex<Journal>> = OnceLock::new();
    JOURNAL.get_or_init(|| Mutex::new(Journal::default()))
}

/// Records one printed line, styling stripped.
pub(crate) fn record(line: &str) {
    let line = super::console::strip_ansi(line);
    if line.trim().is_empty() {
        return;
    }
    let now = Instant::now();
    let mut journal = journal().lock();
    journal.rows.push_back(Row {
        at: now,
        stamp: super::console::local_time(),
        line: line.trim_end().to_owned(),
    });
    while journal.rows.front().is_some_and(|row| {
        now.duration_since(row.at) > WINDOW || journal.rows.len() > MAX_ROWS
    }) {
        journal.rows.pop_front();
    }
}

/// Freezes what `y` copies: `text` is the panic block, prefixed here with the
/// window that led to it.
pub(crate) fn keep_snapshot(block: &str) {
    let mut journal = journal().lock();
    let mut snapshot = recent_of(&journal);
    snapshot.push('\n');
    // The narrator's block opens with a newline of its own (it never continues a
    // half-written line), which would leave two blank rows in the middle of a
    // paste. One is enough to separate the window from the panic.
    snapshot.push_str(block.trim_start_matches('\n'));
    journal.snapshot = Some(snapshot);
}

/// What the console's `y` copies, if a panic has been narrated.
pub(crate) fn snapshot() -> Option<String> {
    journal().lock().snapshot.clone()
}

fn recent_of(journal: &Journal) -> String {
    let mut out = String::new();
    for row in &journal.rows {
        out.push_str(&stamped(&row.stamp, &row.line));
        out.push('\n');
    }
    out
}

/// A line with the time it was recorded, unless it carries its own clock.
///
/// Two producers feed the ring: the console, whose lines open with the clock it
/// printed, and the tracing subscriber, whose lines do not. Stamping the first
/// would put two clocks on one line.
fn stamped(stamp: &str, line: &str) -> String {
    if begins_with_clock(line) {
        return line.to_owned();
    }
    format!("{stamp}  {line}")
}

/// Whether a line opens with `HH:MM:SS`, which is the console's own prefix.
fn begins_with_clock(line: &str) -> bool {
    let bytes = line.as_bytes();
    bytes.len() >= 8
        && bytes[2] == b':'
        && bytes[5] == b':'
        && bytes[..2].iter().all(u8::is_ascii_digit)
        && bytes[3..5].iter().all(u8::is_ascii_digit)
        && bytes[6..8].iter().all(u8::is_ascii_digit)
}

/// The subscriber's writer: forwards every byte to stderr and records each
/// finished line on the way past.
///
/// The subscriber owns the formatting, so this only ever sees bytes; it splits on
/// the newline because a line is what the ring keeps, and holds a partial line
/// between calls because a writer is not promised whole lines.
#[derive(Clone, Copy, Default)]
pub(crate) struct Tee;

impl<'a> MakeWriter<'a> for Tee {
    type Writer = TeeWriter;

    fn make_writer(&'a self) -> Self::Writer {
        TeeWriter::default()
    }
}

/// One write through [`Tee`].
#[derive(Default)]
pub(crate) struct TeeWriter {
    partial: String,
}

impl Write for TeeWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        std::io::stderr().write_all(buf)?;
        self.partial
            .push_str(&String::from_utf8_lossy(buf));
        while let Some(end) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=end).collect();
            record(&line);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::stderr().flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one thing `y` promises: what led here, then the panic, uncoloured.
    #[test]
    fn the_snapshot_is_the_window_then_the_panic() {
        record("\u{1b}[2m11:00:00\u{1b}[0m  ✓ Ready");
        record("  riode error: boom");
        keep_snapshot("\nthread 'main' panicked at src/a.rs:1:1:\nboom\n");
        let snapshot = snapshot().expect("a panic was narrated");
        assert!(
            snapshot.contains("✓ Ready"),
            "styling never reaches a clipboard: {snapshot:?}"
        );
        assert!(!snapshot.contains('\u{1b}'), "{snapshot:?}");
        assert!(snapshot.contains("riode error: boom"), "{snapshot:?}");
        assert!(
            snapshot.trim_end().ends_with("boom"),
            "the panic is the last thing in the paste: {snapshot:?}"
        );
        let (window, block) = snapshot.split_once("\n\n").expect("window, then blank, then block");
        assert!(window.contains("Ready"), "{snapshot:?}");
        assert!(block.starts_with("thread 'main' panicked"), "{snapshot:?}");
    }
}
