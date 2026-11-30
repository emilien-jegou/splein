// Responsibility: logind wire types — session states and inhibit-what masks.

/// A session's state, from the wire `State` strings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionState {
    /// The session the user is currently on.
    Active,
    /// Logged in but not active (another VT).
    Online,
    /// The session is being torn down.
    #[default]
    Closing,
}

impl SessionState {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "active" => Self::Active,
            "online" => Self::Online,
            _ => Self::Closing,
        }
    }
}

/// What a sleep inhibitor blocks — the `what` string of logind's `Inhibit`
/// (colon-separated wire words).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InhibitWhat {
    pub shutdown: bool,
    pub sleep: bool,
    pub idle: bool,
    pub handle_power_key: bool,
    pub handle_suspend_key: bool,
    pub handle_hibernate_key: bool,
    pub handle_lid_switch: bool,
}

impl InhibitWhat {
    /// Every delayable action — the common "keep the screen on" set.
    pub const SLEEP_AND_SHUTDOWN: Self = Self {
        shutdown: true,
        sleep: true,
        ..Self::NONE
    };

    /// Only the idle inhibitor bit.
    pub const IDLE_ONLY: Self = Self {
        idle: true,
        ..Self::NONE
    };

    /// No inhibition at all.
    pub const NONE: Self = Self {
        shutdown: false,
        sleep: false,
        idle: false,
        handle_power_key: false,
        handle_suspend_key: false,
        handle_hibernate_key: false,
        handle_lid_switch: false,
    };

    /// The wire string (colon-separated, the logind order).
    pub fn wire(&self) -> String {
        let words = [
            ("shutdown", self.shutdown),
            ("sleep", self.sleep),
            ("idle", self.idle),
            ("handle-power-key", self.handle_power_key),
            ("handle-suspend-key", self.handle_suspend_key),
            ("handle-hibernate-key", self.handle_hibernate_key),
            ("handle-lid-switch", self.handle_lid_switch),
        ];
        words
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(word, _)| word)
            .collect::<Vec<_>>()
            .join(":")
    }
}

/// The inhibitor mode: block (deny the action while held) or delay (allow
/// it, but postpone until the inhibitor releases — max InhibitDelayMaxSecs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InhibitMode {
    #[default]
    Block,
    Delay,
}

impl InhibitMode {
    /// The colon-separated wire form (empty for `[`InhibitWhat::NONE`]).
    pub fn wire(&self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Delay => "delay",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_states_read_the_wire() {
        assert_eq!(SessionState::from_wire("active"), SessionState::Active);
        assert_eq!(SessionState::from_wire("online"), SessionState::Online);
        assert_eq!(SessionState::from_wire("closing"), SessionState::Closing);
        assert_eq!(SessionState::from_wire("junk"), SessionState::Closing);
    }

    #[test]
    fn inhibit_what_builds_the_wire_string() {
        assert_eq!(InhibitWhat::NONE.wire(), "");
        assert_eq!(InhibitWhat::SLEEP_AND_SHUTDOWN.wire(), "shutdown:sleep");
        let what = InhibitWhat {
            sleep: true,
            idle: true,
            ..InhibitWhat::NONE
        };
        assert_eq!(what.wire(), "sleep:idle");
    }

    #[test]
    fn inhibit_modes_read_the_wire() {
        assert_eq!(InhibitMode::Block.wire(), "block");
        assert_eq!(InhibitMode::Delay.wire(), "delay");
    }
}
