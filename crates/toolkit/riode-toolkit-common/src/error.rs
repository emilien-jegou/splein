// Responsibility: The error vocabulary shared by every toolkit hook.

/// The error surface a toolkit hook exposes: values on the hook
/// (`last_error: Signal<Option<HookError>>`), never panics or silent logs.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HookError {
    /// The hook's backing daemon/protocol is absent; the command was a no-op.
    #[error("backing service unavailable")]
    Unavailable,
    /// The backing daemon or protocol went away mid-session (DBus name lost,
    /// Wayland connection dropped). The hook degrades to unavailable.
    #[error("backing service disconnected")]
    Disconnected,
    /// The backend refused or failed a command; the string carries the detail.
    #[error("backend command failed: {0}")]
    Backend(String),
    /// The work was abandoned before it finished (a newer request replaced it,
    /// the component unmounted, the caller cancelled). Not a failure: a caller
    /// reporting this as an error is a bug.
    #[error("cancelled")]
    Cancelled,
    /// The work exceeded its deadline. Which deadline is the caller's to name:
    /// the transport knows whether it was connect, headers or body.
    #[error("timed out")]
    Timeout,
}

/// Result alias for toolkit commands the caller awaits.
pub type HookResult<T> = Result<T, HookError>;
