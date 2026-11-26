// Responsibility: Command-line parsing and dispatch for the riode-lint binary.

use std::path::{Path, PathBuf};

use crate::{Action, Config};

#[derive(Clone, Copy)]
enum Scope {
    All,
    Policy,
    Clippy,
}

pub fn run(root: PathBuf, default_config: &str) -> u8 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (config_path, rest) = split_config(args, default_config);
    let config = match load(&root, &config_path, default_config) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let Some((scope, action)) = parse_action(&rest) else {
        return usage();
    };
    match scope {
        Scope::All => crate::run(&root, &config, action),
        Scope::Policy => crate::policy(&root, &config, action),
        Scope::Clippy => crate::clippy(&root, &config, action),
    }
}

fn split_config(args: Vec<String>, default: &str) -> (String, Vec<String>) {
    let mut config = default.to_owned();
    let mut rest = Vec::new();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--config" | "-c" => {
                if let Some(path) = iter.next() {
                    config = path;
                }
            }
            _ => rest.push(arg),
        }
    }
    (config, rest)
}

fn load(root: &Path, path: &str, default: &str) -> Result<Config, String> {
    match Config::load(root, Path::new(path)) {
        Ok(config) => Ok(config),
        Err(_) if path == default => Ok(Config::default()),
        Err(message) => Err(message),
    }
}

fn parse_action(args: &[String]) -> Option<(Scope, Action)> {
    match args {
        [] => Some((Scope::All, Action::Check)),
        [command] if command == "check" => Some((Scope::All, Action::Check)),
        [command] if command == "update" => Some((Scope::All, Action::Update)),
        [command] if command == "report" => Some((Scope::All, Action::Report)),
        [scope, value] if scope == "policy" => Some((Scope::Policy, parse_action_value(value)?)),
        [scope, value] if scope == "clippy" => Some((Scope::Clippy, clippy_action(value)?)),
        _ => None,
    }
}

fn parse_action_value(value: &str) -> Option<Action> {
    match value {
        "check" => Some(Action::Check),
        "update" => Some(Action::Update),
        "report" => Some(Action::Report),
        _ => None,
    }
}

fn clippy_action(value: &str) -> Option<Action> {
    match value {
        "check" => Some(Action::Check),
        "update" => Some(Action::Update),
        _ => None,
    }
}

fn usage() -> u8 {
    eprintln!(
        "usage: riode-lint [--config PATH] [check|update|report]\n       \
         riode-lint [--config PATH] policy [check|update|report]\n       \
         riode-lint [--config PATH] clippy [check|update]"
    );
    2
}
