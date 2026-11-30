// Responsibility: Polkit agent wire types — requests, identities, bridge events.

use serde::{Deserialize, Serialize};

/// An identity PolKit says may authenticate the request — a user or a group,
/// in the canonical `unix-user:name` / `unix-group:name` wire form.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolkitIdentity {
    /// `unix-user` or `unix-group`.
    pub kind: String,
    /// The user or group name (PolKit may also hand us numeric ids).
    pub id: String,
}

impl PolkitIdentity {
    /// Parses the `a{sv}`-style subject string PolKit sends
    /// (e.g. `unix-user:emilien` or `unix-user:1000`).
    pub fn parse(wire: &str) -> Option<Self> {
        let (kind, id) = wire.split_once(':')?;
        Some(Self {
            kind: kind.to_string(),
            id: id.to_string(),
        })
    }

    /// The canonical wire form.
    pub fn wire(&self) -> String {
        format!("{}:{}", self.kind, self.id)
    }

    /// Whether this identity names a user (as opposed to a group).
    pub fn is_user(&self) -> bool {
        self.kind == "unix-user"
    }

    /// The numeric uid, when PolKit handed us one instead of a name.
    pub fn numeric_id(&self) -> Option<u32> {
        self.id.parse().ok()
    }

    /// The PAM username for this identity, when it names an authenticatable
    /// user: a group is not a user, and a numeric uid resolves through the
    /// user database. `None` means the identity cannot drive a PAM session.
    pub fn pam_user(&self) -> Option<String> {
        if !self.is_user() {
            return None;
        }
        match self.numeric_id() {
            Some(uid) => user_name_for_uid(uid),
            None => Some(self.id.clone()),
        }
    }
}

/// Resolves a uid through the user database (PAM wants the name).
fn user_name_for_uid(uid: u32) -> Option<String> {
    use std::ffi::CStr;
    // SAFETY: getpwuid returns a pointer into libc's static user data; we
    // copy the name out before anything else touches it.
    let passwd = unsafe { libc::getpwuid(uid) };
    if passwd.is_null() {
        None
    } else {
        // SAFETY: `passwd` points into libc's static user data, valid until
        // the next call; the name is copied out before anything else runs.
        let name = unsafe { (*passwd).pw_name };
        // SAFETY: `name` is a valid NUL-terminated C string from `passwd`.
        Some(unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned())
    }
}

/// One authentication request from the PolKit authority — the "enter your
/// password to do X" dialog before any conversation starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuthRequest {
    /// Machine-readable identifier of the action being authorized.
    pub action_id: String,
    /// The main message to present to the user.
    pub message: String,
    /// FreeDesktop icon name; may be empty.
    pub icon_name: String,
    /// Identifies this request across begin/cancel/response calls.
    pub cookie: String,
    /// Identities that may be used to authenticate.
    pub identities: Vec<PolkitIdentity>,
}

/// Agent events, marshalled from the DBus interface to the reactive thread.
/// `Authenticated` travels the other way — flow → backend, over the same
/// channel — when PAM accepted and the cookie must reach the authority.
#[derive(Clone, Debug, PartialEq)]
pub enum PolkitEvent {
    /// The authority wants an authentication for this request.
    Begin(AuthRequest),
    /// The authority cancelled the request with this cookie.
    Cancel(String),
    /// The flow finished authenticating; the backend reports the cookie.
    Authenticated { cookie: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_round_trip_the_canonical_wire_form() {
        let identity = PolkitIdentity::parse("unix-user:emilien").expect("identity");
        assert!(identity.is_user());
        assert_eq!(identity.numeric_id(), None);
        assert_eq!(identity.wire(), "unix-user:emilien");
        let numeric = PolkitIdentity::parse("unix-user:1000").expect("identity");
        assert_eq!(numeric.numeric_id(), Some(1000));
        assert!(PolkitIdentity::parse("unix-group:wheel").is_some());
        assert!(PolkitIdentity::parse("no-colon").is_none());
    }
}
