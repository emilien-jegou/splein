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
    let _ = subscriber.try_init();
}
