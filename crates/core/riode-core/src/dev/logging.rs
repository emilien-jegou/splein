// Responsibility: The development tracing setup, in the one place that is not behind a feature.

use super::imports::*;

/// Initializes tracing defaults for the selected development-console mode.
///
/// This lives in `dev` rather than beside the reload machinery: a shipped build keeps
/// the logging and loses the reloading, so the subscriber must not be gated with it.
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
        // The subscriber formats; the tee keeps a copy of each finished line so a
        // panic can put the log window on the clipboard with itself.
        .with_writer(super::journal::Tee)
        .with_filter(filter);
    let subscriber = tracing_subscriber::registry()
        .with(frame_profile::layer())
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
