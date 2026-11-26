// Responsibility: Workspace guardrail CLI (structural checks and Clippy ratchet).

#![allow(clippy::redundant_pub_crate)] // bin root: module paths are not public API

pub(crate) mod clippy_ratchet;
pub(crate) mod repo;
pub(crate) mod structural;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = dispatch(&args);
    ExitCode::from(code)
}

fn dispatch(args: &[String]) -> u8 {
    match args {
        [command, action] if command == "guardrails" => match action.as_str() {
            "check" => structural::check(),
            "update" => structural::update(),
            "report" => structural::report(),
            _ => usage(),
        },
        [command, action] if command == "clippy" => match action.as_str() {
            "check" => clippy_ratchet::check(),
            "update" => clippy_ratchet::update(),
            _ => usage(),
        },
        [] | [_] if args.is_empty() || args[0] == "check" => {
            let structural = structural::check();
            let clippy = clippy_ratchet::check();
            structural.max(clippy)
        }
        [command] if command == "update" => {
            let structural = structural::update();
            let clippy = clippy_ratchet::update();
            structural.max(clippy)
        }
        _ => usage(),
    }
}

fn usage() -> u8 {
    eprintln!(
        "usage: cargo xtask [check|update]\n       \
         cargo xtask guardrails [check|update|report]\n       \
         cargo xtask clippy [check|update]"
    );
    2
}
