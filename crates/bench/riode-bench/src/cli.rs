//! Command-line argument and subcommand definitions.

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Discover and run Riode performance benchmarks")]
pub(crate) struct Cli {
    /// Benchmark manifest (defaults to bench/benchmark.ron in the current directory).
    #[arg(long, global = true, default_value = "bench/benchmark.ron")]
    pub(super) manifest: PathBuf,
    /// Fjall database directory for benchmark runs.
    #[arg(long, global = true)]
    pub(super) store: Option<PathBuf>,
    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// List benchmark packages, their scenarios, and configured reports.
    List,
    /// Check that scenario packages resolve to runnable Cargo targets.
    Audit,
    /// List every configured benchmark scenario and its declared demand.
    Scenarios,
    /// List the configured semantic markers.
    Markers,
    /// List run IDs and lifecycle status stored in Fjall.
    Runs,
    /// Show suite, namespace, scenario, report, or run data.
    Show {
        /// Optional path: namespace, namespace.stats, namespace.report.id, scenario, or run <id>.
        #[arg(value_name = "PATH", num_args = 0..=2)]
        path: Vec<String>,
        /// Select workload dimensions as name=value (repeatable).
        #[arg(long = "param")]
        parameters: Vec<String>,
        /// Filter scenarios by tag (repeatable; all tags must match).
        #[arg(long = "tag")]
        tags: Vec<String>,
        /// Emit the selected result as JSON.
        #[arg(long)]
        json: bool,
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
    /// Climb a scenario's load ladder until it stops keeping its declared frame budget.
    ///
    /// Each rung is an ordinary recorded run, so a climb leaves the same evidence a run does and
    /// adds the level the build stopped coping at.
    Climb {
        /// Manifest scenario ID that declares a `climb` block.
        scenario: String,
    },
    /// List stored load climbs: the scenario, the knob, and the level each ladder stopped at.
    Climbs,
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
        /// Workload parameter name to use as the independent variable.
        #[arg(long = "by-param")]
        parameter: String,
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
pub(crate) enum OutputFormat {
    #[default]
    Text,
    Json,
    Markdown,
}
