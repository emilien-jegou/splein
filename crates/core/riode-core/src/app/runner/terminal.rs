// Responsibility: The launching terminal's input mode — raw keystrokes for the console worker, and
// a cooked terminal back on every way this process can end.

//! # Why not `crossterm::terminal::enable_raw_mode`
//!
//! Crossterm's raw mode is `cfmakeraw`: it clears `OPOST`, so the kernel stops
//! expanding `\n` into `\r\n`. Every writer in the crate then has to remember to
//! emit `\r\n` itself — the banner does (`writeln!` in [`dev::console`]), and the
//! panic narrator did not, which is why a caught panic printed a staircase: the
//! head, then the message indented by the length of the head, then the stack
//! deeper again on every line.
//!
//! The console worker only needs *input* in raw mode: one keystroke at a time,
//! nothing echoed, nothing line-buffered. Output can stay cooked, and then a
//! `\n` is a newline for everybody — the banner, the panic narrator and the
//! tracing subscriber alike. That is the whole fix: clear `ICANON`, `ECHO` and
//! `IEXTEN`, and leave `c_oflag` (`OPOST`, `ONLCR`) alone.
//!
//! `ISIG` stays *on*, so Ctrl-C is a signal rather than a byte the console has
//! to be alive to read. The default SIGINT action would then kill the process
//! with the terminal still raw, so a handler puts the terminal back and exits:
//! Ctrl-C works even when the frame loop is wedged, which is exactly when a
//! developer reaches for it.
//!
//! [`dev::console`]: crate::dev::console

/// The terminal's input settings for the console worker, restored on drop.
///
/// The guard owns the saved settings, so restoring is a drop rather than a call
/// somebody has to remember; the signal handler reaches the same settings
/// through [`SAVED`] because a signal cannot wait for a drop.
pub(super) struct RawInput {
    #[cfg(unix)]
    saved: libc::termios,
}

#[cfg(unix)]
mod platform {
    use super::RawInput;
    use libc::c_int;
    use std::cell::UnsafeCell;

    /// The settings to put back, reachable from a signal handler.
    ///
    /// A `Mutex` is not usable here — a handler may not take a lock a wedged
    /// thread is holding, and the thread that owns this one is exactly the one
    /// that may be wedged. So it is a plain slot, written once by
    /// [`RawInput::acquire`] before the handlers are installed, read by the
    /// handler, and cleared by the drop.
    struct Slot(UnsafeCell<Option<libc::termios>>);

    // SAFETY: the slot is written before any handler can read it (handlers are
    // installed after the write, on the same thread), and the handler reads it
    // as a copy. Losing the race would restore settings that are still the
    // ones we saved, which is the outcome we wanted anyway.
    unsafe impl Sync for Slot {}

    static SAVED: Slot = Slot(UnsafeCell::new(None));

    /// The signals that mean "stop", and so have to stop *with a cooked terminal*.
    const STOPPING: [c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

    /// Puts the terminal back and leaves, from signal context.
    ///
    /// `tcsetattr` and `_exit` are async-signal-safe; nothing here allocates or
    /// locks. Routing Ctrl-C through `SIG_DFL` instead would skip this, and the
    /// shell that inherits the terminal would have no line editing until the
    /// user ran `stty sane`.
    extern "C" fn restore_and_exit(signal: c_int) {
        // SAFETY: see `SAVED`; `_exit` ends the process, so nothing observes the
        // slot mid-read.
        unsafe {
            if let Some(saved) = *SAVED.0.get() {
                let _ = libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &saved);
            }
            libc::_exit(128 + signal);
        }
    }

    pub(super) fn acquire() -> Option<RawInput> {
        // SAFETY: `saved` is zeroed and then initialized by `tcgetattr` before it
        // is read; every call below gets a live descriptor and a valid pointer to
        // a stack or static value.
        unsafe {
            let mut saved: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(libc::STDIN_FILENO, &mut saved) != 0 {
                return None;
            }
            let mut raw = saved;
            raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::IEXTEN);
            raw.c_iflag &= !libc::IXON;
            raw.c_cc[libc::VMIN] = 1;
            raw.c_cc[libc::VTIME] = 0;
            if libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) != 0 {
                return None;
            }
            *SAVED.0.get() = Some(saved);
            for signal in STOPPING {
                libc::signal(signal, restore_and_exit as *const () as libc::sighandler_t);
            }
            Some(RawInput { saved })
        }
    }

    pub(super) fn restore(input: &RawInput) {
        // SAFETY: the descriptor is the one `acquire` read, and `input.saved` is
        // the settings it read from it.
        unsafe {
            let _ = libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &input.saved);
            *SAVED.0.get() = None;
        }
    }
}

/// Non-unix has no `termios`: crossterm's raw mode is all there is, and its
/// `OPOST` side effect does not exist on a console with no `termios` flags.
#[cfg(not(unix))]
mod platform {
    use super::RawInput;

    pub(super) fn acquire() -> Option<RawInput> {
        crossterm::terminal::enable_raw_mode().ok()?;
        Some(RawInput {})
    }

    pub(super) fn restore(_input: &RawInput) {
        drop(crossterm::terminal::disable_raw_mode());
    }
}

impl RawInput {
    /// Puts stdin in raw-input mode, or reports that the terminal refused.
    ///
    /// `None` is a console without key control, not a failure worth a line: the
    /// banner already drops its `r`/`s`/`q` hints when input is not a terminal.
    pub(super) fn acquire() -> Option<Self> {
        platform::acquire()
    }
}

impl Drop for RawInput {
    fn drop(&mut self) {
        platform::restore(self);
    }
}
