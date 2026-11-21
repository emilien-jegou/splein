//! Named report projections over stored distributions and declared timeseries.

use super::*;
use serde::Serialize;

pub(super) fn run_report(
    store_root: &std::path::Path,
    report: &Report,
    format: cli::OutputFormat,
) -> Result<(), String> {
    let store = BenchStore::open(store_root)?;
    let mut groups = BTreeMap::<String, Vec<(String, Vec<FrameRecord>, Vec<EventRecord>)>>::new();
    let mut excluded = Vec::new();

    for run_id in store.list_runs()? {
        let metadata: serde_json::Value =
            serde_json::from_slice(&store.metadata(&run_id)?).map_err(|e| e.to_string())?;
        if metadata["schema_version"].as_u64() != Some(3) {
            excluded.push((run_id, "unsupported run schema; expected 3".into()));
            continue;
        }
        let scenarios = metadata["scenarios"].as_array();
        let belongs = scenarios.is_some_and(|scenarios| {
            scenarios.iter().any(|value| {
                value
                    .as_str()
                    .is_some_and(|scenario| report.scenarios.iter().any(|id| id == scenario))
            })
        });
        if !belongs {
            continue;
        }
        let status = store.status(&run_id)?;
        if status != "complete" {
            excluded.push((run_id, format!("status={status}")));
            continue;
        }
        if let Err(reason) = super::validate_run_in_store(&store, &run_id, false) {
            excluded.push((run_id, format!("invalid run: {reason}")));
            continue;
        }
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary(&run_id)?).map_err(|error| error.to_string())?;
        let events = timeseries_events(&summary);
        let mismatch = report
            .required_metadata
            .iter()
            .find_map(|(name, expected)| {
                let summary_value = summary["metadata"]
                    .get(name)
                    .and_then(|value| serde_json::from_value::<BenchValue>(value.clone()).ok());
                let found = events
                    .iter()
                    .find(|event| event.kind == "metadata" && event.name == *name);
                let value = summary_value
                    .as_ref()
                    .or_else(|| found.and_then(|event| event.value.as_ref()));
                let actual = value.map(bench_value_string);
                let matches = actual.as_deref().is_some_and(|actual| {
                    actual == expected
                        || matches!(value, Some(BenchValue::String(_))) && actual.contains(expected)
                });
                (!matches).then(|| format!("{name}={}", actual.unwrap_or_else(|| "missing".into())))
            });
        if let Some(reason) = mismatch {
            excluded.push((run_id, format!("incompatible environment: {reason}")));
            continue;
        }
        let scenario_name = scenarios
            .and_then(|values| {
                values.iter().find_map(|value| {
                    value
                        .as_str()
                        .filter(|scenario| report.scenarios.iter().any(|id| id == *scenario))
                })
            })
            .unwrap_or("scenario=unknown");
        let group = match report.group_by.as_str() {
            "scenario_size" => metadata["scenario_size"]
                .as_u64()
                .map(|size| format!("size={size}"))
                .unwrap_or_else(|| "size=unspecified".into()),
            "scenario_cohort" => {
                let size = metadata["scenario_size"]
                    .as_u64()
                    .map(|size| format!("size={size}"))
                    .unwrap_or_else(|| "size=unspecified".into());
                let commit = metadata["git_sha"].as_str().unwrap_or("unknown");
                let dirty = metadata["dirty_tree"].as_bool().unwrap_or(false);
                let catalog = metadata["manifest_git_blob"].as_str().unwrap_or("unknown");
                format!(
                    "{scenario_name} {size} commit={} dirty={dirty} catalog={}",
                    &commit[..commit.len().min(8)],
                    &catalog[..catalog.len().min(8)]
                )
            }
            "scenario" => scenarios
                .and_then(|values| {
                    values.iter().find_map(|value| {
                        value
                            .as_str()
                            .filter(|scenario| report.scenarios.iter().any(|id| id == *scenario))
                    })
                })
                .unwrap_or("scenario=unknown")
                .to_owned(),
            other => return Err(format!("unsupported report group_by {other:?}")),
        };
        let frames = timeseries_frames(&summary);
        groups
            .entry(group)
            .or_default()
            .push((run_id, frames, events));
    }

    let projection = project_report(report, &groups, &excluded, store_root);
    match format {
        cli::OutputFormat::Text => render_report_text(&projection, report),
        cli::OutputFormat::Json => println!(
            "{}",
            serde_json::to_string_pretty(&projection).map_err(|error| error.to_string())?
        ),
        cli::OutputFormat::Markdown => render_report_markdown(&projection),
    }
    Ok(())
}

#[derive(Serialize)]
struct ReportProjection {
    title: String,
    database: String,
    excluded_runs: Vec<ExcludedRunProjection>,
    groups: Vec<ReportGroupProjection>,
}

#[derive(Serialize)]
struct ExcludedRunProjection {
    run_id: String,
    reason: String,
}

#[derive(Serialize)]
struct ReportGroupProjection {
    group: String,
    run_ids: Vec<String>,
    metrics: Vec<ReportMetricProjection>,
}

#[derive(Serialize)]
struct ReportMetricProjection {
    metric_id: String,
    unit: Option<&'static str>,
    sample_count: usize,
    mean: Option<f64>,
    max: Option<f64>,
    percentiles: BTreeMap<String, f64>,
    frame_share_percentiles: BTreeMap<String, f64>,
    frame_share_mean: Option<f64>,
}

fn project_report(
    report: &Report,
    groups: &BTreeMap<String, Vec<(String, Vec<FrameRecord>, Vec<EventRecord>)>>,
    excluded: &[(String, String)],
    store_root: &std::path::Path,
) -> ReportProjection {
    let groups = groups
        .iter()
        .map(|(group, runs)| {
            let mut metric_ids = report.frame_metrics.clone();
            for (_, _, events) in runs {
                for event in events {
                    if event.kind == "counter"
                        && !event.name.ends_with(".calls")
                        && report
                            .counter_prefixes
                            .iter()
                            .any(|prefix| event.name.starts_with(prefix))
                        && !metric_ids.contains(&event.name)
                    {
                        metric_ids.push(event.name.clone());
                    }
                }
            }
            metric_ids.sort();
            let metrics = metric_ids
                .into_iter()
                .map(|metric_id| {
                    let (values, shares) = report_metric_values(&metric_id, runs);
                    let mean = (!values.is_empty())
                        .then(|| values.iter().sum::<f64>() / values.len() as f64);
                    let max = values.iter().copied().reduce(f64::max);
                    let percentiles = report
                        .percentiles
                        .iter()
                        .filter_map(|percentile| {
                            (!values.is_empty()).then(|| {
                                (
                                    format!("p{percentile}"),
                                    quantile(&values, *percentile as f64 / 100.0),
                                )
                            })
                        })
                        .collect();
                    let unit = (metric_id.starts_with("frame.")
                        || metric_id.starts_with("marker."))
                    .then_some("ns");
                    let frame_share_percentiles = if shares.is_empty() {
                        BTreeMap::new()
                    } else {
                        BTreeMap::from([
                            ("p50".into(), quantile(&shares, 0.5)),
                            ("p95".into(), quantile(&shares, 0.95)),
                        ])
                    };
                    ReportMetricProjection {
                        metric_id,
                        unit,
                        sample_count: values.len(),
                        mean,
                        max,
                        percentiles,
                        frame_share_percentiles,
                        frame_share_mean: (!shares.is_empty())
                            .then(|| shares.iter().sum::<f64>() / shares.len() as f64),
                    }
                })
                .collect();
            ReportGroupProjection {
                group: group.clone(),
                run_ids: runs.iter().map(|(run_id, _, _)| run_id.clone()).collect(),
                metrics,
            }
        })
        .collect();
    ReportProjection {
        title: report.title.clone(),
        database: store_root.display().to_string(),
        excluded_runs: excluded
            .iter()
            .map(|(run_id, reason)| ExcludedRunProjection {
                run_id: run_id.clone(),
                reason: reason.clone(),
            })
            .collect(),
        groups,
    }
}

fn render_report_text(projection: &ReportProjection, report: &Report) {
    println!("{}", projection.title);
    println!("Database: {}", projection.database);
    if !projection.excluded_runs.is_empty() {
        println!("Excluded matching runs:");
        for excluded in &projection.excluded_runs {
            println!("  {}: {}", excluded.run_id, excluded.reason);
        }
    }
    if projection.groups.is_empty() {
        println!("No complete matching runs.");
        return;
    }
    for group in &projection.groups {
        println!("\n{} — {} runs", group.group, group.run_ids.len());
        for run_id in &group.run_ids {
            println!("  run: {run_id}");
        }
        for metric in &group.metrics {
            if metric.sample_count == 0 {
                println!("  {}: unavailable", metric.metric_id);
                continue;
            }
            print!("  {}:", metric.metric_id);
            for percentile in &report.percentiles {
                let key = format!("p{percentile}");
                if let Some(value) = metric.percentiles.get(&key) {
                    print!(" {key}={}", format_report_value(&metric.metric_id, *value));
                }
            }
            println!(
                " mean={} max={} samples={}",
                metric.mean.map_or_else(
                    || "unavailable".into(),
                    |value| format_report_value(&metric.metric_id, value)
                ),
                metric.max.map_or_else(
                    || "unavailable".into(),
                    |value| format_report_value(&metric.metric_id, value)
                ),
                metric.sample_count
            );
            if !metric.frame_share_percentiles.is_empty()
                && metric.metric_id != "frame.present_interval_ns"
            {
                println!(
                    "    frame_share_p50={:.2}% frame_share_p95={:.2}% frame_share_mean={:.2}%",
                    metric.frame_share_percentiles["p50"],
                    metric.frame_share_percentiles["p95"],
                    metric.frame_share_mean.unwrap_or_default()
                );
            }
        }
    }
}

fn render_report_markdown(projection: &ReportProjection) {
    println!("# {}", projection.title);
    println!("\nDatabase: `{}`", projection.database);
    for excluded in &projection.excluded_runs {
        println!("\nExcluded `{}`: {}", excluded.run_id, excluded.reason);
    }
    for group in &projection.groups {
        println!("\n## {} ({} runs)", group.group, group.run_ids.len());
        println!(
            "Runs: {}",
            group
                .run_ids
                .iter()
                .map(|id| format!("`{id}`"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!("\n| Metric | Samples | Mean | Max | Percentiles | Frame share |");
        println!("|---|---:|---:|---:|---|---:|");
        for metric in &group.metrics {
            let pcts = metric
                .percentiles
                .iter()
                .map(|(name, value)| format!("{name}={value:.2}"))
                .collect::<Vec<_>>()
                .join(", ");
            let frame_share = metric
                .frame_share_mean
                .map_or_else(|| "—".into(), |value| format!("{value:.2}%"));
            println!(
                "| `{}` | {} | {} | {} | {} | {} |",
                metric.metric_id,
                metric.sample_count,
                metric
                    .mean
                    .map_or_else(|| "unavailable".into(), |v| format!("{v:.2}")),
                metric
                    .max
                    .map_or_else(|| "unavailable".into(), |v| format!("{v:.2}")),
                pcts,
                frame_share,
            );
        }
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn report_quantiles_follow_summary_nearest_rank_policy() {
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 0.50), 2.0);
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 0.95), 4.0);
    }

    #[test]
    fn report_treats_wgpu_present_duration_as_unavailable() {
        let frame = FrameRecord {
            present_ns: 0,
            ..FrameRecord::default()
        };
        let metadata = |renderer: &str| EventRecord {
            kind: "metadata".into(),
            name: "backend_renderer".into(),
            value: Some(BenchValue::String(renderer.into())),
            ..EventRecord::default()
        };
        let wgpu = vec![("run".into(), vec![frame.clone()], vec![metadata("wgpu")])];
        let other = vec![("run".into(), vec![frame], vec![metadata("other")])];
        assert!(report_metric_values("frame.present_ns", &wgpu).0.is_empty());
        assert_eq!(
            report_metric_values("frame.present_ns", &other).0,
            vec![0.0]
        );
    }

    #[test]
    fn report_projection_uses_the_same_metric_points_and_nearest_rank_values() {
        let report = Report {
            id: "test".into(),
            title: "Test".into(),
            scenarios: vec![],
            required_metadata: BTreeMap::new(),
            group_by: "scenario".into(),
            frame_metrics: vec!["frame.total_ns".into(), "frame.layout_ns".into()],
            counter_prefixes: vec![],
            percentiles: vec![50, 95],
        };
        let runs = BTreeMap::from([(
            "scene".into(),
            vec![(
                "run".into(),
                vec![
                    FrameRecord {
                        frame_id: 1,
                        total_ns: 10,
                        ..FrameRecord::default()
                    },
                    FrameRecord {
                        frame_id: 2,
                        total_ns: 30,
                        ..FrameRecord::default()
                    },
                ],
                vec![],
            )],
        )]);
        let projection = project_report(&report, &runs, &[], std::path::Path::new("store"));
        let projected = serde_json::to_value(projection).unwrap();
        let metrics = projected["groups"][0]["metrics"].as_array().unwrap();
        let total = metrics
            .iter()
            .find(|metric| metric["metric_id"] == "frame.total_ns")
            .unwrap();
        let layout = metrics
            .iter()
            .find(|metric| metric["metric_id"] == "frame.layout_ns")
            .unwrap();
        assert_eq!(total["sample_count"], 2);
        assert_eq!(total["percentiles"]["p50"], 10.0);
        assert_eq!(layout["sample_count"], 2);
        assert_eq!(layout["mean"], 0.0);
    }
}

pub(super) fn timeseries_events(summary: &serde_json::Value) -> Vec<EventRecord> {
    let mut events: Vec<_> = summary["timeseries"]
        .as_object()
        .into_iter()
        .flat_map(|series| series.iter())
        .filter(|(metric, _)| metric.starts_with("marker."))
        .flat_map(|(metric, points)| {
            points
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(move |point| {
                    Some(EventRecord {
                        frame_id: point["frame_id"].as_u64()?,
                        kind: "counter".into(),
                        name: metric.clone(),
                        value: Some(BenchValue::F64(point["value"].as_f64()?)),
                        ..EventRecord::default()
                    })
                })
        })
        .collect();
    if let Some(metadata) = summary["metadata"].as_object() {
        for (name, value) in metadata
            .iter()
            .filter(|(name, _)| name.starts_with("backend_"))
        {
            if let Ok(value) = serde_json::from_value::<BenchValue>(value.clone()) {
                events.push(EventRecord {
                    kind: "metadata".into(),
                    name: name.clone(),
                    value: Some(value),
                    ..EventRecord::default()
                });
            }
        }
    }
    events
}

pub(super) fn timeseries_frames(summary: &serde_json::Value) -> Vec<FrameRecord> {
    let mut frames = BTreeMap::<u64, FrameRecord>::new();
    for (metric, points) in summary["timeseries"]
        .as_object()
        .into_iter()
        .flat_map(|series| series.iter())
        .filter(|(metric, _)| metric.starts_with("frame."))
    {
        for point in points.as_array().into_iter().flatten() {
            let (Some(frame_id), Some(value)) =
                (point["frame_id"].as_u64(), point["value"].as_f64())
            else {
                continue;
            };
            let frame = frames.entry(frame_id).or_insert_with(|| FrameRecord {
                frame_id,
                ..FrameRecord::default()
            });
            match metric.as_str() {
                "frame.total_ns" => frame.total_ns = value as u64,
                "frame.reactivity_ns" => frame.reactivity_ns = value as u64,
                "frame.layout_ns" => frame.layout_ns = value as u64,
                "frame.spatial_ns" => frame.spatial_ns = value as u64,
                "frame.compile_ns" => frame.compile_ns = value as u64,
                "frame.raster_ns" => frame.raster_ns = value as u64,
                "frame.present_ns" => frame.present_ns = value as u64,
                "frame.present_interval_ns" => frame.present_interval_ns = Some(value as u64),
                _ => {}
            }
        }
    }
    frames.into_values().collect()
}

pub(super) fn bench_value_string(value: &BenchValue) -> String {
    match value {
        BenchValue::Bool(value) => value.to_string(),
        BenchValue::I64(value) => value.to_string(),
        BenchValue::U64(value) => value.to_string(),
        BenchValue::F64(value) => value.to_string(),
        BenchValue::String(value) => value.clone(),
    }
}

pub(super) fn report_metric_values(
    metric: &str,
    runs: &[(String, Vec<FrameRecord>, Vec<EventRecord>)],
) -> (Vec<f64>, Vec<f64>) {
    let mut values = Vec::new();
    let mut shares = Vec::new();
    let frame_metric = metric.strip_prefix("frame.");
    for (_, frames, events) in runs {
        if let Some(field) = frame_metric {
            let renderer = events.iter().find_map(|event| {
                (event.kind == "metadata" && event.name == "backend_renderer")
                    .then(|| match event.value.as_ref() {
                        Some(BenchValue::String(value)) => Some(value.as_str()),
                        _ => None,
                    })
                    .flatten()
            });
            if field == "present_ns" && renderer == Some("wgpu") {
                continue;
            }
            for frame in frames {
                let value = match field {
                    "total_ns" => Some(frame.total_ns as f64),
                    "reactivity_ns" => Some(frame.reactivity_ns as f64),
                    "layout_ns" => Some(frame.layout_ns as f64),
                    "spatial_ns" => Some(frame.spatial_ns as f64),
                    "compile_ns" => Some(frame.compile_ns as f64),
                    "raster_ns" => Some(frame.raster_ns as f64),
                    "present_ns" => Some(frame.present_ns as f64),
                    "present_interval_ns" => frame.present_interval_ns.map(|v| v as f64),
                    other => {
                        let _ = other;
                        None
                    }
                };
                if let Some(value) = value {
                    values.push(value);
                    if field != "total_ns" && field != "present_interval_ns" && frame.total_ns > 0 {
                        shares.push(value / frame.total_ns as f64 * 100.0);
                    }
                }
            }
        } else {
            let mut by_frame = BTreeMap::<u64, f64>::new();
            for event in events {
                if event.kind == "counter" && event.name == *metric {
                    let value = match event.value.as_ref() {
                        Some(BenchValue::U64(value)) => Some(*value as f64),
                        Some(BenchValue::I64(value)) => Some(*value as f64),
                        Some(BenchValue::F64(value)) => Some(*value),
                        _ => None,
                    };
                    if let Some(value) = value {
                        *by_frame.entry(event.frame_id).or_default() += value;
                    }
                }
            }
            for frame in frames {
                let value = by_frame.get(&frame.frame_id).copied();
                if let Some(value) = value {
                    values.push(value);
                    let duration_metric = metric.ends_with("_ns")
                        || (metric.starts_with("marker.") && !metric.ends_with(".calls"));
                    if duration_metric && frame.total_ns > 0 {
                        shares.push(value / frame.total_ns as f64 * 100.0);
                    }
                }
            }
        }
    }
    (values, shares)
}

pub(super) fn quantile(values: &[f64], q: f64) -> f64 {
    let mut values = values.to_vec();
    values.sort_by(f64::total_cmp);
    let index =
        ((values.len() as f64 * q.clamp(0.0, 1.0)).ceil() as usize).clamp(1, values.len()) - 1;
    values[index]
}

pub(super) fn format_report_value(metric: &str, value: f64) -> String {
    if metric.ends_with("_ns") {
        format!("{:.2} µs", value / 1_000.0)
    } else if metric.ends_with("_bytes") {
        format!("{:.2} KiB", value / 1_024.0)
    } else {
        format!("{value:.2}")
    }
}
