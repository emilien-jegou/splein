// Responsibility: The PAM helper child — dlopen libpam and run the conversation.

use crate::pam_appdata::AppData;
use crate::pam_replies::Replies;
use crate::wire::{Frames, PamEvent, PamMessage, PamResponse, PamResult};
use std::ffi::{CStr, CString};
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;

/// The child entry point. Either the scripted stub (`stub_script` names a file of `PamEvent`s to
/// play) or the real libpam conversation via runtime dlopen — libpam is never linked into the shell
/// binary (quickshell's fork design, kept: the child dies on abort, taking any pam state with it).
///
/// The script arrives as an argument from the parent, never from the environment: an exported
/// variable used to be able to swap the conversation for one that ends in `Success`, which is a
/// fail-open switch compiled into the helper (`roadmap/audit.md` H6). A process that can pass this
/// argument already chose to spawn the helper, so it gains nothing.
pub(crate) fn child_main(
    service: &Service<'_>,
    stub_script: Option<&str>,
    reader: &mut BufReader<UnixStream>,
    writer: &mut BufWriter<UnixStream>,
) {
    if let Some(script) = stub_script {
        run_stub(script, reader, writer);
        return;
    }
    run_pam(service, reader, writer);
}

/// What the conversation is about: the PAM stack directory, the service name and the user.
///
/// Three strings that always travel together (`roadmap/signatures.md`, rule 1) and that a wrong slot
/// in — `config_dir` and `config` are both paths, the compiler cannot tell them apart — is exactly
/// the mistake the audit's H8 named.
pub(crate) struct Service<'a> {
    /// The directory the stack files live in, `/etc/pam.d`.
    pub config_dir: &'a str,
    /// The stack's name, `polkit-1`.
    pub config: &'a str,
    /// The account authenticating.
    pub user: &'a str,
}

/// Why a [`Service`] cannot be handed to libpam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ServiceError {
    /// One of the three strings holds a NUL byte, which a C string cannot carry.
    InteriorNul {
        /// Which field, so the message names the argument rather than the call.
        field: &'static str,
    },
}

/// The three strings `pam_start_confdir` takes, as C strings, validated once.
///
/// `CString::new(text).unwrap_or_default()` used to sit at the call site, so a
/// NUL in the user name or the service name reached libpam as the *empty*
/// string: a start that fails for a reason nothing can read back, one layer
/// above an argument that looked correct. Validating ahead of the FFI block
/// leaves the call site no fallback to take.
struct CService {
    config_dir: CString,
    config: CString,
    user: CString,
}

impl CService {
    fn new(service: &Service<'_>) -> Result<Self, ServiceError> {
        let checked = |field: &'static str, text: &str| {
            CString::new(text).map_err(|_| ServiceError::InteriorNul { field })
        };
        Ok(Self {
            config_dir: checked("config_dir", service.config_dir)?,
            config: checked("config", service.config)?,
            user: checked("user", service.user)?,
        })
    }
}

/// The scripted stub: plays the script's events, reading one Response for
/// every Message prompt, then exits with the script's final event.
fn run_stub(script: &str, reader: &mut BufReader<UnixStream>, writer: &mut BufWriter<UnixStream>) {
    let Ok(text) = std::fs::read_to_string(script) else {
        let _unused = Frames::new(&mut *writer).write(&PamEvent::Exit(PamResult::StartFailed)); // best-effort: the parent may be gone
        return;
    };
    for line in text.lines() {
        let Ok(event) = serde_json::from_str::<PamEvent>(line) else {
            continue;
        };
        match event {
            PamEvent::Message(message) => {
                if Frames::new(&mut *writer)
                    .write(&PamEvent::Message(message))
                    .is_err()
                {
                    return;
                }
                Frames::new(&mut *reader).read().ok(); // one response per prompt
            }
            PamEvent::Exit(result) => {
                let _unused = Frames::new(&mut *writer).write(&PamEvent::Exit(result)); // best-effort: the parent may be gone
                return;
            }
            PamEvent::Response(_) => {}
        }
    }
    let _unused = Frames::new(&mut *writer).write(&PamEvent::Exit(PamResult::PamError));
    // best-effort: the parent may be gone
}

type PamHandle = *mut libc::c_void;

/// libpam's conversation struct, exactly `{ conv, appdata }`.
#[repr(C)]
struct PamConvStruct {
    conv: PamConvFn,
    appdata: *mut Conversation,
}

type PamConvFn = extern "C" fn(
    msg_count: libc::c_int,
    msg: *const *const PamMessageStr,
    resp: *mut *mut PamResponseStr,
    appdata: *mut libc::c_void,
) -> libc::c_int;

#[repr(C)]
struct PamMessageStr {
    style: libc::c_int,
    msg: *const libc::c_char,
}

#[repr(C)]
pub(crate) struct PamResponseStr {
    pub(crate) resp: *mut libc::c_char,
    pub(crate) resp_retcode: libc::c_int,
}

type PamStartFn = unsafe extern "C" fn(
    service: *const libc::c_char,
    user: *const libc::c_char,
    conv: *const PamConvStruct,
    confdir: *const libc::c_char,
    handle: *mut PamHandle,
) -> libc::c_int;

type PamSimpleFn = unsafe extern "C" fn(handle: PamHandle, flags: libc::c_int) -> libc::c_int;

struct PamLib {
    start_confdir: PamStartFn,
    authenticate: PamSimpleFn,
    end: PamSimpleFn,
    _library: libloading::Library,
}

#[allow(clippy::multiple_unsafe_ops_per_block)] // one dlopen conversation, annotated as a unit
unsafe fn load_pam() -> Option<PamLib> {
    // SAFETY: dlopen of the system PAM provider; symbols are the documented
    // libpam ABI.
    unsafe {
        use libloading::Symbol;
        let library = libloading::Library::new("libpam.so.0").ok()?;
        let start_confdir: PamStartFn = **library
            .get::<Symbol<PamStartFn>>(b"pam_start_confdir")
            .ok()?;
        let authenticate: PamSimpleFn = **library
            .get::<Symbol<PamSimpleFn>>(b"pam_authenticate")
            .ok()?;
        let end: PamSimpleFn = **library.get::<Symbol<PamSimpleFn>>(b"pam_end").ok()?;
        Some(PamLib {
            start_confdir,
            authenticate,
            end,
            _library: library,
        })
    }
}

/// The Rust-side conversation state: pipes only — everything else is owned
/// by libpam's handle.
struct Conversation {
    reader: BufReader<UnixStream>,
    writer: BufWriter<UnixStream>,
}

/// The real conversation: pam_start_confdir → pam_authenticate with the
/// callback relaying prompts over the pipe.
fn run_pam(
    service: &Service<'_>,
    reader: &mut BufReader<UnixStream>,
    writer: &mut BufWriter<UnixStream>,
) {
    // SAFETY: dlopen + symbol resolution, annotated as one unit below.
    #[allow(clippy::multiple_unsafe_ops_per_block)]
    let Some(pam) = (unsafe { load_pam() }) else {
        let _unused = Frames::new(&mut *writer).write(&PamEvent::Exit(PamResult::StartFailed)); // best-effort: the parent may be gone
        return;
    };
    let state = AppData::new(Conversation {
        reader: BufReader::new(reader.get_ref().try_clone().expect("fd clone")),
        writer: BufWriter::new(writer.get_ref().try_clone().expect("fd clone")),
    });
    let conv = PamConvStruct {
        conv: conversation,
        appdata: state.as_ptr(),
    };
    let service = match CService::new(service) {
        Ok(service) => service,
        Err(ServiceError::InteriorNul { field }) => {
            tracing::error!(
                target: "riode::toolkit",
                "pam: the {field} holds a NUL byte, which libpam cannot read; refusing to start"
            );
            let _unused = Frames::new(&mut *writer).write(&PamEvent::Exit(PamResult::StartFailed)); // best-effort: the parent may be gone
            return;
        }
    };
    let mut handle: PamHandle = std::ptr::null_mut();
    // SAFETY: FFI per libpam's contract; the child owns every allocation.
    let status = unsafe {
        (pam.start_confdir)(
            service.config.as_ptr(),
            service.user.as_ptr(),
            &conv,
            service.config_dir.as_ptr(),
            &mut handle,
        )
    };
    if status != 0 {
        let _unused = Frames::new(&mut *writer).write(&PamEvent::Exit(PamResult::StartFailed)); // best-effort: the parent may be gone
        return;
    }
    // SAFETY: libpam's documented contract; handle from our pam_start.
    #[allow(clippy::multiple_unsafe_ops_per_block)]
    let result = unsafe { (pam.authenticate)(handle, 0) };
    let outcome = match result {
        0 => PamResult::Success,    // PAM_SUCCESS
        6 => PamResult::MaxTries,   // PAM_MAXTRIES
        7 => PamResult::AuthFailed, // PAM_AUTH_ERR
        _ => PamResult::PamError,
    };
    // SAFETY: paired with our pam_start; libpam frees the handle.
    unsafe { (pam.end)(handle, result) };
    let _unused = Frames::new(&mut *writer).write(&PamEvent::Exit(outcome)); // best-effort: the parent may be gone
}

/// The pam_conv callback: relay PAM's messages over the pipe, read answers.
/// For `msg_count > 1` libpam reads an array of `msg_count` responses, so the
/// array is allocated up front and filled per message — a single overwrite
/// would leave libpam reading uninitialized entries past index 0.
extern "C" fn conversation(
    msg_count: libc::c_int,
    msg: *const *const PamMessageStr,
    resp: *mut *mut PamResponseStr,
    appdata: *mut libc::c_void,
) -> libc::c_int {
    // SAFETY: libpam passes our own appdata back.
    let state = unsafe { &mut *(appdata as *mut Conversation) };
    if msg.is_null() || resp.is_null() {
        return 4; // PAM_CONV_ERR
    }
    let Some(mut replies) = Replies::new(msg_count) else {
        return 4; // PAM_CONV_ERR: an impossible count, or no memory
    };
    for index in 0..msg_count as isize {
        // SAFETY: reading libpam-owned message pointers, one annotated unit.
        #[allow(clippy::multiple_unsafe_ops_per_block)]
        let (style, text) = unsafe {
            let message = *msg.offset(index);
            let raw = (*message).msg;
            let text = if raw.is_null() {
                String::new()
            } else {
                CStr::from_ptr(raw).to_string_lossy().into_owned()
            };
            ((*message).style, text)
        };
        // styles: 1 = prompt echo off, 2 = prompt echo on, 3 = error, 4 = info
        let message = PamMessage {
            message: text,
            echo: style == 2,
            error: style == 3,
            response_required: style == 1 || style == 2,
        };
        if Frames::new(&mut state.writer)
            .write(&PamEvent::Message(message))
            .is_err()
        {
            return 4; // PAM_CONV_ERR (libpam frees the array)
        }
        if style != 3 && style != 4 {
            match Frames::new(&mut state.reader).read() {
                Ok(PamEvent::Response(PamResponse { response, .. })) => {
                    replies.answer(
                        libc::c_int::try_from(index).unwrap_or(libc::c_int::MAX),
                        &response,
                    );
                }
                _ => return 4, // PAM_CONV_ERR (libpam frees the array)
            }
        }
    }
    // SAFETY: libpam reads replies[0..msg_count]; hand the array over once.
    #[allow(clippy::multiple_unsafe_ops_per_block)]
    unsafe {
        *resp = replies.release();
    }
    0 // PAM_SUCCESS
}

#[cfg(test)]
#[path = "pam_child_tests.rs"]
mod tests;
