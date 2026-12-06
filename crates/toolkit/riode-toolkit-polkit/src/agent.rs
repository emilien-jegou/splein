// Responsibility: The polkit DBus agent — served interface plus authority calls.

use crate::types::{AuthRequest, PolkitEvent, PolkitIdentity};
use parking_lot::Mutex;
use std::ffi::CString;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub(crate) const AUTHORITY_DEST: &str = "org.freedesktop.PolicyKit1.Authority";
pub(crate) const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
/// Shared sink the DBus interface forwards requests into.
pub(crate) type EventSink = Arc<Mutex<Option<Sender<PolkitEvent>>>>;

/// A subject, in the PolKit `(sa{sv})` form: a subject-kind string plus a
/// variant dict (`unix-user` with a `uid` u32 variant). The authority rejects
/// any other shape.
fn subject_variant(uid: u32) -> Value<'static> {
    let mut details = std::collections::HashMap::new();
    details.insert("uid".to_string(), Value::from(uid));
    Value::from(("unix-user", details))
}

/// The agent's DBus interface. PolKit's authority calls us, we forward into
/// the sink; the flow answers on the reactive side.
struct AgentIface {
    sink: EventSink,
}

type IdentityDetails = std::collections::HashMap<String, OwnedValue>;

fn parse_identities(values: Vec<(String, IdentityDetails)>) -> Vec<PolkitIdentity> {
    values
        .into_iter()
        .filter_map(|(kind, details)| parse_identity_fields(kind, &details))
        .collect()
}

/// One identity arrives as the PolKit `(sa{sv})` struct: a kind string plus a
/// variant dict (`unix-user` carries a `uid` u32, `unix-group` a `gid`). The
/// bare `kind:id` string form is kept as a fallback (tests, legacy senders).
// Only the tests exercise the standalone parser today; it stays for the
// `(sa{sv})` wire form when a sender stops using the bare-string fallback.
#[cfg(test)]
fn parse_identity(value: &OwnedValue) -> Option<PolkitIdentity> {
    if let Ok((kind, details)) =
        <(String, std::collections::HashMap<String, OwnedValue>)>::try_from(value.clone())
    {
        return parse_identity_fields(kind, &details);
    }
    PolkitIdentity::parse(&value.downcast_ref::<zbus::zvariant::Str>().ok()?.to_string())
}

fn parse_identity_fields(kind: String, details: &IdentityDetails) -> Option<PolkitIdentity> {
    let id = detail_u32(details, "uid")
        .or_else(|| detail_u32(details, "gid"))
        .map(|id| id.to_string())
        .or_else(|| details.get("name").and_then(|v| v.downcast_ref::<String>().ok()));
    id.map(|id| PolkitIdentity { kind, id })
}

/// Reads one u32 detail from the identity dict (variants unwrap through
/// `downcast_ref`).
fn detail_u32(details: &std::collections::HashMap<String, OwnedValue>, key: &str) -> Option<u32> {
    details.get(key).and_then(|v| v.downcast_ref::<u32>().ok())
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
#[allow(clippy::too_many_arguments)]
impl AgentIface {
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        icon_name: String,
        _details: std::collections::HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, IdentityDetails)>,
    ) -> zbus::fdo::Result<()> {
        let request = AuthRequest {
            action_id,
            message,
            icon_name,
            cookie,
            identities: parse_identities(identities),
        };
        if let Some(sink) = self.sink.lock().as_ref() {
            sink.send(PolkitEvent::Begin(request)).ok();
        }
        Ok(())
    }

    async fn cancel_authentication(&self, cookie: String) -> zbus::fdo::Result<()> {
        if let Some(sink) = self.sink.lock().as_ref() {
            sink.send(PolkitEvent::Cancel(cookie)).ok();
        }
        Ok(())
    }
}

/// Serves the agent interface at `path` on an existing (async-backed) connection.
pub(crate) fn serve(conn: &zbus::blocking::Connection, path: &str, sink: EventSink) -> zbus::Result<()> {
    let iface = AgentIface { sink };
    conn.object_server().at(path, iface)?;
    Ok(())
}

/// Registers the agent with the authority (the authority only speaks to
/// registered agents).
pub(crate) fn register(
    conn: &zbus::blocking::Connection,
    subject: &str,
    locale: &str,
    path: &str,
) -> zbus::Result<()> {
    let uid = parse_uid(subject)
        .ok_or_else(|| zbus::Error::Failure("subject does not identify a local user".into()))?;
    let proxy = zbus::blocking::Proxy::new(
        conn,
        AUTHORITY_DEST,
        ObjectPath::try_from(AUTHORITY_PATH).expect("authority path"),
        AUTHORITY_DEST,
    )?;
    proxy.call(
        "RegisterAuthenticationAgent",
        &(subject_variant(uid), locale, path),
    )
}

/// Reports a completed authentication back to the authority. PolKit expects
/// the responding process's uid (it validates against the caller).
///
/// Crate-only, and deliberately: a cookie is the authority's own challenge, so a
/// crate that could call this could answer a challenge with no PAM behind it.
/// The one producer is the flow's success transition — see
/// [`Polkit`](crate::Polkit), whose docs pin it as unspellable from outside. The
/// cookie is skipped in the span because it is a credential, not a name.
#[tracing::instrument(skip_all, fields(uid, subject = %subject))]
pub(crate) fn authentication_response(
    conn: &zbus::blocking::Connection,
    uid: u32,
    cookie: &str,
    subject: &str,
) -> zbus::Result<()> {
    let subject_uid = parse_uid(subject)
        .ok_or_else(|| zbus::Error::Failure("subject does not identify a local user".into()))?;
    let proxy = zbus::blocking::Proxy::new(
        conn,
        AUTHORITY_DEST,
        ObjectPath::try_from(AUTHORITY_PATH).expect("authority path"),
        AUTHORITY_DEST,
    )?;
    proxy.call(
        "AuthenticationAgentResponse2",
        &(uid, cookie, subject_variant(subject_uid)),
    )
}

fn parse_uid(subject: &str) -> Option<u32> {
    let id = subject.rsplit(':').next()?;
    if let Ok(uid) = id.parse() {
        return Some(uid);
    }
    let name = CString::new(id).ok()?;
    // SAFETY: getpwnam reads the NUL-terminated name and returns libc-owned
    // static storage; copy the uid before another NSS call can invalidate it.
    let entry = unsafe { libc::getpwnam(name.as_ptr()) };
    (!entry.is_null()).then(|| {
        // SAFETY: `entry` is non-null and points at libc-owned static storage
        // valid until the next NSS call; reading `pw_uid` here, before any
        // other lookup, cannot race or dangle.
        unsafe { (*entry).pw_uid }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_uid_parsing_never_defaults_an_unknown_user_to_root() {
        assert_eq!(parse_uid("unix-user:0"), Some(0));
        assert_eq!(parse_uid("unix-user:root"), Some(0));
        assert_eq!(parse_uid("unix-user:riode-no-such-user-998174"), None);
        assert_eq!(parse_uid("not-a-subject:"), None);
    }

    /// The authority sends identities as `(sa{sv})` structs: kind plus a
    /// details dict whose `uid` names the user.
    #[test]
    fn identities_parse_from_the_polkit_struct_form() {
        let mut details = std::collections::HashMap::new();
        details.insert(
            "uid".to_string(),
            OwnedValue::try_from(Value::from(1000u32)).expect("owned uid"),
        );
        let identity = ("unix-user".to_string(), details);
        let parsed = parse_identities(vec![identity]);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].kind, "unix-user");
        assert_eq!(parsed[0].id, "1000");
        assert!(parsed[0].is_user());
        assert_eq!(parsed[0].numeric_id(), Some(1000));
    }

    #[test]
    fn group_identities_parse_their_gid() {
        let mut details = std::collections::HashMap::new();
        details.insert(
            "gid".to_string(),
            OwnedValue::try_from(Value::from(10u32)).expect("owned gid"),
        );
        let identity = ("unix-group".to_string(), details);
        let parsed = parse_identities(vec![identity]);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].kind, "unix-group");
        assert_eq!(parsed[0].id, "10");
        assert!(!parsed[0].is_user());
    }

    /// The bare `kind:id` string form still parses (fallback).
    #[test]
    fn identities_still_parse_from_the_string_form() {
        let wire = OwnedValue::try_from(Value::from("unix-user:emilien")).expect("owned");
        let parsed = parse_identity(&wire).expect("legacy string identity");
        assert_eq!(parsed.id, "emilien");
    }
}
