// Responsibility: Hot-reload module entry point and public facade re-exports.

/// What a child of this module needs from outside it, gathered once.
mod imports {
    pub(super) use crate::dev::{console, DevConsole};
    pub(super) use crate::runtime::instances;
    pub(super) use rustc_hash::{FxHashMap, FxHashSet};
    pub(super) use std::path::{Path, PathBuf};
}

pub mod abi;
pub mod builder;
pub mod chrome;
pub mod component;
pub mod contract;
pub mod depinfo;
pub mod dylib;
pub mod events;
pub mod freshness;
pub mod noise;
pub mod orchestrator;
mod quiet;
pub mod registry;
pub mod supervisor;
pub mod telemetry;
pub mod watcher;
pub mod window;

pub use abi::component_build_fingerprint;
pub use builder::blaze::BlazeRunner;
pub use builder::cargo::CargoRunner;
pub use builder::BuildRunner;
pub use chrome::HotWindowInfo;
pub use component::ComponentReloadExtension;
pub use contract::{ContractError, LoadedUiContract};
pub use dylib::DylibReloader;
pub use events::{SupervisorEvent, SupervisorState};
pub use orchestrator::{HotReload, SharedFactory};
pub use supervisor::DevSupervisor;
pub use telemetry::{HotReloadStats, ReloadReport};
pub use watcher::FileWatcher;
pub use window::{ComponentRootFn, ComponentVersionFn, HotTitleFn, HotWindowFn};

// Responsibility: Hot-reload module entry point and public facade re-exports.

pub const HOT_PROFILE: &str = "release";

/// The target subdirectory cargo writes `profile`'s artifacts into.
///
/// `dev` is stored as `debug`, and every other profile keeps its own name. One
/// definition: the builder asks for an artifact, the loader reads it back, and
/// neither may assume the profile they want is called `debug` or `release`.
pub fn profile_dir(profile: &str) -> &str {
    if profile == "dev" {
        "debug"
    } else {
        profile
    }
}

/// The file name cargo gives a cdylib built from `package`.
///
/// `libfoo_bar.so` on Linux, `libfoo_bar.dylib` on macOS, `foo_bar.dll` on
/// Windows — `std::env::consts` is the only source of truth for that, so a host
/// on another platform looks for the file cargo actually produced.
pub fn dylib_file_name(package: &str) -> String {
    format!(
        "{}{}{}",
        std::env::consts::DLL_PREFIX,
        package.replace('-', "_"),
        std::env::consts::DLL_SUFFIX
    )
}
