// Responsibility: The xdg-desktop-portal FileChooser conversation — connect, ask, and read the answer.

use std::collections::HashMap;

use riode_toolkit_common::HookError;
use riode_toolkit_dbus::{BusKind, DBusConnection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::picker::{PickerOptions, Picked};
use crate::portal::{PORTAL_DEST, PORTAL_PATH};
use crate::uri::file_uri_to_path;

/// The portal interface that shows a file dialog.
const FILE_CHOOSER_IFACE: &str = "org.freedesktop.portal.FileChooser";
/// The per-request object every portal method answers on.
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";

/// Which of the two dialogs to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    /// Choose one or more existing files, or a folder.
    Open,
    /// Choose a location and a name to write.
    Save,
}

/// Asks the desktop for a file dialog and waits for the user's answer.
///
/// Blocks until the dialog closes — that is the portal's contract — so it runs on a thread of its
/// own, never on the reactive thread. It owns its connection: a picker is a one-shot conversation, and
/// a connection kept alive between dialogs would hold a bus name for a command nobody repeats.
pub(crate) fn ask(request: Request, options: &PickerOptions) -> Picked {
    let conn = match DBusConnection::connect(BusKind::Session) {
        Ok(conn) => conn,
        Err(error) => return Picked::Failed(format!("no session bus: {error}")),
    };
    match converse(&conn, request, options) {
        Ok(picked) => picked,
        Err(error) => Picked::Failed(error.to_string()),
    }
}

/// The conversation itself, over a connection the caller owns (a test fixture supplies a p2p one).
fn converse(
    conn: &DBusConnection,
    request: Request,
    options: &PickerOptions,
) -> Result<Picked, HookError> {
    let proxy = conn.proxy(PORTAL_DEST, PORTAL_PATH, FILE_CHOOSER_IFACE)?;
    // Subscribed *before* the call, and without a path filter: a desktop that answers without
    // showing anything (a remembered choice, a sandbox with no backend) can answer before the call
    // returns, and a subscription opened afterwards would wait forever for an answer that already
    // arrived. The handle the call returns is what tells our answer from any other's.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(PORTAL_DEST)
        .map_err(|error| HookError::Backend(format!("portal sender: {error}")))?
        .interface(REQUEST_IFACE)
        .map_err(|error| HookError::Backend(format!("portal interface: {error}")))?
        .member("Response")
        .map_err(|error| HookError::Backend(format!("portal member: {error}")))?
        .build();
    let answers = conn.message_iter(rule)?;

    let (method, body) = match request {
        Request::Open => ("OpenFile", open_options(options)),
        Request::Save => ("SaveFile", save_options(options)),
    };
    // An empty parent window: the portal centres the dialog on the screen. Naming the surface would
    // need the Wayland handle, which no window backend here exposes yet.
    let handle: OwnedObjectPath = proxy
        .call(method, &("", options.title.as_str(), body))
        .map_err(|error| HookError::Backend(format!("{method}: {error}")))?;

    for message in answers.flatten() {
        let mine = {
            let header = message.header();
            header.path().map(|path| path.as_str().to_string())
        };
        if mine.as_deref() != Some(handle.as_str()) {
            continue;
        }
        let Ok((code, results)) = message
            .body()
            .deserialize::<(u32, HashMap<String, OwnedValue>)>()
        else {
            continue;
        };
        return Ok(interpret(code, &results));
    }
    // The iterator ended with the connection: the portal went away mid-dialog.
    Err(HookError::Disconnected)
}

/// The portal's answer code and results, as the app sees them.
///
/// `0` is success, `1` is the user's dismissal, anything else is the desktop refusing — and a refusal
/// is not a cancellation: the app has to know the difference to offer a fallback.
fn interpret(code: u32, results: &HashMap<String, OwnedValue>) -> Picked {
    match code {
        0 => {
            let uris: Vec<String> = results
                .get("uris")
                .and_then(|value| Vec::<String>::try_from(value.clone()).ok())
                .unwrap_or_default();
            let paths: Vec<std::path::PathBuf> =
                uris.iter().filter_map(|uri| file_uri_to_path(uri)).collect();
            if paths.is_empty() {
                // Success with no usable path: every URI was a document we cannot open as a file.
                Picked::Failed("the dialog answered with nothing this app can open".into())
            } else {
                Picked::Files(paths)
            }
        }
        1 => Picked::Cancelled,
        other => Picked::Failed(format!("the desktop refused the dialog (code {other})")),
    }
}

/// The options an open dialog takes.
fn open_options(options: &PickerOptions) -> HashMap<String, OwnedValue> {
    let mut body = base_options(options);
    if options.multiple {
        body.insert("multiple".into(), owned(true));
    }
    if options.directory {
        body.insert("directory".into(), owned(true));
    }
    body
}

/// The options a save dialog takes.
fn save_options(options: &PickerOptions) -> HashMap<String, OwnedValue> {
    let mut body = base_options(options);
    if let Some(name) = options.current_name.as_deref() {
        body.insert("current_name".into(), owned(name.to_string()));
    }
    body
}

/// The options both dialogs share.
fn base_options(options: &PickerOptions) -> HashMap<String, OwnedValue> {
    let mut body: HashMap<String, OwnedValue> = HashMap::new();
    if let Some(label) = options.accept_label.as_deref() {
        body.insert("accept_label".into(), owned(label.to_string()));
    }
    if !options.filters.is_empty() {
        body.insert("filters".into(), filters(&options.filters));
    }
    body
}

/// The type dropdown, as the portal's `a(sa(us))`.
///
/// The inner `(u, s)` is `(0, glob)` — kind 0 is "a pattern matched against the name", which is the
/// only kind the spec defines and therefore the only one this can emit.
fn filters(filters: &[crate::picker::FileFilter]) -> OwnedValue {
    let entries: Vec<(String, Vec<(u32, String)>)> = filters
        .iter()
        .map(|filter| {
            let globs = filter
                .patterns
                .iter()
                .map(|pattern| (0u32, pattern.clone()))
                .collect();
            (filter.label.clone(), globs)
        })
        .collect();
    owned(entries)
}

/// One option value, in the portal's variant encoding.
fn owned<T>(value: T) -> OwnedValue
where
    Value<'static>: From<T>,
{
    Value::from(value)
        .try_into()
        .unwrap_or_else(|_| OwnedValue::from(0u8))
}

#[cfg(test)]
#[path = "picker_request_tests.rs"]
mod picker_request_tests;
