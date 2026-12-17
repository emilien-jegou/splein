// Responsibility: Renders one filed incident as a terminal block — the panic's own line first,
// then what only the engine knows.

use super::super::incident::Incident;
use std::io::IsTerminal;

/// Writes one incident to stderr.
///
/// The write error is dropped on purpose: `eprint!` panics when stderr is gone (a
/// closed pipe, a full disk), and a panic inside a panic hook aborts the process —
/// turning the one failure the boundary had already survived into a SIGABRT. A
/// report nobody can read must not be fatal.
pub(super) fn report(incident: &Incident) {
    use std::io::Write;
    let ink = Ink::detect();
    let block = render(incident, ink);
    drop(write!(std::io::stderr(), "{block}"));
    if ink == Ink::Pretty {
        offer_copy(&block);
    }
}

/// Freezes what `y` would copy, and says the key is there.
///
/// The block is kept *beside* the log window rather than reconstructed later:
/// by the time a developer reaches for `y`, five seconds of further output would
/// have pushed the panic out of the ring, which is exactly the report they
/// wanted. The hint prints only where the console can read a key — a piped
/// report has nothing to press.
fn offer_copy(block: &str) {
    if !crate::dev::console::input_available() {
        return;
    }
    crate::dev::journal::keep_snapshot(block);
    use std::io::Write;
    drop(write!(
        std::io::stderr(),
        "  \x1b[2mpress \x1b[0m\x1b[1my\x1b[0m\x1b[2m to copy this and the log window before it\x1b[0m\n"
    ));
}

/// Writes the one line a repeat gets: no head, no stack, just that it is still
/// happening and how often.
pub(super) fn report_repeat(incident: &Incident, total: usize) {
    use std::io::Write;
    drop(write!(
        std::io::stderr(),
        "{}",
        render_repeat(incident, total, Ink::detect())
    ));
}

/// How many stack frames a terminal report shows before it summarises the rest.
const VISIBLE_FRAMES: usize = 10;

/// How many a piped report shows: enough to place the failure, not enough to
/// bury the log. `RUST_BACKTRACE` asks for all of them.
const LOGGED_FRAMES: usize = 6;

/// ANSI styling, resolved once per report.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ink {
    /// Aligned columns and colour, for a terminal.
    Pretty,
    /// Plain lines for a pipe, a log file, or `NO_COLOR`.
    Plain,
}

impl Ink {
    /// Styling for this process's stderr.
    ///
    /// Colour is for a human looking at a terminal: piping to a file gets the
    /// plain form, and `NO_COLOR` always wins.
    pub(super) fn detect() -> Self {
        let no_colour = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
        if no_colour || !std::io::stderr().is_terminal() {
            return Self::Plain;
        }
        Self::Pretty
    }
}

/// The block itself — pure, so the exact wording and layout are pinned by tests.
///
/// The first two lines are the panic's own announcement, because this block is the
/// only writer for a panic a boundary caught. [`head`] says what that shape is and
/// what it deliberately cannot reproduce.
pub(super) fn render(incident: &Incident, ink: Ink) -> String {
    let mut out = head(incident, ink);
    if ink == Ink::Pretty {
        out.push_str("\x1b[1;31mriode\x1b[0m · panic context\n");
    } else {
        out.push_str("riode: panic context\n");
    }
    push_row(&mut out, ink, "chain", &incident.site.chain);
    if !incident.site.origin.is_empty() {
        push_row(&mut out, ink, "origin", &incident.site.origin);
    }
    push_row(&mut out, ink, "thread", thread_name(incident));
    // Both forms carry a stack: a terminal gets a generous one, a log file the
    // top few, and `RUST_BACKTRACE` gets everything.
    let limit = match ink {
        Ink::Pretty => VISIBLE_FRAMES,
        Ink::Plain if backtrace_requested() => usize::MAX,
        Ink::Plain => LOGGED_FRAMES,
    };
    push_stack(&mut out, ink, incident.detail.as_deref(), limit);
    out
}

/// The one line a repeat gets — pure, like [`render`].
///
/// No head and no stack: the head would claim the panic happened again this
/// instant, and the stack would be the same stack. What a reader needs from the
/// hundredth occurrence is that it is still happening, how often, and where.
pub(super) fn render_repeat(incident: &Incident, total: usize, ink: Ink) -> String {
    let mut out = match ink {
        Ink::Pretty => format!("\x1b[1;31mriode\x1b[0m · still failing ×{total}\n"),
        Ink::Plain => format!("riode: still failing ×{total}\n"),
    };
    push_row(&mut out, ink, "where", &incident.site.location);
    push_row(&mut out, ink, "chain", &incident.site.chain);
    push_row(&mut out, ink, "thread", thread_name(incident));
    out
}

/// The panic's own announcement, in std's shape:
/// `thread '{thread}' panicked at {location}:` and the payload on the next line.
///
/// The shape is reproduced because a caught panic has to stay as findable as a
/// fatal one: a log grep, an editor's output parser and a test harness all
/// recognise `panicked at file:line:col`, and none of them should need to know
/// that the engine caught this one.
///
/// It is **not** byte-identical to std, and cannot be. `std::panicking`'s default
/// hook (see `library/std/src/panicking.rs`) writes
///
/// ```text
/// \nthread '{name}' ({tid}) panicked at {location}:\n{msg}
/// ```
///
/// where `{tid}` is `thread::current_os_id()` — `pub(crate)`, with no stable
/// equivalent — and the leading newline exists so the head never continues a
/// half-written line. We match the newline and the `<unnamed>` convention, and we
/// print the thread *name* in the `thread` row instead of an id we cannot read.
/// The rest of the shape has been stable for years; if std renames it, this is
/// the one function to change, and `panic_tests` pins what it produces.
fn head(incident: &Incident, ink: Ink) -> String {
    // The escapes wrap whole lines, never a token inside one: `panicked at
    // file:line:col` has to stay findable as contiguous text by the log greps
    // and harness parsers that look for it.
    let (open, close) = match ink {
        Ink::Pretty => ("\x1b[1;31m", "\x1b[0m"),
        Ink::Plain => ("", ""),
    };
    format!(
        "\n{open}thread '{}' panicked at {}:{close}\n{open}{}{close}\n",
        thread_name(incident),
        incident.site.location,
        incident.message
    )
}

/// The thread a report names: its name, or std's `<unnamed>` for a thread nobody
/// named — which is also what an incident that was never a panic falls back to,
/// since it carries no thread at all.
fn thread_name(incident: &Incident) -> &str {
    match incident.site.thread.as_str() {
        "" => "<unnamed>",
        name => name,
    }
}

fn backtrace_requested() -> bool {
    std::env::var_os("RUST_BACKTRACE").is_some_and(|value| value != "0")
}

fn push_row(out: &mut String, ink: Ink, label: &str, value: &str) {
    match ink {
        Ink::Pretty => out.push_str(&format!("  \x1b[2m{label:<7}\x1b[0m {value}\n")),
        Ink::Plain => out.push_str(&format!("  {label:<7} {value}\n")),
    }
}

fn push_stack(out: &mut String, ink: Ink, backtrace: Option<&str>, limit: usize) {
    let Some(backtrace) = backtrace else {
        return;
    };
    let frames = frames(backtrace);
    if frames.is_empty() {
        return;
    }
    push_row(out, ink, "stack", "");
    for frame in frames.iter().take(limit) {
        match ink {
            Ink::Pretty => out.push_str(&format!("          {}\n", styled_frame(frame))),
            Ink::Plain => out.push_str(&format!("          {frame}\n")),
        }
    }
    if frames.len() > limit {
        out.push_str(&format!("          … {} more\n", frames.len() - limit));
    }
}

/// Splits a `Backtrace` rendering into one line per frame.
///
/// `Backtrace`'s display puts the symbol on one line and its `at file:line` on
/// the next; a report wants them together, so the location rides in parentheses
/// on the frame that names it.
fn frames(backtrace: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in backtrace.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("at ") {
            if let Some(last) = out.last_mut() {
                // A language-internal location is dropped rather than shown: the
                // symbol above already names which std function, and the path it
                // came from is a toolchain directory nobody can open.
                if !language_internal(rest) {
                    last.push_str(" (");
                    last.push_str(rest);
                    last.push(')');
                }
                continue;
            }
        }
        out.push(trimmed.to_string());
    }
    trim_to_panic_site(&mut out);
    renumber(&mut out);
    out
}

/// Whether a frame's location is the language's own source rather than the app's.
///
/// `std`, `core` and `alloc` are compiled into the toolchain, so their paths name
/// a build directory and a commit hash — `/rustc/<hash>/library/core/src/…`, or
/// the nix store's `…/lib/rustlib/src/rust/library/…`. Both are unopenable and
/// both repeat what the symbol on the same line already says, so the report keeps
/// the symbol and drops the file. Everything else stays: a path under the crate
/// (`./crates/…`) is the one a reader can click, and a dependency's is how they
/// learn which version they are looking at.
fn language_internal(location: &str) -> bool {
    location.starts_with("/rustc/") || location.contains("/lib/rustlib/src/rust/")
}

/// A frame as a terminal shows it: the number dim, the location dim-cyan.
///
/// The words are untouched — this only wraps them in escapes — so a reader who
/// pipes the same report gets the same frame, and a grep of a coloured terminal's
/// scrollback still matches the text it did before.
fn styled_frame(frame: &str) -> String {
    let (body, location) = match frame.rsplit_once(" (") {
        Some((body, location)) => match location.strip_suffix(')') {
            Some(location) => (body, Some(location)),
            None => (frame, None),
        },
        None => (frame, None),
    };
    let mut out = String::with_capacity(frame.len() + 24);
    match body.split_once(": ") {
        Some((number, symbol))
            if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            out.push_str(&format!("\x1b[2m{number}:\x1b[0m {symbol}"));
        }
        _ => out.push_str(body),
    }
    if let Some(location) = location {
        out.push_str(&format!(" \x1b[2;36m({location})\x1b[0m"));
    }
    out
}

/// Numbers the frames as shown, so the first one a reader sees is `0`.
///
/// The indices belong to the captured stack, which `trim_to_panic_site` has just
/// shortened; leaving them alone makes the report open on `10:` and read like a
/// bug rather than a choice.
fn renumber(frames: &mut [String]) {
    for (index, frame) in frames.iter_mut().enumerate() {
        let Some((number, rest)) = frame.split_once(": ") else {
            continue;
        };
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        *frame = format!("{index}: {rest}");
    }
}

/// Drops the frames that are the machinery catching the panic rather than the code
/// that panicked.
///
/// The stack is captured *inside* the hook, so the raw one begins with the
/// engine's own capture, a `Box<dyn Fn>::call` shim, and then std's panic entry
/// points — six or so frames before the line the developer actually wrote. Handing
/// those to a reader through a ten-frame window is not a cosmetic problem: it
/// hides the panic site, which is the one frame the report exists to show.
///
/// Only the leading run is cut, and only down to the first frame that is not
/// `std::panicking::` — which is the code that called `panic!`, `unwrap`,
/// `expect` or `assert!`. The stored `Incident::detail` keeps every frame: a crash
/// reporter wants the whole stack, and where to start reading is a presentation
/// decision, not a capture one.
fn trim_to_panic_site(frames: &mut Vec<String>) {
    /// Symbols of the panic machinery, outermost last.
    ///
    /// Matched as text because a backtrace is text: there is no stable way to ask
    /// whether a frame is std's. A release that renames them degrades to showing
    /// the machinery, which is what every backtrace did before this existed.
    const MACHINERY: [&str; 3] = [
        "std::panicking::",
        "core::panicking::",
        "__rustc::rust_begin_unwind",
    ];
    let is_machinery = |frame: &String| MACHINERY.iter().any(|name| frame.contains(name));
    let Some(entry) = frames.iter().position(is_machinery) else {
        return;
    };
    // Everything before the first entry point is the capture plumbing, and the
    // consecutive run from there is the machinery. The frame after the run is the
    // code that called `panic!`, `unwrap`, `expect` or `assert!` — the first one
    // worth reading.
    let mut end = entry;
    while frames.get(end).is_some_and(is_machinery) {
        end += 1;
    }
    frames.drain(..end);
}
