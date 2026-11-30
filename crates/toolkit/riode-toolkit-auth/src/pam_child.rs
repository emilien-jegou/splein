// Responsibility: The PAM helper child — dlopen libpam and run the conversation.

use crate::wire::{read_event, write_event, PamEvent, PamMessage, PamResult, PamResponse};
use std::ffi::{CStr, CString};
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;

/// The child entry point. Either the scripted stub (tests; `RIODE_PAM_STUB`
/// names a script file of PamEvents to play) or the real libpam conversation
/// via runtime dlopen — libpam is never linked into the shell binary
/// (quickshell's fork design, kept: the child dies on abort, taking any
/// pam state with it).
pub(crate) fn child_main(
    config_dir: &str,
    config: &str,
    user: &str,
    reader: &mut BufReader<UnixStream>,
    writer: &mut BufWriter<UnixStream>,
) {
    if let Ok(script) = std::env::var("RIODE_PAM_STUB") {
        run_stub(&script, reader, writer);
        return;
    }
    run_pam(config_dir, config, user, reader, writer);
}

/// The scripted stub: plays the script's events, reading one Response for
/// every Message prompt, then exits with the script's final event.
fn run_stub(script: &str, reader: &mut BufReader<UnixStream>, writer: &mut BufWriter<UnixStream>) {
    let Ok(text) = std::fs::read_to_string(script) else {
        let _unused = write_event(writer, &PamEvent::Exit(PamResult::StartFailed)); // best-effort: the parent may be gone
        return;
    };
    for line in text.lines() {
        let Ok(event) = serde_json::from_str::<PamEvent>(line) else {
            continue;
        };
        match event {
            PamEvent::Message(message) => {
                if write_event(writer, &PamEvent::Message(message)).is_err() {
                    return;
                }
                read_event(reader).ok(); // one response per prompt
            }
            PamEvent::Exit(result) => {
                let _unused = write_event(writer, &PamEvent::Exit(result)); // best-effort: the parent may be gone
                return;
            }
            PamEvent::Response(_) => {}
        }
    }
    let _unused = write_event(writer, &PamEvent::Exit(PamResult::PamError)); // best-effort: the parent may be gone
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
struct PamResponseStr {
    resp: *mut libc::c_char,
    resp_retcode: libc::c_int,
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
        let authenticate: PamSimpleFn =
            **library.get::<Symbol<PamSimpleFn>>(b"pam_authenticate").ok()?;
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
    config_dir: &str,
    config: &str,
    user: &str,
    reader: &mut BufReader<UnixStream>,
    writer: &mut BufWriter<UnixStream>,
) {
    // SAFETY: dlopen + symbol resolution, annotated as one unit below.
    #[allow(clippy::multiple_unsafe_ops_per_block)]
    let Some(pam) = (unsafe { load_pam() }) else {
        let _unused = write_event(writer, &PamEvent::Exit(PamResult::StartFailed)); // best-effort: the parent may be gone
        return;
    };
    let state = Box::into_raw(Box::new(Conversation {
        reader: BufReader::new(reader.get_ref().try_clone().expect("fd clone")),
        writer: BufWriter::new(writer.get_ref().try_clone().expect("fd clone")),
    }));
    let conv = PamConvStruct {
        conv: conversation,
        appdata: state,
    };
    let c_string = |text: &str| CString::new(text).unwrap_or_default();
    let handle: PamHandle = std::ptr::null_mut();
    // SAFETY: FFI per libpam's contract; the child owns every allocation.
    let status = unsafe {
        (pam.start_confdir)(
            c_string(config).as_ptr(),
            c_string(user).as_ptr(),
            &conv,
            c_string(config_dir).as_ptr(),
            &handle as *const PamHandle as *mut PamHandle,
        )
    };
    if status != 0 {
        let _unused = write_event(writer, &PamEvent::Exit(PamResult::StartFailed)); // best-effort: the parent may be gone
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
    let _unused = write_event(writer, &PamEvent::Exit(outcome)); // best-effort: the parent may be gone
}

/// The pam_conv callback: relay PAM's messages over the pipe, read answers.
extern "C" fn conversation(
    msg_count: libc::c_int,
    msg: *const *const PamMessageStr,
    resp: *mut *mut PamResponseStr,
    appdata: *mut libc::c_void,
) -> libc::c_int {
    // SAFETY: libpam passes our own appdata back.
    let state = unsafe { &mut *(appdata as *mut Conversation) };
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
        };
        if write_event(&mut state.writer, &PamEvent::Message(message)).is_err() {
            return 4; // PAM_CONV_ERR
        }
        if style != 3 && style != 4 {
            match read_event(&mut state.reader) {
                Ok(PamEvent::Response(PamResponse { response, .. })) => {
                    let answer = CString::new(response).unwrap_or_default().into_raw();
                    let reply = Box::new(PamResponseStr {
                        resp: answer,
                        resp_retcode: 0,
                    });
                    // SAFETY: libpam owns (and frees) the reply we hand over.
                    unsafe { *resp = Box::into_raw(reply) };
                }
                _ => return 4,
            }
        }
    }
    0 // PAM_SUCCESS
}
