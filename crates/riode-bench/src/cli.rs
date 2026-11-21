//! Command-line argument and subcommand definitions.

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Discover and run Riode performance benchmarks")]
pub(super) struct Cli {
    /// Benchmark manifest (defaults to benchmark.ron in the current directory).
    #[arg(long, global = true, default_value = "benchmark.ron")]
    pub(super) manifest: PathBuf,
    /// Fjall database directory for benchmark runs.
    #[arg(long, global = true)]
    pub(super) store: Option<PathBuf>,
    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// List classified targets and the scenarios they support.
    List,
    /// Check that every workspace package is classified exactly once.
    Audit,
    /// List every configured benchmark scenario and its declared demand.
    Scenarios,
    /// List the configured semantic markers.
    Markers,
    /// List run IDs and lifecycle status stored in Fjall.
    Runs,
    /// Show a run's provenance and typed summary.
    Show {
        /// Run ID from the benchmark store.
        run: String,
        /// Output representation.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Run a named RON-defined analysis directly against the shared store.
    Report {
        /// Report ID from benchmark.ron.
        name: String,
        /// Output representation.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Show the latest stored result for a scenario, optionally compared with its prior run.
    Stats {
        /// Scenario ID from benchmark.ron.
        scenario: String,
        /// Select a workload size when the scenario has a size ladder.
        #[arg(long)]
        size: Option<u64>,
        /// Compare with the previous stored group (`@last`) or rerun a Git/Jujutsu revision.
        #[arg(long)]
        diff: Option<String>,
        /// Allow incompatible or dirty-tree inputs.
        #[arg(long)]
        exploratory: bool,
        /// Minimum absolute percentage delta to call out.
        #[arg(long, default_value_t = 5.0)]
        noise_floor_percent: f64,
        /// Qualified metric IDs to compare.
        #[arg(long = "metric")]
        metrics: Vec<String>,
        /// Return failure when a selected cost metric exceeds critical_pct.
        #[arg(long)]
        fail_on_regression: bool,
    },
    /// Remove oldest completed runs; defaults to a dry run.
    Prune {
        /// Number of newest completed runs to retain.
        #[arg(long, default_value_t = 30)]
        keep: usize,
        /// Perform the deletions (without this flag, only show candidates).
        #[arg(long)]
        apply: bool,
    },
    /// Build and launch a configured benchmark scenario into the Fjall store.
    #[command(alias = "record")]
    Run {
        /// Manifest target/scenario ID, or `all` for app targets with scenarios.
        target: String,
    },
    /// Validate run metadata, bounded samples, marker completeness, and drops.
    Validate {
        /// Run ID from the benchmark store.
        run: String,
    },
    /// Compare compatible runs while retaining frame-level distributions.
    Compare {
        /// Baseline followed by one or more candidate run IDs; with --ref, one scenario ID.
        #[arg(num_args = 0..)]
        runs: Vec<String>,
        /// Git reference to record as a baseline in a temporary worktree.
        #[arg(long = "ref")]
        git_ref: Option<String>,
        /// Allow unlike targets, scenarios, and host/toolchain fingerprints.
        #[arg(long)]
        exploratory: bool,
        /// Minimum absolute p50 percentage delta to call out (reporting only).
        #[arg(long, default_value_t = 5.0)]
        noise_floor_percent: f64,
        /// Qualified metric IDs to compare (for example frame.total_ns).
        #[arg(long = "metric")]
        metrics: Vec<String>,
        /// Return failure when any selected cost metric exceeds critical_pct.
        #[arg(long)]
        fail_on_regression: bool,
    },
    /// Compare independent paired repetitions using run-level medians.
    CompareRepeated {
        /// At least three baseline run IDs for one workload/size.
        #[arg(long, required = true, num_args = 2..)]
        baseline: Vec<String>,
        /// At least three candidate run IDs for the same repetitions.
        #[arg(long, required = true, num_args = 2..)]
        candidate: Vec<String>,
        /// Allow dirty or host/configuration-incompatible inputs.
        #[arg(long)]
        exploratory: bool,
        /// Descriptive minimum absolute percentage delta to call out.
        #[arg(long, default_value_t = 5.0)]
        noise_floor_percent: f64,
        /// Qualified metric IDs to compare (for example frame.total_ns).
        #[arg(long = "metric")]
        metrics: Vec<String>,
        /// Return failure when any selected cost metric exceeds critical_pct.
        #[arg(long)]
        fail_on_regression: bool,
    },
    /// Fit a latency-versus-size curve from compatible runs.
    Scale {
        /// Numeric metadata field containing the workload size.
        #[arg(long)]
        size_metadata: String,
        /// Frame metric to summarize with the median.
        #[arg(long, default_value = "frame.total_ns")]
        metric: String,
        /// At least two validated run IDs.
        #[arg(required = true, num_args = 2..)]
        runs: Vec<String>,
        /// Allow dirty or host/configuration-incompatible runs.
        #[arg(long)]
        exploratory: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub(super) enum OutputFormat {
    #[default]
    Text,
    Json,
    Markdown,
}
