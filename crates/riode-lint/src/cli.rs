// Responsibility: Command-line parsing and dispatch for the riode-lint binary.

use std::path::{Path, PathBuf};

use crate::{Action, Config};

enum Mode {
    Check,
    Update,
    Report,
}

pub fn run(root: PathBuf, default_config: &str) -> u8 {
    run_with_base(root, default_config, Config::default())
}

/// Runs with a project-provided base policy; an optional config file patches it.
pub fn run_with_base(root: PathBuf, default_config: &str, base: Config) -> u8 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (config_path, mode) = match parse(args, default_config) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            return usage();
        }
    };
    let config = match load(&root, &config_path, default_config, base) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let action = match mode {
        Mode::Check => Action::Check,
        Mode::Update => Action::Update,
        Mode::Report => Action::Report,
    };
    crate::run(&root, &config, action)
}

fn parse(args: Vec<String>, default: &str) -> Result<(String, Mode), String> {
    let mut config = default.to_owned();
    let mut mode = Mode::Check;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--config" | "-c" => {
                config = iter.next().ok_or("missing value after --config")?;
            }
            "--update" => mode = Mode::Update,
            "--report" => mode = Mode::Report,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok((config, mode))
}

fn load(root: &Path, path: &str, default: &str, base: Config) -> Result<Config, String> {
    let config_path = Path::new(path);
    if path == default {
        let full_path = if config_path.is_absolute() {
            config_path.to_path_buf()
        } else {
            root.join(config_path)
        };
        match full_path.try_exists() {
            Ok(false) => return Ok(base),
            Ok(true) => {}
            Err(error) => {
                return Err(format!("cannot inspect {}: {error}", full_path.display()));
            }
        }
    }
    Config::load_onto(root, config_path, base)
}

fn usage() -> u8 {
    eprintln!("usage: riode-lint [--config PATH] [--update|--report]");
    2
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
