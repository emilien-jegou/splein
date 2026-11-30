// Responsibility: The polkit DBus agent — served interface plus authority calls.

use crate::types::{AuthRequest, PolkitEvent, PolkitIdentity};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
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

fn parse_identities(values: Vec<OwnedValue>) -> Vec<PolkitIdentity> {
    values
        .iter()
        .filter_map(|value| {
            value
                .downcast_ref::<zbus::zvariant::Str>()
                .ok()
                .map(|s| s.to_string())
        })
        .filter_map(|wire| PolkitIdentity::parse(&wire))
        .collect()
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
        identities: Vec<OwnedValue>,
    ) -> zbus::fdo::Result<()> {
        let request = AuthRequest {
            action_id,
            message,
            icon_name,
            cookie,
            identities: parse_identities(identities),
        };
        if let Some(sink) = self.sink.lock().expect("agent sink").as_ref() {
            sink.send(PolkitEvent::Begin(request)).ok();
        }
        Ok(())
    }

    async fn cancel_authentication(&self, cookie: String) -> zbus::fdo::Result<()> {
        if let Some(sink) = self.sink.lock().expect("agent sink").as_ref() {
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
    let proxy = zbus::blocking::Proxy::new(
        conn,
        AUTHORITY_DEST,
        ObjectPath::try_from(AUTHORITY_PATH).expect("authority path"),
        AUTHORITY_DEST,
    )?;
    proxy.call(
        "RegisterAuthenticationAgent",
        &(subject_variant(parse_uid(subject)), locale, path),
    )
}

/// Reports a completed authentication back to the authority. PolKit expects
/// the responding process's uid (it validates against the caller).
pub fn authentication_response(
    conn: &zbus::blocking::Connection,
    uid: u32,
    cookie: &str,
    subject: &str,
) -> zbus::Result<()> {
    let proxy = zbus::blocking::Proxy::new(
        conn,
        AUTHORITY_DEST,
        ObjectPath::try_from(AUTHORITY_PATH).expect("authority path"),
        AUTHORITY_DEST,
    )?;
    proxy.call(
        "AuthenticationAgentResponse2",
        &(uid, cookie, subject_variant(parse_uid(subject))),
    )
}

fn parse_uid(subject: &str) -> u32 {
    subject.rsplit(':').next().and_then(|id| id.parse().ok()).unwrap_or(0)
}
