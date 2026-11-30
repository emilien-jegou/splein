// Responsibility: The states a read can be in, and what they mean for a screen.

/// Where a read stands.
///
/// Separate from `data` because "nothing yet" and "nothing because it failed"
/// render differently, and a `data.is_none()` check cannot tell them apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueryStatus {
    /// Not started: a dependent query whose `when` is false, or an inert hook.
    #[default]
    Idle,
    /// A fetch is in flight and there is no value yet.
    Pending,
    /// A value landed at least once.
    Success,
    /// The last attempt failed.
    Error,
}

/// Where a write stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MutationState<O> {
    /// Nothing has run.
    #[default]
    Idle,
    /// A run is in flight.
    Pending,
    /// The last run succeeded.
    Success(O),
    /// The last run failed.
    Error(riode_toolkit_common::HookError),
}
