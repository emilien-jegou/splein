use clap::Parser;
mod cli;
use cli::{Cli, Command, ExportFormat};
use riode_bench::{BenchStore, BenchValue, EventRecord, FrameRecord, TreatmentActionSeries};
mod config;
mod report;
mod stats;
use stats::*;
mod runner;
use config::{load_manifest, Manifest, Report, Scenario, Target, TargetKind};
use report::*;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufWriter, Write},
    path::PathBuf,
    process::{Command as ProcessCommand, ExitCode},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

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
    let manifest =
        load_manifest(&source).map_err(|error| format!("{}: {error}", manifest_file.display()))?;

    match command {
        Command::List => {
            for target in &manifest.targets {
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
                for scenario in manifest
                    .scenarios
                    .iter()
                    .filter(|scenario| scenario.target == target.id)
                {
                    println!(
                        "  {} — {} (repetitions: {}, size ladder: {:?}, markers: [{}], metrics: [{}])",
                        scenario.id,
                        scenario.description,
                        scenario.repetitions,
                        scenario.size_ladder,
                        scenario
                            .demanded_markers
                            .iter()
                            .map(|marker| marker.id())
                            .collect::<Vec<_>>()
                            .join(", "),
                        scenario
                            .demanded_metrics
                            .iter()
                            .map(|metric| metric.id())
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                }
            }
            if !manifest.reports.is_empty() {
                println!("Reports:");
                for report in &manifest.reports {
                    println!("  {} — {}", report.id, report.title);
                }
            }
        }
        Command::Audit => audit_workspace(&manifest)?,
        Command::Scenarios => {
            for scenario in &manifest.scenarios {
                println!(
                    "{} → {} | warmup={} sample={} @ {}Hz | repetitions={} timeout={}s",
                    scenario.id,
                    scenario.target,
                    scenario.warmup_frames,
                    scenario.sample_frames,
                    scenario.pacing_hz,
                    scenario.repetitions,
                    scenario.timeout_seconds,
                );
                println!(
                    "  markers: [{}]",
                    scenario
                        .demanded_markers
                        .iter()
                        .map(|marker| marker.id())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                println!(
                    "  metrics: [{}]",
                    scenario
                        .demanded_metrics
                        .iter()
                        .map(|metric| metric.id())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                println!("  target parameters: {:?}", scenario.target_parameters);
            }
        }
        Command::Markers => {
            for marker in &manifest.markers {
                println!("{}", marker.id());
            }
        }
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
        Command::Show { run, format } => show_run(&store, &run, format)?,
        Command::Report { name, format } => {
            let report = manifest
                .reports
                .iter()
                .find(|report| report.id == name)
                .ok_or_else(|| format!("unknown report {name:?}; use `list` to inspect targets"))?;
            run_report(&store, report, format)?;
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
        Command::Run { target } => {
            let output = store;
            if target == "all" {
                runner::record_all_targets(&manifest, &manifest_file, output)?;
            } else {
                runner::record_target(&manifest, &manifest_file, &target, output)?;
            }
        }
        Command::Validate { run } => validate_run(&store, &run)?,
        Command::Compare {
            runs,
            git_ref,
            exploratory,
            noise_floor_percent,
            metrics,
            fail_on_regression,
        } => match (git_ref, runs.as_slice()) {
            (Some(git_ref), [scenario]) => compare_reference(
                &manifest,
                &manifest_file,
                &store,
                &git_ref,
                scenario,
                exploratory,
                noise_floor_percent,
                fail_on_regression,
                manifest.thresholds.critical_pct,
                &metrics,
            )?,
            (Some(_), _) => {
                return Err("compare --ref requires exactly one scenario ID".into());
            }
            (None, [baseline, candidates @ ..]) if !candidates.is_empty() => {
                if candidates.len() == 1 {
                    compare_runs_selected(
                        &store,
                        baseline,
                        &candidates[0],
                        exploratory,
                        noise_floor_percent,
                        fail_on_regression,
                        manifest.thresholds.critical_pct,
                        &metrics,
                    )?;
                } else {
                    compare_matrix(
                        &store,
                        baseline,
                        candidates,
                        exploratory,
                        noise_floor_percent,
                        fail_on_regression,
                        manifest.thresholds.critical_pct,
                        &metrics,
                    )?;
                }
            }
            (None, _) => {
                return Err("compare requires a baseline and one or more candidates, or --ref <git-ref> <scenario>".into());
            }
        },
        Command::CompareRepeated {
            baseline,
            candidate,
            exploratory,
            noise_floor_percent,
            metrics,
            fail_on_regression,
        } => compare_repeated_runs(
            &store,
            &baseline,
            &candidate,
            exploratory,
            noise_floor_percent,
            fail_on_regression,
            manifest.thresholds.critical_pct,
            &metrics,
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

fn show_run(
    store_root: &std::path::Path,
    run_id: &str,
    format: cli::OutputFormat,
) -> Result<(), String> {
    validate_run_quiet(store_root, run_id)?;
    let store = BenchStore::open(store_root)?;
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.metadata(run_id)?).map_err(|error| error.to_string())?;
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    match format {
        cli::OutputFormat::Json => println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "run_id": run_id,
                "status": store.status(run_id)?,
                "metadata": metadata,
                "summary": summary,
            }))
            .map_err(|error| error.to_string())?
        ),
        cli::OutputFormat::Text => {
            println!("{run_id} [{}]", store.status(run_id)?);
            println!(
                "target={} scenario={} revision={} dirty={}",
                metadata["target_id"].as_str().unwrap_or("unknown"),
                metadata["scenarios"]
                    .as_array()
                    .map(|items| items
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .collect::<Vec<_>>()
                        .join(","))
                    .unwrap_or_else(|| "unknown".into()),
                metadata["git_sha"].as_str().unwrap_or("unknown"),
                metadata["dirty_tree"].as_bool().unwrap_or(false),
            );
            for (metric, distribution) in summary["metrics"].as_object().into_iter().flatten() {
                println!(
                    "{metric}: count={} mean={} p50={} p95={} max={}",
                    distribution["count"].as_u64().unwrap_or(0),
                    distribution["mean"].as_f64().unwrap_or_default(),
                    distribution["p50"].as_f64().unwrap_or_default(),
                    distribution["p95"].as_f64().unwrap_or_default(),
                    distribution["max"].as_f64().unwrap_or_default(),
                );
            }
            for (metric, details) in summary["semantic_metrics"]
                .as_object()
                .into_iter()
                .flatten()
            {
                let distribution = &details["distribution"];
                println!(
                    "{metric}: count={} mean={} p50={} p95={} max={} unit={}",
                    distribution["count"].as_u64().unwrap_or(0),
                    distribution["mean"].as_f64().unwrap_or_default(),
                    distribution["p50"].as_f64().unwrap_or_default(),
                    distribution["p95"].as_f64().unwrap_or_default(),
                    distribution["max"].as_f64().unwrap_or_default(),
                    details["unit"].as_str().unwrap_or("unknown"),
                );
            }
            for (metric, points) in summary["timeseries"].as_object().into_iter().flatten() {
                println!(
                    "{metric}: {} retained points",
                    points.as_array().map_or(0, Vec::len)
                );
            }
        }
        cli::OutputFormat::Markdown => {
            println!("# Run `{run_id}`\n");
            println!("- Status: `{}`", store.status(run_id)?);
            println!(
                "- Target: `{}`",
                metadata["target_id"].as_str().unwrap_or("unknown")
            );
            println!(
                "- Revision: `{}` (dirty: `{}`)",
                metadata["git_sha"].as_str().unwrap_or("unknown"),
                metadata["dirty_tree"].as_bool().unwrap_or(false)
            );
            println!(
                "\n| Metric | Count | Mean | p50 | p95 | Max |\n|---|---:|---:|---:|---:|---:|"
            );
            for (metric, distribution) in summary["metrics"].as_object().into_iter().flatten() {
                println!(
                    "| `{metric}` | {} | {} | {} | {} | {} |",
                    distribution["count"].as_u64().unwrap_or(0),
                    distribution["mean"].as_f64().unwrap_or_default(),
                    distribution["p50"].as_f64().unwrap_or_default(),
                    distribution["p95"].as_f64().unwrap_or_default(),
                    distribution["max"].as_f64().unwrap_or_default(),
                );
            }
            for (metric, details) in summary["semantic_metrics"]
                .as_object()
                .into_iter()
                .flatten()
            {
                let distribution = &details["distribution"];
                println!(
                    "| `{metric}` | {} | {} | {} | {} | {} |",
                    distribution["count"].as_u64().unwrap_or(0),
                    distribution["mean"].as_f64().unwrap_or_default(),
                    distribution["p50"].as_f64().unwrap_or_default(),
                    distribution["p95"].as_f64().unwrap_or_default(),
                    distribution["max"].as_f64().unwrap_or_default(),
                );
            }
        }
    }
    Ok(())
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
    let retained_samples = summary["timeseries"].is_object();
    write!(writer, "{{\"metadata\":").map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut *writer, &metadata).map_err(|error| error.to_string())?;
    write!(writer, ",\"summary\":").map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut *writer, &summary).map_err(|error| error.to_string())?;
    write!(writer, ",\"frames\":[").map_err(|error| error.to_string())?;
    let mut first = true;
    let frames = if retained_samples {
        report::timeseries_frames(&summary)
    } else {
        store.frame_samples(run_id)?
    };
    for frame in frames {
        if !first {
            write!(writer, ",").map_err(|error| error.to_string())?;
        }
        first = false;
        serde_json::to_writer(&mut *writer, &frame).map_err(|error| error.to_string())?;
    }
    write!(writer, "],\"events\":[").map_err(|error| error.to_string())?;
    let events = if retained_samples {
        report::timeseries_events(&summary)
    } else {
        store.event_samples(run_id)?
    };
    first = true;
    for event in events {
        if !first {
            write!(writer, ",").map_err(|error| error.to_string())?;
        }
        first = false;
        serde_json::to_writer(&mut *writer, &event).map_err(|error| error.to_string())?;
    }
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
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    let frames = if summary["timeseries"].is_object() {
        report::timeseries_frames(&summary)
    } else {
        store.frame_samples(run_id)?
    };
    for frame in frames {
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
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    let events = if summary["timeseries"].is_object() {
        report::timeseries_events(&summary)
    } else {
        store.event_samples(run_id)?
    };
    for event in events {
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
}

fn write_csv_field(writer: &mut impl Write, value: &str) -> Result<(), String> {
    write!(writer, "\"{}\"", value.replace('"', "\"\"")).map_err(|error| error.to_string())
}

#[cfg(test)]
fn compare_runs(
    store_root: &std::path::Path,
    baseline_id: &str,
    candidate_id: &str,
    exploratory: bool,
    noise_floor_percent: f64,
) -> Result<(), String> {
    compare_runs_selected(
        store_root,
        baseline_id,
        candidate_id,
        exploratory,
        noise_floor_percent,
        false,
        5.0,
        &[],
    )
}

fn compare_runs_selected(
    store_root: &std::path::Path,
    baseline_id: &str,
    candidate_id: &str,
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    critical_pct: f64,
    requested_metrics: &[String],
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

    let selected_metrics = resolve_metric_selection(&baseline.metadata, requested_metrics)?;
    let mut unique_metrics = std::collections::HashSet::new();
    for metric in &selected_metrics {
        if config::MetricId::parse(metric).is_none() {
            return Err(format!(
                "unsupported metric ID {metric:?}; use a qualified ID such as frame.total_ns"
            ));
        }
        if !unique_metrics.insert(metric) {
            return Err(format!("metric {metric:?} was selected more than once"));
        }
        let baseline_values = metric_values(&store, baseline_id, metric)?;
        let candidate_values = metric_values(&store, candidate_id, metric)?;
        if baseline_values.is_empty() || candidate_values.is_empty() {
            return Err(format!(
                "selected metric {metric:?} is missing from {} or {}",
                if baseline_values.is_empty() {
                    baseline_id
                } else {
                    "baseline"
                },
                if candidate_values.is_empty() {
                    candidate_id
                } else {
                    "candidate"
                },
            ));
        }
    }
    for metric in selected_metrics
        .iter()
        .filter(|metric| metric.starts_with("frame."))
    {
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
        if !selected_metrics.contains(name) {
            continue;
        }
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
    if fail_on_regression {
        let critical = critical_regression_metrics(
            &store,
            baseline_id,
            candidate_id,
            &selected_metrics,
            critical_pct,
        )?;
        if !critical.is_empty() {
            return Err(format!(
                "critical regression threshold exceeded for {}",
                critical.join(", ")
            ));
        }
    }
    Ok(())
}

fn critical_regression_metrics(
    store: &BenchStore,
    baseline_id: &str,
    candidate_id: &str,
    metrics: &[String],
    critical_pct: f64,
) -> Result<Vec<String>, String> {
    let mut critical = Vec::new();
    for metric in metrics {
        let baseline = metric_values(store, baseline_id, metric)?;
        let candidate = metric_values(store, candidate_id, metric)?;
        if baseline.is_empty() || candidate.is_empty() {
            return Err(format!("selected metric {metric:?} is unavailable"));
        }
        let baseline_p50 = distribution(&baseline).p50;
        let candidate_p50 = distribution(&candidate).p50;
        if is_critical_cost_regression(baseline_p50, candidate_p50, critical_pct) {
            critical.push(metric.clone());
        }
    }
    Ok(critical)
}

fn is_critical_cost_regression(baseline: f64, candidate: f64, critical_pct: f64) -> bool {
    baseline > 0.0
        && candidate.is_finite()
        && (candidate - baseline) / baseline * 100.0 > critical_pct
}

fn resolve_metric_selection(
    metadata: &serde_json::Value,
    requested: &[String],
) -> Result<Vec<String>, String> {
    let mut metrics = if requested.is_empty() {
        metadata["demanded_metrics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    } else {
        requested.to_vec()
    };
    if requested.is_empty() {
        for marker in metadata["demanded_markers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(|marker| format!("marker.{marker}"))
        {
            if !metrics.contains(&marker) {
                metrics.push(marker);
            }
        }
    }
    if metrics.is_empty() {
        metrics.extend(
            [
                "frame.total_ns",
                "frame.reactivity_ns",
                "frame.layout_ns",
                "frame.spatial_ns",
                "frame.compile_ns",
                "frame.raster_ns",
                "frame.present_ns",
                "frame.present_interval_ns",
            ]
            .into_iter()
            .map(str::to_owned),
        );
    }
    let mut seen = std::collections::HashSet::new();
    for metric in &metrics {
        if config::MetricId::parse(metric).is_none() {
            return Err(format!(
                "unsupported metric ID {metric:?}; use a qualified ID such as frame.total_ns"
            ));
        }
        if !seen.insert(metric) {
            return Err(format!("metric {metric:?} was selected more than once"));
        }
    }
    Ok(metrics)
}

fn compare_matrix(
    store_root: &std::path::Path,
    baseline_id: &str,
    candidate_ids: &[String],
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    critical_pct: f64,
    requested_metrics: &[String],
) -> Result<(), String> {
    validate_noise_floor(noise_floor_percent)?;
    if candidate_ids.len() < 2 {
        return Err("candidate matrix requires at least two candidate runs".into());
    }
    validate_run_quiet(store_root, baseline_id)?;
    let mut seen_runs = std::collections::HashSet::from([baseline_id]);
    for candidate_id in candidate_ids {
        if !seen_runs.insert(candidate_id.as_str()) {
            return Err(format!(
                "run {candidate_id:?} appears more than once in matrix"
            ));
        }
        validate_run_quiet(store_root, candidate_id)?;
    }
    let store = BenchStore::open(store_root)?;
    let baseline = load_run(&store, baseline_id)?;
    let metrics = resolve_metric_selection(&baseline.metadata, requested_metrics)?;
    let mut candidates = Vec::with_capacity(candidate_ids.len());
    for candidate_id in candidate_ids {
        let candidate = load_run(&store, candidate_id)?;
        let mismatches = comparison_compatibility_mismatches(
            &store,
            baseline_id,
            candidate_id,
            &baseline,
            &candidate,
        )?;
        let dirty =
            baseline.metadata["dirty_tree"] == true || candidate.metadata["dirty_tree"] == true;
        if (!mismatches.is_empty() || dirty) && !exploratory {
            let mut reasons = mismatches;
            if dirty {
                reasons.push("dirty tree");
            }
            return Err(format!(
                "incompatible runs for candidate {candidate_id:?} ({}); pass --exploratory to compare anyway",
                reasons.join(", ")
            ));
        }
        if exploratory {
            let mut reasons = mismatches;
            if dirty {
                reasons.push("dirty tree");
            }
            if !reasons.is_empty() {
                eprintln!(
                    "candidate {candidate_id}: exploratory comparison ({})",
                    reasons.join(", ")
                );
            }
        }
        let mut metric_distributions = BTreeMap::new();
        for metric in &metrics {
            let values = metric_values(&store, candidate_id, metric)?;
            if values.is_empty() {
                return Err(format!(
                    "selected metric {metric:?} is missing from run {candidate_id:?}"
                ));
            }
            metric_distributions.insert(metric.clone(), distribution(&values));
        }
        candidates.push((candidate_id.as_str(), metric_distributions));
    }
    let mut baseline_distributions = BTreeMap::new();
    for metric in &metrics {
        let values = metric_values(&store, baseline_id, metric)?;
        if values.is_empty() {
            return Err(format!(
                "selected metric {metric:?} is missing from baseline {baseline_id:?}"
            ));
        }
        baseline_distributions.insert(metric.clone(), distribution(&values));
    }

    print!(
        "{}",
        format_comparison_matrix(
            baseline_id,
            &metrics,
            &baseline_distributions,
            &candidates,
            noise_floor_percent,
        )
    );
    if fail_on_regression {
        let critical: Vec<_> = metrics
            .iter()
            .flat_map(|metric| {
                let base = baseline_distributions[metric].p50;
                candidates.iter().filter_map(move |(candidate_id, values)| {
                    let candidate = values[metric].p50;
                    is_critical_cost_regression(base, candidate, critical_pct)
                        .then(|| format!("{candidate_id}:{metric}"))
                })
            })
            .collect();
        if !critical.is_empty() {
            return Err(format!(
                "critical regression threshold exceeded for {}",
                critical.join(", ")
            ));
        }
    }
    Ok(())
}

fn format_comparison_matrix(
    baseline_id: &str,
    metrics: &[String],
    baseline: &BTreeMap<String, Distribution>,
    candidates: &[(&str, BTreeMap<String, Distribution>)],
    noise_floor_percent: f64,
) -> String {
    let mut output = format!(
        "Candidate comparison matrix (p50; Δ vs baseline; noise floor {noise_floor_percent:.2}%)\n"
    );
    use std::fmt::Write as _;
    let _ = write!(output, "metric | {baseline_id}");
    for (candidate_id, _) in candidates {
        let _ = write!(output, " | {candidate_id}");
    }
    output.push('\n');
    for metric in metrics {
        let base = baseline[metric].p50;
        let _ = write!(output, "{metric} | {base:.2}");
        for (_, candidate_metrics) in candidates {
            let value = candidate_metrics[metric].p50;
            let delta = value - base;
            if base == 0.0 {
                let _ = write!(output, " | {value:.2} (Δ {delta:+.2}; % n/a)");
            } else {
                let percent = delta / base * 100.0;
                let floor_annotation = if percent.abs() < noise_floor_percent {
                    "; below noise floor"
                } else {
                    ""
                };
                let _ = write!(
                    output,
                    " | {value:.2} (Δ {delta:+.2}; {percent:+.2}%{floor_annotation})"
                );
            }
        }
        output.push('\n');
    }
    output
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
        ("demanded_markers", "semantic marker demand"),
        ("demanded_metrics", "metric demand"),
        ("os", "OS"),
        ("kernel", "kernel"),
        ("arch", "architecture"),
        ("cpu_model", "CPU model"),
        ("logical_cpu_count", "logical CPU count"),
        ("memory_total_bytes", "memory"),
        ("target_triple", "target triple"),
        ("rustc", "Rust toolchain"),
        ("cargo_version", "Cargo toolchain"),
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
        ("target_parameters", "target workload parameters"),
        ("target_environment", "legacy target environment controls"),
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
    fail_on_regression: bool,
    critical_pct: f64,
    requested_metrics: &[String],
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
    let baseline_metadata = load_run(&store, &baseline[&baseline_indices[0]])?.metadata;
    let mut selected_metrics = if requested_metrics.is_empty() {
        let mut metrics = baseline_metadata["demanded_metrics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        for marker in baseline_metadata["demanded_markers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(|marker| format!("marker.{marker}"))
        {
            if !metrics.contains(&marker) {
                metrics.push(marker);
            }
        }
        metrics
    } else {
        requested_metrics.to_vec()
    };
    if selected_metrics.is_empty() {
        selected_metrics = [
            "frame.total_ns",
            "frame.reactivity_ns",
            "frame.layout_ns",
            "frame.spatial_ns",
            "frame.compile_ns",
            "frame.raster_ns",
            "frame.present_ns",
            "frame.present_interval_ns",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
    }
    let mut selected_set = std::collections::HashSet::new();
    for metric in &selected_metrics {
        if config::MetricId::parse(metric).is_none() {
            return Err(format!(
                "unsupported metric ID {metric:?}; use a qualified ID such as frame.total_ns"
            ));
        }
        if !selected_set.insert(metric) {
            return Err(format!("metric {metric:?} was selected more than once"));
        }
        for (repetition, baseline_id) in &baseline {
            let candidate_id = &candidate[repetition];
            if metric_values(&store, baseline_id, metric)?.is_empty()
                || metric_values(&store, candidate_id, metric)?.is_empty()
            {
                return Err(format!(
                    "selected metric {metric:?} is missing from repetition {repetition}"
                ));
            }
        }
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

    for metric in selected_metrics
        .iter()
        .filter(|metric| metric.starts_with("frame."))
    {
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
            if !selected_metrics.contains(name) {
                continue;
            }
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
    if fail_on_regression {
        let mut critical = Vec::new();
        for metric in &selected_metrics {
            let mut baseline_medians = Vec::with_capacity(baseline_indices.len());
            let mut candidate_medians = Vec::with_capacity(candidate_indices.len());
            for repetition in &baseline_indices {
                baseline_medians
                    .push(distribution(&metric_values(&store, &baseline[repetition], metric)?).p50);
                candidate_medians.push(
                    distribution(&metric_values(&store, &candidate[repetition], metric)?).p50,
                );
            }
            let baseline_p50 = distribution(&baseline_medians).p50;
            let candidate_p50 = distribution(&candidate_medians).p50;
            if is_critical_cost_regression(baseline_p50, candidate_p50, critical_pct) {
                critical.push(metric.clone());
            }
        }
        if !critical.is_empty() {
            return Err(format!(
                "critical regression threshold exceeded for {}",
                critical.join(", ")
            ));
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
    fail_on_regression: bool,
    critical_pct: f64,
    requested_metrics: &[String],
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
    if current_target.kind != TargetKind::App {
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
    let reference_manifest = load_manifest(&reference_source)
        .map_err(|error| format!("invalid reference manifest: {error}"))?;
    let (reference_target, reference_scenario) = find_scenario(&reference_manifest, scenario_id)?;
    if reference_target.kind != TargetKind::App {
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
            let reference_run = runner::record_scenario(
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
            let candidate_run = runner::record_scenario(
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
                fail_on_regression,
                critical_pct,
                requested_metrics,
            )?;
        } else {
            for (reference_run, candidate_run) in reference_runs.iter().zip(&candidate_runs) {
                compare_runs_selected(
                    &store_root,
                    reference_run,
                    candidate_run,
                    exploratory,
                    noise_floor_percent,
                    fail_on_regression,
                    critical_pct,
                    requested_metrics,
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
    let scenario = manifest
        .scenarios
        .iter()
        .find(|scenario| scenario.id == scenario_id)
        .ok_or_else(|| format!("unknown scenario ID {scenario_id:?}"))?;
    let target = manifest
        .targets
        .iter()
        .find(|target| target.id == scenario.target)
        .ok_or_else(|| {
            format!(
                "scenario {:?} references unknown target {:?}",
                scenario.id, scenario.target
            )
        })?;
    Ok((target, scenario))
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
    if config::MetricId::parse(metric).is_none() {
        return Err(format!(
            "unsupported metric ID {metric:?}; use a qualified ID such as frame.total_ns"
        ));
    }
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
                "target_parameters",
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
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    if summary["action_samples"].is_object() {
        let durations = serde_json::from_value(summary["action_samples"].clone())
            .map_err(|error| format!("invalid action sample summary: {error}"))?;
        let present = serde_json::from_value(summary["action_present_samples"].clone())
            .map_err(|error| format!("invalid action-present sample summary: {error}"))?;
        return Ok((durations, present));
    }
    let mut durations = BTreeMap::<String, Vec<f64>>::new();
    let mut present_latencies = BTreeMap::<String, Vec<f64>>::new();
    let mut starts = BTreeMap::<u64, (String, u64, u64)>::new();
    let mut pending_present = Vec::<(String, u64, u64)>::new();
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            match event.kind.as_str() {
                "action_start" => {
                    if let Some(BenchValue::U64(sequence)) = event.value {
                        starts.insert(sequence, (event.name, event.elapsed_ns, event.frame_id));
                    }
                }
                "action_end" => {
                    let sequence = match event.value {
                        Some(BenchValue::U64(sequence)) => Some(sequence),
                        _ => None,
                    };
                    if let Some((name, started_ns, _)) =
                        sequence.and_then(|sequence| starts.remove(&sequence))
                    {
                        if event.elapsed_ns >= started_ns {
                            durations
                                .entry(name.clone())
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
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    if let Some(series) = summary["treatment_action_samples"].as_array() {
        let mut samples = TreatmentActionSamples::new();
        for item in series {
            let retained: TreatmentActionSeries = serde_json::from_value(item.clone())
                .map_err(|error| format!("invalid treatment action series: {error}"))?;
            samples.insert(
                (retained.treatment, retained.value, retained.action),
                retained.samples,
            );
        }
        return Ok(samples);
    }
    let mut samples = TreatmentActionSamples::new();
    let mut active_treatment: Option<(String, String)> = None;
    let mut action_starts = BTreeMap::<u64, (String, u64, Option<(String, String)>)>::new();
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
                    if let Some(BenchValue::U64(sequence)) = event.value {
                        action_starts.insert(
                            sequence,
                            (event.name, event.elapsed_ns, active_treatment.clone()),
                        );
                    }
                }
                "action_end" => {
                    let sequence = match event.value {
                        Some(BenchValue::U64(sequence)) => Some(sequence),
                        _ => None,
                    };
                    if let Some((name, started_ns, treatment)) =
                        sequence.and_then(|sequence| action_starts.remove(&sequence))
                    {
                        if let (Some((treatment_name, treatment_value)), true) =
                            (treatment, event.elapsed_ns >= started_ns)
                        {
                            samples
                                .entry((treatment_name, treatment_value, name))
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
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    if let Some(metadata) = summary["metadata"].as_object() {
        let mut values = BTreeMap::new();
        for (name, value) in metadata {
            if !name.starts_with("backend_") {
                continue;
            }
            let value = serde_json::from_value(value.clone())
                .map_err(|error| format!("invalid stored metadata {name:?}: {error}"))?;
            values.insert(name.clone(), value);
        }
        return Ok(values);
    }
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
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    if let Some(timeseries) = summary["timeseries"].as_object() {
        let mut counters = BTreeMap::new();
        for (metric, points) in timeseries {
            if !metric.starts_with("marker.") {
                continue;
            }
            let values = points
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|point| point["value"].as_f64())
                .collect::<Vec<_>>();
            counters.insert(metric.clone(), values);
        }
        return Ok(counters);
    }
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
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    let metric = if metric.starts_with("frame.") || metric.starts_with("marker.") {
        metric.to_owned()
    } else {
        format!("frame.{metric}")
    };
    if let Some(points) = summary["timeseries"][&metric].as_array() {
        return Ok(points
            .iter()
            .filter_map(|point| point["value"].as_f64())
            .collect());
    }
    if metric.starts_with("marker.") {
        let mut values = Vec::new();
        store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
            for event in chunk {
                if event.kind == "counter" && event.name == metric {
                    if let Some(value) = numeric_event_value(event.value.as_ref()) {
                        values.push(value);
                    }
                }
            }
            Ok(())
        })?;
        return Ok(values);
    }
    let field = metric.strip_prefix("frame.").unwrap_or(&metric);
    let mut values = Vec::new();
    store.for_each_frame_chunk::<FrameRecord>(run_id, |chunk| {
        for frame in chunk {
            let value = match field {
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

fn collect_frame_samples(frame: &FrameRecord, samples: &mut BTreeMap<&'static str, Vec<f64>>) {
    macro_rules! collect {
        ($field:ident) => {
            samples
                .entry(stringify!($field))
                .or_default()
                .push(frame.$field as f64);
        };
    }
    collect!(total_ns);
    collect!(reactivity_ns);
    collect!(layout_ns);
    collect!(spatial_ns);
    collect!(compile_ns);
    collect!(raster_ns);
    collect!(present_ns);
    collect!(layout_nodes);
    collect!(damage_rects);
    collect!(chunks);
    collect!(commands);
    collect!(cached_chunks);
    collect!(layers);
    collect!(material_draws);
    if let Some(value) = frame.present_interval_ns {
        samples
            .entry("present_interval_ns")
            .or_default()
            .push(value as f64);
    }
    macro_rules! collect_optional {
        ($field:ident) => {
            if let Some(value) = frame.$field {
                samples
                    .entry(stringify!($field))
                    .or_default()
                    .push(value as f64);
            }
        };
    }
    collect_optional!(renderer_uploaded_bytes);
    collect_optional!(renderer_chunk_cache_hits);
    collect_optional!(renderer_chunk_cache_misses);
    collect_optional!(renderer_scene_ops);
    collect_optional!(renderer_rect_vertices);
    collect_optional!(renderer_glyph_vertices);
    collect_optional!(renderer_image_vertices);
}

fn validate_frame_summary_samples(
    stored: &serde_json::Value,
    samples: &BTreeMap<&'static str, Vec<f64>>,
    qualified: bool,
) -> Result<(), String> {
    let samples: BTreeMap<String, Vec<f64>> = samples
        .iter()
        .map(|(name, values)| {
            (
                if qualified {
                    format!("frame.{name}")
                } else {
                    (*name).to_owned()
                },
                values.clone(),
            )
        })
        .collect();
    validate_named_summary_samples(stored, &samples, "frame metrics")
}

fn validate_named_summary_samples(
    stored: &serde_json::Value,
    samples: &BTreeMap<String, Vec<f64>>,
    section: &str,
) -> Result<(), String> {
    let stored_metrics = stored
        .as_object()
        .ok_or_else(|| format!("run summary has no {section} object"))?;
    if stored_metrics.len() != samples.len() {
        return Err(format!(
            "run summary {section} has {} entries; raw records recompute {}",
            stored_metrics.len(),
            samples.len()
        ));
    }
    for (name, values) in samples {
        let expected = distribution(values);
        let actual = stored_metrics
            .get(name)
            .ok_or_else(|| format!("run summary {section} is missing {name:?}"))?;
        if actual["count"].as_u64() != Some(values.len() as u64) {
            return Err(format!(
                "run summary {section} entry {name:?} count does not match raw records"
            ));
        }
        for (field, expected_value) in [
            ("mean", expected.mean),
            ("min", expected.min),
            ("p50", expected.p50),
            ("p90", expected.p90),
            ("p95", expected.p95),
            ("p99", expected.p99),
            ("max", expected.max),
        ] {
            let actual_value = actual[field]
                .as_f64()
                .ok_or_else(|| format!("run summary metric {name:?} has no {field}"))?;
            let tolerance = expected_value.abs().max(1.0) * f64::EPSILON * 4.0;
            if (actual_value - expected_value).abs() > tolerance {
                return Err(format!(
                    "run summary {section} entry {name:?} {field}={actual_value} does not match raw-record value {expected_value}"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
fn frame_summary_json(samples: &BTreeMap<&'static str, Vec<f64>>) -> serde_json::Value {
    let metrics: serde_json::Map<_, _> = samples
        .iter()
        .map(|(name, values)| {
            let distribution = distribution(values);
            (
                format!("frame.{name}"),
                serde_json::json!({
                    "count": values.len(),
                    "mean": distribution.mean,
                    "min": distribution.min,
                    "p50": distribution.p50,
                    "p90": distribution.p90,
                    "p95": distribution.p95,
                    "p99": distribution.p99,
                    "max": distribution.max
                }),
            )
        })
        .collect();
    serde_json::Value::Object(metrics)
}

#[cfg(test)]
fn named_summary_json(samples: &BTreeMap<String, Vec<f64>>) -> serde_json::Value {
    let entries: serde_json::Map<_, _> = samples
        .iter()
        .map(|(name, values)| {
            let distribution = distribution(values);
            (
                name.clone(),
                serde_json::json!({
                    "count": values.len(),
                    "mean": distribution.mean,
                    "min": distribution.min,
                    "p50": distribution.p50,
                    "p90": distribution.p90,
                    "p95": distribution.p95,
                    "p99": distribution.p99,
                    "max": distribution.max
                }),
            )
        })
        .collect();
    serde_json::Value::Object(entries)
}

fn validate_run(store_root: &std::path::Path, run_id: &str) -> Result<(), String> {
    validate_run_with_output(store_root, run_id, true)
}

fn validate_run_quiet(store_root: &std::path::Path, run_id: &str) -> Result<(), String> {
    validate_run_with_output(store_root, run_id, false)
}

fn validate_run_with_output(
    store_root: &std::path::Path,
    run_id: &str,
    print_success: bool,
) -> Result<(), String> {
    let store = BenchStore::open(store_root)?;
    if store.status(run_id)? != "complete" {
        return Err(format!("run {run_id:?} is not marked complete"));
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.metadata(run_id)?).map_err(|error| error.to_string())?;
    if metadata["timeseries"].is_array() {
        return validate_summary_only_run(&store, run_id, &metadata, print_success);
    }
    if !matches!(metadata["schema_version"].as_u64(), Some(1 | 2 | 3)) {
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
    let demanded_markers = if metadata["schema_version"].as_u64() == Some(3) {
        validate_metadata_name_list(&metadata["demanded_markers"], "demanded_markers")?
    } else {
        std::collections::HashSet::new()
    };
    let demanded_metrics = if metadata["schema_version"].as_u64() == Some(3) {
        validate_metadata_name_list(&metadata["demanded_metrics"], "demanded_metrics")?
    } else {
        std::collections::HashSet::new()
    };
    let scenario_size = metadata["scenario_size"].as_u64();
    let size_metadata = metadata["size_metadata"].as_str();
    if scenario_size.is_some() != size_metadata.is_some() {
        return Err(
            "run metadata must declare both scenario_size and size_metadata, or neither".into(),
        );
    }
    let mut observed_metadata = std::collections::HashSet::new();
    let mut observed_values = BTreeMap::<String, BenchValue>::new();
    let mut marker_status = BTreeMap::<String, String>::new();
    let mut semantic_metric_samples = BTreeMap::<String, Vec<f64>>::new();
    let mut semantic_metric_frame_ids = BTreeMap::<String, std::collections::BTreeSet<u64>>::new();
    let mut observed_milestones = std::collections::HashSet::new();
    let mut last_milestone_rank = None::<u8>;
    let mut milestone_samples = BTreeMap::<String, (u64, String)>::new();

    let mut frame_count = 0usize;
    let mut previous_frame_id = None;
    let mut sampled_frame_ids = std::collections::BTreeSet::new();
    let mut frame_samples = BTreeMap::<&'static str, Vec<f64>>::new();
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
            sampled_frame_ids.insert(frame_id);
            frame_count += 1;
            collect_frame_samples(&frame, &mut frame_samples);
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
    let mut active_actions = BTreeMap::<u64, String>::new();
    let typed_action_tokens = metadata["schema_version"].as_u64() == Some(3);
    let mut next_legacy_action_id = 0_u64;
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
                    let sequence = match event.value.as_ref() {
                        Some(BenchValue::U64(sequence)) => *sequence,
                        _ if !typed_action_tokens => {
                            next_legacy_action_id += 1;
                            next_legacy_action_id
                        }
                        _ => {
                            return Err(format!(
                                "action start event {index} has no sequence ID"
                            ))
                        }
                    };
                    if active_actions
                        .insert(sequence, name.to_owned())
                        .is_some()
                    {
                        return Err(format!("action sequence {sequence} has duplicate starts"));
                    }
                }
                "action_end" => {
                    let sequence = match event.value.as_ref() {
                        Some(BenchValue::U64(sequence)) => *sequence,
                        _ if !typed_action_tokens => active_actions
                            .iter()
                            .find_map(|(sequence, start_name)| {
                                (start_name == name).then_some(*sequence)
                            })
                            .ok_or_else(|| {
                                format!(
                                    "action {name:?} ended without a start marker"
                                )
                            })?,
                        _ => {
                            return Err(format!("action end event {index} has no sequence ID"))
                        }
                    };
                    let Some(start_name) = active_actions.remove(&sequence) else {
                        return Err(format!(
                            "action {name:?} sequence {sequence} ended without a start"
                        ));
                    };
                    if start_name != name {
                        return Err(format!(
                            "action sequence {sequence} changed name from {start_name:?} to {name:?}"
                        ));
                    }
                    completed_actions.insert(name.to_owned());
                }
                "frame_present" => {}
                "milestone" => {
                    let rank = match name {
                        "window_appeared" => 0,
                        "first_render" => 1,
                        "visual_settled" => 2,
                        _ => return Err(format!("unknown milestone {name:?}")),
                    };
                    if !observed_milestones.insert(name.to_owned()) {
                        return Err(format!("milestone {name:?} was emitted more than once"));
                    }
                    if last_milestone_rank.is_some_and(|last| rank <= last) {
                        return Err(format!("milestone {name:?} is out of order"));
                    }
                    let Some(BenchValue::String(origin)) = event.value.as_ref() else {
                        return Err(format!("milestone {name:?} has no origin"));
                    };
                    if !matches!(origin.as_str(), "client" | "engine" | "backend") {
                        return Err(format!("milestone {name:?} has invalid origin {origin:?}"));
                    }
                    milestone_samples.insert(name.to_owned(), (event.elapsed_ns, origin.clone()));
                    last_milestone_rank = Some(rank);
                }
                "metadata" => {
                    if event.value.is_none() {
                        return Err(format!("metadata event {index} has no typed value"));
                    }
                    observed_metadata.insert(event.name.clone());
                    observed_values.insert(
                        event.name.clone(),
                        event.value.clone().expect("metadata value checked above"),
                    );
                    if let Some(marker) = name.strip_prefix("marker_status.") {
                        let Some(BenchValue::String(status)) = event.value.as_ref() else {
                            return Err(format!(
                                "marker status metadata {name:?} has no string value"
                            ));
                        };
                        if !matches!(status.as_str(), "available" | "unavailable") {
                            return Err(format!(
                                "marker status metadata {name:?} has invalid value {status:?}"
                            ));
                        }
                        if marker_status
                            .insert(marker.to_owned(), status.clone())
                            .is_some()
                        {
                            return Err(format!("duplicate marker status for {marker:?}"));
                        }
                    }
                }
                "counter" => {
                    if !matches!(
                        event.value.as_ref(),
                        Some(BenchValue::I64(_) | BenchValue::U64(_) | BenchValue::F64(_))
                    ) {
                        return Err(format!("counter event {index} has no numeric value"));
                    }
                    if name.starts_with("marker.") && !name.ends_with(".calls") {
                        if let Some(value) = numeric_event_value(event.value.as_ref()) {
                            if !semantic_metric_frame_ids
                                .entry(name.to_owned())
                                .or_default()
                                .insert(event.frame_id)
                            {
                                return Err(format!(
                                    "semantic metric {name:?} has duplicate samples for frame {}",
                                    event.frame_id
                                ));
                            }
                            semantic_metric_samples
                                .entry(name.to_owned())
                                .or_default()
                                .push(value);
                        }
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
    for marker in &demanded_markers {
        match marker_status.get(*marker) {
            Some(status) if status == "available" => {}
            Some(_) => {
                return Err(format!(
                    "demanded semantic marker {marker:?} was unavailable during the run"
                ));
            }
            None => {
                return Err(format!(
                    "run is missing availability status for demanded marker {marker:?}"
                ));
            }
        }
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
            active_actions.into_values().collect::<Vec<_>>().join(", ")
        ));
    }
    if let Some(active) = active_treatment {
        return Err(format!("run has unfinished treatment {active:?}"));
    }

    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    let summary_schema = summary["schema_version"].as_u64();
    if !matches!(summary_schema, Some(1 | 2)) {
        return Err("run summary has an unsupported or missing schema_version".into());
    }
    if metadata["schema_version"].as_u64() == Some(3) && summary_schema != Some(2) {
        return Err("schema-3 run metadata requires a schema-2 semantic summary".into());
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
    validate_frame_summary_samples(
        &summary["metrics"],
        &frame_samples,
        summary_schema == Some(2),
    )?;
    if summary_schema == Some(2) {
        let stored_semantic_metrics = summary["semantic_metrics"]
            .as_object()
            .ok_or("schema-2 run summary has no semantic_metrics object")?;
        if stored_semantic_metrics.len() != semantic_metric_samples.len() {
            return Err(
                "semantic metric summary entries do not match stored counter samples".into(),
            );
        }
        let distributions = stored_semantic_metrics
            .iter()
            .map(|(id, metric)| (id.clone(), metric["distribution"].clone()))
            .collect::<serde_json::Map<_, _>>();
        validate_named_summary_samples(
            &serde_json::Value::Object(distributions),
            &semantic_metric_samples,
            "semantic metrics",
        )?;
        for metric in demanded_metrics
            .iter()
            .filter(|metric| metric.starts_with("marker."))
        {
            let Some(values) = semantic_metric_samples.get(*metric) else {
                return Err(format!(
                    "run is missing demanded semantic metric {metric:?}"
                ));
            };
            if values.len() != frame_count {
                return Err(format!(
                    "semantic metric {metric:?} has {} samples; expected one per frame ({frame_count})",
                    values.len()
                ));
            }
            if semantic_metric_frame_ids.get(*metric) != Some(&sampled_frame_ids) {
                return Err(format!(
                    "semantic metric {metric:?} is not sampled exactly once for every frame"
                ));
            }
            let summary_metric = &stored_semantic_metrics[*metric];
            if summary_metric["unit"] != "ns"
                || summary_metric["direction"] != "lower"
                || summary_metric["capability"] != "host_cpu"
            {
                return Err(format!(
                    "semantic metric {metric:?} has invalid unit/direction/capability metadata"
                ));
            }
        }
        for marker in &demanded_markers {
            if summary["marker_availability"][*marker]["status"] != "available" {
                return Err(format!(
                    "run summary availability for demanded marker {marker:?} is missing or unavailable"
                ));
            }
        }
        let stored_availability = summary["marker_availability"]
            .as_object()
            .ok_or("schema-2 run summary has no marker_availability object")?;
        if stored_availability.len() != marker_status.len() {
            return Err("marker availability summary does not match status events".into());
        }
        for (marker, status) in &marker_status {
            if stored_availability[marker]["status"].as_str() != Some(status) {
                return Err(format!(
                    "marker availability summary for {marker:?} does not match its status event"
                ));
            }
            if status == "unavailable" && stored_availability[marker]["reason"].as_str().is_none() {
                return Err(format!(
                    "unavailable marker {marker:?} has no capability reason"
                ));
            }
        }
        let stored_milestones = summary["milestones"]
            .as_object()
            .ok_or("schema-2 run summary has no milestones object")?;
        if stored_milestones.len() != milestone_samples.len() {
            return Err("milestone summary entries do not match milestone events".into());
        }
        for (name, (elapsed_ns, origin)) in &milestone_samples {
            if stored_milestones[name]["elapsed_ns"].as_u64() != Some(*elapsed_ns)
                || stored_milestones[name]["origin"].as_str() != Some(origin)
            {
                return Err(format!(
                    "milestone summary {name:?} does not match its event"
                ));
            }
        }
        if metadata.get("timeseries").is_some() {
            validate_declared_timeseries(
                &metadata["timeseries"],
                &summary["timeseries"],
                &sampled_frame_ids,
            )?;
        }
    }
    let (action_durations, action_present_latencies) = action_values(&store, run_id)?;
    validate_named_summary_samples(&summary["actions"], &action_durations, "actions")?;
    validate_named_summary_samples(
        &summary["action_to_present"],
        &action_present_latencies,
        "action_to_present",
    )?;
    let dropped = summary["dropped_records"]
        .as_u64()
        .ok_or("summary has no dropped_records counter")?;
    if dropped != 0 {
        return Err(format!("run is incomplete: {dropped} records were dropped"));
    }
    if print_success {
        println!(
            "Valid run {}: {} frames, {} events, commit {}",
            run_id,
            frame_count,
            event_count,
            metadata["git_sha"].as_str().unwrap_or("unknown")
        );
    }
    Ok(())
}

fn validate_summary_only_run(
    store: &BenchStore,
    run_id: &str,
    metadata: &serde_json::Value,
    print_success: bool,
) -> Result<(), String> {
    if metadata["schema_version"].as_u64() != Some(3) {
        return Err("bounded-timeseries retention requires run metadata schema 3".into());
    }
    for field in [
        "target_id",
        "package",
        "git_sha",
        "os",
        "arch",
        "target_triple",
    ] {
        if metadata[field].as_str().is_none() {
            return Err(format!("run metadata has no string field {field:?}"));
        }
    }
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    if summary["schema_version"].as_u64() != Some(2) {
        return Err("bounded-timeseries run requires summary schema 2".into());
    }
    let expected_frames = metadata["sample_frames"]
        .as_u64()
        .filter(|count| *count > 0)
        .ok_or("run metadata has no positive sample_frames count")?;
    if summary["frame_count"].as_u64() != Some(expected_frames) {
        return Err(format!(
            "summary has {} sampled frames; expected {expected_frames}",
            summary["frame_count"]
        ));
    }
    if summary["dropped_records"].as_u64() != Some(0) {
        return Err("run is incomplete: summary reports dropped records".into());
    }
    if summary["incomplete_actions"].as_u64() != Some(0) {
        return Err("run has unfinished action markers".into());
    }
    if summary["active_treatments"]
        .as_array()
        .is_none_or(|treatments| !treatments.is_empty())
    {
        return Err("run has unfinished treatment markers".into());
    }
    let scenarios = validate_metadata_name_list(&metadata["scenarios"], "scenarios")?;
    let started = summary["scenarios_started"]
        .as_array()
        .ok_or("summary has no scenarios_started list")?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect::<std::collections::HashSet<_>>();
    let ended = summary["scenarios_ended"]
        .as_array()
        .ok_or("summary has no scenarios_ended list")?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect::<std::collections::HashSet<_>>();
    if started != scenarios || ended != scenarios {
        return Err("run scenario start/end markers do not match metadata".into());
    }
    let required_metadata =
        validate_metadata_name_list(&metadata["required_metadata"], "required_metadata")?;
    for name in required_metadata {
        if summary["metadata"].get(name).is_none() {
            return Err(format!("run is missing required metadata {name:?}"));
        }
    }
    let required_actions =
        validate_metadata_name_list(&metadata["required_actions"], "required_actions")?;
    let action_samples = summary["action_samples"]
        .as_object()
        .ok_or("summary has no bounded action_samples object")?;
    let action_present_samples = summary["action_present_samples"]
        .as_object()
        .ok_or("summary has no bounded action_present_samples object")?;
    let treatment_samples = summary["treatment_action_samples"]
        .as_array()
        .ok_or("summary has no bounded treatment_action_samples list")?;
    if treatment_samples.iter().any(|series| {
        series["samples"].as_array().is_none_or(|samples| {
            samples.len() as u64 > expected_frames
                || samples
                    .iter()
                    .any(|sample| sample.as_f64().is_none_or(|value| !value.is_finite()))
        })
    }) {
        return Err("treatment action samples exceed their retention bound".into());
    }
    let required_action_names: std::collections::HashSet<_> =
        required_actions.iter().copied().collect();
    if action_samples
        .keys()
        .any(|action| !required_action_names.contains(action.as_str()))
        || action_present_samples
            .keys()
            .any(|action| !required_action_names.contains(action.as_str()))
    {
        return Err("summary contains undeclared action timeseries".into());
    }
    for (action, samples) in action_samples {
        let samples = samples
            .as_array()
            .ok_or_else(|| format!("action {action:?} samples are not an array"))?;
        if samples.len() as u64 > expected_frames
            || samples
                .iter()
                .any(|sample| sample.as_f64().is_none_or(|value| !value.is_finite()))
        {
            return Err(format!(
                "action {action:?} samples exceed their retention bound"
            ));
        }
        if summary["actions"][action]["count"].as_u64() != Some(samples.len() as u64) {
            return Err(format!(
                "action {action:?} distribution does not match retained samples"
            ));
        }
    }
    for (action, samples) in action_present_samples {
        let samples = samples
            .as_array()
            .ok_or_else(|| format!("action-to-present {action:?} samples are not an array"))?;
        if samples.len() as u64 > expected_frames
            || samples
                .iter()
                .any(|sample| sample.as_f64().is_none_or(|value| !value.is_finite()))
        {
            return Err(format!(
                "action-to-present {action:?} samples exceed their retention bound"
            ));
        }
    }
    for action in required_actions {
        if summary["actions"].get(action).is_none() {
            return Err(format!("run is missing required action {action:?}"));
        }
        let values = action_samples
            .get(action)
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("run has no bounded samples for required action {action:?}"))?;
        if values.is_empty() || values.len() as u64 > expected_frames {
            return Err(format!(
                "required action {action:?} has invalid sample count {}",
                values.len()
            ));
        }
        debug_assert_eq!(
            summary["actions"][action]["count"].as_u64(),
            Some(values.len() as u64)
        );
    }
    let demanded_markers =
        validate_metadata_name_list(&metadata["demanded_markers"], "demanded_markers")?;
    for marker in demanded_markers {
        if summary["marker_availability"][marker]["status"] != "available" {
            return Err(format!("run has unavailable demanded marker {marker:?}"));
        }
        let metric_id = format!("marker.{marker}");
        let Some(metric) = summary["semantic_metrics"].get(&metric_id) else {
            return Err(format!("run is missing demanded marker samples {marker:?}"));
        };
        if metric["distribution"]["count"].as_u64() != Some(expected_frames) {
            return Err(format!(
                "demanded marker {marker:?} has incomplete per-frame distribution samples"
            ));
        }
    }
    let demanded_metrics =
        validate_metadata_name_list(&metadata["demanded_metrics"], "demanded_metrics")?;
    for metric in demanded_metrics {
        let section = if metric.starts_with("marker.") {
            "semantic_metrics"
        } else {
            "metrics"
        };
        if summary[section].get(metric).is_none() {
            return Err(format!("run is missing demanded metric {metric:?}"));
        }
    }
    let declared_timeseries: std::collections::HashSet<_> = metadata["timeseries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|declaration| declaration["metric"].as_str())
        .collect();
    let mut required_timeseries: std::collections::HashSet<String> = metadata["demanded_metrics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect();
    required_timeseries.extend(
        metadata["demanded_markers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(|marker| format!("marker.{marker}")),
    );
    for metric in required_timeseries {
        if !declared_timeseries.contains(metric.as_str()) {
            return Err(format!(
                "demanded metric {metric:?} has no retained timeseries declaration"
            ));
        }
    }
    let sampled_frame_ids: std::collections::BTreeSet<u64> = (1..=expected_frames).collect();
    validate_declared_timeseries(
        &metadata["timeseries"],
        &summary["timeseries"],
        &sampled_frame_ids,
    )?;
    if let Some(size) = metadata["scenario_size"].as_u64() {
        let field = metadata["size_metadata"]
            .as_str()
            .ok_or("run metadata size_metadata is missing")?;
        let actual = summary["metadata"]
            .get(field)
            .and_then(|value| serde_json::from_value::<BenchValue>(value.clone()).ok())
            .and_then(|value| match value {
                BenchValue::U64(value) => Some(value),
                _ => None,
            })
            .ok_or_else(|| format!("run is missing numeric size metadata {field:?}"))?;
        if actual != size {
            return Err(format!(
                "size metadata {field:?} is {actual}; expected scenario size {size}"
            ));
        }
    }
    if print_success {
        println!(
            "Valid run {run_id}: {expected_frames} frames, {} events summarized, commit {}",
            summary["event_count"].as_u64().unwrap_or(0),
            metadata["git_sha"].as_str().unwrap_or("unknown")
        );
    }
    Ok(())
}

fn validate_declared_timeseries(
    declarations: &serde_json::Value,
    stored: &serde_json::Value,
    sampled_frame_ids: &std::collections::BTreeSet<u64>,
) -> Result<(), String> {
    let declarations = declarations
        .as_array()
        .ok_or("run metadata timeseries must be an array")?;
    let stored = stored
        .as_object()
        .ok_or("run summary has no timeseries object")?;
    if stored.len() != declarations.len() {
        return Err("stored timeseries do not match declarations".into());
    }
    for declaration in declarations {
        let metric = declaration["metric"]
            .as_str()
            .filter(|metric| !metric.is_empty())
            .ok_or("timeseries declaration has no metric ID")?;
        let every_frames = declaration["every_frames"]
            .as_u64()
            .filter(|every| *every > 0)
            .ok_or_else(|| format!("timeseries {metric:?} has invalid every_frames"))?;
        let max_points = declaration["max_points"]
            .as_u64()
            .filter(|max| *max > 0)
            .ok_or_else(|| format!("timeseries {metric:?} has invalid max_points"))?
            as usize;
        let points = stored
            .get(metric)
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("stored timeseries {metric:?} is missing"))?;
        if points.len() > max_points {
            return Err(format!(
                "stored timeseries {metric:?} has {} points, exceeding max_points {max_points}",
                points.len()
            ));
        }
        let expected_count =
            (sampled_frame_ids.len() as u64 / every_frames).min(max_points as u64) as usize;
        if points.len() != expected_count {
            return Err(format!(
                "stored timeseries {metric:?} has {} points; expected {expected_count} for its sampling resolution",
                points.len()
            ));
        }
        let mut previous_frame_id = None;
        for (index, point) in points.iter().enumerate() {
            let frame_id = point["frame_id"]
                .as_u64()
                .ok_or_else(|| format!("timeseries {metric:?} has invalid frame_id"))?;
            let expected_sample_index = (index as u64 + 1) * every_frames;
            if point["sample_index"].as_u64() != Some(expected_sample_index) {
                return Err(format!(
                    "stored timeseries {metric:?} does not match its sampling resolution"
                ));
            }
            if previous_frame_id.is_some_and(|previous| frame_id <= previous) {
                return Err(format!(
                    "stored timeseries {metric:?} has duplicate or out-of-order frame IDs"
                ));
            }
            previous_frame_id = Some(frame_id);
        }
        if points.iter().any(|point| {
            point["value"]
                .as_f64()
                .is_none_or(|value| !value.is_finite())
        }) {
            return Err(format!(
                "stored timeseries {metric:?} has a non-finite value"
            ));
        }
    }
    Ok(())
}

fn numeric_event_value(value: Option<&BenchValue>) -> Option<f64> {
    match value {
        Some(BenchValue::U64(value)) => Some(*value as f64),
        Some(BenchValue::I64(value)) => Some(*value as f64),
        Some(BenchValue::F64(value)) => Some(*value),
        _ => None,
    }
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
    fn summary_only_runs_validate_complete_and_reject_incomplete_status() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-summary-only-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = BenchStore::open(&root).unwrap();
        let metadata = serde_json::json!({
            "schema_version": 3,
            "target_id": "demo",
            "package": "demo",
            "git_sha": "abc",
            "os": "linux",
            "arch": "x86_64",
            "target_triple": "x86_64-unknown-linux-gnu",
            "sample_frames": 1,
            "scenarios": ["demo.run"],
            "required_metadata": [],
            "required_actions": [],
            "demanded_markers": ["text_cache"],
            "demanded_metrics": ["frame.total_ns"],
            "timeseries": [
                {"metric": "frame.total_ns", "every_frames": 1, "max_points": 1},
                {"metric": "marker.text_cache", "every_frames": 1, "max_points": 1}
            ]
        });
        let summary = serde_json::json!({
            "schema_version": 2,
            "dropped_records": 0,
            "frame_count": 1,
            "event_count": 2,
            "metrics": {"frame.total_ns": {"count": 1}},
            "actions": {},
            "action_to_present": {},
            "action_samples": {},
            "action_present_samples": {},
            "semantic_metrics": {"marker.text_cache": {"distribution": {"count": 1}}},
            "marker_availability": {"text_cache": {"status": "available"}},
            "milestones": {},
            "timeseries": {
                "frame.total_ns": [{"sample_index": 1, "frame_id": 12, "value": 100.0}],
                "marker.text_cache": [{"sample_index": 1, "frame_id": 12, "value": 5.0}]
            },
            "metadata": {},
            "scenarios_started": ["demo.run"],
            "scenarios_ended": ["demo.run"],
            "incomplete_actions": 0,
            "active_treatments": [],
            "treatment_action_samples": []
        });
        store.ensure_run("summary-complete").unwrap();
        store
            .put_metadata("summary-complete", &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        store
            .finish_run(
                "summary-complete",
                &serde_json::to_vec(&summary).unwrap(),
                0,
            )
            .unwrap();
        drop(store);
        assert!(validate_run(&root, "summary-complete").is_ok());

        let store = BenchStore::open(&root).unwrap();
        store.ensure_run("summary-incomplete").unwrap();
        store
            .put_metadata(
                "summary-incomplete",
                &serde_json::to_vec(&metadata).unwrap(),
            )
            .unwrap();
        let mut incomplete = summary;
        incomplete["dropped_records"] = serde_json::json!(1);
        store
            .finish_run(
                "summary-incomplete",
                &serde_json::to_vec(&incomplete).unwrap(),
                1,
            )
            .unwrap();
        drop(store);
        assert!(validate_run(&root, "summary-incomplete")
            .unwrap_err()
            .contains("not marked complete"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn report_marker_zeros_are_values_but_missing_custom_counters_stay_missing() {
        let runs = vec![(
            "run".to_owned(),
            vec![
                FrameRecord {
                    frame_id: 1,
                    total_ns: 100,
                    ..FrameRecord::default()
                },
                FrameRecord {
                    frame_id: 2,
                    total_ns: 200,
                    ..FrameRecord::default()
                },
            ],
            vec![
                EventRecord {
                    elapsed_ns: 0,
                    frame_id: 1,
                    kind: "counter".into(),
                    name: "marker.text_cache".into(),
                    value: Some(BenchValue::U64(20)),
                },
                EventRecord {
                    elapsed_ns: 0,
                    frame_id: 2,
                    kind: "counter".into(),
                    name: "marker.text_cache".into(),
                    value: Some(BenchValue::U64(0)),
                },
                EventRecord {
                    elapsed_ns: 0,
                    frame_id: 1,
                    kind: "counter".into(),
                    name: "custom.work_ns".into(),
                    value: Some(BenchValue::U64(20)),
                },
            ],
        )];
        let (marker_values, marker_shares) = report_metric_values("marker.text_cache", &runs);
        assert_eq!(marker_values, [20.0, 0.0]);
        assert_eq!(marker_shares, [20.0, 0.0]);
        let (custom_values, custom_shares) = report_metric_values("custom.work_ns", &runs);
        assert_eq!(custom_values, [20.0]);
        assert_eq!(custom_shares, [20.0]);
    }

    #[test]
    fn target_parameters_use_typed_values_and_canonical_names() {
        let valid = BTreeMap::from([
            (
                "scroll_mode".into(),
                config::ParameterValue::String("virtual".into()),
            ),
            ("step_px".into(), config::ParameterValue::U64(2)),
            ("enabled".into(), config::ParameterValue::Bool(true)),
        ]);
        assert!(config::validate_target_parameters(&valid).is_ok());
        assert!(config::validate_target_parameters(&BTreeMap::from([(
            "bad-name".into(),
            config::ParameterValue::String("x".into())
        )]))
        .is_err());
        assert!(config::validate_target_parameters(&BTreeMap::from([(
            "not_finite".into(),
            config::ParameterValue::F64(f64::NAN)
        )]))
        .is_err());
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
            "schema_version": 3,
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
            "required_actions": ["scroll"],
            "demanded_markers": ["text_cache"],
            "demanded_metrics": ["marker.text_cache"]
        });
        store.ensure_run("test-run").unwrap();
        store
            .put_metadata("test-run", &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        let mut frame = FrameRecord::default();
        frame.frame_id = 1;
        let mut frame_samples = BTreeMap::new();
        collect_frame_samples(&frame, &mut frame_samples);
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
                value: Some(BenchValue::U64(1)),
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
                frame_id: 1,
                kind: "counter".into(),
                name: "marker.text_cache".into(),
                value: Some(BenchValue::U64(0)),
                ..Default::default()
            },
            EventRecord {
                elapsed_ns: 200,
                frame_id: 1,
                kind: "action_end".into(),
                name: "scroll".into(),
                value: Some(BenchValue::U64(1)),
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
            EventRecord {
                kind: "metadata".into(),
                name: "marker_status.text_cache".into(),
                value: Some(BenchValue::String("available".into())),
                ..Default::default()
            },
        ];
        store.write_event_chunk("test-run", 0, &events).unwrap();
        let action_summaries = BTreeMap::from([("scroll".to_owned(), vec![100.0])]);
        store
            .finish_run(
                "test-run",
                &serde_json::to_vec(&serde_json::json!({
                    "schema_version": 2,
                    "dropped_records": 0,
                    "frame_count": 1,
                    "event_count": 11,
                    "metrics": frame_summary_json(&frame_samples),
                    "actions": named_summary_json(&action_summaries),
                    "action_to_present": named_summary_json(&action_summaries),
                    "semantic_metrics": {
                        "marker.text_cache": {
                            "unit": "ns",
                            "direction": "lower",
                            "capability": "host_cpu",
                            "distribution": {
                                "count": 1,
                                "mean": 0.0,
                                "min": 0.0,
                                "p50": 0.0,
                                "p90": 0.0,
                                "p95": 0.0,
                                "p99": 0.0,
                                "max": 0.0
                            }
                        }
                    },
                    "marker_availability": {"text_cache": {"status": "available"}},
                    "milestones": {}
                }))
                .unwrap(),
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
        let mut large_frame_samples = BTreeMap::new();
        collect_frame_samples(&large_frame, &mut large_frame_samples);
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
                &serde_json::to_vec(&serde_json::json!({
                    "schema_version": 2,
                    "dropped_records": 0,
                    "frame_count": 1,
                    "event_count": 11,
                    "metrics": frame_summary_json(&large_frame_samples),
                    "actions": named_summary_json(&action_summaries),
                    "action_to_present": named_summary_json(&action_summaries),
                    "semantic_metrics": {
                        "marker.text_cache": {
                            "unit": "ns",
                            "direction": "lower",
                            "capability": "host_cpu",
                            "distribution": {
                                "count": 1,
                                "mean": 0.0,
                                "min": 0.0,
                                "p50": 0.0,
                                "p90": 0.0,
                                "p95": 0.0,
                                "p99": 0.0,
                                "max": 0.0
                            }
                        }
                    },
                    "marker_availability": {"text_cache": {"status": "available"}},
                    "milestones": {}
                }))
                .unwrap(),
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
        let store = BenchStore::open(&run).unwrap();
        let mut unavailable_marker = events.clone();
        unavailable_marker
            .iter_mut()
            .find(|event| event.name == "marker_status.text_cache")
            .unwrap()
            .value = Some(BenchValue::String("unavailable".into()));
        store
            .write_event_chunk("test-run", 0, &unavailable_marker)
            .unwrap();
        store.flush().unwrap();
        drop(store);
        assert!(validate_run(&run, "test-run")
            .unwrap_err()
            .contains("was unavailable"));
        let store = BenchStore::open(&run).unwrap();
        store.write_event_chunk("test-run", 0, &events).unwrap();
        store.flush().unwrap();
        drop(store);
        let comparison = compare_runs(&run, "test-run", "test-run", false, 5.0);
        assert!(comparison.is_ok(), "{comparison:?}");
        assert!(compare_runs(&run, "test-run", "large-run", false, 5.0)
            .unwrap_err()
            .contains("scenario size"));
        scale_runs(
            &run,
            "logical_rows",
            "frame.total_ns",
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
        assert_eq!(exported["events"].as_array().unwrap().len(), 11);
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
    fn run_cli_is_primary_and_record_remains_a_compatibility_alias() {
        for spelling in ["run", "record"] {
            let cli =
                Cli::try_parse_from(["riode-bench", spelling, "scroll-demo.resize_ramp"]).unwrap();
            assert!(matches!(
                cli.command,
                Command::Run { ref target } if target == "scroll-demo.resize_ramp"
            ));
        }
    }

    #[test]
    fn diff_and_compare_cli_accept_pair_and_candidate_matrix_with_metric_selection() {
        let diff = Cli::try_parse_from(["riode-bench", "diff", "base", "candidate"]).unwrap();
        assert!(matches!(
            diff.command,
            Command::Compare { ref runs, .. } if runs == &["base", "candidate"]
        ));
        let matrix = Cli::try_parse_from([
            "riode-bench",
            "compare",
            "base",
            "candidate-a",
            "candidate-b",
            "--metric",
            "frame.total_ns",
            "--fail-on-regression",
        ])
        .unwrap();
        assert!(matches!(
            matrix.command,
            Command::Compare {
                ref runs,
                ref metrics,
                fail_on_regression: true,
                ..
            }
                if runs == &["base", "candidate-a", "candidate-b"]
                    && metrics == &["frame.total_ns"]
        ));
    }

    #[test]
    fn candidate_matrix_aligns_each_candidate_on_the_same_metric_rows() {
        let metrics = vec!["frame.total_ns".to_owned(), "marker.text_cache".to_owned()];
        let baseline = BTreeMap::from([
            ("frame.total_ns".into(), distribution(&[100.0, 120.0])),
            ("marker.text_cache".into(), distribution(&[20.0, 40.0])),
        ]);
        let candidates = vec![
            (
                "candidate-a",
                BTreeMap::from([
                    ("frame.total_ns".into(), distribution(&[80.0, 100.0])),
                    ("marker.text_cache".into(), distribution(&[20.0, 20.0])),
                ]),
            ),
            (
                "candidate-b",
                BTreeMap::from([
                    ("frame.total_ns".into(), distribution(&[120.0, 140.0])),
                    ("marker.text_cache".into(), distribution(&[40.0, 60.0])),
                ]),
            ),
        ];
        let matrix = format_comparison_matrix("baseline", &metrics, &baseline, &candidates, 5.0);
        assert!(matrix.contains("metric | baseline | candidate-a | candidate-b"));
        assert!(matrix.contains("frame.total_ns | 100.00 | 80.00"));
        assert!(matrix.contains("marker.text_cache | 20.00 | 20.00"));
        assert!(matrix.contains("below noise floor"));
        assert_eq!(matrix.lines().count(), 4);
    }

    #[test]
    fn show_cli_accepts_structured_format() {
        let cli =
            Cli::try_parse_from(["riode-bench", "show", "run-1", "--format", "markdown"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Show {
                ref run,
                format: cli::OutputFormat::Markdown,
            } if run == "run-1"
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
            "--metric",
            "frame.total_ns",
            "--fail-on-regression",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::CompareRepeated {
                baseline,
                candidate,
                metrics,
                fail_on_regression: true,
                ..
            } if baseline == ["b1", "b2", "b3"]
                && candidate == ["c1", "c2", "c3"]
                && metrics == ["frame.total_ns"]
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
    fn analyzer_identifies_injected_phase_delta_across_repetitions() {
        let baseline = vec![vec![1_000.0; 40], vec![1_010.0; 40], vec![990.0; 40]];
        let candidate = vec![vec![1_250.0; 40], vec![1_260.0; 40], vec![1_240.0; 40]];
        let result = paired_run_median_summary("layout_ns", &baseline, &candidate, 5.0).unwrap();
        assert_eq!(result.delta_p50, 250.0);
        assert!(result.ci_low > 0.0);
        assert_eq!(result.assessment, "positive shift; interval excludes zero");
    }

    #[test]
    fn raw_frame_samples_reproduce_and_guard_the_stored_summary() {
        let frames = [
            FrameRecord {
                total_ns: 100,
                layout_ns: 20,
                ..Default::default()
            },
            FrameRecord {
                total_ns: 200,
                layout_ns: 40,
                ..Default::default()
            },
        ];
        let mut samples = BTreeMap::new();
        for frame in &frames {
            collect_frame_samples(frame, &mut samples);
        }
        let summary = frame_summary_json(&samples);
        assert!(validate_frame_summary_samples(&summary, &samples, true).is_ok());
        let legacy_metrics = summary
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, value)| {
                (
                    name.strip_prefix("frame.").unwrap().to_owned(),
                    value.clone(),
                )
            })
            .collect();
        assert!(validate_frame_summary_samples(
            &serde_json::Value::Object(legacy_metrics),
            &samples,
            false,
        )
        .is_ok());
        let mut corrupted = summary;
        corrupted["frame.layout_ns"]["p50"] = serde_json::json!(999);
        assert!(validate_frame_summary_samples(&corrupted, &samples, true)
            .unwrap_err()
            .contains("does not match raw-record"));
        let actions = BTreeMap::from([("scroll".to_owned(), vec![10.0, 20.0, 30.0])]);
        let action_summary = named_summary_json(&actions);
        assert!(validate_named_summary_samples(&action_summary, &actions, "actions").is_ok());
        let mut corrupted_action = action_summary;
        corrupted_action["scroll"]["p95"] = serde_json::json!(1);
        assert!(
            validate_named_summary_samples(&corrupted_action, &actions, "actions")
                .unwrap_err()
                .contains("does not match raw-record")
        );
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
            schema_version: 2,
            thresholds: config::Thresholds {
                noticeable_pct: 2.0,
                critical_pct: 5.0,
            },
            markers: vec![
                config::Marker::TextCache,
                config::Marker::LayoutResolve,
                config::Marker::RasterBatch,
                config::Marker::GpuUpload,
                config::Marker::EventDispatch,
            ],
            metrics: vec![config::MetricDefinition {
                id: config::MetricId::FrameTotalNs,
                unit: "ns".into(),
                aggregation: "distribution".into(),
                direction: "lower".into(),
                source: "frame".into(),
                capability: "host_cpu".into(),
            }],
            reports: Vec::new(),
            targets: vec![Target {
                id: "demo".into(),
                package: "demo".into(),
                kind: TargetKind::App,
                binary: None,
                other_binaries: Vec::new(),
            }],
            scenarios: vec![Scenario {
                id: "demo.scale".into(),
                target: "demo".into(),
                description: "scale".into(),
                warmup_frames: 1,
                sample_frames: 2,
                pacing_hz: 60,
                repetitions: 1,
                timeout_seconds: 600,
                demanded_markers: Vec::new(),
                demanded_metrics: vec![config::MetricId::FrameTotalNs],
                timeseries: vec![config::TimeseriesDeclaration {
                    metric: config::MetricId::FrameTotalNs,
                    every_frames: 1,
                    max_points: 2,
                }],
                required_metadata: vec!["rows".into()],
                required_actions: Vec::new(),
                size_ladder,
                size_metadata: Some("rows".into()),
                resize_ramp: None,
                target_parameters: BTreeMap::new(),
            }],
        };
        assert!(config::validate_manifest(&make_manifest(vec![100, 1_000, 10_000])).is_ok());
        assert!(config::validate_manifest(&make_manifest(vec![100, 100])).is_err());
        assert!(config::validate_manifest(&make_manifest(vec![0, 100])).is_err());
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
    fn critical_regression_boundary_and_zero_baseline_are_explicit() {
        assert!(!is_critical_cost_regression(100.0, 105.0, 5.0));
        assert!(is_critical_cost_regression(100.0, 105.01, 5.0));
        assert!(!is_critical_cost_regression(0.0, 100.0, 5.0));
        assert!(!is_critical_cost_regression(100.0, 95.0, 5.0));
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
        .targets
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
        .targets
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
    for target in &manifest.targets {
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

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("riode-bench: {error}");
            ExitCode::FAILURE
        }
    }
}
