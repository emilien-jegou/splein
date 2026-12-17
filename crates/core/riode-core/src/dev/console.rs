// Responsibility: Human-readable development lifecycle output.

// The build-progress half of this file prints what the code-swap loop is doing. Without the
// `hot-reload` feature there is no loop, so those printers have no caller — which is the
// absence meant, not a loose end: the display ships with the machinery that feeds it.
#![cfg_attr(not(feature = "hot-reload"), allow(dead_code))]

use super::imports::*;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use parking_lot::Mutex;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

// One finished console line: the write a developer reads, and the copy the
// journal keeps so a panic can hand the last seconds of output to the clipboard
// with itself. The newline is a plain `\n` — the console never leaves the
// terminal's output flags raw, so the kernel expands it (see
// `app::runner::terminal`).
macro_rules! writeln {
    ($writer:expr, $($arg:tt)*) => {{
        let line = format!($($arg)*);
        $crate::dev::journal::record(&line);
        std::io::Write::write_fmt(&mut $writer, format_args!("{line}\n"))
    }};
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DevConsole {
    #[default]
    Normal,
    Verbose,
    Off,
}

impl DevConsole {
    fn enabled(self) -> bool {
        self != Self::Off
    }
}

/// Whether stderr is a terminal a human is looking at.
///
/// The single definition for this module: `NO_COLOR` set *and non-empty* opts out,
/// per the spec — an exported-but-blank `NO_COLOR=` keeps colour, which is what
/// the panic reporter already does.
fn terminal_ui() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
        && io::stderr().is_terminal()
        && std::env::var("TERM").map_or(true, |term| term != "dumb")
}

fn styled(code: &str, text: &str) -> String {
    if terminal_ui() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

fn line(mark: &str, heading: &str, detail: Option<String>) {
    let mut spinner = spinner_state()
        .lock();
    let mut stderr = io::stderr().lock();
    clear_notice(&mut stderr, &mut spinner);
    if spinner.active && spinner.interactive {
        drop(write!(stderr, "\r\x1b[2K"));
    }
    spinner.active = false;
    let detail = detail.unwrap_or_default();
    drop(writeln!(
        stderr,
        "{}  {mark} {heading}{}{}",
        local_time(),
        if detail.is_empty() { "" } else { " · " },
        detail
    ));
}

fn erase_build_display(state: &mut SpinnerState, stderr: &mut io::StderrLock<'_>) {
    if terminal_ui() {
        if state.active && state.interactive {
            if state.diagnostic_rows > 0 {
                drop(write!(stderr, "\x1b[{}A", state.diagnostic_rows));
            }
            drop(write!(
                stderr,
                "\r\x1b[{}M\x1b[?25h",
                state.diagnostic_rows.saturating_add(1)
            ));
        } else if state.diagnostic_rows > 0 {
            drop(write!(
                stderr,
                "\x1b[{}A\r\x1b[{}M",
                state.diagnostic_rows, state.diagnostic_rows
            ));
        }
        drop(stderr.flush());
    }
    state.active = false;
    state.diagnostic_rows = 0;
    state.last_failure = None;
}

fn completed_line(mark: &str, heading: &str, detail: Option<String>) {
    let mut state = spinner_state()
        .lock();
    let mut stderr = io::stderr().lock();
    clear_notice(&mut stderr, &mut state);
    erase_build_display(&mut state, &mut stderr);
    let detail = detail.unwrap_or_default();
    drop(writeln!(
        stderr,
        "{}  {mark} {heading}{}{}",
        local_time(),
        if detail.is_empty() { "" } else { " · " },
        detail
    ));
}

struct SpinnerState {
    active: bool,
    interactive: bool,
    frame: usize,
    last_paint: Instant,
    build_started: Instant,
    timestamp: String,
    source: String,
    session_started: Option<Instant>,
    reloads: u64,
    failed_builds: u64,
    compact_errors: bool,
    diagnostic_rows: usize,
    building_label: &'static str,
    last_failure: Option<Vec<CompactDiagnostic>>,
    /// Generation of the notice on the last row, or `0` for none. A bump is what
    /// tells the eraser its notice is still the one on screen.
    notice: u64,
}

fn spinner_state() -> &'static Mutex<SpinnerState> {
    static STATE: OnceLock<Mutex<SpinnerState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(SpinnerState {
            active: false,
            interactive: false,
            frame: 0,
            last_paint: Instant::now(),
            build_started: Instant::now(),
            timestamp: String::new(),
            source: String::new(),
            session_started: None,
            reloads: 0,
            failed_builds: 0,
            compact_errors: false,
            diagnostic_rows: 0,
            building_label: "Building…",
            last_failure: None,
            notice: 0,
        })
    })
}

fn paint_spinner(stderr: &mut io::StderrLock<'_>, state: &SpinnerState, clear_line: bool) {
    const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let frame = styled("1;36", FRAMES[state.frame % FRAMES.len()]);
    let source = if state.source.is_empty() {
        String::new()
    } else {
        format!(" {}", styled("2", &state.source))
    };
    let clear = if clear_line {
        "\x1b[?25l\r\x1b[2K"
    } else {
        "\r"
    };
    let elapsed = format_duration(state.build_started.elapsed());
    let line = format!(
        "{clear}{}  {frame} {}{source} · {:>8}",
        state.timestamp,
        styled("1;33", state.building_label),
        elapsed
    );
    drop(stderr.write_all(line.as_bytes()));
    drop(stderr.flush());
}

/// Draws one notice on the row the cursor is on, and takes it back after `ttl`.
///
/// A notice is not a log line: it reports something the developer just did — `y`
/// copied the panic — and it has to be gone before it reads as history. So it
/// borrows the current row instead of appending one, and anything printed in the
/// meantime wins: the eraser fires only while its generation is still current,
/// which [`clear_notice`] resets every time a real line goes out.
pub(crate) fn notice(success: bool, text: &str, ttl: Duration) {
    if !terminal_ui() {
        return;
    }
    let generation = {
        let mut state = spinner_state()
            .lock();
        let mut stderr = io::stderr().lock();
        clear_notice(&mut stderr, &mut state);
        state.notice = state.notice.wrapping_add(1).max(1);
        let mark = if success {
            styled("1;32", "✓")
        } else {
            styled("1;31", "✗")
        };
        drop(write!(stderr, "\r\x1b[2K  {mark} {}", styled("1", text)));
        drop(stderr.flush());
        state.notice
    };
    thread::spawn(move || {
        thread::sleep(ttl);
        let mut state = spinner_state()
            .lock();
        if state.notice != generation {
            return;
        }
        let mut stderr = io::stderr().lock();
        clear_notice(&mut stderr, &mut state);
        drop(stderr.flush());
    });
}

/// Erases a notice still sitting on the last row, so the next line starts clean.
fn clear_notice(stderr: &mut impl Write, state: &mut SpinnerState) {
    if state.notice == 0 {
        return;
    }
    state.notice = 0;
    let stderr = stderr;
    drop(write!(stderr, "\r\x1b[2K"));
}

pub(crate) fn finish_spinner() {    let mut state = spinner_state()
        .lock();
    if state.active && state.interactive {
        let mut stderr = io::stderr().lock();
        drop(write!(stderr, "\r\x1b[2K\x1b[?25h"));
        drop(stderr.flush());
    }
    state.active = false;
}

pub(crate) fn finish_build() {
    let mut state = spinner_state()
        .lock();
    let mut stderr = io::stderr().lock();
    erase_build_display(&mut state, &mut stderr);
}

pub(crate) fn relative_path(path: &Path) -> String {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    path.strip_prefix(cwd).unwrap_or(path).display().to_string()
}

fn source_summary(paths: &[PathBuf], fallback: &Path) -> String {
    let mut unique = Vec::new();
    for path in paths {
        let path = relative_path(path);
        if !unique.contains(&path) {
            unique.push(path);
        }
    }
    if unique.is_empty() {
        return relative_path(fallback);
    }
    let mut summary = unique[0].clone();
    if unique.len() > 1 {
        summary.push_str(&format!(" (+{} more)", unique.len() - 1));
    }
    summary
}

pub(crate) struct StartupInfo<'a> {
    pub mode: DevConsole,
    pub title: &'a str,
    pub build_engine: Option<&'a str>,
    pub backend: &'a BackendStartupInfo,
    pub watching: Option<&'a Path>,
    pub hot_reload: bool,
    pub elapsed: Duration,
}

fn reset_session(elapsed: Duration) {
    let mut state = spinner_state()
        .lock();
    state.session_started = Some(
        Instant::now()
            .checked_sub(elapsed)
            .unwrap_or_else(Instant::now),
    );
    state.reloads = 0;
    state.failed_builds = 0;
    state.compact_errors = false;
    state.last_failure = None;
}

fn print_backend_details(stderr: &mut impl Write, backend: &BackendStartupInfo) {
    let mut stderr = stderr;
    drop(writeln!(
        stderr,
        "  {} {}",
        styled("36", &format!("{:<13}", "Renderer")),
        backend.renderer
    ));
    if let Some(device) = backend.device.as_deref() {
        drop(writeln!(
            stderr,
            "  {} {}",
            styled("36", &format!("{:<13}", "Device")),
            device
        ));
    }
    if let Some(surface) = backend.surface.as_deref() {
        drop(writeln!(
            stderr,
            "  {} {}",
            styled("36", &format!("{:<13}", "Surface")),
            surface
        ));
    }
    if backend.software_rendering {
        drop(writeln!(
            stderr,
            "{}",
            styled("1;33", "⚠ Software rendering active · CPU device selected")
        ));
    }
}

/// The two rows that place a build: the compiler that produced it, and the
/// framework version the app is written against.
///
/// Both are build-time constants, folded in by `env!` and the build script, so a
/// bug report from this terminal can be matched to a checkout without a round
/// trip: a nightly that changed an unwind detail and a released toolchain are
/// different suspects, and the banner names which one is running.
fn print_identity(stderr: &mut impl Write) {
    let mut stderr = stderr;
    drop(writeln!(
        stderr,
        "  {} {}",
        styled("36", &format!("{:<13}", "Toolchain")),
        option_env!("RIODE_RUSTC_VERSION").unwrap_or("unknown toolchain")
    ));
    drop(writeln!(
        stderr,
        "  {} {}",
        styled("36", &format!("{:<13}", "Riode")),
        env!("CARGO_PKG_VERSION")
    ));
}

fn print_watching(stderr: &mut impl Write, path: &Path, hot_reload: bool) {    let mut stderr = stderr;
    drop(writeln!(
        stderr,
        "  {} {}{}",
        styled("36", &format!("{:<13}", "Watching")),
        relative_path(path),
        if hot_reload {
            styled("2", " (hot-reload)")
        } else {
            String::new()
        }
    ));
}

fn print_key_hints(stderr: &mut impl Write, hot_reload: bool) {
    let mut stderr = stderr;
    let hints = if hot_reload {
        "r force reload · s compact/expand errors · q quit"
    } else {
        "s compact/expand errors · q quit"
    };
    if input_available() {
        drop(writeln!(stderr, "  {}", styled("2", hints)));
    }
}

pub(crate) fn startup(info: StartupInfo<'_>) {
    let StartupInfo {
        mode,
        title,
        build_engine,
        backend,
        watching,
        hot_reload,
        elapsed,
    } = info;
    if !mode.enabled() {
        return;
    }
    reset_session(elapsed);
    let mut stderr = io::stderr().lock();
    drop(writeln!(
        stderr,
        "{} {}",
        styled("1;36", "◆ RIODE"),
        styled(
            "2",
            if cfg!(debug_assertions) {
                "· development mode"
            } else {
                "· production mode"
            }
        )
    ));
    drop(writeln!(
        stderr,
        "  {} {}",
        styled("1", &format!("{:<13}", "Title")),
        styled("1;34", title)
    ));
    if let Some(engine) = build_engine {
        drop(writeln!(
            stderr,
            "  {} {engine}",
            styled("36", &format!("{:<13}", "Build engine"))
        ));
    }
    print_identity(&mut stderr);
    print_backend_details(&mut stderr, backend);
    if let Some(path) = watching {
        print_watching(&mut stderr, path, hot_reload);
    }
    print_key_hints(&mut stderr, hot_reload);
    drop(writeln!(
        stderr,
        "\n{}  {} {}",
        local_time(),
        styled("1;32", "✓ Ready"),
        styled("1;33", &format!("· {}", format_duration(elapsed)))
    ));
}

pub(crate) fn input_available() -> bool {
    io::stdin().is_terminal()
        && io::stderr().is_terminal()
        && std::env::var("TERM").map_or(true, |term| term != "dumb")
}

pub(crate) fn toggle_summary_mode() {
    let (compact_errors, diagnostics, old_rows) = {
        let mut state = spinner_state()
            .lock();
        state.compact_errors = !state.compact_errors;
        let diagnostics = state.last_failure.clone();
        let old_rows = state.diagnostic_rows;
        (state.compact_errors, diagnostics, old_rows)
    };
    let Some(diagnostics) = diagnostics else {
        return;
    };
    if !input_available() {
        return;
    }
    let mut state = spinner_state()
        .lock();
    if state.active || old_rows == 0 {
        return;
    }
    let mut stderr = io::stderr().lock();
    if terminal_ui() {
        drop(write!(stderr, "\x1b[{old_rows}A\r\x1b[{old_rows}M"));
    }
    state.diagnostic_rows = render_error_diagnostics(&mut stderr, &diagnostics, compact_errors);
    drop(stderr.flush());
}

/// Reports that a running build was cut because newer edits arrived.
///
/// Worth a line rather than a silent restart: a build that never finishes is
/// otherwise indistinguishable from a build that is slow, and this is the one
/// place that says which of the two the developer is watching.
pub(crate) fn build_cut(mode: DevConsole, elapsed: Duration) {
    if !mode.enabled() {
        return;
    }
    completed_line(
        &styled("1;33", "⟲"),
        &styled("1", "Build cut"),
        Some(styled(
            "2",
            &format!("edited again · {} in", format_duration(elapsed)),
        )),
    );
}

pub(crate) fn build_started(
    mode: DevConsole,
    sources: &[PathBuf],
    fallback: &Path,
    preparing_hot_reload: bool,
) {
    if !mode.enabled() {
        return;
    }
    let interactive = terminal_ui();
    let mut state = spinner_state()
        .lock();
    let mut stderr = io::stderr().lock();
    state.active = true;
    state.interactive = interactive;
    state.frame = 0;
    state.last_paint = Instant::now();
    state.build_started = Instant::now();
    state.timestamp = local_time();
    state.source = if preparing_hot_reload {
        String::new()
    } else {
        source_summary(sources, fallback)
    };
    state.building_label = if preparing_hot_reload {
        "Preparing hot-reload…"
    } else {
        "Building…"
    };
    if interactive {
        paint_spinner(&mut stderr, &state, true);
    } else {
        drop(writeln!(
            stderr,
            "{}  {}{}",
            state.timestamp,
            state.building_label,
            if state.source.is_empty() {
                String::new()
            } else {
                format!(" {}", state.source)
            }
        ));
    }
}

pub(crate) fn building(mode: DevConsole) {
    if !mode.enabled() {
        return;
    }
    let mut state = spinner_state()
        .lock();
    let mut stderr = io::stderr().lock();
    if state.active && state.interactive && state.last_paint.elapsed() >= Duration::from_millis(90)
    {
        state.frame = state.frame.wrapping_add(1);
        state.last_paint = Instant::now();
        paint_spinner(&mut stderr, &state, false);
    }
}

pub(crate) fn build_failed(
    mode: DevConsole,
    elapsed: Duration,
    log: &[String],
    sources: &[PathBuf],
) {
    if !mode.enabled() {
        return;
    }
    spinner_state()
        .lock()
        .failed_builds += 1;
    let compact_errors = spinner_state()
        .lock()
        .compact_errors;
    let mut diagnostics: Vec<_> = compact_diagnostics(log)
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    diagnostics.sort_by_key(|diagnostic| match diagnostic.severity {
        Severity::Error => 0,
        Severity::Warning => 1,
    });
    let errors = diagnostics.len();
    let counts = if errors == 0 {
        String::new()
    } else {
        format!(" · {errors} error{}", if errors == 1 { "" } else { "s" })
    };
    completed_line(
        &styled("31", "✗"),
        &styled("1", "Build failed"),
        Some(format!(
            "{}{}   {}",
            styled("1;33", &format_duration(elapsed)),
            styled("2", &counts),
            styled("2", &source_summary(sources, Path::new(".")))
        )),
    );
    let mut stderr = io::stderr().lock();
    let diagnostic_rows = render_error_diagnostics(&mut stderr, &diagnostics, compact_errors);
    let mut state = spinner_state()
        .lock();
    state.diagnostic_rows = diagnostic_rows;
    state.last_failure = Some(diagnostics);
}

fn render_error_diagnostics(
    mut stderr: &mut io::StderrLock<'_>,
    diagnostics: &[CompactDiagnostic],
    compact: bool,
) -> usize {
    let mut rows = 0;
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        let severity = styled("1;31", &diagnostic.prefix);
        let badge = styled("41;97", &format!(" {} ", index + 1));
        if compact {
            let locations = diagnostic.locations.join(" · ");
            let suffix = if locations.is_empty() {
                String::new()
            } else {
                format!(" {} {}", styled("2", "·"), styled("36", &locations))
            };
            drop(writeln!(
                stderr,
                "  {badge} {severity}: {}{suffix}",
                diagnostic.message
            ));
            rows += rendered_rows(&format!(
                "  {} {}: {}{}",
                format_args!(" {} ", index + 1),
                diagnostic.prefix,
                diagnostic.message,
                if locations.is_empty() {
                    String::new()
                } else {
                    format!(" · {locations}")
                }
            ));
        } else {
            drop(writeln!(
                stderr,
                "  {badge} {severity}: {}",
                diagnostic.message
            ));
            rows += rendered_rows(&format!(
                "  {} {}: {}",
                format_args!(" {} ", index + 1),
                diagnostic.prefix,
                diagnostic.message
            ));
            for location in &diagnostic.locations {
                drop(writeln!(
                    stderr,
                    "       {} {}",
                    styled("36", "-->"),
                    styled("2", location)
                ));
                rows += rendered_rows(&format!("       --> {location}"));
            }
        }
    }
    rows
}

fn rendered_rows(line: &str) -> usize {
    #[cfg(feature = "desktop")]
    let width = crossterm::terminal::size()
        .map(|(width, _)| usize::from(width.max(1)))
        .unwrap_or(usize::MAX);
    #[cfg(not(feature = "desktop"))]
    let width = usize::MAX;
    let chars = strip_ansi(line).chars().count().max(1);
    chars.div_ceil(width)
}

pub(crate) fn session_ended() {
    finish_spinner();
    let summary = {
        let mut state = spinner_state()
            .lock();
        state
            .session_started
            .take()
            .map(|started| (started.elapsed(), state.reloads, state.failed_builds))
    };
    let Some((elapsed, reloads, failed_builds)) = summary else {
        return;
    };
    line(
        &styled("1;36", "■"),
        &styled("1", "Development session ended"),
        Some(styled(
            "2",
            &format!(
                "{} · {reloads} reloads · {failed_builds} failed builds",
                format_duration(elapsed)
            ),
        )),
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Severity {
    Error,
    Warning,
}

#[derive(Clone)]
struct CompactDiagnostic {
    severity: Severity,
    prefix: String,
    message: String,
    locations: Vec<String>,
}

fn compact_diagnostics(log: &[String]) -> Vec<CompactDiagnostic> {
    let mut diagnostics: Vec<CompactDiagnostic> = Vec::new();
    for raw in log {
        let line = strip_ansi(raw);
        let trimmed = line.trim();
        let header = if trimmed.starts_with("error:")
            || trimmed.starts_with("error[")
            || trimmed.starts_with("warning:")
            || trimmed.starts_with("warning[")
        {
            let (prefix, message) = trimmed.split_once(':').unwrap_or((trimmed, ""));
            if message.contains("could not compile") || message.contains("aborting due to") {
                continue;
            }
            Some((
                if prefix.starts_with("error") {
                    Severity::Error
                } else {
                    Severity::Warning
                },
                prefix.to_owned(),
                message.trim().to_owned(),
            ))
        } else {
            None
        };

        if let Some((severity, prefix, message)) = header {
            diagnostics.push(CompactDiagnostic {
                severity,
                prefix,
                message,
                locations: Vec::new(),
            });
            continue;
        }

        if let Some(location) = trimmed.strip_prefix("-->") {
            if let Some(current) = diagnostics.last_mut() {
                let location = location.trim().to_owned();
                if !current.locations.contains(&location) {
                    current.locations.push(location);
                }
            }
        }
    }
    diagnostics
}

pub(crate) fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for code in chars.by_ref() {
                if ('@'..='~').contains(&code) {
                    break;
                }
            }
        } else {
            output.push(ch);
        }
    }
    output
}

pub(crate) fn reload_succeeded(mode: DevConsole, build_time: Duration, reload_time: Duration) {
    if !mode.enabled() {
        return;
    }
    spinner_state()
        .lock()
        .reloads += 1;
    completed_line(
        &styled("1;36", "⚙"),
        &styled("1", "Hot-reload ready"),
        Some(styled(
            "1;33",
            &format_duration(build_time.saturating_add(reload_time)),
        )),
    );
}

pub(crate) fn reload_failed(mode: DevConsole, detail: &str) {
    if mode.enabled() {
        completed_line(
            &styled("31", "✗"),
            &styled("1", "Reload failed"),
            Some(styled("2", detail)),
        );
    }
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs_f64();
    if seconds >= 1.0 {
        format!("{seconds:.2}s")
    } else if seconds >= 0.001 {
        format!("{:.1}ms", seconds * 1000.0)
    } else {
        format!("{}µs", duration.as_micros())
    }
}

#[allow(clippy::multiple_unsafe_ops_per_block)]
pub(crate) fn local_time() -> String {
    let mut timestamp: libc::time_t = 0;
    // SAFETY: `timestamp` and `local` are fully initialized stack values and
    // both libc calls receive valid, non-aliasing pointers.
    unsafe {
        libc::time(&mut timestamp);
        let mut local: libc::tm = std::mem::zeroed();
        #[cfg(unix)]
        let success = !libc::localtime_r(&timestamp, &mut local).is_null();
        #[cfg(windows)]
        let success = libc::localtime_s(&mut local, &timestamp) == 0;
        #[cfg(not(any(unix, windows)))]
        let success = false;
        if success {
            return format!(
                "{:02}:{:02}:{:02}",
                local.tm_hour, local.tm_min, local.tm_sec
            );
        }
    }
    "--:--:--".to_owned()
}
