use clap::{Parser, Subcommand, ValueEnum};
use riode_bench::{BenchStore, BenchValue, EventRecord, FrameRecord};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufWriter, Write},
    path::PathBuf,
    process::{Command as ProcessCommand, ExitCode},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Parser)]
#[command(about = "Discover and run Riode performance benchmarks")]
struct Cli {
    /// Benchmark manifest (defaults to benchmark.ron in the current directory).
    #[arg(long, global = true, default_value = "benchmark.ron")]
    manifest: PathBuf,
    /// Fjall database directory for benchmark runs.
    #[arg(long, global = true)]
    store: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List classified targets and the scenarios they support.
    List,
    /// Check that every workspace package is classified exactly once.
    Audit,
    /// List run IDs and lifecycle status stored in Fjall.
    Runs,
    /// Remove oldest completed runs; defaults to a dry run.
    Prune {
        /// Number of newest completed runs to retain.
        #[arg(long, default_value_t = 30)]
        keep: usize,
        /// Perform the deletions (without this flag, only show candidates).
        #[arg(long)]
        apply: bool,
    },
    /// Build and launch an app target, recording into the Fjall store.
    Record {
        /// Manifest target/scenario ID, or `all` for app targets with scenarios.
        target: String,
        /// Fjall database directory (overrides --store for this recording).
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Validate metadata, frame/event chunks, marker completeness, and drops.
    Validate {
        /// Run ID from the benchmark store.
        run: String,
    },
    /// Compare compatible runs while retaining frame-level distributions.
    Compare {
        /// Two run IDs for a stored comparison; with --ref, one scenario ID.
        #[arg(num_args = 0..=2)]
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
    },
    /// Fit a latency-versus-size curve from compatible runs.
    Scale {
        /// Numeric metadata field containing the workload size.
        #[arg(long)]
        size_metadata: String,
        /// Frame metric to summarize with the median.
        #[arg(long, default_value = "total_ns")]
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
enum ExportFormat {
    Json,
    Csv,
    EventsCsv,
}

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    target: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    id: String,
    package: String,
    kind: String,
    #[serde(default)]
    binary: Option<String>,
    #[serde(default)]
    other_binaries: Vec<String>,
    #[serde(default)]
    scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
struct Scenario {
    id: String,
    description: String,
    control: String,
    warmup_frames: u64,
    sample_frames: u64,
    pacing_hz: u32,
    #[serde(default = "default_repetitions")]
    repetitions: u64,
    #[serde(default = "default_timeout_seconds")]
    timeout_seconds: u64,
    #[serde(default)]
    required_metadata: Vec<String>,
    #[serde(default)]
    required_actions: Vec<String>,
    /// Optional target size parameter values; each value produces a separate run.
    #[serde(default)]
    size_ladder: Vec<u64>,
    /// Numeric client metadata field that must equal the selected ladder value.
    #[serde(default)]
    size_metadata: Option<String>,
    /// Additional target-owned controls; recorder-reserved variables are not
    /// permitted here.
    #[serde(default)]
    environment: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct RunMetadata {
    schema_version: u32,
    manifest_schema_version: u32,
    manifest_git_blob: String,
    target_id: String,
    package: String,
    binary: Option<String>,
    scenarios: Vec<String>,
    required_metadata: Vec<String>,
    required_actions: Vec<String>,
    scenario_size: Option<u64>,
    size_metadata: Option<String>,
    warmup_frames: u64,
    sample_frames: u64,
    pacing_hz: u32,
    repetitions: u64,
    repetition_index: u64,
    timeout_seconds: u64,
    target_environment: BTreeMap<String, String>,
    started_unix_ns: u128,
    git_sha: String,
    git_branch: String,
    dirty_tree: bool,
    os: &'static str,
    kernel: Option<String>,
    arch: &'static str,
    cpu_model: Option<String>,
    logical_cpu_count: Option<usize>,
    memory_total_bytes: Option<u64>,
    rustc: String,
    target_triple: String,
    cargo_lock_git_blob: String,
    profile: &'static str,
    features: &'static str,
    launch: String,
}

fn default_timeout_seconds() -> u64 {
    600
}

fn default_repetitions() -> u64 {
    1
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let Cli {
        manifest,
        store,
        command,
    } = cli;
    let store = store.unwrap_or_else(default_store_path);
    let manifest_file = manifest;
    let source = fs::read_to_string(&manifest_file)
        .map_err(|error| format!("cannot read {}: {error}", manifest_file.display()))?;
    let manifest: Manifest = ron::from_str(&source)
        .map_err(|error| format!("invalid {}: {error}", manifest_file.display()))?;
    if manifest.schema_version != 1 {
        return Err(format!(
            "unsupported benchmark manifest schema {}; expected 1",
            manifest.schema_version
        ));
    }
    validate_manifest(&manifest)?;

    match command {
        Command::List => {
            for target in manifest.target {
                let runnable = target
                    .binary
                    .iter()
                    .chain(target.other_binaries.iter())
                    .cloned()
                    .collect::<Vec<_>>();
                println!(
                    "{} [{}] — {}{}",
                    target.id,
                    target.kind,
                    target.package,
                    (!runnable.is_empty())
                        .then(|| format!(" (runnable: {})", runnable.join(", ")))
                        .unwrap_or_default()
                );
                for scenario in target.scenarios {
                    println!(
                        "  {} — {} (control: {}, repetitions: {}, size ladder: {:?})",
                        scenario.id,
                        scenario.description,
                        scenario.control,
                        scenario.repetitions,
                        scenario.size_ladder
                    );
                }
            }
        }
        Command::Audit => audit_workspace(&manifest)?,
        Command::Runs => {
            let store = BenchStore::open(&store)?;
            for run_id in store.list_runs()? {
                let status = store.status(&run_id).unwrap_or_else(|_| "unknown".into());
                let metadata = store
                    .metadata(&run_id)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                    .unwrap_or_default();
                println!(
                    "{run_id} [{status}] {}",
                    metadata["target_id"].as_str().unwrap_or("unknown target")
                );
            }
        }
        Command::Prune { keep, apply } => {
            let store = BenchStore::open(&store)?;
            let candidates = prune_candidates(&store, keep)?;
            if candidates.is_empty() {
                println!("No completed runs to prune.");
            } else {
                for run_id in &candidates {
                    println!(
                        "{} {run_id}",
                        if apply { "Removing" } else { "Would remove" }
                    );
                }
                if apply {
                    for run_id in &candidates {
                        store.remove_run(run_id)?;
                    }
                } else {
                    println!("Dry run only; pass --apply to delete these runs.");
                }
            }
        }
        Command::Record { target, output } => {
            let output = output.unwrap_or(store);
            if target == "all" {
                record_all_targets(&manifest, &manifest_file, output)?;
            } else {
                record_target(&manifest, &manifest_file, &target, output)?;
            }
        }
        Command::Validate { run } => validate_run(&store, &run)?,
        Command::Compare {
            runs,
            git_ref,
            exploratory,
            noise_floor_percent,
        } => match (git_ref, runs.as_slice()) {
            (Some(git_ref), [scenario]) => compare_reference(
                &manifest,
                &manifest_file,
                &store,
                &git_ref,
                scenario,
                exploratory,
                noise_floor_percent,
            )?,
            (Some(_), _) => {
                return Err("compare --ref requires exactly one scenario ID".into());
            }
            (None, [baseline, candidate]) => compare_runs(
                &store,
                baseline,
                candidate,
                exploratory,
                noise_floor_percent,
            )?,
            (None, _) => {
                return Err("compare requires two run IDs, or --ref <git-ref> <scenario>".into());
            }
        },
        Command::CompareRepeated {
            baseline,
            candidate,
            exploratory,
            noise_floor_percent,
        } => compare_repeated_runs(
            &store,
            &baseline,
            &candidate,
            exploratory,
            noise_floor_percent,
        )?,
        Command::Scale {
            size_metadata,
            metric,
            runs,
            exploratory,
        } => scale_runs(&store, &size_metadata, &metric, &runs, exploratory)?,
        Command::Export {
            run,
            format,
            output,
        } => export_run(&store, &run, format, output.as_deref())?,
    }
    Ok(())
}

fn prune_candidates(store: &BenchStore, keep: usize) -> Result<Vec<String>, String> {
    let mut completed = Vec::new();
    for run_id in store.list_runs()? {
        if store.status(&run_id)? != "complete" {
            continue;
        }
        let metadata: serde_json::Value = serde_json::from_slice(&store.metadata(&run_id)?)
            .map_err(|error| format!("invalid metadata for run {run_id:?}: {error}"))?;
        let started = metadata["started_unix_ns"]
            .as_u64()
            .ok_or_else(|| format!("run {run_id:?} has no valid started_unix_ns"))?;
        completed.push((started, run_id));
    }
    completed.sort_by_key(|(started, _)| *started);
    let remove_count = completed.len().saturating_sub(keep);
    Ok(completed
        .into_iter()
        .take(remove_count)
        .map(|(_, run_id)| run_id)
        .collect())
}

fn default_store_path() -> PathBuf {
    if let Some(xdg_data_home) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg_data_home)
            .join("riode")
            .join("benchmarks");
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("Riode")
            .join("Benchmarks");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("riode")
            .join("benchmarks");
    }
    PathBuf::from("riode-bench-data")
}

fn export_run(
    store_root: &std::path::Path,
    run_id: &str,
    format: ExportFormat,
    output: Option<&std::path::Path>,
) -> Result<(), String> {
    validate_run(store_root, run_id)?;
    let store = BenchStore::open(store_root)?;
    if let Some(path) = output {
        let file = fs::File::create(path)
            .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
        let mut writer = BufWriter::new(file);
        export_to_writer(&store, run_id, format, &mut writer)?;
        writer
            .flush()
            .map_err(|error| format!("cannot flush {}: {error}", path.display()))
    } else {
        let stdout = io::stdout();
        let mut writer = stdout.lock();
        export_to_writer(&store, run_id, format, &mut writer)?;
        writer.flush().map_err(|error| error.to_string())
    }
}

fn export_to_writer(
    store: &BenchStore,
    run_id: &str,
    format: ExportFormat,
    writer: &mut impl Write,
) -> Result<(), String> {
    match format {
        ExportFormat::Json => export_json(store, run_id, writer),
        ExportFormat::Csv => export_frames_csv(store, run_id, writer),
        ExportFormat::EventsCsv => export_events_csv(store, run_id, writer),
    }
}

fn export_json(store: &BenchStore, run_id: &str, writer: &mut impl Write) -> Result<(), String> {
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.metadata(run_id)?).map_err(|error| error.to_string())?;
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    write!(writer, "{{\"metadata\":").map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut *writer, &metadata).map_err(|error| error.to_string())?;
    write!(writer, ",\"summary\":").map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut *writer, &summary).map_err(|error| error.to_string())?;
    write!(writer, ",\"frames\":[").map_err(|error| error.to_string())?;
    let mut first = true;
    store.for_each_frame_chunk::<FrameRecord>(run_id, |chunk| {
        for frame in chunk {
            if !first {
                write!(writer, ",").map_err(|error| error.to_string())?;
            }
            first = false;
            serde_json::to_writer(&mut *writer, &frame).map_err(|error| error.to_string())?;
        }
        Ok(())
    })?;
    write!(writer, "],\"events\":[").map_err(|error| error.to_string())?;
    first = true;
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            if !first {
                write!(writer, ",").map_err(|error| error.to_string())?;
            }
            first = false;
            serde_json::to_writer(&mut *writer, &event).map_err(|error| error.to_string())?;
        }
        Ok(())
    })?;
    write!(writer, "]}}").map_err(|error| error.to_string())
}

const CSV_METRICS: &[&str] = &[
    "frame_id",
    "total_ns",
    "reactivity_ns",
    "layout_ns",
    "spatial_ns",
    "compile_ns",
    "raster_ns",
    "present_ns",
    "present_interval_ns",
    "renderer_uploaded_bytes",
    "renderer_chunk_cache_hits",
    "renderer_chunk_cache_misses",
    "renderer_scene_ops",
    "renderer_rect_vertices",
    "renderer_glyph_vertices",
    "renderer_image_vertices",
];

fn export_frames_csv(
    store: &BenchStore,
    run_id: &str,
    writer: &mut impl Write,
) -> Result<(), String> {
    writeln!(writer, "{}", CSV_METRICS.join(",")).map_err(|error| error.to_string())?;
    store.for_each_frame_chunk::<FrameRecord>(run_id, |chunk| {
        for frame in chunk {
            write!(writer, "{}", frame.frame_id).map_err(|error| error.to_string())?;
            macro_rules! value {
                ($field:ident) => {
                    write!(writer, ",{}", frame.$field).map_err(|error| error.to_string())?
                };
            }
            macro_rules! optional {
                ($field:ident) => {
                    if let Some(value) = frame.$field {
                        write!(writer, ",{value}").map_err(|error| error.to_string())?;
                    } else {
                        write!(writer, ",").map_err(|error| error.to_string())?;
                    }
                };
            }
            value!(total_ns);
            value!(reactivity_ns);
            value!(layout_ns);
            value!(spatial_ns);
            value!(compile_ns);
            value!(raster_ns);
            value!(present_ns);
            optional!(present_interval_ns);
            optional!(renderer_uploaded_bytes);
            optional!(renderer_chunk_cache_hits);
            optional!(renderer_chunk_cache_misses);
            optional!(renderer_scene_ops);
            optional!(renderer_rect_vertices);
            optional!(renderer_glyph_vertices);
            optional!(renderer_image_vertices);
            writeln!(writer).map_err(|error| error.to_string())?;
        }
        Ok(())
    })
}

fn export_events_csv(
    store: &BenchStore,
    run_id: &str,
    writer: &mut impl Write,
) -> Result<(), String> {
    writeln!(
        writer,
        "frame_id,elapsed_ns,kind,name,value_type,value_json"
    )
    .map_err(|error| error.to_string())?;
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            write!(writer, "{},{},", event.frame_id, event.elapsed_ns)
                .map_err(|error| error.to_string())?;
            write_csv_field(writer, &event.kind)?;
            write!(writer, ",").map_err(|error| error.to_string())?;
            write_csv_field(writer, &event.name)?;
            if let Some(value) = event.value {
                let (value_type, value_json) = match value {
                    BenchValue::Bool(value) => ("bool", serde_json::to_string(&value)),
                    BenchValue::I64(value) => ("i64", serde_json::to_string(&value)),
                    BenchValue::U64(value) => ("u64", serde_json::to_string(&value)),
                    BenchValue::F64(value) => ("f64", serde_json::to_string(&value)),
                    BenchValue::String(value) => ("string", serde_json::to_string(&value)),
                };
                write!(writer, ",{value_type},").map_err(|error| error.to_string())?;
                write_csv_field(writer, &value_json.map_err(|error| error.to_string())?)?;
            } else {
                write!(writer, ",,").map_err(|error| error.to_string())?;
            }
            writeln!(writer).map_err(|error| error.to_string())?;
        }
        Ok(())
    })
}

fn write_csv_field(writer: &mut impl Write, value: &str) -> Result<(), String> {
    write!(writer, "\"{}\"", value.replace('"', "\"\"")).map_err(|error| error.to_string())
}

fn compare_runs(
    store_root: &std::path::Path,
    baseline_id: &str,
    candidate_id: &str,
    exploratory: bool,
    noise_floor_percent: f64,
) -> Result<(), String> {
    validate_noise_floor(noise_floor_percent)?;
    validate_run(store_root, baseline_id)?;
    validate_run(store_root, candidate_id)?;
    let store = BenchStore::open(store_root)?;
    let baseline = load_run(&store, baseline_id)?;
    let candidate = load_run(&store, candidate_id)?;
    let mismatches = comparison_compatibility_mismatches(
        &store,
        baseline_id,
        candidate_id,
        &baseline,
        &candidate,
    )?;
    if !mismatches.is_empty() && !exploratory {
        return Err(format!(
            "incompatible runs ({} differ); pass --exploratory to compare anyway",
            mismatches.join(", ")
        ));
    }
    let dirty = baseline.metadata["dirty_tree"] == true || candidate.metadata["dirty_tree"] == true;
    if dirty && !exploratory {
        return Err("dirty-tree recordings require --exploratory".into());
    }
    let mut annotation = if mismatches.is_empty() {
        String::new()
    } else {
        format!(" [exploratory: {}]", mismatches.join(", "))
    };
    if dirty {
        annotation.push_str(" [dirty-tree]");
    }
    println!(
        "Comparing {} ({}) → {} ({}){}",
        baseline_id,
        baseline.metadata["git_sha"].as_str().unwrap_or("unknown"),
        candidate_id,
        candidate.metadata["git_sha"].as_str().unwrap_or("unknown"),
        annotation,
    );

    for metric in [
        "total_ns",
        "reactivity_ns",
        "layout_ns",
        "spatial_ns",
        "compile_ns",
        "raster_ns",
        "present_ns",
        "present_interval_ns",
        "renderer_uploaded_bytes",
        "renderer_chunk_cache_hits",
        "renderer_chunk_cache_misses",
        "renderer_scene_ops",
        "renderer_rect_vertices",
        "renderer_glyph_vertices",
        "renderer_image_vertices",
    ] {
        let baseline_values = metric_values(&store, baseline_id, metric)?;
        let candidate_values = metric_values(&store, candidate_id, metric)?;
        if baseline_values.is_empty() || candidate_values.is_empty() {
            continue;
        }
        let before = distribution(&baseline_values);
        let after = distribution(&candidate_values);
        let delta = after.p50 - before.p50;
        let (ci_low, ci_high) =
            bootstrap_median_delta_ci(&baseline_values, &candidate_values, metric);
        let percent = if before.p50 != 0.0 {
            format!("{:+.2}%", delta / before.p50 * 100.0)
        } else {
            "n/a".to_owned()
        };
        let assessment = metric_assessment(
            delta,
            (before.p50 != 0.0).then_some(delta / before.p50 * 100.0),
            ci_low,
            ci_high,
            noise_floor_percent,
        );
        println!(
            "{metric}: mean {:.2} → {:.2}; min {:.2} → {:.2}; p50 {:.2} → {:.2} (Δ {delta:+.2}, {percent}); p90 {:.2} → {:.2}; p95 {:.2} → {:.2}; p99 {:.2} → {:.2}; max {:.2} → {:.2}; 95% within-run block-bootstrap Δ CI [{ci_low:+.2}, {ci_high:+.2}] ({assessment}; noise floor {noise_floor_percent:.2}%); n={} → {}",
            before.mean,
            after.mean,
            before.min,
            after.min,
            before.p50,
            after.p50,
            before.p90,
            after.p90,
            before.p95,
            after.p95,
            before.p99,
            after.p99,
            before.max,
            after.max,
            baseline_values.len(),
            candidate_values.len(),
        );
    }
    let baseline_counters = counter_values(&store, baseline_id)?;
    let candidate_counters = counter_values(&store, candidate_id)?;
    for (name, before_values) in &baseline_counters {
        let Some(after_values) = candidate_counters.get(name) else {
            continue;
        };
        if before_values.is_empty() || after_values.is_empty() {
            continue;
        }
        let before = distribution(before_values);
        let after = distribution(after_values);
        let delta = after.p50 - before.p50;
        let (ci_low, ci_high) =
            bootstrap_median_delta_ci(before_values, after_values, &format!("counter:{name}"));
        println!(
            "counter {name}: mean {:.2} → {:.2}; p50 {:.2} → {:.2} (Δ {delta:+.2}); p95 {:.2} → {:.2}; 95% within-run block-bootstrap Δ CI [{ci_low:+.2}, {ci_high:+.2}]; n={} → {}",
            before.mean,
            after.mean,
            before.p50,
            after.p50,
            before.p95,
            after.p95,
            before_values.len(),
            after_values.len(),
        );
    }
    let (baseline_durations, baseline_present) = action_values(&store, baseline_id)?;
    let (candidate_durations, candidate_present) = action_values(&store, candidate_id)?;
    print_action_comparison("duration", &baseline_durations, &candidate_durations);
    print_action_comparison(
        "action-end → next-present latency",
        &baseline_present,
        &candidate_present,
    );
    report_treatment_actions(&store, baseline_id)?;
    report_treatment_actions(&store, candidate_id)?;
    let baseline_summary: serde_json::Value =
        serde_json::from_slice(&store.summary(baseline_id)?).map_err(|error| error.to_string())?;
    let candidate_summary: serde_json::Value =
        serde_json::from_slice(&store.summary(candidate_id)?).map_err(|error| error.to_string())?;
    print_process_memory_comparison(
        &baseline_summary["process_memory"],
        &candidate_summary["process_memory"],
    );
    Ok(())
}

fn comparison_compatibility_mismatches(
    store: &BenchStore,
    baseline_id: &str,
    candidate_id: &str,
    baseline: &LoadedRun,
    candidate: &LoadedRun,
) -> Result<Vec<&'static str>, String> {
    let compatibility = [
        ("target_id", "target"),
        ("package", "Cargo package"),
        ("binary", "executable target"),
        ("manifest_schema_version", "manifest schema"),
        ("manifest_git_blob", "benchmark manifest"),
        ("scenarios", "scenarios"),
        ("required_metadata", "scenario preconditions"),
        ("required_actions", "scenario action preconditions"),
        ("os", "OS"),
        ("kernel", "kernel"),
        ("arch", "architecture"),
        ("cpu_model", "CPU model"),
        ("logical_cpu_count", "logical CPU count"),
        ("memory_total_bytes", "memory"),
        ("target_triple", "target triple"),
        ("rustc", "Rust toolchain"),
        ("cargo_lock_git_blob", "Cargo.lock"),
        ("profile", "build profile"),
        ("features", "Cargo features"),
        ("pacing_hz", "frame pacing"),
        ("timeout_seconds", "timeout"),
        ("warmup_frames", "warmup"),
        ("sample_frames", "sample length"),
        ("scenario_size", "scenario size"),
        ("size_metadata", "scenario size metadata field"),
        ("repetitions", "repetition count"),
        ("repetition_index", "repetition index"),
        ("target_environment", "target environment controls"),
    ];
    let mut mismatches: Vec<_> = compatibility
        .iter()
        .filter_map(|(field, label)| {
            (baseline.metadata[*field] != candidate.metadata[*field]).then_some(*label)
        })
        .collect();
    let baseline_backend = event_metadata_values(store, baseline_id)?;
    let candidate_backend = event_metadata_values(store, candidate_id)?;
    mismatches.extend(backend_metadata_mismatches(
        &baseline_backend,
        &candidate_backend,
    ));
    Ok(mismatches)
}

fn compare_repeated_runs(
    store_root: &std::path::Path,
    baseline_ids: &[String],
    candidate_ids: &[String],
    exploratory: bool,
    noise_floor_percent: f64,
) -> Result<(), String> {
    validate_noise_floor(noise_floor_percent)?;
    if baseline_ids.len() < 3 || candidate_ids.len() < 3 {
        return Err("compare-repeated requires at least three baseline and candidate runs".into());
    }
    if baseline_ids.len() != candidate_ids.len() {
        return Err("baseline and candidate repetition counts must match".into());
    }
    let store = BenchStore::open(store_root)?;
    let baseline = repeated_run_group(&store, store_root, baseline_ids)?;
    let candidate = repeated_run_group(&store, store_root, candidate_ids)?;
    let baseline_indices: Vec<_> = baseline.keys().copied().collect();
    let candidate_indices: Vec<_> = candidate.keys().copied().collect();
    if baseline_indices != candidate_indices {
        return Err("baseline and candidate runs must contain the same repetition indices".into());
    }

    let mut exploratory_differences = Vec::new();
    let mut dirty_run = false;
    for repetition in &baseline_indices {
        let baseline_id = &baseline[repetition];
        let candidate_id = &candidate[repetition];
        let before = load_run(&store, baseline_id)?;
        let after = load_run(&store, candidate_id)?;
        let mismatches = comparison_compatibility_mismatches(
            &store,
            baseline_id,
            candidate_id,
            &before,
            &after,
        )?;
        if !mismatches.is_empty() && !exploratory {
            return Err(format!(
                "incompatible runs ({} differ); pass --exploratory to compare anyway",
                mismatches.join(", ")
            ));
        }
        let pair_is_dirty =
            before.metadata["dirty_tree"] == true || after.metadata["dirty_tree"] == true;
        if pair_is_dirty && !exploratory {
            return Err("dirty-tree recordings require --exploratory".into());
        }
        dirty_run |= pair_is_dirty;
        exploratory_differences.extend(mismatches);
    }
    exploratory_differences.sort_unstable();
    exploratory_differences.dedup();
    println!(
        "Across-run comparison: {} paired independent repetitions; confidence intervals resample run-level medians.{}",
        baseline_indices.len(),
        format!(
            "{}{}",
            if exploratory_differences.is_empty() {
                String::new()
            } else {
                format!(" [exploratory: {}]", exploratory_differences.join(", "))
            },
            if dirty_run { " [dirty-tree]" } else { "" }
        )
    );

    for metric in [
        "total_ns",
        "reactivity_ns",
        "layout_ns",
        "spatial_ns",
        "compile_ns",
        "raster_ns",
        "present_ns",
        "present_interval_ns",
        "renderer_uploaded_bytes",
        "renderer_chunk_cache_hits",
        "renderer_chunk_cache_misses",
        "renderer_scene_ops",
        "renderer_rect_vertices",
        "renderer_glyph_vertices",
        "renderer_image_vertices",
    ] {
        let mut before_runs = Vec::with_capacity(baseline_indices.len());
        let mut after_runs = Vec::with_capacity(candidate_indices.len());
        for repetition in &baseline_indices {
            let before = metric_values(&store, &baseline[repetition], metric)?;
            let after = metric_values(&store, &candidate[repetition], metric)?;
            if before.is_empty() || after.is_empty() {
                before_runs.clear();
                break;
            }
            before_runs.push(before);
            after_runs.push(after);
        }
        if !before_runs.is_empty() {
            report_paired_run_medians(metric, &before_runs, &after_runs, noise_floor_percent);
        }
    }
    let baseline_counters = baseline_indices
        .iter()
        .map(|index| counter_values(&store, &baseline[index]))
        .collect::<Result<Vec<_>, _>>()?;
    let candidate_counters = candidate_indices
        .iter()
        .map(|index| counter_values(&store, &candidate[index]))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(first) = baseline_counters.first() {
        for name in first.keys() {
            if !baseline_counters.iter().all(|run| run.contains_key(name))
                || !candidate_counters.iter().all(|run| run.contains_key(name))
            {
                continue;
            }
            let before_runs: Vec<_> = baseline_counters
                .iter()
                .map(|run| run[name].clone())
                .collect();
            let after_runs: Vec<_> = candidate_counters
                .iter()
                .map(|run| run[name].clone())
                .collect();
            report_paired_run_medians(name, &before_runs, &after_runs, noise_floor_percent);
        }
    }
    let baseline_actions = baseline_indices
        .iter()
        .map(|index| action_values(&store, &baseline[index]))
        .collect::<Result<Vec<_>, _>>()?;
    let candidate_actions = candidate_indices
        .iter()
        .map(|index| action_values(&store, &candidate[index]))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some((baseline_durations, baseline_present)) = baseline_actions.first() {
        for action in baseline_durations.keys() {
            if !baseline_actions
                .iter()
                .all(|(durations, _)| durations.contains_key(action))
                || !candidate_actions
                    .iter()
                    .all(|(durations, _)| durations.contains_key(action))
            {
                continue;
            }
            let before_runs: Vec<_> = baseline_actions
                .iter()
                .map(|(durations, _)| durations[action].clone())
                .collect();
            let after_runs: Vec<_> = candidate_actions
                .iter()
                .map(|(durations, _)| durations[action].clone())
                .collect();
            report_paired_run_medians(
                &format!("action.{action}.duration_ns"),
                &before_runs,
                &after_runs,
                noise_floor_percent,
            );
        }
        for action in baseline_present.keys() {
            if !baseline_actions
                .iter()
                .all(|(_, present)| present.contains_key(action))
                || !candidate_actions
                    .iter()
                    .all(|(_, present)| present.contains_key(action))
            {
                continue;
            }
            let before_runs: Vec<_> = baseline_actions
                .iter()
                .map(|(_, present)| present[action].clone())
                .collect();
            let after_runs: Vec<_> = candidate_actions
                .iter()
                .map(|(_, present)| present[action].clone())
                .collect();
            report_paired_run_medians(
                &format!("action.{action}.end_to_present_ns"),
                &before_runs,
                &after_runs,
                noise_floor_percent,
            );
        }
    }
    Ok(())
}

fn report_paired_run_medians(
    name: &str,
    before_runs: &[Vec<f64>],
    after_runs: &[Vec<f64>],
    noise_floor_percent: f64,
) {
    let summary = paired_run_median_summary(name, before_runs, after_runs, noise_floor_percent);
    let Some(summary) = summary else {
        return;
    };
    let percent = if summary.baseline_p50 == 0.0 {
        "n/a".to_owned()
    } else {
        format!("{:+.2}%", summary.delta_p50 / summary.baseline_p50 * 100.0)
    };
    println!(
        "  {name}: baseline run-median p50={:.0}, candidate={:.0}, paired delta p50={:+.0} ({percent}), 95% across-run bootstrap CI [{:+.0}, {:+.0}] ({}, n={})",
        summary.baseline_p50,
        summary.candidate_p50,
        summary.delta_p50,
        summary.ci_low,
        summary.ci_high,
        summary.assessment,
        before_runs.len()
    );
}

struct PairedRunMedianSummary {
    baseline_p50: f64,
    candidate_p50: f64,
    delta_p50: f64,
    ci_low: f64,
    ci_high: f64,
    assessment: &'static str,
}

fn paired_run_median_summary(
    name: &str,
    before_runs: &[Vec<f64>],
    after_runs: &[Vec<f64>],
    noise_floor_percent: f64,
) -> Option<PairedRunMedianSummary> {
    if before_runs.len() < 3
        || before_runs.len() != after_runs.len()
        || before_runs
            .iter()
            .chain(after_runs)
            .any(|values| values.is_empty())
    {
        return None;
    }
    let baseline_medians: Vec<_> = before_runs
        .iter()
        .map(|values| distribution(values).p50)
        .collect();
    let candidate_medians: Vec<_> = after_runs
        .iter()
        .map(|values| distribution(values).p50)
        .collect();
    let paired_deltas: Vec<_> = baseline_medians
        .iter()
        .zip(&candidate_medians)
        .map(|(before, after)| after - before)
        .collect();
    let baseline_center = distribution(&baseline_medians).p50;
    let candidate_center = distribution(&candidate_medians).p50;
    let delta = distribution(&paired_deltas).p50;
    let (low, high) = bootstrap_paired_run_median_ci(&paired_deltas, name);
    let delta_percent = if baseline_center == 0.0 {
        None
    } else {
        Some(delta / baseline_center * 100.0)
    };
    let assessment = if delta_percent.is_some_and(|percent| percent.abs() < noise_floor_percent) {
        "below descriptive noise floor"
    } else if low > 0.0 {
        "positive shift; interval excludes zero"
    } else if high < 0.0 {
        "negative shift; interval excludes zero"
    } else {
        "inconclusive"
    };
    Some(PairedRunMedianSummary {
        baseline_p50: baseline_center,
        candidate_p50: candidate_center,
        delta_p50: delta,
        ci_low: low,
        ci_high: high,
        assessment,
    })
}

fn repeated_run_group(
    store: &BenchStore,
    store_root: &std::path::Path,
    run_ids: &[String],
) -> Result<BTreeMap<u64, String>, String> {
    let mut runs = BTreeMap::new();
    let mut reference_metadata: Option<serde_json::Value> = None;
    let mut reference_backend: Option<BTreeMap<String, BenchValue>> = None;
    let mut expected_repetitions = None;
    for run_id in run_ids {
        validate_run(store_root, run_id)?;
        let metadata = load_run(store, run_id)?.metadata;
        let repetition = metadata["repetition_index"]
            .as_u64()
            .ok_or_else(|| format!("run {run_id:?} has no repetition index"))?;
        let declared_repetitions = metadata["repetitions"]
            .as_u64()
            .ok_or_else(|| format!("run {run_id:?} has no repetition count"))?;
        if expected_repetitions
            .replace(declared_repetitions)
            .is_some_and(|expected| expected != declared_repetitions)
        {
            return Err("runs in repetition group declare different repetition counts".into());
        }
        if runs.insert(repetition, run_id.clone()).is_some() {
            return Err(format!(
                "repeated comparison contains duplicate repetition index {repetition}"
            ));
        }
        let mut normalized = metadata.clone();
        normalized["started_unix_ns"] = serde_json::Value::Null;
        normalized["repetition_index"] = serde_json::Value::Null;
        if reference_metadata
            .as_ref()
            .is_some_and(|reference| reference != &normalized)
        {
            return Err(format!(
                "runs in repetition group differ in workload or environment metadata at {run_id:?}"
            ));
        }
        let backend = event_metadata_values(store, run_id)?;
        if reference_backend
            .as_ref()
            .is_some_and(|reference| reference != &backend)
        {
            return Err(format!(
                "runs in repetition group differ in backend/device metadata at {run_id:?}"
            ));
        }
        reference_metadata.get_or_insert(normalized);
        reference_backend.get_or_insert(backend);
    }
    require_complete_repetition_indices(
        &runs,
        expected_repetitions.expect("run group is non-empty"),
    )?;
    Ok(runs)
}

fn require_complete_repetition_indices(
    runs: &BTreeMap<u64, String>,
    expected: u64,
) -> Result<(), String> {
    if runs.len() as u64 != expected || (1..=expected).any(|index| !runs.contains_key(&index)) {
        return Err(format!(
            "repetition group is incomplete: expected all {expected} repetitions, found indices {:?}",
            runs.keys().collect::<Vec<_>>()
        ));
    }
    Ok(())
}

fn metric_assessment(
    delta: f64,
    delta_percent: Option<f64>,
    ci_low: f64,
    ci_high: f64,
    noise_floor_percent: f64,
) -> &'static str {
    let Some(delta_percent) = delta_percent else {
        return "inconclusive (zero baseline)";
    };
    if delta_percent.abs() < noise_floor_percent {
        return "below noise floor";
    }
    if ci_low > 0.0 && delta > 0.0 {
        "regression candidate (within-run separation only)"
    } else if ci_high < 0.0 && delta < 0.0 {
        "improvement candidate (within-run separation only)"
    } else {
        "inconclusive"
    }
}

fn validate_noise_floor(noise_floor_percent: f64) -> Result<(), String> {
    if noise_floor_percent.is_finite() && noise_floor_percent >= 0.0 {
        Ok(())
    } else {
        Err("noise floor percentage must be finite and non-negative".into())
    }
}

fn print_process_memory_comparison(baseline: &serde_json::Value, candidate: &serde_json::Value) {
    let (Some(baseline), Some(candidate)) = (baseline.as_object(), candidate.as_object()) else {
        return;
    };
    for (field, label) in [
        ("baseline_bytes", "baseline"),
        ("peak_bytes", "peak"),
        ("end_bytes", "end"),
    ] {
        let (Some(before), Some(after)) = (
            baseline.get(field).and_then(serde_json::Value::as_u64),
            candidate.get(field).and_then(serde_json::Value::as_u64),
        ) else {
            continue;
        };
        println!(
            "process RSS {label}: {before} → {after} bytes (Δ {:+} bytes)",
            after as i128 - before as i128
        );
    }
}

fn compare_reference(
    current_manifest: &Manifest,
    current_manifest_file: &std::path::Path,
    store_root: &std::path::Path,
    git_ref: &str,
    scenario_id: &str,
    exploratory: bool,
    noise_floor_percent: f64,
) -> Result<(), String> {
    validate_noise_floor(noise_floor_percent)?;
    let current_directory =
        std::env::current_dir().map_err(|error| format!("read current directory: {error}"))?;
    let repository_root = fs::canonicalize(git_output_at(
        &current_directory,
        &["rev-parse", "--show-toplevel"],
    )?)
    .map_err(|error| format!("resolve repository root: {error}"))?;
    let (current_target, current_scenario) = find_scenario(current_manifest, scenario_id)?;
    if current_target.kind != "app" {
        return Err(format!(
            "scenario {scenario_id:?} belongs to non-app target {:?}",
            current_target.id
        ));
    }

    let current_manifest_absolute = fs::canonicalize(current_manifest_file)
        .map_err(|error| format!("resolve manifest path: {error}"))?;
    let manifest_relative = current_manifest_absolute
        .strip_prefix(&repository_root)
        .map_err(|_| "compare --ref requires the manifest to be inside the repository")?
        .to_path_buf();
    if !exploratory && !git_output_at(&current_directory, &["status", "--porcelain"])?.is_empty() {
        return Err("dirty-tree candidate requires --exploratory".into());
    }
    let git_ref_commit = format!("{git_ref}^{{commit}}");
    let reference_sha = git_output_at(
        &repository_root,
        &["rev-parse", "--verify", "--end-of-options", &git_ref_commit],
    )
    .map_err(|error| format!("cannot resolve reference {git_ref:?}: {error}"))?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?
        .as_nanos();
    let benchmark_root = repository_root.join("target").join("riode-bench");
    let worktree_root = benchmark_root.join("reference-worktrees");
    let target_root = benchmark_root.join("isolated-targets");
    fs::create_dir_all(&worktree_root)
        .map_err(|error| format!("create benchmark worktree directory: {error}"))?;
    fs::create_dir_all(&target_root)
        .map_err(|error| format!("create isolated Cargo target directory: {error}"))?;
    let worktree = worktree_root.join(format!("{nonce}"));
    let reference_target_dir = target_root.join(format!("{nonce}-reference"));
    let current_target_dir = target_root.join(format!("{nonce}-candidate"));
    let worktree_output = ProcessCommand::new("git")
        .current_dir(&repository_root)
        .args(["worktree", "add", "--detach"])
        .arg(&worktree)
        .arg(&reference_sha)
        .output()
        .map_err(|error| format!("create reference worktree: {error}"))?;
    if !worktree_output.status.success() {
        return Err(format!(
            "create reference worktree failed: {}",
            String::from_utf8_lossy(&worktree_output.stderr).trim()
        ));
    }
    let _worktree_guard = WorktreeGuard {
        repository_root: repository_root.clone(),
        path: worktree.clone(),
    };

    let reference_manifest_file = worktree.join(&manifest_relative);
    let reference_source = fs::read_to_string(&reference_manifest_file).map_err(|error| {
        format!(
            "read reference manifest {}: {error}",
            reference_manifest_file.display()
        )
    })?;
    let reference_manifest: Manifest = ron::from_str(&reference_source)
        .map_err(|error| format!("invalid reference manifest: {error}"))?;
    if reference_manifest.schema_version != 1 {
        return Err(format!(
            "reference manifest schema {} is unsupported",
            reference_manifest.schema_version
        ));
    }
    validate_manifest(&reference_manifest)?;
    let (reference_target, reference_scenario) = find_scenario(&reference_manifest, scenario_id)?;
    if reference_target.kind != "app" {
        return Err(format!(
            "reference scenario {scenario_id:?} belongs to non-app target {:?}",
            reference_target.id
        ));
    }
    if current_target.id != reference_target.id {
        return Err(format!(
            "scenario {scenario_id:?} maps to target {:?} at candidate and {:?} at reference",
            current_target.id, reference_target.id
        ));
    }
    if !exploratory {
        let current_manifest_blob = git_output_at(
            &current_directory,
            &[
                "hash-object",
                current_manifest_absolute
                    .to_str()
                    .ok_or("manifest path is not valid UTF-8")?,
            ],
        )?;
        let reference_manifest_blob = git_output_at(
            &worktree,
            &[
                "hash-object",
                reference_manifest_file
                    .to_str()
                    .ok_or("reference manifest path is not valid UTF-8")?,
            ],
        )?;
        if current_manifest_blob != reference_manifest_blob {
            return Err(
                "reference and candidate manifests differ; pass --exploratory to compare".into(),
            );
        }
        let current_lock = git_output_at(&current_directory, &["hash-object", "Cargo.lock"])?;
        let reference_lock = git_output_at(&worktree, &["hash-object", "Cargo.lock"])?;
        if current_lock != reference_lock {
            return Err(
                "reference and candidate Cargo.lock files differ; pass --exploratory to compare"
                    .into(),
            );
        }
    }

    let store_root = if store_root.is_absolute() {
        store_root.to_path_buf()
    } else {
        current_directory.join(store_root)
    };
    let sizes: Vec<Option<u64>> = if current_scenario.size_ladder.is_empty() {
        vec![None]
    } else {
        current_scenario
            .size_ladder
            .iter()
            .copied()
            .map(Some)
            .collect()
    };
    for size in sizes {
        let mut reference_runs = Vec::with_capacity(current_scenario.repetitions as usize);
        let mut candidate_runs = Vec::with_capacity(current_scenario.repetitions as usize);
        for repetition in 1..=current_scenario.repetitions {
            println!(
                "Recording reference {reference_sha} in isolated worktree{} (repetition {repetition}/{})",
                size.map(|size| format!(" at size {size}"))
                    .unwrap_or_default(),
                current_scenario.repetitions
            );
            let reference_run = record_scenario(
                &reference_manifest,
                &reference_manifest_file,
                reference_target,
                reference_scenario,
                size,
                repetition,
                store_root.clone(),
                &worktree,
                Some(&reference_target_dir),
            )?;
            reference_runs.push(reference_run.clone());
            println!(
                "Recording current candidate {} repetition {repetition}",
                current_target.id
            );
            let candidate_run = record_scenario(
                current_manifest,
                current_manifest_file,
                current_target,
                current_scenario,
                size,
                repetition,
                store_root.clone(),
                &current_directory,
                Some(&current_target_dir),
            )?;
            candidate_runs.push(candidate_run.clone());
        }
        if current_scenario.repetitions >= 3 {
            compare_repeated_runs(
                &store_root,
                &reference_runs,
                &candidate_runs,
                exploratory,
                noise_floor_percent,
            )?;
        } else {
            for (reference_run, candidate_run) in reference_runs.iter().zip(&candidate_runs) {
                compare_runs(
                    &store_root,
                    reference_run,
                    candidate_run,
                    exploratory,
                    noise_floor_percent,
                )?;
            }
        }
    }
    Ok(())
}

fn find_scenario<'a>(
    manifest: &'a Manifest,
    scenario_id: &str,
) -> Result<(&'a Target, &'a Scenario), String> {
    manifest
        .target
        .iter()
        .find_map(|target| {
            target
                .scenarios
                .iter()
                .find(|scenario| scenario.id == scenario_id)
                .map(|scenario| (target, scenario))
        })
        .ok_or_else(|| format!("unknown scenario ID {scenario_id:?}"))
}

struct WorktreeGuard {
    repository_root: PathBuf,
    path: PathBuf,
}

impl Drop for WorktreeGuard {
    fn drop(&mut self) {
        let _ = ProcessCommand::new("git")
            .current_dir(&self.repository_root)
            .args(["worktree", "remove"])
            .arg(&self.path)
            .output();
    }
}

fn scale_runs(
    store_root: &std::path::Path,
    size_metadata: &str,
    metric: &str,
    run_ids: &[String],
    exploratory: bool,
) -> Result<(), String> {
    if run_ids.len() < 2 {
        return Err("scale requires at least two run IDs".into());
    }
    for run_id in run_ids {
        validate_run(store_root, run_id)?;
    }
    let store = BenchStore::open(store_root)?;
    let mut points = Vec::with_capacity(run_ids.len());
    let mut reference_metadata: Option<serde_json::Value> = None;
    let mut reference_backend: Option<BTreeMap<String, BenchValue>> = None;
    for run_id in run_ids {
        let metadata = load_run(&store, run_id)?.metadata;
        let backend = event_metadata_values(&store, run_id)?;
        if metadata["dirty_tree"] == true && !exploratory {
            return Err(format!("dirty-tree run {run_id:?} requires --exploratory"));
        }
        if let Some(reference) = &reference_metadata {
            let incompatible = [
                "target_id",
                "binary",
                "scenarios",
                "os",
                "kernel",
                "arch",
                "cpu_model",
                "logical_cpu_count",
                "target_triple",
                "rustc",
                "cargo_lock_git_blob",
                "profile",
                "features",
                "target_environment",
                "manifest_schema_version",
                "manifest_git_blob",
                "pacing_hz",
                "warmup_frames",
                "sample_frames",
                "repetitions",
                "size_metadata",
            ]
            .into_iter()
            .filter(|field| reference[*field] != metadata[*field])
            .collect::<Vec<_>>();
            if !incompatible.is_empty() && !exploratory {
                return Err(format!(
                    "incompatible scalability runs ({} differ); pass --exploratory to continue",
                    incompatible.join(", ")
                ));
            }
            if backend
                != *reference_backend
                    .as_ref()
                    .expect("first backend metadata set")
                && !exploratory
            {
                return Err(
                    "incompatible scalability runs (backend/device metadata differs); pass --exploratory to continue"
                        .into(),
                );
            }
        } else {
            reference_metadata = Some(metadata.clone());
            reference_backend = Some(backend);
        }

        let size = metadata_number(&store, run_id, size_metadata)?;
        let values = metric_values(&store, run_id, metric)?;
        if values.is_empty() {
            return Err(format!(
                "run {run_id:?} has no samples for frame metric {metric:?}"
            ));
        }
        points.push(ScalePoint {
            run_id: run_id.clone(),
            size,
            median_ns: distribution(&values).p50,
        });
    }
    points.sort_by(|left, right| left.size.total_cmp(&right.size));
    if points.first().unwrap().size == points.last().unwrap().size {
        return Err("scale requires at least two distinct workload sizes".into());
    }
    let coordinates: Vec<_> = points
        .iter()
        .map(|point| (point.size, point.median_ns))
        .collect();
    let (slope, intercept) = fit_line(&coordinates)?;
    println!(
        "Scalability curve: {metric} median vs {size_metadata}{}",
        if exploratory { " [exploratory]" } else { "" }
    );
    println!(
        "least-squares slope: {:.6} ms per 1,000 size units; intercept: {:.2} ns",
        slope / 1_000.0,
        intercept
    );
    for point in points {
        let fitted = intercept + slope * point.size;
        println!(
            "{} size={:.0} median={:.2} ns fitted={:.2} ns residual={:+.2} ns",
            point.run_id,
            point.size,
            point.median_ns,
            fitted,
            point.median_ns - fitted
        );
    }
    Ok(())
}

struct ScalePoint {
    run_id: String,
    size: f64,
    median_ns: f64,
}

fn fit_line(points: &[(f64, f64)]) -> Result<(f64, f64), String> {
    if points.len() < 2 {
        return Err("linear fit requires at least two points".into());
    }
    let mean_x = points.iter().map(|(x, _)| x).sum::<f64>() / points.len() as f64;
    let mean_y = points.iter().map(|(_, y)| y).sum::<f64>() / points.len() as f64;
    let (covariance, variance) = points.iter().fold((0.0, 0.0), |(cov, var), (x, y)| {
        (
            cov + (x - mean_x) * (y - mean_y),
            var + (x - mean_x).powi(2),
        )
    });
    if variance == 0.0 {
        return Err("linear fit requires at least two distinct size values".into());
    }
    let slope = covariance / variance;
    Ok((slope, mean_y - slope * mean_x))
}

fn metadata_number(store: &BenchStore, run_id: &str, field: &str) -> Result<f64, String> {
    let mut found = None;
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            if event.kind != "metadata" || event.name != field {
                continue;
            }
            if found.is_some() {
                return Err(format!(
                    "run {run_id:?} contains duplicate metadata field {field:?}"
                ));
            }
            let value = match event.value {
                Some(BenchValue::I64(value)) => value as f64,
                Some(BenchValue::U64(value)) => value as f64,
                Some(BenchValue::F64(value)) if value.is_finite() => value,
                _ => {
                    return Err(format!(
                        "metadata field {field:?} in run {run_id:?} is not numeric"
                    ));
                }
            };
            found = Some(value);
        }
        Ok(())
    })?;
    found.ok_or_else(|| format!("run {run_id:?} has no metadata field {field:?}"))
}

fn print_action_comparison(
    metric: &str,
    baseline: &BTreeMap<String, Vec<f64>>,
    candidate: &BTreeMap<String, Vec<f64>>,
) {
    for (name, before_values) in baseline {
        let Some(after_values) = candidate.get(name) else {
            continue;
        };
        if before_values.is_empty() || after_values.is_empty() {
            continue;
        }
        let before = distribution(before_values);
        let after = distribution(after_values);
        let (ci_low, ci_high) = bootstrap_median_delta_ci(
            before_values,
            after_values,
            &format!("action:{name}:{metric}"),
        );
        println!(
            "action {name} {metric}: p50 {:.0} → {:.0} ns (Δ {:+.0}); p95 {:.0} → {:.0} ns; 95% within-run block-bootstrap Δ CI [{ci_low:+.0}, {ci_high:+.0}]; n={} → {}",
            before.p50,
            after.p50,
            after.p50 - before.p50,
            before.p95,
            after.p95,
            before_values.len(),
            after_values.len(),
        );
    }
}

fn action_values(
    store: &BenchStore,
    run_id: &str,
) -> Result<(BTreeMap<String, Vec<f64>>, BTreeMap<String, Vec<f64>>), String> {
    let mut durations = BTreeMap::<String, Vec<f64>>::new();
    let mut present_latencies = BTreeMap::<String, Vec<f64>>::new();
    let mut starts = BTreeMap::<String, (u64, u64)>::new();
    let mut pending_present = Vec::<(String, u64, u64)>::new();
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            match event.kind.as_str() {
                "action_start" => {
                    starts.insert(event.name, (event.elapsed_ns, event.frame_id));
                }
                "action_end" => {
                    if let Some((started_ns, _)) = starts.remove(&event.name) {
                        if event.elapsed_ns >= started_ns {
                            durations
                                .entry(event.name.clone())
                                .or_default()
                                .push((event.elapsed_ns - started_ns) as f64);
                        }
                    }
                    pending_present.push((event.name, event.elapsed_ns, event.frame_id));
                }
                "frame_present" => {
                    let mut pending = Vec::with_capacity(pending_present.len());
                    for (name, ended_ns, action_frame_id) in pending_present.drain(..) {
                        if event.frame_id > action_frame_id && event.elapsed_ns >= ended_ns {
                            present_latencies
                                .entry(name)
                                .or_default()
                                .push((event.elapsed_ns - ended_ns) as f64);
                        } else {
                            pending.push((name, ended_ns, action_frame_id));
                        }
                    }
                    pending_present = pending;
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok((durations, present_latencies))
}

type TreatmentActionSamples = BTreeMap<(String, String, String), Vec<f64>>;

fn treatment_action_values(
    store: &BenchStore,
    run_id: &str,
) -> Result<TreatmentActionSamples, String> {
    let mut samples = TreatmentActionSamples::new();
    let mut active_treatment: Option<(String, String)> = None;
    let mut action_starts = BTreeMap::<String, (u64, Option<(String, String)>)>::new();
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            match event.kind.as_str() {
                "treatment_start" => {
                    let value =
                        serde_json::to_string(&event.value).map_err(|error| error.to_string())?;
                    active_treatment = Some((event.name, value));
                }
                "treatment_end" => active_treatment = None,
                "action_start" => {
                    action_starts.insert(event.name, (event.elapsed_ns, active_treatment.clone()));
                }
                "action_end" => {
                    if let Some((started_ns, treatment)) = action_starts.remove(&event.name) {
                        if let (Some((treatment_name, treatment_value)), true) =
                            (treatment, event.elapsed_ns >= started_ns)
                        {
                            samples
                                .entry((treatment_name, treatment_value, event.name))
                                .or_default()
                                .push((event.elapsed_ns - started_ns) as f64);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok(samples)
}

fn report_treatment_actions(store: &BenchStore, run_id: &str) -> Result<(), String> {
    let samples = treatment_action_values(store, run_id)?;
    let mut levels = BTreeMap::<(String, String), Vec<(String, Vec<f64>)>>::new();
    for ((treatment, value, action), values) in samples {
        let stats = distribution(&values);
        println!(
            "{run_id} treatment {treatment}={value}, action {action}: duration p50 {:.0} ns, p95 {:.0} ns, n={}",
            stats.p50,
            stats.p95,
            values.len()
        );
        levels
            .entry((treatment, action))
            .or_default()
            .push((value, values));
    }
    for ((treatment, action), mut levels) in levels {
        levels.sort_by(|left, right| left.0.cmp(&right.0));
        if levels.len() != 2 {
            continue;
        }
        let (before_label, before) = &levels[0];
        let (after_label, after) = &levels[1];
        let pair_count = before.len().min(after.len());
        if pair_count == 0 {
            continue;
        }
        let deltas: Vec<_> = before
            .iter()
            .zip(after)
            .map(|(before, after)| after - before)
            .collect();
        let ratios: Vec<_> = before
            .iter()
            .zip(after)
            .filter_map(|(before, after)| (*before != 0.0).then_some(after / before))
            .collect();
        let (ci_low, ci_high) =
            bootstrap_paired_median_ci(&deltas, &format!("{treatment}:{action}"));
        let median_delta = distribution(&deltas).p50;
        let ratio = if ratios.is_empty() {
            "n/a".to_owned()
        } else {
            format!("{:.3}x", distribution(&ratios).p50)
        };
        println!(
            "{run_id} paired treatment {treatment} action {action}: {before_label} → {after_label}; median Δ {median_delta:+.0} ns (95% within-run paired block-bootstrap CI [{ci_low:+.0}, {ci_high:+.0}]); median ratio {ratio}; pairs={pair_count}"
        );
    }
    Ok(())
}

fn bootstrap_paired_median_ci(values: &[f64], label: &str) -> (f64, f64) {
    const RESAMPLES: usize = 1_000;
    const BLOCK_LEN: usize = 20;
    let mut seed = 0xcbf29ce484222325_u64;
    for byte in label.bytes() {
        seed ^= byte as u64;
        seed = seed.wrapping_mul(0x100000001b3);
    }
    let mut rng = BootstrapRng(seed);
    let mut sample = Vec::with_capacity(values.len());
    let mut medians = Vec::with_capacity(RESAMPLES);
    for _ in 0..RESAMPLES {
        sample_blocks(values, BLOCK_LEN, &mut rng, &mut sample);
        medians.push(median(&mut sample));
    }
    medians.sort_by(f64::total_cmp);
    let lower = ((RESAMPLES as f64 * 0.025).floor() as usize).min(RESAMPLES - 1);
    let upper = ((RESAMPLES as f64 * 0.975).ceil() as usize - 1).min(RESAMPLES - 1);
    (medians[lower], medians[upper])
}

fn backend_metadata_mismatches(
    baseline: &BTreeMap<String, BenchValue>,
    candidate: &BTreeMap<String, BenchValue>,
) -> Vec<&'static str> {
    [
        ("backend_renderer", "backend renderer"),
        ("backend_device", "rendering device"),
        ("backend_device_driver", "device driver"),
        ("backend_surface", "surface/present mode"),
        ("backend_surface_width_px", "surface width"),
        ("backend_surface_height_px", "surface height"),
        ("backend_scale_factor", "window scale factor"),
        ("backend_software_rendering", "software-rendering mode"),
    ]
    .into_iter()
    .filter_map(|(field, label)| {
        let before = baseline.get(field);
        let after = candidate.get(field);
        ((before.is_some() || after.is_some()) && before != after).then_some(label)
    })
    .collect()
}

fn event_metadata_values(
    store: &BenchStore,
    run_id: &str,
) -> Result<BTreeMap<String, BenchValue>, String> {
    let mut values = BTreeMap::new();
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            if event.kind != "metadata" || !event.name.starts_with("backend_") {
                continue;
            }
            let value = event
                .value
                .clone()
                .ok_or_else(|| format!("backend metadata {:?} has no value", event.name))?;
            if values.insert(event.name.clone(), value).is_some() {
                return Err(format!(
                    "run {run_id:?} contains duplicate backend metadata {:?}",
                    event.name
                ));
            }
        }
        Ok(())
    })?;
    Ok(values)
}

fn counter_values(store: &BenchStore, run_id: &str) -> Result<BTreeMap<String, Vec<f64>>, String> {
    let mut counters = BTreeMap::<String, Vec<f64>>::new();
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            if event.kind != "counter" {
                continue;
            }
            if event.name == "process_rss_bytes" {
                continue;
            }
            let value = match event.value {
                Some(BenchValue::I64(value)) => value as f64,
                Some(BenchValue::U64(value)) => value as f64,
                Some(BenchValue::F64(value)) if value.is_finite() => value,
                _ => continue,
            };
            counters.entry(event.name).or_default().push(value);
        }
        Ok(())
    })?;
    Ok(counters)
}

struct LoadedRun {
    metadata: serde_json::Value,
}

fn load_run(store: &BenchStore, run_id: &str) -> Result<LoadedRun, String> {
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.metadata(run_id)?).map_err(|error| error.to_string())?;
    Ok(LoadedRun { metadata })
}

fn metric_values(store: &BenchStore, run_id: &str, metric: &str) -> Result<Vec<f64>, String> {
    let mut values = Vec::new();
    store.for_each_frame_chunk::<FrameRecord>(run_id, |chunk| {
        for frame in chunk {
            let value = match metric {
                "total_ns" => Some(frame.total_ns as f64),
                "reactivity_ns" => Some(frame.reactivity_ns as f64),
                "layout_ns" => Some(frame.layout_ns as f64),
                "spatial_ns" => Some(frame.spatial_ns as f64),
                "compile_ns" => Some(frame.compile_ns as f64),
                "raster_ns" => Some(frame.raster_ns as f64),
                "present_ns" => Some(frame.present_ns as f64),
                "present_interval_ns" => frame.present_interval_ns.map(|value| value as f64),
                "renderer_uploaded_bytes" => {
                    frame.renderer_uploaded_bytes.map(|value| value as f64)
                }
                "renderer_chunk_cache_hits" => {
                    frame.renderer_chunk_cache_hits.map(|value| value as f64)
                }
                "renderer_chunk_cache_misses" => {
                    frame.renderer_chunk_cache_misses.map(|value| value as f64)
                }
                "renderer_scene_ops" => frame.renderer_scene_ops.map(|value| value as f64),
                "renderer_rect_vertices" => frame.renderer_rect_vertices.map(|value| value as f64),
                "renderer_glyph_vertices" => {
                    frame.renderer_glyph_vertices.map(|value| value as f64)
                }
                "renderer_image_vertices" => {
                    frame.renderer_image_vertices.map(|value| value as f64)
                }
                _ => None,
            };
            if let Some(value) = value {
                values.push(value);
            }
        }
        Ok(())
    })?;
    Ok(values)
}

#[derive(Clone, Copy)]
struct Distribution {
    mean: f64,
    min: f64,
    p50: f64,
    p90: f64,
    p95: f64,
    p99: f64,
    max: f64,
}

fn distribution(values: &[f64]) -> Distribution {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        let index = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
        sorted[index]
    };
    Distribution {
        mean: sorted.iter().sum::<f64>() / sorted.len() as f64,
        min: sorted[0],
        p50: percentile(0.50),
        p90: percentile(0.90),
        p95: percentile(0.95),
        p99: percentile(0.99),
        max: sorted[sorted.len() - 1],
    }
}

/// Deterministic two-sample circular block bootstrap for the median delta.
///
/// The interval reflects within-run temporal variation, not machine-to-machine
/// or run-to-run variance. Callers should not treat it as a regression gate.
fn bootstrap_median_delta_ci(baseline: &[f64], candidate: &[f64], metric: &str) -> (f64, f64) {
    const RESAMPLES: usize = 1000;
    const BLOCK_LEN: usize = 20;
    let mut seed = 0xcbf29ce484222325_u64;
    for byte in metric.bytes() {
        seed ^= byte as u64;
        seed = seed.wrapping_mul(0x100000001b3);
    }
    let mut rng = BootstrapRng(seed);
    let mut deltas = Vec::with_capacity(RESAMPLES);
    let mut baseline_sample = Vec::with_capacity(baseline.len());
    let mut candidate_sample = Vec::with_capacity(candidate.len());
    for _ in 0..RESAMPLES {
        sample_blocks(baseline, BLOCK_LEN, &mut rng, &mut baseline_sample);
        sample_blocks(candidate, BLOCK_LEN, &mut rng, &mut candidate_sample);
        deltas.push(median(&mut baseline_sample) - median(&mut candidate_sample));
    }
    deltas.sort_by(f64::total_cmp);
    let lower = ((RESAMPLES as f64 * 0.025).floor() as usize).min(RESAMPLES - 1);
    let upper = ((RESAMPLES as f64 * 0.975).ceil() as usize - 1).min(RESAMPLES - 1);
    // Convert candidate-minus-baseline, matching the headline p50 delta.
    (-deltas[upper], -deltas[lower])
}

/// Paired bootstrap over independent run-level median deltas, not frame samples.
fn bootstrap_paired_run_median_ci(deltas: &[f64], metric: &str) -> (f64, f64) {
    const RESAMPLES: usize = 10_000;
    let mut seed = 0x517cc1b727220a95_u64;
    for byte in metric.bytes() {
        seed = (seed ^ byte as u64).wrapping_mul(0x100000001b3);
    }
    let mut rng = BootstrapRng(seed.max(1));
    let mut sample = Vec::with_capacity(deltas.len());
    let mut estimates = Vec::with_capacity(RESAMPLES);
    for _ in 0..RESAMPLES {
        sample.clear();
        for _ in 0..deltas.len() {
            sample.push(deltas[rng.index(deltas.len())]);
        }
        estimates.push(distribution(&sample).p50);
    }
    estimates.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        let index = ((estimates.len() as f64 * p).ceil() as usize).clamp(1, estimates.len()) - 1;
        estimates[index]
    };
    (percentile(0.025), percentile(0.975))
}

fn sample_blocks(values: &[f64], block_len: usize, rng: &mut BootstrapRng, output: &mut Vec<f64>) {
    output.clear();
    while output.len() < values.len() {
        let start = rng.index(values.len());
        for offset in 0..block_len {
            output.push(values[(start + offset) % values.len()]);
            if output.len() == values.len() {
                break;
            }
        }
    }
}

fn median(values: &mut Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[(values.len() - 1) / 2]
}

struct BootstrapRng(u64);

impl BootstrapRng {
    fn index(&mut self, len: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 as usize) % len
    }
}

fn validate_run(store_root: &std::path::Path, run_id: &str) -> Result<(), String> {
    let store = BenchStore::open(store_root)?;
    if store.status(run_id)? != "complete" {
        return Err(format!("run {run_id:?} is not marked complete"));
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.metadata(run_id)?).map_err(|error| error.to_string())?;
    if metadata["schema_version"].as_u64() != Some(1) {
        return Err("unsupported or missing run schema_version".into());
    }
    for field in [
        "target_id",
        "package",
        "git_sha",
        "os",
        "arch",
        "target_triple",
        "rustc",
    ] {
        if metadata[field].as_str().is_none() {
            return Err(format!("run metadata has no string field {field:?}"));
        }
    }
    if metadata["dirty_tree"].as_bool().is_none() {
        return Err("run metadata has no dirty_tree flag".into());
    }
    let scenarios = metadata["scenarios"]
        .as_array()
        .ok_or("run metadata has no scenarios list")?;
    if scenarios.is_empty() {
        return Err("run metadata declares no scenarios".into());
    }
    let expected_frames = metadata["sample_frames"]
        .as_u64()
        .filter(|count| *count > 0)
        .ok_or("run metadata has no positive sample_frames count")?;
    let repetitions = metadata["repetitions"]
        .as_u64()
        .filter(|count| *count > 0)
        .ok_or("run metadata has no positive repetitions count")?;
    if metadata["repetition_index"]
        .as_u64()
        .is_none_or(|index| index == 0 || index > repetitions)
    {
        return Err("run metadata has invalid repetition_index".into());
    }
    if metadata["warmup_frames"].as_u64().is_none() {
        return Err("run metadata has no warmup_frames count".into());
    }
    if metadata["pacing_hz"].as_u64().is_none_or(|hz| hz == 0) {
        return Err("run metadata has no positive pacing_hz".into());
    }
    if metadata["timeout_seconds"]
        .as_u64()
        .is_none_or(|seconds| seconds == 0)
    {
        return Err("run metadata has no positive timeout_seconds".into());
    }
    let expected_scenarios: std::collections::HashSet<_> = scenarios
        .iter()
        .map(|value| {
            value
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("run metadata contains an invalid scenario ID")
        })
        .collect::<Result<_, _>>()?;
    if expected_scenarios.len() != scenarios.len() {
        return Err("run metadata contains duplicate scenario IDs".into());
    }
    let required_metadata =
        validate_metadata_name_list(&metadata["required_metadata"], "required_metadata")?;
    let required_actions =
        validate_metadata_name_list(&metadata["required_actions"], "required_actions")?;
    let scenario_size = metadata["scenario_size"].as_u64();
    let size_metadata = metadata["size_metadata"].as_str();
    if scenario_size.is_some() != size_metadata.is_some() {
        return Err(
            "run metadata must declare both scenario_size and size_metadata, or neither".into(),
        );
    }
    let mut observed_metadata = std::collections::HashSet::new();
    let mut observed_values = BTreeMap::<String, BenchValue>::new();

    let mut frame_count = 0usize;
    let mut previous_frame_id = None;
    store.for_each_frame_chunk::<FrameRecord>(run_id, |chunk| {
        for frame in chunk {
            let frame_id = frame.frame_id;
            if previous_frame_id.is_some_and(|previous| frame_id <= previous) {
                return Err(format!(
                    "frame record {} has non-increasing frame_id {frame_id}",
                    frame_count + 1
                ));
            }
            previous_frame_id = Some(frame_id);
            frame_count += 1;
        }
        Ok(())
    })?;
    if frame_count == 0 {
        return Err("run contains no frame records".into());
    }
    if frame_count as u64 != expected_frames {
        return Err(format!(
            "run contains {frame_count} frames; expected {expected_frames}"
        ));
    }

    let mut started = std::collections::HashSet::new();
    let mut ended = std::collections::HashSet::new();
    let mut active_actions = std::collections::HashSet::new();
    let mut completed_actions = std::collections::HashSet::new();
    let mut active_treatment: Option<String> = None;
    let mut event_count = 0usize;
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            let index = event_count + 1;
            let name = event.name.as_str();
            match event.kind.as_str() {
                "scenario_start" => {
                    if !expected_scenarios.contains(name) {
                        return Err(format!("unexpected scenario marker {name:?}"));
                    }
                    if !started.insert(name.to_owned()) {
                        return Err(format!("scenario {name:?} has duplicate start markers"));
                    }
                }
                "scenario_end" => {
                    if !started.contains(name) {
                        return Err(format!("scenario {name:?} ended before it started"));
                    }
                    if !ended.insert(name.to_owned()) {
                        return Err(format!("scenario {name:?} has duplicate end markers"));
                    }
                }
                "action_start" => {
                    if !active_actions.insert(name.to_owned()) {
                        return Err(format!("action {name:?} has duplicate start markers"));
                    }
                }
                "action_end" => {
                    if !active_actions.remove(name) {
                        return Err(format!("action {name:?} ended without a start marker"));
                    }
                    completed_actions.insert(name.to_owned());
                }
                "frame_present" => {}
                "metadata" => {
                    if event.value.is_none() {
                        return Err(format!("metadata event {index} has no typed value"));
                    }
                    observed_metadata.insert(event.name.clone());
                    observed_values.insert(
                        event.name.clone(),
                        event.value.clone().expect("metadata value checked above"),
                    );
                }
                "counter" => {
                    if !matches!(
                        event.value.as_ref(),
                        Some(BenchValue::I64(_) | BenchValue::U64(_) | BenchValue::F64(_))
                    ) {
                        return Err(format!("counter event {index} has no numeric value"));
                    }
                }
                "treatment_start" => {
                    if event.value.is_none() {
                        return Err(format!("treatment event {index} has no typed value"));
                    }
                    if !active_actions.is_empty() {
                        return Err(format!(
                            "treatment {name:?} started while actions are active"
                        ));
                    }
                    if let Some(active) = active_treatment.as_ref() {
                        return Err(format!(
                            "treatment {name:?} started while treatment {active:?} is active"
                        ));
                    }
                    active_treatment = Some(name.to_owned());
                }
                "treatment_end" => {
                    if active_treatment.as_deref() != Some(name) {
                        return Err(format!(
                            "treatment {name:?} ended without a matching active start"
                        ));
                    }
                    if !active_actions.is_empty() {
                        return Err(format!("treatment {name:?} ended while actions are active"));
                    }
                    active_treatment = None;
                }
                kind => {
                    return Err(format!("event record {index} has unknown kind {kind:?}"));
                }
            }
            event_count += 1;
        }
        Ok(())
    })?;
    for scenario in scenarios {
        let id = scenario
            .as_str()
            .ok_or("run metadata contains an invalid scenario ID")?;
        if !started.contains(id) || !ended.contains(id) {
            return Err(format!("scenario {id:?} is missing start or end marker"));
        }
    }
    if let Some(missing) = required_metadata
        .iter()
        .find(|name| !observed_metadata.contains(**name))
    {
        return Err(format!(
            "run is missing required client metadata field {missing:?}"
        ));
    }
    if let Some(missing) = required_actions
        .iter()
        .find(|name| !completed_actions.contains(**name))
    {
        return Err(format!(
            "run is missing required action marker pair {missing:?}"
        ));
    }
    if let (Some(expected), Some(field)) = (scenario_size, size_metadata) {
        let value = observed_values
            .get(field)
            .ok_or_else(|| format!("run is missing size metadata field {field:?}"))?;
        let actual = match value {
            BenchValue::U64(value) => Some(*value),
            BenchValue::I64(value) => u64::try_from(*value).ok(),
            BenchValue::F64(value)
                if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 =>
            {
                Some(*value as u64)
            }
            _ => None,
        };
        if actual != Some(expected) {
            return Err(format!(
                "size metadata {field:?} is {actual:?}; expected scenario size {expected}"
            ));
        }
    }
    if !active_actions.is_empty() {
        return Err(format!(
            "run has unfinished action markers: {}",
            active_actions.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if let Some(active) = active_treatment {
        return Err(format!("run has unfinished treatment {active:?}"));
    }

    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    if summary["schema_version"].as_u64() != Some(1) {
        return Err("run summary has an unsupported or missing schema_version".into());
    }
    if summary["frame_count"].as_u64() != Some(frame_count as u64) {
        return Err(format!(
            "run summary frame_count {:?} does not match stored frame count {frame_count}",
            summary["frame_count"]
        ));
    }
    if summary["event_count"].as_u64() != Some(event_count as u64) {
        return Err(format!(
            "run summary event_count {:?} does not match stored event count {event_count}",
            summary["event_count"]
        ));
    }
    let dropped = summary["dropped_records"]
        .as_u64()
        .ok_or("summary has no dropped_records counter")?;
    if dropped != 0 {
        return Err(format!("run is incomplete: {dropped} records were dropped"));
    }
    println!(
        "Valid run {}: {} frames, {} events, commit {}",
        run_id,
        frame_count,
        event_count,
        metadata["git_sha"].as_str().unwrap_or("unknown")
    );
    Ok(())
}

fn validate_metadata_name_list<'a>(
    value: &'a serde_json::Value,
    field: &str,
) -> Result<std::collections::HashSet<&'a str>, String> {
    let names = value
        .as_array()
        .ok_or_else(|| format!("run metadata has no {field} list"))?;
    let parsed: std::collections::HashSet<_> = names
        .iter()
        .map(|value| {
            value
                .as_str()
                .filter(|name| !name.trim().is_empty() && name.len() <= 128)
                .ok_or_else(|| format!("run metadata contains an invalid name in {field}"))
        })
        .collect::<Result<_, _>>()?;
    if parsed.len() != names.len() {
        return Err(format!("run metadata contains duplicate names in {field}"));
    }
    Ok(parsed)
}

fn record_target(
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    target_or_scenario_id: &str,
    store_root: PathBuf,
) -> Result<(), String> {
    let target = manifest
        .target
        .iter()
        .find(|target| target.id == target_or_scenario_id);
    if let Some(target) = target {
        return record_target_scenarios(
            manifest,
            manifest_file,
            target,
            &target.scenarios,
            store_root,
        );
    }
    let (target, scenario) = find_scenario(manifest, target_or_scenario_id)?;
    if target.kind != "app" {
        return Err(format!(
            "scenario {target_or_scenario_id:?} belongs to target {:?}, classified as {:?}, not app",
            target.id,
            target.kind
        ));
    }
    record_target_scenarios(
        manifest,
        manifest_file,
        target,
        std::slice::from_ref(scenario),
        store_root,
    )
}

fn record_target_scenarios(
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    target: &Target,
    scenarios: &[Scenario],
    store_root: PathBuf,
) -> Result<(), String> {
    if target.kind != "app" {
        return Err(format!(
            "target {:?} is classified as {:?}, not app",
            target.id, target.kind
        ));
    }
    if scenarios.is_empty() {
        return Err(format!("app target {:?} declares no scenarios", target.id));
    }
    for scenario in scenarios {
        let sizes: Vec<Option<u64>> = if scenario.size_ladder.is_empty() {
            vec![None]
        } else {
            scenario.size_ladder.iter().copied().map(Some).collect()
        };
        for size in sizes {
            for repetition in 1..=scenario.repetitions {
                record_scenario(
                    manifest,
                    manifest_file,
                    target,
                    scenario,
                    size,
                    repetition,
                    store_root.clone(),
                    std::path::Path::new("."),
                    None,
                )?;
            }
        }
    }
    Ok(())
}

fn record_scenario(
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    target: &Target,
    scenario: &Scenario,
    scenario_size: Option<u64>,
    repetition_index: u64,
    store_root: PathBuf,
    working_directory: &std::path::Path,
    cargo_target_dir: Option<&std::path::Path>,
) -> Result<String, String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?;
    let size_suffix = scenario_size
        .map(|size| format!("-{size}"))
        .unwrap_or_default();
    let run_id = format!(
        "{}-{}-{}{size_suffix}-rep{repetition_index}",
        now.as_nanos(),
        target.id,
        scenario.id
    );
    let git_sha = git_output_at(working_directory, &["rev-parse", "HEAD"])?;
    let git_branch = git_output_at(working_directory, &["branch", "--show-current"])?;
    let dirty_tree = !git_output_at(working_directory, &["status", "--porcelain"])?.is_empty();
    let rustc = ProcessCommand::new("rustc")
        .arg("-vV")
        .output()
        .map_err(|error| format!("cannot query rustc: {error}"))?;
    let rustc = String::from_utf8_lossy(&rustc.stdout).into_owned();
    let target_triple = rustc
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .unwrap_or("unknown")
        .to_owned();
    let cargo_lock_git_blob = git_output_at(working_directory, &["hash-object", "Cargo.lock"])?;
    let manifest_path = manifest_file.display().to_string();
    let manifest_git_blob = git_output_at(working_directory, &["hash-object", &manifest_path])?;
    let metadata = RunMetadata {
        schema_version: 1,
        manifest_schema_version: manifest.schema_version,
        manifest_git_blob,
        target_id: target.id.clone(),
        package: target.package.clone(),
        binary: target.binary.clone(),
        scenarios: vec![scenario.id.clone()],
        required_metadata: scenario.required_metadata.clone(),
        required_actions: scenario.required_actions.clone(),
        scenario_size,
        size_metadata: scenario.size_metadata.clone(),
        warmup_frames: scenario.warmup_frames,
        sample_frames: scenario.sample_frames,
        pacing_hz: scenario.pacing_hz,
        repetitions: scenario.repetitions,
        repetition_index,
        timeout_seconds: scenario.timeout_seconds,
        target_environment: scenario.environment.clone(),
        started_unix_ns: now.as_nanos(),
        git_sha,
        git_branch,
        dirty_tree,
        os: std::env::consts::OS,
        kernel: host_kernel(),
        arch: std::env::consts::ARCH,
        cpu_model: host_cpu_model(),
        logical_cpu_count: std::thread::available_parallelism().ok().map(usize::from),
        memory_total_bytes: host_memory_total(),
        rustc: rustc.trim().to_owned(),
        target_triple,
        cargo_lock_git_blob,
        profile: "release",
        features: "Cargo defaults",
        launch: format!(
            "cargo run --locked --release -p {}{}",
            target.package,
            target
                .binary
                .as_deref()
                .map(|binary| format!(" --bin {binary}"))
                .unwrap_or_default()
        ),
    };
    let metadata_bytes = serde_json::to_vec(&metadata).map_err(|error| error.to_string())?;
    let store = BenchStore::open(&store_root)?;
    store.ensure_run(&run_id)?;
    store.put_metadata(&run_id, &metadata_bytes)?;
    store.flush()?;
    drop(store);

    println!(
        "Recording {} as {run_id} in {}",
        target.id,
        store_root.display()
    );
    let mut cargo = ProcessCommand::new("cargo");
    cargo.current_dir(working_directory).args([
        "run",
        "--locked",
        "--release",
        "-p",
        &target.package,
    ]);
    if let Some(binary) = target.binary.as_deref() {
        cargo.args(["--bin", binary]);
    }
    cargo
        .env("RIODE_BENCH_STORE", &store_root)
        .env("RIODE_BENCH_RUN_ID", &run_id)
        .env("RIODE_BENCH_SCENARIO", &scenario.id)
        .env(
            "RIODE_BENCH_WARMUP_FRAMES",
            scenario.warmup_frames.to_string(),
        )
        .env(
            "RIODE_BENCH_SAMPLE_FRAMES",
            scenario.sample_frames.to_string(),
        )
        .env("RIODE_BENCH_PACING_HZ", scenario.pacing_hz.to_string());
    for (name, value) in &scenario.environment {
        cargo.env(name, value);
    }
    if let Some(size) = scenario_size {
        cargo.env("RIODE_BENCH_SIZE", size.to_string());
    }
    cargo
        .env("RIODE_BENCH_REPETITION", repetition_index.to_string())
        .env("RIODE_BENCH_REPETITIONS", scenario.repetitions.to_string());
    if let Some(target_dir) = cargo_target_dir {
        cargo.env("CARGO_TARGET_DIR", target_dir);
    }
    let child = cargo.spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            if let Ok(store) = BenchStore::open(&store_root) {
                let _ = store.fail_run(&run_id, &format!("could not launch cargo: {error}"));
            }
            return Err(format!("could not launch cargo: {error}"));
        }
    };
    let deadline = Instant::now() + Duration::from_secs(scenario.timeout_seconds);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let message = format!(
                    "benchmark target exceeded {} second timeout",
                    scenario.timeout_seconds
                );
                if let Ok(store) = BenchStore::open(&store_root) {
                    let _ = store.fail_run(&run_id, &message);
                }
                return Err(message);
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let message = format!("could not wait for benchmark target: {error}");
                if let Ok(store) = BenchStore::open(&store_root) {
                    let _ = store.fail_run(&run_id, &message);
                }
                return Err(message);
            }
        }
    };
    if !status.success() {
        if let Ok(store) = BenchStore::open(&store_root) {
            let _ = store.fail_run(&run_id, &format!("target exited with status {status}"));
        }
        return Err(format!("benchmark target exited with status {}", status));
    }
    let store = BenchStore::open(&store_root)?;
    if store.status(&run_id)? != "complete" {
        store.fail_run(
            &run_id,
            "target exited successfully without finalizing the recording",
        )?;
        return Err(format!(
            "target exited successfully, but run {run_id:?} did not finalize"
        ));
    }
    println!("Run ID: {run_id}");
    Ok(run_id)
}

fn record_all_targets(
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    store_root: PathBuf,
) -> Result<(), String> {
    let targets: Vec<_> = manifest
        .target
        .iter()
        .filter(|target| target.kind == "app" && !target.scenarios.is_empty())
        .collect();
    if targets.is_empty() {
        return Err("no app targets declare benchmark scenarios".into());
    }
    for target in targets {
        record_target(manifest, manifest_file, &target.id, store_root.clone())?;
    }
    Ok(())
}

fn host_kernel() -> Option<String> {
    let output = ProcessCommand::new("uname").args(["-sr"]).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(target_os = "linux")]
fn host_cpu_model() -> Option<String> {
    fs::read_to_string("/proc/cpuinfo")
        .ok()?
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            matches!(key.trim(), "model name" | "Hardware").then(|| value.trim().to_owned())
        })
}

#[cfg(target_os = "macos")]
fn host_cpu_model() -> Option<String> {
    let output = ProcessCommand::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn host_cpu_model() -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
fn host_memory_total() -> Option<u64> {
    let meminfo = fs::read_to_string("/proc/meminfo").ok()?;
    let line = meminfo.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kibibytes = line.split_whitespace().nth(1)?.parse::<u64>().ok()?;
    kibibytes.checked_mul(1024)
}

#[cfg(target_os = "macos")]
fn host_memory_total() -> Option<u64> {
    let output = ProcessCommand::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().parse().ok())
        .flatten()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn host_memory_total() -> Option<u64> {
    None
}

fn git_output_at(directory: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let output = ProcessCommand::new("git")
        .current_dir(directory)
        .args(args)
        .output()
        .map_err(|error| format!("could not run git {}: {error}", args.join(" ")))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenario_environment_controls_cannot_override_recorder_state() {
        let valid = BTreeMap::from([
            ("SCROLL_DEMO_MODE".into(), "virtual".into()),
            ("RIODE_SCROLL_STEP".into(), "2".into()),
        ]);
        assert!(validate_scenario_environment(&valid).is_ok());
        assert!(validate_scenario_environment(&BTreeMap::from([(
            "RIODE_BENCH_SIZE".into(),
            "1".into()
        )]))
        .unwrap_err()
        .contains("recorder-owned"));
        assert!(
            validate_scenario_environment(&BTreeMap::from([("bad-name".into(), "x".into())]))
                .is_err()
        );
    }

    #[test]
    fn backend_compatibility_includes_surface_geometry() {
        let baseline = BTreeMap::from([
            ("backend_surface_width_px".into(), BenchValue::U64(800)),
            ("backend_surface_height_px".into(), BenchValue::U64(600)),
            ("backend_scale_factor".into(), BenchValue::F64(1.0)),
        ]);
        let mut candidate = baseline.clone();
        assert!(backend_metadata_mismatches(&baseline, &candidate).is_empty());
        candidate.insert("backend_scale_factor".into(), BenchValue::F64(1.5));
        assert_eq!(
            backend_metadata_mismatches(&baseline, &candidate),
            ["window scale factor"]
        );
    }

    #[test]
    fn validation_rejects_malformed_or_duplicate_precondition_names() {
        assert!(
            validate_metadata_name_list(&serde_json::json!(["rows", 2]), "required_metadata")
                .unwrap_err()
                .contains("invalid name")
        );
        assert!(validate_metadata_name_list(
            &serde_json::json!(["rows", "rows"]),
            "required_metadata"
        )
        .unwrap_err()
        .contains("duplicate"));
        assert!(validate_metadata_name_list(&serde_json::json!([""]), "required_actions").is_err());
    }

    #[test]
    fn validation_requires_complete_scenario_and_zero_drops() {
        let run = std::env::temp_dir().join(format!(
            "riode-bench-validation-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&run).unwrap();
        let store = BenchStore::open(&run).unwrap();
        let metadata = serde_json::json!({
            "schema_version": 1,
            "git_sha": "abc",
            "dirty_tree": false,
            "warmup_frames": 0,
            "sample_frames": 1,
            "pacing_hz": 60,
            "started_unix_ns": 123,
            "scenario_size": 250,
            "size_metadata": "logical_rows",
            "timeout_seconds": 600,
            "repetitions": 1,
            "repetition_index": 1,
            "target_id": "test",
            "package": "test",
            "os": "test",
            "arch": "test",
            "target_triple": "test",
            "rustc": "test",
            "scenarios": ["scene"],
            "required_metadata": ["logical_rows"],
            "required_actions": ["scroll"]
        });
        store.ensure_run("test-run").unwrap();
        store
            .put_metadata("test-run", &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        let mut frame = FrameRecord::default();
        frame.frame_id = 1;
        store.write_frame_chunk("test-run", 0, &[frame]).unwrap();
        let events = [
            EventRecord {
                kind: "scenario_start".into(),
                name: "scene".into(),
                ..Default::default()
            },
            EventRecord {
                kind: "treatment_start".into(),
                name: "rendering_strategy".into(),
                value: Some(BenchValue::String("fine".into())),
                ..Default::default()
            },
            EventRecord {
                elapsed_ns: 100,
                frame_id: 1,
                kind: "action_start".into(),
                name: "scroll".into(),
                ..Default::default()
            },
            EventRecord {
                kind: "metadata".into(),
                name: "logical_rows".into(),
                value: Some(BenchValue::U64(250)),
                ..Default::default()
            },
            EventRecord {
                kind: "counter".into(),
                name: "visible_rows".into(),
                value: Some(BenchValue::U64(20)),
                ..Default::default()
            },
            EventRecord {
                elapsed_ns: 200,
                frame_id: 1,
                kind: "action_end".into(),
                name: "scroll".into(),
                ..Default::default()
            },
            EventRecord {
                elapsed_ns: 300,
                frame_id: 2,
                kind: "frame_present".into(),
                ..Default::default()
            },
            EventRecord {
                kind: "treatment_end".into(),
                name: "rendering_strategy".into(),
                ..Default::default()
            },
            EventRecord {
                kind: "scenario_end".into(),
                name: "scene".into(),
                ..Default::default()
            },
        ];
        store.write_event_chunk("test-run", 0, &events).unwrap();
        store
            .finish_run(
                "test-run",
                br#"{"schema_version":1,"dropped_records":0,"frame_count":1,"event_count":9}"#,
                0,
            )
            .unwrap();
        store.ensure_run("large-run").unwrap();
        let mut large_metadata = metadata.clone();
        large_metadata["started_unix_ns"] = serde_json::json!(456);
        large_metadata["scenario_size"] = serde_json::json!(500);
        store
            .put_metadata("large-run", &serde_json::to_vec(&large_metadata).unwrap())
            .unwrap();
        let mut large_frame = FrameRecord::default();
        large_frame.frame_id = 1;
        large_frame.total_ns = 2_000;
        store
            .write_frame_chunk("large-run", 0, &[large_frame])
            .unwrap();
        let mut large_events = events.clone();
        large_events
            .iter_mut()
            .find(|event| event.kind == "metadata")
            .unwrap()
            .value = Some(BenchValue::U64(500));
        store
            .write_event_chunk("large-run", 0, &large_events)
            .unwrap();
        store
            .finish_run(
                "large-run",
                br#"{"schema_version":1,"dropped_records":0,"frame_count":1,"event_count":9}"#,
                0,
            )
            .unwrap();
        let (durations, present_latencies) = action_values(&store, "test-run").unwrap();
        assert_eq!(durations["scroll"], [100.0]);
        assert_eq!(present_latencies["scroll"], [100.0]);
        let treatment_samples = treatment_action_values(&store, "test-run").unwrap();
        let treatment_value =
            serde_json::to_string(&Some(BenchValue::String("fine".into()))).unwrap();
        assert_eq!(
            treatment_samples[&(
                "rendering_strategy".into(),
                treatment_value,
                "scroll".into()
            )],
            [100.0]
        );
        assert_eq!(
            counter_values(&store, "test-run").unwrap()["visible_rows"],
            [20.0]
        );
        assert_eq!(
            metadata_number(&store, "large-run", "logical_rows").unwrap(),
            500.0
        );
        drop(store);

        assert!(validate_run(&run, "test-run").is_ok());
        assert!(compare_runs(&run, "test-run", "test-run", false, 5.0).is_ok());
        assert!(compare_runs(&run, "test-run", "large-run", false, 5.0)
            .unwrap_err()
            .contains("scenario size"));
        scale_runs(
            &run,
            "logical_rows",
            "total_ns",
            &["test-run".into(), "large-run".into()],
            false,
        )
        .unwrap();
        let store = BenchStore::open(&run).unwrap();
        let mut csv = Vec::new();
        export_frames_csv(&store, "test-run", &mut csv).unwrap();
        let csv = String::from_utf8(csv).unwrap();
        assert!(csv.starts_with("frame_id,total_ns,"));
        assert!(csv.lines().nth(1).unwrap().starts_with("1,0,0,"));
        let mut events_csv = Vec::new();
        export_events_csv(&store, "test-run", &mut events_csv).unwrap();
        let events_csv = String::from_utf8(events_csv).unwrap();
        assert!(events_csv.starts_with("frame_id,elapsed_ns,kind,name,value_type,value_json\n"));
        assert!(events_csv.contains("\"treatment_start\""));
        assert!(events_csv.contains("string,\"\"\"fine\"\"\""));
        drop(store);
        let json_path = run.join("export.json");
        export_run(&run, "test-run", ExportFormat::Json, Some(&json_path)).unwrap();
        let exported: serde_json::Value =
            serde_json::from_slice(&fs::read(json_path).unwrap()).unwrap();
        assert_eq!(exported["metadata"]["git_sha"], "abc");
        assert_eq!(exported["summary"]["dropped_records"], 0);
        assert_eq!(exported["frames"].as_array().unwrap().len(), 1);
        assert_eq!(exported["events"].as_array().unwrap().len(), 9);
        let store = BenchStore::open(&run).unwrap();
        let mut mismatched_size_events = events.clone();
        mismatched_size_events
            .iter_mut()
            .find(|event| event.kind == "metadata")
            .unwrap()
            .value = Some(BenchValue::U64(251));
        store
            .write_event_chunk("test-run", 0, &mismatched_size_events)
            .unwrap();
        store.flush().unwrap();
        drop(store);
        assert!(validate_run(&run, "test-run")
            .unwrap_err()
            .contains("expected scenario size 250"));
        let store = BenchStore::open(&run).unwrap();
        store.write_event_chunk("test-run", 0, &events).unwrap();
        let mut unmet_metadata = metadata.clone();
        unmet_metadata["required_metadata"] = serde_json::json!(["absent_field"]);
        store
            .put_metadata("test-run", &serde_json::to_vec(&unmet_metadata).unwrap())
            .unwrap();
        store.flush().unwrap();
        drop(store);
        assert!(validate_run(&run, "test-run")
            .unwrap_err()
            .contains("absent_field"));
        let store = BenchStore::open(&run).unwrap();
        store
            .put_metadata("test-run", &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        store.flush().unwrap();
        let mut unmet_action = metadata.clone();
        unmet_action["required_actions"] = serde_json::json!(["missing_action"]);
        store
            .put_metadata("test-run", &serde_json::to_vec(&unmet_action).unwrap())
            .unwrap();
        store.flush().unwrap();
        drop(store);
        assert!(validate_run(&run, "test-run")
            .unwrap_err()
            .contains("missing_action"));
        let store = BenchStore::open(&run).unwrap();
        store
            .put_metadata("test-run", &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        store.flush().unwrap();
        let mut dirty_metadata = metadata;
        dirty_metadata["dirty_tree"] = serde_json::Value::Bool(true);
        store
            .put_metadata("test-run", &serde_json::to_vec(&dirty_metadata).unwrap())
            .unwrap();
        store.flush().unwrap();
        drop(store);
        assert!(compare_runs(&run, "test-run", "test-run", false, 5.0)
            .unwrap_err()
            .contains("dirty-tree"));
        assert!(compare_runs(&run, "test-run", "test-run", true, 5.0).is_ok());
        let store = BenchStore::open(&run).unwrap();
        store.ensure_run("partial-run").unwrap();
        store
            .finish_run("partial-run", br#"{"dropped_records":1}"#, 1)
            .unwrap();
        assert_eq!(
            prune_candidates(&store, 0).unwrap(),
            ["test-run", "large-run"]
        );
        store.remove_run("test-run").unwrap();
        store.remove_run("large-run").unwrap();
        assert_eq!(store.list_runs().unwrap(), ["partial-run"]);
        store.ensure_run("failed-run").unwrap();
        store.fail_run("failed-run", "test launch failure").unwrap();
        assert_eq!(store.status("failed-run").unwrap(), "failed");
        store.remove_run("failed-run").unwrap();
        drop(store);
        assert!(validate_run(&run, "partial-run")
            .unwrap_err()
            .contains("not marked complete"));
        fs::remove_dir_all(run).unwrap();
    }

    #[test]
    fn compare_ref_cli_accepts_reference_and_scenario_positionally() {
        let cli = Cli::try_parse_from([
            "riode-bench",
            "compare",
            "--ref",
            "origin/main",
            "scroll-demo.frame",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::Compare {
                git_ref: Some(ref git_ref),
                ref runs,
                ..
            } if git_ref == "origin/main"
                && runs.len() == 1
                && runs[0] == "scroll-demo.frame"
        ));
    }

    #[test]
    fn compare_repeated_cli_accepts_paired_run_groups() {
        let cli = Cli::try_parse_from([
            "riode-bench",
            "compare-repeated",
            "--baseline",
            "b1",
            "b2",
            "b3",
            "--candidate",
            "c1",
            "c2",
            "c3",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::CompareRepeated {
                baseline,
                candidate,
                ..
            } if baseline == ["b1", "b2", "b3"] && candidate == ["c1", "c2", "c3"]
        ));
    }

    #[test]
    fn across_run_bootstrap_resamples_paired_medians_deterministically() {
        let deltas = [10.0, 20.0, 30.0];
        let first = bootstrap_paired_run_median_ci(&deltas, "total_ns");
        let second = bootstrap_paired_run_median_ci(&deltas, "total_ns");
        assert_eq!(first, second);
        assert!(first.0 > 0.0);
        assert!(first.1 >= first.0);
    }

    #[test]
    fn repeated_summary_uses_each_run_median_as_one_paired_sample() {
        let baseline = vec![vec![10.0, 12.0], vec![20.0, 22.0], vec![30.0, 32.0]];
        let candidate = vec![vec![20.0, 22.0], vec![30.0, 32.0], vec![40.0, 42.0]];
        let summary = paired_run_median_summary("total_ns", &baseline, &candidate, 5.0).unwrap();
        assert_eq!(summary.baseline_p50, 20.0);
        assert_eq!(summary.candidate_p50, 30.0);
        assert_eq!(summary.delta_p50, 10.0);
        assert!(summary.ci_low > 0.0);
        assert_eq!(summary.assessment, "positive shift; interval excludes zero");
    }

    #[test]
    fn repeated_comparison_requires_the_full_repetition_group() {
        let complete = BTreeMap::from([(1, "b1".into()), (2, "b2".into()), (3, "b3".into())]);
        assert!(require_complete_repetition_indices(&complete, 3).is_ok());
        let incomplete = BTreeMap::from([(1, "b1".into()), (3, "b3".into())]);
        assert!(require_complete_repetition_indices(&incomplete, 3)
            .unwrap_err()
            .contains("incomplete"));
    }

    #[test]
    fn manifest_size_ladders_must_be_positive_and_strictly_increasing() {
        let make_manifest = |size_ladder| Manifest {
            schema_version: 1,
            target: vec![Target {
                id: "demo".into(),
                package: "demo".into(),
                kind: "app".into(),
                binary: None,
                other_binaries: Vec::new(),
                scenarios: vec![Scenario {
                    id: "demo.scale".into(),
                    description: "scale".into(),
                    control: "env".into(),
                    warmup_frames: 1,
                    sample_frames: 2,
                    pacing_hz: 60,
                    repetitions: 1,
                    timeout_seconds: 600,
                    required_metadata: vec!["rows".into()],
                    required_actions: Vec::new(),
                    size_ladder,
                    size_metadata: Some("rows".into()),
                    environment: BTreeMap::new(),
                }],
            }],
        };
        assert!(validate_manifest(&make_manifest(vec![100, 1_000, 10_000])).is_ok());
        assert!(validate_manifest(&make_manifest(vec![100, 100])).is_err());
        assert!(validate_manifest(&make_manifest(vec![0, 100])).is_err());
    }

    #[test]
    fn reference_worktree_guard_removes_only_its_temporary_checkout() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-worktree-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let repository = root.join("repo");
        let worktree = root.join("reference");
        fs::create_dir_all(&repository).unwrap();
        let git = |directory: &std::path::Path, args: &[&str]| {
            ProcessCommand::new("git")
                .current_dir(directory)
                .args(args)
                .output()
                .unwrap()
        };
        assert!(git(&repository, &["init", "-q"]).status.success());
        assert!(git(&repository, &["config", "user.name", "Bench Test"])
            .status
            .success());
        assert!(git(
            &repository,
            &["config", "user.email", "bench@example.invalid"]
        )
        .status
        .success());
        fs::write(repository.join("tracked.txt"), "fixture").unwrap();
        assert!(git(&repository, &["add", "tracked.txt"]).status.success());
        assert!(git(&repository, &["commit", "-qm", "fixture"])
            .status
            .success());
        assert!(git(
            &repository,
            &[
                "worktree",
                "add",
                "--detach",
                worktree.to_str().unwrap(),
                "HEAD"
            ]
        )
        .status
        .success());

        drop(WorktreeGuard {
            repository_root: repository.clone(),
            path: worktree.clone(),
        });

        let listing = git(&repository, &["worktree", "list", "--porcelain"]);
        assert!(listing.status.success());
        let listing = String::from_utf8(listing.stdout).unwrap();
        assert_eq!(
            listing
                .lines()
                .filter(|line| line.starts_with("worktree "))
                .count(),
            1
        );
        assert!(!worktree.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn block_bootstrap_delta_is_reproducible_and_directional() {
        let baseline = vec![10.0; 100];
        let candidate = vec![16.0; 100];
        let first = bootstrap_median_delta_ci(&baseline, &candidate, "total_ns");
        let second = bootstrap_median_delta_ci(&baseline, &candidate, "total_ns");
        assert_eq!(first, second);
        assert_eq!(first, (6.0, 6.0));
        assert_eq!(
            bootstrap_median_delta_ci(&baseline, &baseline, "total_ns"),
            (0.0, 0.0)
        );
    }

    #[test]
    fn paired_bootstrap_ci_is_reproducible() {
        let values = vec![4.0; 80];
        assert_eq!(
            bootstrap_paired_median_ci(&values, "fine-vs-coarse"),
            (4.0, 4.0)
        );
    }

    #[test]
    fn distribution_reports_requested_percentiles_and_bounds() {
        let values: Vec<_> = (1..=100).map(f64::from).collect();
        let stats = distribution(&values);
        assert_eq!(stats.mean, 50.5);
        assert_eq!(stats.min, 1.0);
        assert_eq!(stats.p50, 50.0);
        assert_eq!(stats.p90, 90.0);
        assert_eq!(stats.p95, 95.0);
        assert_eq!(stats.p99, 99.0);
        assert_eq!(stats.max, 100.0);
    }

    #[test]
    fn noise_floor_classification_requires_both_threshold_and_directional_ci() {
        assert_eq!(
            metric_assessment(10.0, Some(10.0), 1.0, 20.0, 5.0),
            "regression candidate (within-run separation only)"
        );
        assert_eq!(
            metric_assessment(10.0, Some(2.0), 1.0, 20.0, 5.0),
            "below noise floor"
        );
        assert_eq!(
            metric_assessment(10.0, Some(10.0), -1.0, 20.0, 5.0),
            "inconclusive"
        );
        assert!(validate_noise_floor(f64::NAN).is_err());
        assert!(validate_noise_floor(-1.0).is_err());
    }

    #[test]
    fn scalability_fit_reports_slope_and_intercept() {
        let points = [
            (1_000.0, 2_000_000.0),
            (2_000.0, 4_000_000.0),
            (3_000.0, 6_000_000.0),
        ];
        let (slope, intercept) = fit_line(&points).unwrap();
        assert_eq!(slope, 2_000.0);
        assert_eq!(intercept, 0.0);
        assert!((slope / 1_000.0 - 2.0).abs() < f64::EPSILON);
        assert!(fit_line(&[(1.0, 1.0), (1.0, 2.0)])
            .unwrap_err()
            .contains("distinct"));
    }
}

fn audit_workspace(manifest: &Manifest) -> Result<(), String> {
    let output = std::process::Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|error| format!("failed to run cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("could not parse cargo metadata: {error}"))?;
    let members: std::collections::HashSet<_> = metadata["workspace_members"]
        .as_array()
        .ok_or("cargo metadata omitted workspace_members")?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata omitted packages")?;
    let workspace_packages: Vec<_> = packages
        .iter()
        .filter(|package| {
            package["id"]
                .as_str()
                .is_some_and(|id| members.contains(id))
        })
        .filter_map(|package| package["name"].as_str())
        .collect();
    let classified: std::collections::HashSet<_> = manifest
        .target
        .iter()
        .map(|target| target.package.as_str())
        .collect();
    let missing: Vec<_> = workspace_packages
        .iter()
        .filter(|package| !classified.contains(**package))
        .copied()
        .collect();
    let unknown: Vec<_> = classified
        .iter()
        .filter(|package| !workspace_packages.contains(package))
        .copied()
        .collect();
    if !missing.is_empty() || !unknown.is_empty() {
        return Err(format!(
            "workspace classification mismatch; unclassified: [{}], unknown: [{}]",
            missing.join(", "),
            unknown.join(", ")
        ));
    }
    let runnable_targets: std::collections::HashSet<(String, String)> = packages
        .iter()
        .filter(|package| {
            package["id"]
                .as_str()
                .is_some_and(|id| members.contains(id))
        })
        .flat_map(|package| {
            let package_name = package["name"].as_str().unwrap_or_default().to_owned();
            package["targets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|target| {
                    target["kind"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|kind| matches!(kind.as_str(), Some("bin" | "example")))
                })
                .filter_map(move |target| {
                    target["name"]
                        .as_str()
                        .map(|name| (package_name.clone(), name.to_owned()))
                })
        })
        .collect();
    let classified_runnable: std::collections::HashSet<(String, String)> = manifest
        .target
        .iter()
        .flat_map(|target| {
            target
                .binary
                .iter()
                .chain(target.other_binaries.iter())
                .map(|binary| (target.package.clone(), binary.clone()))
        })
        .collect();
    let missing_runnable: Vec<_> = runnable_targets
        .difference(&classified_runnable)
        .map(|(package, name)| format!("{package}/{name}"))
        .collect();
    let unknown_runnable: Vec<_> = classified_runnable
        .difference(&runnable_targets)
        .map(|(package, name)| format!("{package}/{name}"))
        .collect();
    if !missing_runnable.is_empty() || !unknown_runnable.is_empty() {
        return Err(format!(
            "runnable-target classification mismatch; unclassified: [{}], unknown: [{}]",
            missing_runnable.join(", "),
            unknown_runnable.join(", ")
        ));
    }
    for target in &manifest.target {
        let package = packages
            .iter()
            .find(|package| package["name"].as_str() == Some(target.package.as_str()))
            .ok_or_else(|| {
                format!(
                    "manifest package {:?} is missing from Cargo metadata",
                    target.package
                )
            })?;
        for binary in target.binary.iter().chain(target.other_binaries.iter()) {
            let found = package["targets"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|candidate| {
                    candidate["name"].as_str() == Some(binary.as_str())
                        && candidate["kind"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|kind| matches!(kind.as_str(), Some("bin" | "example")))
                });
            if !found {
                return Err(format!(
                "manifest target {:?} names binary/example {binary:?} not found in package {:?}",
                target.id, target.package
            ));
            }
        }
    }
    println!(
        "Benchmark manifest covers all {} workspace packages and {} runnable targets.",
        workspace_packages.len(),
        runnable_targets.len()
    );
    Ok(())
}

fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    use std::collections::HashSet;

    let mut target_ids = HashSet::new();
    let mut package_names = HashSet::new();
    let mut scenario_ids = HashSet::new();
    let mut runnable_ids = HashSet::new();
    for target in &manifest.target {
        if target.id.trim().is_empty()
            || target.package.trim().is_empty()
            || target.id.contains('\0')
        {
            return Err("target IDs and package names must not be empty".into());
        }
        if !target_ids.insert(&target.id) {
            return Err(format!("duplicate target ID {:?}", target.id));
        }
        if !package_names.insert(&target.package) {
            return Err(format!(
                "workspace package {:?} is classified more than once",
                target.package
            ));
        }
        for binary in target.binary.iter().chain(target.other_binaries.iter()) {
            if binary.trim().is_empty()
                || !runnable_ids.insert((target.package.as_str(), binary.as_str()))
            {
                return Err(format!(
                    "runnable target names must be non-empty and unique: {}/{}",
                    target.package, binary
                ));
            }
        }
        if !matches!(
            target.kind.as_str(),
            "app" | "microbenchmark" | "build_only" | "not_applicable"
        ) {
            return Err(format!(
                "target {:?} has unsupported kind {:?}",
                target.id, target.kind
            ));
        }
        for scenario in &target.scenarios {
            if scenario.id.trim().is_empty()
                || scenario.control.trim().is_empty()
                || scenario.id.contains('\0')
            {
                return Err(format!(
                    "scenario IDs and control mechanisms must not be empty (target {:?})",
                    target.id
                ));
            }
            if !scenario_ids.insert(&scenario.id) {
                return Err(format!("duplicate scenario ID {:?}", scenario.id));
            }
            validate_scenario_environment(&scenario.environment)
                .map_err(|error| format!("scenario {:?}: {error}", scenario.id))?;
            if scenario.sample_frames == 0 {
                return Err(format!(
                    "scenario {:?} must request at least one measured frame",
                    scenario.id
                ));
            }
            if scenario.repetitions == 0 {
                return Err(format!(
                    "scenario {:?} must request positive repetitions",
                    scenario.id
                ));
            }
            let mut required_metadata = HashSet::new();
            for name in &scenario.required_metadata {
                if name.trim().is_empty() || name.contains('\0') {
                    return Err(format!(
                        "scenario {:?} has an invalid required metadata name",
                        scenario.id
                    ));
                }
                if !required_metadata.insert(name) {
                    return Err(format!(
                        "scenario {:?} repeats required metadata field {:?}",
                        scenario.id, name
                    ));
                }
            }
            let mut action_names = HashSet::new();
            for action in &scenario.required_actions {
                if action.is_empty() || action.len() > 128 || !action_names.insert(action) {
                    return Err(format!(
                        "scenario {:?} required_actions must contain unique names of 1..=128 bytes",
                        scenario.id
                    ));
                }
            }
            if scenario.pacing_hz == 0 {
                return Err(format!(
                    "scenario {:?} must request a positive pacing_hz",
                    scenario.id
                ));
            }
            if scenario.timeout_seconds == 0 {
                return Err(format!(
                    "scenario {:?} must request a positive timeout_seconds",
                    scenario.id
                ));
            }
            if scenario.size_ladder.iter().any(|size| *size == 0)
                || scenario
                    .size_ladder
                    .windows(2)
                    .any(|pair| pair[0] >= pair[1])
            {
                return Err(format!(
                    "scenario {:?} size_ladder values must be positive and strictly increasing",
                    scenario.id
                ));
            }
        }
    }
    Ok(())
}

fn is_recorder_environment_variable(name: &str) -> bool {
    matches!(
        name,
        "RIODE_BENCH_STORE"
            | "RIODE_BENCH_RUN_ID"
            | "RIODE_BENCH_SCENARIO"
            | "RIODE_BENCH_WARMUP_FRAMES"
            | "RIODE_BENCH_SAMPLE_FRAMES"
            | "RIODE_BENCH_PACING_HZ"
            | "RIODE_BENCH_SIZE"
            | "RIODE_BENCH_REPETITION"
            | "RIODE_BENCH_REPETITIONS"
    )
}

fn validate_scenario_environment(environment: &BTreeMap<String, String>) -> Result<(), String> {
    for (name, value) in environment {
        let mut bytes = name.bytes();
        let valid_name = bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_uppercase() || byte == b'_')
            && bytes.all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
        if !valid_name || name.len() > 128 || value.len() > 4096 || value.contains('\0') {
            return Err(format!("invalid environment control {name:?}"));
        }
        if is_recorder_environment_variable(name) {
            return Err(format!(
                "cannot override recorder-owned environment variable {name:?}"
            ));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("riode-bench: {error}");
            ExitCode::FAILURE
        }
    }
}
