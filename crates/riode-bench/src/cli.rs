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
    /// Analyze legacy trace-span samples in matching runs (not retained by current runs).
    Tree {
        /// Report ID from benchmark.ron.
        report: String,
        /// Exact tracing span path, such as `present::render_frame`; use
        /// `components` for a flat component-type work ranking.
        root: String,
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
    /// Validate metadata, frame/event chunks, marker completeness, and drops.
    Validate {
        /// Run ID from the benchmark store.
        run: String,
    },
    /// Compare compatible runs while retaining frame-level distributions.
    #[command(alias = "diff")]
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
    /// Export a run as a JSON bundle or frame-metrics CSV.
    Export {
        /// Run ID from the benchmark store.
        run: String,
        /// Export format.
        #[arg(long, value_enum, default_value_t = ExportFormat::Json)]
        format: ExportFormat,
        /// Output path (defaults to stdout).
        #[arg(long)]
        output: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(super) enum ExportFormat {
    Json,
    Csv,
    EventsCsv,
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub(super) enum OutputFormat {
    #[default]
    Text,
    Json,
    Markdown,
}
