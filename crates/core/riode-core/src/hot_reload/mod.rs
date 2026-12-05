// Responsibility: Hot-reload module entry point, developer logging initializers, and public facade re-exports.

pub mod abi;
pub mod builder;
pub mod chrome;
pub mod component;
pub mod console;
pub mod contract;
pub mod depinfo;
pub mod dylib;
pub mod events;
pub mod freshness;
pub mod noise;
pub mod orchestrator;
pub mod registry;
pub mod supervisor;
pub mod telemetry;
pub mod watcher;
pub mod window;

pub use abi::component_abi_fingerprint;
pub use builder::blaze::BlazeRunner;
pub use builder::cargo::CargoRunner;
pub use builder::BuildRunner;
pub use chrome::HotWindowInfo;
pub use component::ComponentReloadExtension;
pub use console::DevConsole;
pub use contract::{ContractError, LoadedUiContract};
pub use dylib::DylibReloader;
pub use events::{SupervisorEvent, SupervisorState};
pub use orchestrator::{HotReload, SharedFactory};
pub use supervisor::DevSupervisor;
pub use telemetry::{HotReloadStats, ReloadReport};
pub use watcher::FileWatcher;
pub use window::{ComponentRootFn, ComponentVersionFn, HotTitleFn, HotWindowFn};

// Responsibility: Hot-reload module entry point, developer logging initializers, and public facade re-exports.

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

/// Initializes tracing defaults for the selected development-console mode.
pub fn init_dev_logging(mode: DevConsole) {
    use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, Layer};
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        if mode == DevConsole::Verbose {
            "info".parse().expect("valid filter")
        } else {
            "error".parse().expect("valid filter")
        }
    });
    let filter = if mode == DevConsole::Verbose {
        filter
            .add_directive("GENERAL=warn".parse().unwrap())
            .add_directive("wgpu_hal=warn".parse().unwrap())
            .add_directive("naga=warn".parse().unwrap())
    } else {
        filter
    };

    let formatting = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_filter(filter);
    let subscriber = tracing_subscriber::registry()
        .with(crate::runtime::frame_profile::layer())
        .with(formatting);
    if subscriber.try_init().is_err() {
        // Somebody already installed a subscriber: our filter and the frame profiler
        // are not in it, which is exactly the kind of absence that reads as "the dev
        // console is broken". Say it once, on stderr, so it is not silent.
        use std::io::Write;
        drop(writeln!(
            std::io::stderr(),
            "riode: a tracing subscriber was already installed, so dev logging keeps \
             its own configuration; call init_dev_logging before installing one"
        ));
    }
}
