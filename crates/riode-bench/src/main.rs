use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    process::{Command as ProcessCommand, ExitCode},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Parser)]
#[command(about = "Discover and run Riode performance benchmarks")]
struct Cli {
    /// Benchmark manifest (defaults to benchmark.ron in the current directory).
    #[arg(long, global = true, default_value = "benchmark.ron")]
    manifest: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List classified targets and the scenarios they support.
    List,
    /// Check that every workspace package is classified exactly once.
    Audit,
    /// Build and launch an app target, recording until it exits.
    Record {
        /// Manifest target ID (must be classified as an app).
        target: String,
        /// Output run directory (defaults under target/riode-bench).
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Validate metadata, frame/event JSONL, marker completeness, and drops.
    Validate {
        /// Run directory containing run.json, frames.jsonl, events.jsonl.
        run: PathBuf,
    },
    /// Compare compatible runs while retaining frame-level distributions.
    Compare {
        baseline: PathBuf,
        candidate: PathBuf,
        /// Allow unlike targets, scenarios, and host/toolchain fingerprints.
        #[arg(long)]
        exploratory: bool,
    },
    /// Export a run as a JSON bundle or frame-metrics CSV.
    Export {
        /// Run directory.
        run: PathBuf,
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
}

#[derive(Serialize)]
struct RunMetadata {
    schema_version: u32,
    manifest_schema_version: u32,
    target_id: String,
    package: String,
    scenarios: Vec<String>,
    warmup_frames: u64,
    sample_frames: u64,
    pacing_hz: u32,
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

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let source = fs::read_to_string(&cli.manifest)
        .map_err(|error| format!("cannot read {}: {error}", cli.manifest.display()))?;
    let manifest: Manifest = ron::from_str(&source)
        .map_err(|error| format!("invalid {}: {error}", cli.manifest.display()))?;
    if manifest.schema_version != 1 {
        return Err(format!(
            "unsupported benchmark manifest schema {}; expected 1",
            manifest.schema_version
        ));
    }
    validate_manifest(&manifest)?;

    match cli.command {
        Command::List => {
            for target in manifest.target {
                println!("{} [{}] — {}", target.id, target.kind, target.package);
                for scenario in target.scenarios {
                    println!(
                        "  {} — {} (control: {})",
                        scenario.id, scenario.description, scenario.control
                    );
                }
            }
        }
        Command::Audit => audit_workspace(&manifest)?,
        Command::Record { target, output } => {
            record_target(&manifest, &target, output)?;
        }
        Command::Validate { run } => validate_run(&run)?,
        Command::Compare {
            baseline,
            candidate,
            exploratory,
        } => compare_runs(&baseline, &candidate, exploratory)?,
        Command::Export {
            run,
            format,
            output,
        } => export_run(&run, format, output.as_deref())?,
    }
    Ok(())
}

fn export_run(
    run_dir: &std::path::Path,
    format: ExportFormat,
    output: Option<&std::path::Path>,
) -> Result<(), String> {
    validate_run(run_dir)?;
    let contents = match format {
        ExportFormat::Json => {
            let metadata: serde_json::Value = serde_json::from_slice(
                &fs::read(run_dir.join("run.json")).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            let frames = read_jsonl(&run_dir.join("frames.jsonl"))?;
            let events = read_jsonl(&run_dir.join("events.jsonl"))?;
            serde_json::to_string_pretty(&serde_json::json!({
                "metadata": metadata,
                "frames": frames,
                "events": events,
            }))
            .map_err(|error| error.to_string())?
        }
        ExportFormat::Csv => export_frames_csv(run_dir)?,
    };
    if let Some(path) = output {
        fs::write(path, contents)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    } else {
        print!("{contents}");
        Ok(())
    }
}

fn read_jsonl(path: &std::path::Path) -> Result<Vec<serde_json::Value>, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    text.lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("invalid JSONL in {}: {error}", path.display()))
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

fn export_frames_csv(run_dir: &std::path::Path) -> Result<String, String> {
    let frames = read_jsonl(&run_dir.join("frames.jsonl"))?;
    let mut csv = format!("{}\n", CSV_METRICS.join(","));
    for frame in frames {
        for (index, key) in CSV_METRICS.iter().enumerate() {
            if index > 0 {
                csv.push(',');
            }
            if let Some(value) = frame.get(*key).filter(|value| !value.is_null()) {
                csv.push_str(&value.to_string());
            }
        }
        csv.push('\n');
    }
    Ok(csv)
}

fn compare_runs(
    baseline_dir: &std::path::Path,
    candidate_dir: &std::path::Path,
    exploratory: bool,
) -> Result<(), String> {
    validate_run(baseline_dir)?;
    validate_run(candidate_dir)?;
    let baseline = load_run(baseline_dir)?;
    let candidate = load_run(candidate_dir)?;
    let compatibility = [
        ("target_id", "target"),
        ("scenarios", "scenarios"),
        ("os", "OS"),
        ("kernel", "kernel"),
        ("arch", "architecture"),
        ("cpu_model", "CPU model"),
        ("logical_cpu_count", "logical CPU count"),
        ("memory_total_bytes", "memory"),
        ("target_triple", "target triple"),
        ("rustc", "Rust toolchain"),
        ("pacing_hz", "frame pacing"),
        ("warmup_frames", "warmup"),
        ("sample_frames", "sample length"),
    ];
    let mismatches: Vec<_> = compatibility
        .iter()
        .filter_map(|(field, label)| {
            (baseline.metadata[*field] != candidate.metadata[*field]).then_some(*label)
        })
        .collect();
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
        baseline_dir.display(),
        baseline.metadata["git_sha"].as_str().unwrap_or("unknown"),
        candidate_dir.display(),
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
        let baseline_values = metric_values(&baseline.frames, metric);
        let candidate_values = metric_values(&candidate.frames, metric);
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
        let signal = if ci_low <= 0.0 && ci_high >= 0.0 {
            "inconclusive"
        } else {
            "separated"
        };
        println!(
            "{metric}: mean {:.2} → {:.2}; min {:.2} → {:.2}; p50 {:.2} → {:.2} (Δ {delta:+.2}, {percent}); p90 {:.2} → {:.2}; p95 {:.2} → {:.2}; p99 {:.2} → {:.2}; max {:.2} → {:.2}; 95% within-run block-bootstrap Δ CI [{ci_low:+.2}, {ci_high:+.2}] ({signal}); n={} → {}",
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
    Ok(())
}

struct LoadedRun {
    metadata: serde_json::Value,
    frames: Vec<serde_json::Value>,
}

fn load_run(run_dir: &std::path::Path) -> Result<LoadedRun, String> {
    let metadata: serde_json::Value = serde_json::from_slice(
        &fs::read(run_dir.join("run.json")).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let frame_text =
        fs::read_to_string(run_dir.join("frames.jsonl")).map_err(|error| error.to_string())?;
    let frames = frame_text
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("invalid frame record: {error}"))?;
    Ok(LoadedRun { metadata, frames })
}

fn metric_values(frames: &[serde_json::Value], key: &str) -> Vec<f64> {
    frames
        .iter()
        .filter_map(|frame| frame[key].as_f64())
        .collect()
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

fn validate_run(run_dir: &std::path::Path) -> Result<(), String> {
    let read_json = |name: &str| -> Result<serde_json::Value, String> {
        let path = run_dir.join(name);
        let source = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        serde_json::from_str(&source)
            .map_err(|error| format!("invalid {}: {error}", path.display()))
    };
    let metadata = read_json("run.json")?;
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
    if metadata["warmup_frames"].as_u64().is_none() {
        return Err("run metadata has no warmup_frames count".into());
    }
    if metadata["pacing_hz"].as_u64().is_none_or(|hz| hz == 0) {
        return Err("run metadata has no positive pacing_hz".into());
    }
    let expected_scenarios: std::collections::HashSet<_> = scenarios
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();

    let frames_path = run_dir.join("frames.jsonl");
    let frames = fs::read_to_string(&frames_path)
        .map_err(|error| format!("cannot read {}: {error}", frames_path.display()))?;
    let mut frame_count = 0usize;
    let mut previous_frame_id = None;
    for (index, line) in frames.lines().enumerate() {
        let value: serde_json::Value = serde_json::from_str(line)
            .map_err(|error| format!("invalid frame record {}: {error}", index + 1))?;
        let frame_id = value["frame_id"]
            .as_u64()
            .ok_or_else(|| format!("frame record {} has no frame_id", index + 1))?;
        if previous_frame_id.is_some_and(|previous| frame_id <= previous) {
            return Err(format!(
                "frame record {} has non-increasing frame_id {frame_id}",
                index + 1
            ));
        }
        previous_frame_id = Some(frame_id);
        frame_count += 1;
    }
    if frame_count == 0 {
        return Err("run contains no frame records".into());
    }
    if frame_count as u64 != expected_frames {
        return Err(format!(
            "run contains {frame_count} frames; expected {expected_frames}"
        ));
    }

    let events_path = run_dir.join("events.jsonl");
    let events = fs::read_to_string(&events_path)
        .map_err(|error| format!("cannot read {}: {error}", events_path.display()))?;
    let mut started = std::collections::HashSet::new();
    let mut ended = std::collections::HashSet::new();
    let mut active_actions = std::collections::HashSet::new();
    for (index, line) in events.lines().enumerate() {
        let value: serde_json::Value = serde_json::from_str(line)
            .map_err(|error| format!("invalid event record {}: {error}", index + 1))?;
        if value["elapsed_ns"].as_u64().is_none() || value["frame_id"].as_u64().is_none() {
            return Err(format!(
                "event record {} has no elapsed_ns or frame_id",
                index + 1
            ));
        }
        let name = value["name"]
            .as_str()
            .ok_or_else(|| format!("event record {} has no name", index + 1))?;
        match value["kind"].as_str() {
            Some("scenario_start") => {
                if !expected_scenarios.contains(name) {
                    return Err(format!("unexpected scenario marker {name:?}"));
                }
                if !started.insert(name.to_owned()) {
                    return Err(format!("scenario {name:?} has duplicate start markers"));
                }
            }
            Some("scenario_end") => {
                if !started.contains(name) {
                    return Err(format!("scenario {name:?} ended before it started"));
                }
                if !ended.insert(name.to_owned()) {
                    return Err(format!("scenario {name:?} has duplicate end markers"));
                }
            }
            Some("action_start") => {
                if !active_actions.insert(name.to_owned()) {
                    return Err(format!("action {name:?} has duplicate start markers"));
                }
            }
            Some("action_end") => {
                if !active_actions.remove(name) {
                    return Err(format!("action {name:?} ended without a start marker"));
                }
            }
            Some(kind) => {
                return Err(format!(
                    "event record {} has unknown kind {kind:?}",
                    index + 1
                ));
            }
            None => return Err(format!("event record {} has no kind", index + 1)),
        }
    }
    for scenario in scenarios {
        let id = scenario
            .as_str()
            .ok_or("run metadata contains an invalid scenario ID")?;
        if !started.contains(id) || !ended.contains(id) {
            return Err(format!("scenario {id:?} is missing start or end marker"));
        }
    }
    if !active_actions.is_empty() {
        return Err(format!(
            "run has unfinished action markers: {}",
            active_actions.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }

    let summary = read_json("summary.json")?;
    let dropped = summary["dropped_records"]
        .as_u64()
        .ok_or("summary has no dropped_records counter")?;
    if dropped != 0 {
        return Err(format!("run is incomplete: {dropped} records were dropped"));
    }
    println!(
        "Valid run {}: {} frames, {} events, commit {}",
        run_dir.display(),
        frame_count,
        events.lines().count(),
        metadata["git_sha"].as_str().unwrap_or("unknown")
    );
    Ok(())
}

fn record_target(
    manifest: &Manifest,
    target_id: &str,
    output: Option<PathBuf>,
) -> Result<(), String> {
    let target = manifest
        .target
        .iter()
        .find(|target| target.id == target_id)
        .ok_or_else(|| format!("unknown target ID {target_id:?}"))?;
    if target.kind != "app" {
        return Err(format!(
            "target {target_id:?} is classified as {:?}, not app",
            target.kind
        ));
    }
    if target.scenarios.is_empty() {
        return Err(format!("app target {target_id:?} declares no scenarios"));
    }
    if target.scenarios.len() != 1 {
        return Err(format!(
            "record currently requires exactly one scenario per app target; {target_id:?} declares {}",
            target.scenarios.len()
        ));
    }
    let scenario = &target.scenarios[0];

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?;
    let run_dir = output.unwrap_or_else(|| {
        PathBuf::from("target/riode-bench").join(format!("{}-{target_id}", now.as_nanos()))
    });
    let git_sha = git_output(&["rev-parse", "HEAD"])?;
    let git_branch = git_output(&["branch", "--show-current"])?;
    let dirty_tree = !git_output(&["status", "--porcelain"])?.is_empty();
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
    let cargo_lock_git_blob = git_output(&["hash-object", "Cargo.lock"])?;
    fs::create_dir_all(&run_dir)
        .map_err(|error| format!("cannot create {}: {error}", run_dir.display()))?;
    let metadata = RunMetadata {
        schema_version: 1,
        manifest_schema_version: manifest.schema_version,
        target_id: target.id.clone(),
        package: target.package.clone(),
        scenarios: target
            .scenarios
            .iter()
            .map(|scenario| scenario.id.clone())
            .collect(),
        warmup_frames: scenario.warmup_frames,
        sample_frames: scenario.sample_frames,
        pacing_hz: scenario.pacing_hz,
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
        profile: "dev",
        features: "Cargo defaults",
        launch: format!("cargo run -p {}", target.package),
    };
    let metadata_path = run_dir.join("run.json");
    let metadata_file = fs::File::create(&metadata_path)
        .map_err(|error| format!("cannot create {}: {error}", metadata_path.display()))?;
    serde_json::to_writer_pretty(metadata_file, &metadata)
        .map_err(|error| format!("cannot write {}: {error}", metadata_path.display()))?;

    println!("Recording {} to {}", target.id, run_dir.display());
    let status = ProcessCommand::new("cargo")
        .args(["run", "-p", &target.package])
        .env("RIODE_BENCH_RUN_DIR", &run_dir)
        .env("RIODE_BENCH_SCENARIO", &scenario.id)
        .env(
            "RIODE_BENCH_WARMUP_FRAMES",
            scenario.warmup_frames.to_string(),
        )
        .env(
            "RIODE_BENCH_SAMPLE_FRAMES",
            scenario.sample_frames.to_string(),
        )
        .env("RIODE_BENCH_PACING_HZ", scenario.pacing_hz.to_string())
        .status()
        .map_err(|error| format!("could not launch cargo: {error}"))?;
    if !status.success() {
        return Err(format!("benchmark target exited with status {}", status));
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

fn git_output(args: &[&str]) -> Result<String, String> {
    let output = ProcessCommand::new("git")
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
        fs::write(
            run.join("run.json"),
            concat!(
                r#"{"schema_version":1,"git_sha":"abc","dirty_tree":false,"warmup_frames":0,"sample_frames":1,"pacing_hz":60,"#,
                r#""target_id":"test","package":"test","os":"test","arch":"test","#,
                r#""target_triple":"test","rustc":"test","scenarios":["scene"]}"#,
            ),
        )
        .unwrap();
        fs::write(run.join("frames.jsonl"), "{\"frame_id\":1}\n").unwrap();
        fs::write(
            run.join("events.jsonl"),
            concat!(
                "{\"elapsed_ns\":0,\"frame_id\":0,\"kind\":\"scenario_start\",\"name\":\"scene\"}\n",
                "{\"elapsed_ns\":1,\"frame_id\":1,\"kind\":\"scenario_end\",\"name\":\"scene\"}\n",
            ),
        )
        .unwrap();
        fs::write(
            run.join("summary.json"),
            r#"{"schema_version":1,"dropped_records":0}"#,
        )
        .unwrap();

        assert!(validate_run(&run).is_ok());
        assert!(compare_runs(&run, &run, false).is_ok());
        let csv = export_frames_csv(&run).unwrap();
        assert!(csv.starts_with("frame_id,total_ns,"));
        assert!(csv.contains("1,,,,,,,,,,,,,,,\n"));
        let json_path = run.join("export.json");
        export_run(&run, ExportFormat::Json, Some(&json_path)).unwrap();
        let exported: serde_json::Value =
            serde_json::from_slice(&fs::read(json_path).unwrap()).unwrap();
        assert_eq!(exported["metadata"]["git_sha"], "abc");
        assert_eq!(exported["frames"].as_array().unwrap().len(), 1);
        assert_eq!(exported["events"].as_array().unwrap().len(), 2);
        fs::write(
            run.join("run.json"),
            concat!(
                r#"{"schema_version":1,"git_sha":"abc","dirty_tree":true,"warmup_frames":0,"sample_frames":1,"pacing_hz":60,"#,
                r#""target_id":"test","package":"test","os":"test","arch":"test","#,
                r#""target_triple":"test","rustc":"test","scenarios":["scene"]}"#,
            ),
        )
        .unwrap();
        assert!(compare_runs(&run, &run, false)
            .unwrap_err()
            .contains("dirty-tree"));
        assert!(compare_runs(&run, &run, true).is_ok());
        fs::write(
            run.join("summary.json"),
            r#"{"schema_version":1,"dropped_records":1}"#,
        )
        .unwrap();
        assert!(validate_run(&run)
            .unwrap_err()
            .contains("records were dropped"));
        fs::remove_dir_all(run).unwrap();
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
    println!(
        "Benchmark manifest covers all {} workspace packages.",
        workspace_packages.len()
    );
    Ok(())
}

fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    use std::collections::HashSet;

    let mut target_ids = HashSet::new();
    let mut package_names = HashSet::new();
    let mut scenario_ids = HashSet::new();
    for target in &manifest.target {
        if target.id.trim().is_empty() || target.package.trim().is_empty() {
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
            if scenario.id.trim().is_empty() || scenario.control.trim().is_empty() {
                return Err(format!(
                    "scenario IDs and control mechanisms must not be empty (target {:?})",
                    target.id
                ));
            }
            if !scenario_ids.insert(&scenario.id) {
                return Err(format!("duplicate scenario ID {:?}", scenario.id));
            }
            if scenario.sample_frames == 0 {
                return Err(format!(
                    "scenario {:?} must request at least one measured frame",
                    scenario.id
                ));
            }
            if scenario.pacing_hz == 0 {
                return Err(format!(
                    "scenario {:?} must request a positive pacing_hz",
                    scenario.id
                ));
            }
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
