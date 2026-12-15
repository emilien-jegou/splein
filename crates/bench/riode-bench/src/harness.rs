// Responsibility: Reads the environment one benchmark process is started with — the runner's half of
// the contract that was previously restated, near enough verbatim, in every workload's `main`.

use std::time::Instant;

use crate::recorder::{BenchExtension, BenchHandle};

/// The inputs one benchmark process is started with, already open for recording.
///
/// The runner writes these variables and a workload reads them. Both halves live in this crate, so
/// the contract has one definition: a workload's `main` names its own page and nothing else.
pub struct BenchRun {
    /// The recorder to attach to the app, bounded to the scenario's measured window.
    pub extension: BenchExtension,
    /// Where the workload records what its shape was, and how it finishes the run.
    pub handle: BenchHandle,
    /// The scenario the runner asked for, e.g. `proportion.scenario.colour`.
    pub scenario: String,
    /// The frame rate the runner asked for.
    pub pacing_hz: u32,
}

impl BenchRun {
    /// Read the environment the runner started this process with.
    ///
    /// The start instant is passed in rather than read here, so a workload can take it before the
    /// first allocation it makes — a startup measurement that began after the env was read would
    /// not be a startup measurement.
    ///
    /// # Errors
    ///
    /// Fails when a variable the runner sets is missing or is not the number it should be. The
    /// message names the variable, because a workload run by hand is the usual cause.
    pub fn from_env(process_started_at: Instant) -> std::io::Result<Self> {
        let scenario = variable("RIODE_BENCH_SCENARIO")?;
        let store_root = variable("RIODE_BENCH_STORE")?;
        let run_id = variable("RIODE_BENCH_RUN_ID")?;
        let pacing_hz = number("RIODE_BENCH_PACING_HZ")?;
        let warmup_frames = number("RIODE_BENCH_WARMUP_FRAMES")?;
        let sample_frames = number("RIODE_BENCH_SAMPLE_FRAMES")?;
        // Absent means the window closes on its frame cap alone, which is what a paced workload
        // wants: its frames are the display's, so a duration and a count are the same statement.
        let sample_seconds = optional_number("RIODE_BENCH_SAMPLE_SECONDS")?;

        let (mut extension, handle) = BenchExtension::create_bounded()
            .store_root(store_root)
            .run_id(&run_id)
            .scenario_id(scenario.clone())
            .warmup_frames(warmup_frames)
            .sample_frames(sample_frames)
            .maybe_sample_seconds(sample_seconds)
            .call()?;
        extension.set_process_started_at(process_started_at);

        Ok(Self {
            extension,
            handle,
            scenario,
            pacing_hz,
        })
    }
}

/// A scenario parameter, read once by the workload's `main` and passed to the page.
///
/// The name is the parameter as the scenario's `defs.ron` spells it (`proportion_rows`); the runner
/// exports it upper-cased. A value that is missing, unparsable or zero falls back rather than
/// failing, because a workload run by hand is a workload with no scenario driving it.
///
/// This is deliberately *not* read from inside a view: `std::env::var` takes a lock and allocates,
/// and a benchmark that did that per row would be measuring its own parameter lookup.
pub fn count_parameter(name: &str, fallback: usize) -> usize {
    let exported = format!("RIODE_BENCH_PARAM_{}", name.to_ascii_uppercase());
    std::env::var(exported)
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|count| *count > 0)
        .unwrap_or(fallback)
}

/// A variable the runner must have set.
fn variable(name: &str) -> std::io::Result<String> {
    std::env::var(name).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{name} must be set — start the workload with `riode-bench run <scenario>`"),
        )
    })
}

/// A variable the runner sets only when the scenario asks for it.
fn optional_number<T: std::str::FromStr>(name: &str) -> std::io::Result<Option<T>> {
    match std::env::var(name) {
        Ok(text) => text.parse().map(Some).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{name} must be a number, not {text:?}"),
            )
        }),
        Err(_) => Ok(None),
    }
}

/// A variable the runner must have set to a number.
fn number<T: std::str::FromStr>(name: &str) -> std::io::Result<T> {
    let text = variable(name)?;
    text.parse().map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{name} must be an integer, not {text:?}"),
        )
    })
}
