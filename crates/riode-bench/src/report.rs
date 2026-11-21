//! Named report projections and trace/component analysis output.

use super::*;
use serde::Serialize;

pub(super) fn run_report(
    store_root: &std::path::Path,
    report: &Report,
    tree_root: Option<&str>,
    format: cli::OutputFormat,
) -> Result<(), String> {
    let store = BenchStore::open(store_root)?;
    let mut groups = BTreeMap::<String, Vec<(String, Vec<FrameRecord>, Vec<EventRecord>)>>::new();
    let mut excluded = Vec::new();

    for run_id in store.list_runs()? {
        let metadata: serde_json::Value =
            serde_json::from_slice(&store.metadata(&run_id)?).map_err(|e| e.to_string())?;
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
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary(&run_id)?).map_err(|error| error.to_string())?;
        let events = if summary["timeseries"].is_object() {
            timeseries_events(&summary)
        } else {
            store.event_samples(&run_id)?
        };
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
        let frames = if summary["timeseries"].is_object() {
            timeseries_frames(&summary)
        } else {
            store.frame_samples(&run_id)?
        };
        groups
            .entry(group)
            .or_default()
            .push((run_id, frames, events));
    }

    if tree_root.is_none() {
        let projection = project_report(report, &groups, &excluded, store_root);
        match format {
            cli::OutputFormat::Text => render_report_text(&projection, report),
            cli::OutputFormat::Json => println!(
                "{}",
                serde_json::to_string_pretty(&projection).map_err(|error| error.to_string())?
            ),
            cli::OutputFormat::Markdown => render_report_markdown(&projection),
        }
        return Ok(());
    }
    println!("{}", report.title);
    println!("Database: {}", store_root.display());
    if tree_root.is_none()
        && report
            .counter_prefixes
            .iter()
            .any(|prefix| prefix.starts_with("trace_span."))
    {
        println!(
            "Span inclusive times overlap their descendants; use .self_ns for exclusive time."
        );
    }
    if !excluded.is_empty() {
        println!("Excluded matching runs:");
        for (run, reason) in excluded {
            println!("  {run}: {reason}");
        }
    }
    if groups.is_empty() {
        println!("No complete matching runs.");
        return Ok(());
    }

    for (group, runs) in groups {
        println!("\n{group} — {} runs", runs.len());
        for (run_id, _, _) in &runs {
            println!("  run: {run_id}");
        }
        if let Some(root) = tree_root {
            if runs.iter().any(|(_, _, events)| {
                !events
                    .iter()
                    .any(|event| event.name.starts_with("trace_span."))
            }) {
                println!(
                    "  Trace/component samples are not retained by the bounded semantic schema."
                );
                continue;
            }
            let signal_detail = runs.iter().find_map(|(_, _, events)| {
                events
                    .iter()
                    .find(|event| event.kind == "metadata" && event.name == "trace_signal_detail")
                    .and_then(|event| match event.value.as_ref() {
                        Some(BenchValue::Bool(enabled)) => Some(*enabled),
                        _ => None,
                    })
            });
            match signal_detail {
                Some(true) => println!("  Signal-level tracing: enabled"),
                Some(false) => {
                    println!("  Signal-level tracing: disabled (set RIODE_BENCH_SIGNAL_TRACE=1 when recording)")
                }
                None => println!("  Signal-level tracing: unavailable in these recordings"),
            }
            if root == "components" {
                print_component_summary(&runs);
            } else {
                print_span_tree(root, &runs);
            }
            continue;
        }
        let mut metric_names = report.frame_metrics.clone();
        for (_, _, events) in &runs {
            for event in events {
                if event.kind == "counter"
                    && report
                        .counter_prefixes
                        .iter()
                        .any(|prefix| event.name.starts_with(prefix))
                    && !metric_names.contains(&event.name)
                {
                    metric_names.push(event.name.clone());
                }
            }
        }
        metric_names.sort();
        for metric in metric_names {
            let (values, shares) = report_metric_values(&metric, &runs);
            if values.is_empty() {
                println!("  {metric}: unavailable");
                continue;
            }
            print!("  {metric}:");
            for percentile in &report.percentiles {
                let value = quantile(&values, *percentile as f64 / 100.0);
                print!(" p{percentile}={}", format_report_value(&metric, value));
            }
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            print!(
                " mean={} max={} samples={}",
                format_report_value(&metric, mean),
                format_report_value(&metric, max),
                values.len()
            );
            if !shares.is_empty() && metric != "frame.present_interval_ns" {
                let p50 = quantile(&shares, 0.5);
                let p95 = quantile(&shares, 0.95);
                let mean = shares.iter().sum::<f64>() / shares.len() as f64;
                print!(
                    " frame_share_p50={p50:.2}% frame_share_p95={p95:.2}% frame_share_mean={mean:.2}%"
                );
            }
            println!();
        }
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
    summary["timeseries"]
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
        .collect()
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

pub(super) fn print_component_summary(runs: &[(String, Vec<FrameRecord>, Vec<EventRecord>)]) {
    type FrameKey = (String, u64);
    type SpanValues = (f64, f64, u64); // inclusive ns, exclusive ns, calls
    type ComponentPhase = (Option<String>, String, String); // parent type, type, phase

    let mut paths_by_hash = BTreeMap::<String, String>::new();
    let mut frame_keys = Vec::<FrameKey>::new();
    let mut frame_totals = BTreeMap::<FrameKey, f64>::new();
    let mut frame_budgets = BTreeMap::<FrameKey, f64>::new();
    for (run_id, frames, events) in runs {
        for frame in frames {
            let key = (run_id.clone(), frame.frame_id);
            frame_keys.push(key.clone());
            frame_totals.insert(key, frame.total_ns as f64);
        }
        let pacing_hz = events.iter().find_map(|event| {
            (event.kind == "metadata" && event.name == "pacing_hz")
                .then(|| event.value.as_ref())
                .flatten()
                .and_then(|value| match value {
                    BenchValue::U64(value) if *value > 0 => Some(*value as f64),
                    BenchValue::I64(value) if *value > 0 => Some(*value as f64),
                    _ => None,
                })
        });
        if let Some(hz) = pacing_hz {
            for frame in frames {
                frame_budgets.insert((run_id.clone(), frame.frame_id), 1_000_000_000.0 / hz);
            }
        }
        for event in events {
            if event.kind != "metadata" {
                continue;
            }
            if let (Some(hash), Some(path)) = (
                event.name.strip_prefix("trace_span_path."),
                event.value.as_ref().and_then(|value| match value {
                    BenchValue::String(path) => Some(path.as_str()),
                    _ => None,
                }),
            ) {
                paths_by_hash.insert(hash.to_owned(), path.to_owned());
            }
        }
    }
    frame_keys.sort();
    frame_keys.dedup();

    let mut component_values = BTreeMap::<ComponentPhase, BTreeMap<FrameKey, SpanValues>>::new();
    for (run_id, _, events) in runs {
        for event in events {
            if event.kind != "counter" || !event.name.starts_with("trace_span.") {
                continue;
            }
            let Some((metric, field)) = event.name.rsplit_once('.') else {
                continue;
            };
            let Some(hash) = metric.rsplit('.').next() else {
                continue;
            };
            let Some(path) = paths_by_hash.get(hash) else {
                continue;
            };
            let segments = path.split('/').collect::<Vec<_>>();
            let Some(index) = segments
                .iter()
                .rposition(|part| part.starts_with("component::"))
            else {
                continue;
            };
            let Some(phase) = segments.get(index + 1).copied() else {
                continue;
            };
            if !matches!(
                phase,
                "build" | "reconcile" | "layout" | "intrinsic_measure" | "scene_emit"
            ) {
                continue;
            }
            let component = segments[index]
                .strip_prefix("component::")
                .unwrap_or(segments[index])
                .to_owned();
            let parent = segments[..index]
                .iter()
                .rposition(|part| part.starts_with("component::"))
                .map(|parent_index| {
                    segments[parent_index]
                        .strip_prefix("component::")
                        .unwrap_or(segments[parent_index])
                        .to_owned()
                });
            let value = event.value.as_ref().and_then(|value| match value {
                BenchValue::U64(value) => Some(*value as f64),
                BenchValue::I64(value) => Some(*value as f64),
                BenchValue::F64(value) => Some(*value),
                _ => None,
            });
            let Some(value) = value else {
                continue;
            };
            let frame = component_values
                .entry((parent, component, phase.to_owned()))
                .or_default()
                .entry((run_id.clone(), event.frame_id))
                .or_default();
            match field {
                "inclusive_ns" => frame.0 += value,
                "self_ns" => frame.1 += value,
                "calls" => frame.2 = frame.2.saturating_add(value as u64),
                _ => {}
            }
        }
    }
    if component_values.is_empty() {
        println!("  Component ownership data unavailable in these recordings.");
        return;
    }
    for frames in component_values.values_mut() {
        for key in &frame_keys {
            frames.entry(key.clone()).or_default();
        }
    }

    let mut components = BTreeMap::<String, BTreeMap<FrameKey, f64>>::new();
    for ((_parent, component, _phase), frames) in &component_values {
        let totals = components.entry(component.clone()).or_default();
        for (key, values) in frames {
            *totals.entry(key.clone()).or_default() += values.1;
        }
    }
    let mut attributed_by_frame = BTreeMap::<FrameKey, f64>::new();
    for frames in components.values() {
        for (key, value) in frames {
            *attributed_by_frame.entry(key.clone()).or_default() += value;
        }
    }
    let unassigned = frame_totals
        .iter()
        .map(|(key, total)| {
            (
                key,
                total - attributed_by_frame.get(key).copied().unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>();
    let unassigned_ns = unassigned
        .iter()
        .map(|(_, ns)| ns / 1_000.0)
        .collect::<Vec<_>>();
    let unassigned_frame_share = unassigned
        .iter()
        .filter_map(|(key, ns)| {
            frame_totals
                .get(key)
                .filter(|total| **total > 0.0)
                .map(|total| ns / total * 100.0)
        })
        .collect::<Vec<_>>();
    let unassigned_budget_share = unassigned
        .iter()
        .filter_map(|(key, ns)| {
            frame_budgets
                .get(key)
                .filter(|budget| **budget > 0.0)
                .map(|budget| ns / budget * 100.0)
        })
        .collect::<Vec<_>>();
    let mut ranked = components.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|(left_name, left), (right_name, right)| {
        let p50 = |values: &BTreeMap<FrameKey, f64>| {
            quantile(&values.values().copied().collect::<Vec<_>>(), 0.5)
        };
        p50(right)
            .total_cmp(&p50(left))
            .then_with(|| left_name.cmp(right_name))
    });

    println!("  Ranked component types (direct/exclusive measured span CPU):");
    for (component, totals) in ranked {
        let owned = totals.values().map(|ns| ns / 1_000.0).collect::<Vec<_>>();
        let phase_values = component_values
            .iter()
            .filter(|((_, name, _), _)| name == &component)
            .collect::<Vec<_>>();
        let calls = phase_values
            .iter()
            .flat_map(|(_, frames)| frames.values())
            .map(|values| values.2)
            .sum::<u64>();
        let observed_frames = frame_keys
            .iter()
            .filter(|key| {
                phase_values
                    .iter()
                    .any(|(_, frames)| frames.get(*key).is_some_and(|values| values.2 > 0))
            })
            .count();
        let frame_share = totals
            .iter()
            .filter_map(|(key, ns)| {
                frame_totals
                    .get(key)
                    .filter(|total| **total > 0.0)
                    .map(|total| ns / total * 100.0)
            })
            .collect::<Vec<_>>();
        let budget_share = totals
            .iter()
            .filter_map(|(key, ns)| {
                frame_budgets
                    .get(key)
                    .filter(|budget| **budget > 0.0)
                    .map(|budget| ns / budget * 100.0)
            })
            .collect::<Vec<_>>();
        println!(
            "  {component}: exclusive_p50={:.2} µs exclusive_p95={:.2} µs frame_share_p50={:.1}% budget_share_p50={} calls={calls} observed_frames={observed_frames}/{}",
            quantile(&owned, 0.5),
            quantile(&owned, 0.95),
            if frame_share.is_empty() { 0.0 } else { quantile(&frame_share, 0.5) },
            if budget_share.is_empty() {
                "unavailable".to_owned()
            } else {
                format!("{:.1}%", quantile(&budget_share, 0.5))
            },
            totals.len(),
        );
    }

    let mut children = BTreeMap::<Option<String>, Vec<String>>::new();
    for (parent, component, _phase) in component_values.keys() {
        let siblings = children.entry(parent.clone()).or_default();
        if !siblings.contains(component) {
            siblings.push(component.clone());
        }
    }
    for siblings in children.values_mut() {
        siblings.sort_by(|left, right| {
            let p50 = |component: &str| {
                let values = component_values
                    .iter()
                    .filter(|((_, name, _), _)| name == component)
                    .flat_map(|(_, frames)| frames.values().map(|value| value.1 / 1_000.0))
                    .collect::<Vec<_>>();
                quantile(&values, 0.5)
            };
            p50(right)
                .total_cmp(&p50(left))
                .then_with(|| left.cmp(right))
        });
    }

    println!(
        "  Observed component-span hierarchy (direct cost; children are not rolled into parents):"
    );
    if let Some(roots) = children.get(&None) {
        let mut ancestry = Vec::new();
        for root in roots {
            print_component_tree_node(
                None,
                root,
                1,
                &children,
                &component_values,
                &frame_totals,
                &frame_budgets,
                &mut ancestry,
            );
        }
    } else {
        println!("    No component root relationships were recorded.");
    }
    println!(
        "  Not assigned to named component spans: p50={:.2} µs p95={:.2} µs frame_share_p50={:.1}% budget_share_p50={}",
        quantile(&unassigned_ns, 0.5),
        quantile(&unassigned_ns, 0.95),
        if unassigned_frame_share.is_empty() {
            0.0
        } else {
            quantile(&unassigned_frame_share, 0.5)
        },
        if unassigned_budget_share.is_empty() {
            "unavailable".to_owned()
        } else {
            format!("{:.1}%", quantile(&unassigned_budget_share, 0.5))
        }
    );
    println!(
        "  Note: hierarchy reflects observed component-span nesting; the remainder includes shared/uninstrumented CPU. GPU execution is unavailable."
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn print_component_tree_node(
    parent: Option<&str>,
    component: &str,
    depth: usize,
    children: &BTreeMap<Option<String>, Vec<String>>,
    values: &BTreeMap<(Option<String>, String, String), BTreeMap<(String, u64), (f64, f64, u64)>>,
    frame_totals: &BTreeMap<(String, u64), f64>,
    frame_budgets: &BTreeMap<(String, u64), f64>,
    ancestry: &mut Vec<String>,
) {
    if ancestry.iter().any(|ancestor| ancestor == component) {
        println!(
            "  {}{component}: recursive type; not expanded",
            "  ".repeat(depth)
        );
        return;
    }
    ancestry.push(component.to_owned());

    let mut phases = values
        .iter()
        .filter(|((node_parent, name, _), _)| node_parent.as_deref() == parent && name == component)
        .collect::<Vec<_>>();
    phases.sort_by(|((_, _, left_phase), left), ((_, _, right_phase), right)| {
        let p50 = |frames: &BTreeMap<(String, u64), (f64, f64, u64)>| {
            quantile(
                &frames
                    .values()
                    .map(|values| values.1 / 1_000.0)
                    .collect::<Vec<_>>(),
                0.5,
            )
        };
        p50(right)
            .total_cmp(&p50(left))
            .then_with(|| left_phase.cmp(right_phase))
    });
    let mut direct_by_frame = BTreeMap::<(String, u64), f64>::new();
    for (_, frames) in &phases {
        for (key, value) in *frames {
            *direct_by_frame.entry(key.clone()).or_default() += value.1;
        }
    }
    let direct = direct_by_frame
        .values()
        .map(|ns| ns / 1_000.0)
        .collect::<Vec<_>>();
    let frame_share = direct_by_frame
        .iter()
        .filter_map(|(key, ns)| {
            frame_totals
                .get(key)
                .filter(|total| **total > 0.0)
                .map(|total| ns / total * 100.0)
        })
        .collect::<Vec<_>>();
    let budget_share = direct_by_frame
        .iter()
        .filter_map(|(key, ns)| {
            frame_budgets
                .get(key)
                .filter(|budget| **budget > 0.0)
                .map(|budget| ns / budget * 100.0)
        })
        .collect::<Vec<_>>();
    let calls = phases
        .iter()
        .flat_map(|(_, frames)| frames.values())
        .map(|value| value.2)
        .sum::<u64>();
    let observed = direct_by_frame
        .values()
        .filter(|value| **value > 0.0)
        .count();
    println!(
        "  {}{component}: direct_p50={:.2} µs direct_p95={:.2} µs frame_share_p50={:.1}% budget_share_p50={} calls={calls} frames={observed}/{}",
        "  ".repeat(depth),
        quantile(&direct, 0.5),
        quantile(&direct, 0.95),
        if frame_share.is_empty() { 0.0 } else { quantile(&frame_share, 0.5) },
        if budget_share.is_empty() {
            "unavailable".to_owned()
        } else {
            format!("{:.1}%", quantile(&budget_share, 0.5))
        },
        direct_by_frame.len(),
    );
    for ((_, _, phase), frames) in phases {
        let inclusive = frames
            .values()
            .map(|value| value.0 / 1_000.0)
            .collect::<Vec<_>>();
        let exclusive = frames
            .values()
            .map(|value| value.1 / 1_000.0)
            .collect::<Vec<_>>();
        let phase_calls = frames.values().map(|value| value.2).sum::<u64>();
        println!(
            "  {}{phase}: inclusive_p50={:.2} µs exclusive_p50={:.2} µs calls={phase_calls}",
            "  ".repeat(depth + 1),
            quantile(&inclusive, 0.5),
            quantile(&exclusive, 0.5),
        );
    }
    if let Some(nested) = children.get(&Some(component.to_owned())) {
        for child in nested {
            print_component_tree_node(
                Some(component),
                child,
                depth + 1,
                children,
                values,
                frame_totals,
                frame_budgets,
                ancestry,
            );
        }
    }
    ancestry.pop();
}

pub(super) fn print_span_tree(root: &str, runs: &[(String, Vec<FrameRecord>, Vec<EventRecord>)]) {
    let normalized_root = root.replace("::", "/");
    let mut paths_by_hash = BTreeMap::<String, String>::new();
    let mut frame_keys = Vec::new();
    let mut frame_totals = BTreeMap::<(String, u64), f64>::new();
    let mut frame_budgets = BTreeMap::<(String, u64), f64>::new();

    for (run_id, frames, events) in runs {
        frame_keys.extend(frames.iter().map(|frame| (run_id.clone(), frame.frame_id)));
        for frame in frames {
            frame_totals.insert((run_id.clone(), frame.frame_id), frame.total_ns as f64);
        }
        let pacing_hz = events.iter().find_map(|event| {
            (event.kind == "metadata" && event.name == "pacing_hz")
                .then(|| event.value.as_ref())
                .flatten()
                .and_then(|value| match value {
                    BenchValue::U64(value) if *value > 0 => Some(*value as f64),
                    BenchValue::I64(value) if *value > 0 => Some(*value as f64),
                    _ => None,
                })
        });
        if let Some(hz) = pacing_hz {
            for frame in frames {
                frame_budgets.insert((run_id.clone(), frame.frame_id), 1_000_000_000.0 / hz);
            }
        }
        for event in events {
            if event.kind == "metadata" {
                if let (Some(hash), Some(path)) = (
                    event.name.strip_prefix("trace_span_path."),
                    event.value.as_ref().and_then(|value| match value {
                        BenchValue::String(path) => Some(path.as_str()),
                        _ => None,
                    }),
                ) {
                    paths_by_hash.insert(hash.to_owned(), path.to_owned());
                }
            }
        }
    }
    frame_keys.sort();
    frame_keys.dedup();
    let exact_root = paths_by_hash
        .values()
        .find(|path| path.as_str() == root || path.as_str() == normalized_root)
        .cloned();
    let root = exact_root
        .or_else(|| {
            paths_by_hash
                .values()
                .find(|path| {
                    path.ends_with(&format!("/{root}"))
                        || path.ends_with(&format!("/{normalized_root}"))
                })
                .cloned()
        })
        .unwrap_or_else(|| normalized_root.to_owned());
    let renderer_tree_root = paths_by_hash
        .values()
        .find(|path| {
            path.ends_with("present/render_frame")
                && (path.as_str() == root || path.starts_with(&format!("{root}/")))
        })
        .cloned();
    let include_renderer_metrics = renderer_tree_root.is_some();
    let renderer_tree_root = renderer_tree_root.unwrap_or_default();

    let mut per_path_frame = BTreeMap::<String, BTreeMap<(String, u64), (f64, f64, u64)>>::new();
    for (run_id, _, events) in runs {
        for event in events {
            if event.kind != "counter" || !event.name.starts_with("trace_span.") {
                continue;
            }
            let Some((metric, field)) = event.name.rsplit_once('.') else {
                continue;
            };
            if field != "inclusive_ns" && field != "self_ns" && field != "calls" {
                continue;
            }
            let Some(hash) = metric.rsplit('.').next() else {
                continue;
            };
            let Some(path) = paths_by_hash.get(hash) else {
                continue;
            };
            let execute_suffix = format!("{renderer_tree_root}/execute");
            let path = if let Some(prefix) = path.strip_suffix(&execute_suffix) {
                format!("{prefix}{renderer_tree_root}/encode_submit/execute")
            } else {
                path.clone()
            };
            if path != root && !path.starts_with(&format!("{root}/")) {
                continue;
            }
            let Some(value) = event.value.as_ref().and_then(|value| match value {
                BenchValue::U64(value) => Some(*value as f64),
                BenchValue::I64(value) => Some(*value as f64),
                BenchValue::F64(value) => Some(*value),
                _ => None,
            }) else {
                continue;
            };
            let values = per_path_frame
                .entry(path)
                .or_default()
                .entry((run_id.clone(), event.frame_id))
                .or_default();
            match field {
                "inclusive_ns" => values.0 += value,
                "self_ns" => values.1 += value,
                "calls" => values.2 = values.2.saturating_add(value as u64),
                _ => unreachable!(),
            }
        }
    }
    if include_renderer_metrics {
        for (run_id, _, events) in runs {
            for event in events {
                if event.kind != "counter" {
                    continue;
                }
                let child = match event.name.as_str() {
                    "renderer.scene_build_ns" => "scene_build",
                    "renderer.upload_cpu_ns" => "upload",
                    "renderer.encode_submit_cpu_ns" => "encode_submit",
                    _ => continue,
                };
                let Some(value) = event.value.as_ref().and_then(|value| match value {
                    BenchValue::U64(value) => Some(*value as f64),
                    BenchValue::I64(value) => Some(*value as f64),
                    BenchValue::F64(value) => Some(*value),
                    _ => None,
                }) else {
                    continue;
                };
                let values = per_path_frame
                    .entry(format!("{renderer_tree_root}/{child}"))
                    .or_default()
                    .entry((run_id.clone(), event.frame_id))
                    .or_default();
                values.0 += value;
                values.1 += value;
                values.2 = values.2.saturating_add(1);
            }
        }
    }
    for per_frame in per_path_frame.values_mut() {
        for key in &frame_keys {
            per_frame.entry(key.clone()).or_default();
        }
    }

    let Some(root_values) = per_path_frame.get(&root) else {
        println!("  No trace samples for root {root:?}; recordings need span-path metadata.");
        return;
    };
    if root_values.is_empty() {
        println!("  No trace samples for root {root:?}.");
        return;
    }

    let mut children = BTreeMap::<String, Vec<String>>::new();
    for path in per_path_frame.keys() {
        if path == &root {
            continue;
        }
        if let Some(parent) = path.rsplit_once('/').map(|(parent, _)| parent) {
            if parent == root || parent.starts_with(&format!("{root}/")) {
                children
                    .entry(parent.to_owned())
                    .or_default()
                    .push(path.clone());
            }
        }
    }
    for paths in children.values_mut() {
        paths.sort_by(|left, right| {
            let median = |path: &str| {
                per_path_frame
                    .get(path)
                    .map(|values| {
                        quantile(
                            &values
                                .values()
                                .map(|value| value.0 / 1_000.0)
                                .collect::<Vec<_>>(),
                            0.5,
                        )
                    })
                    .unwrap_or_default()
            };
            median(right)
                .total_cmp(&median(left))
                .then_with(|| left.cmp(right))
        });
    }
    println!(
        "  Tree rooted at {root} (median per-frame inclusive; CPU only; parent remainder excludes shown children):"
    );
    print_span_tree_node(
        &root,
        0,
        &children,
        &per_path_frame,
        &frame_totals,
        &frame_budgets,
    );
}

pub(super) fn print_span_tree_node(
    path: &str,
    depth: usize,
    children: &BTreeMap<String, Vec<String>>,
    values: &BTreeMap<String, BTreeMap<(String, u64), (f64, f64, u64)>>,
    frame_totals: &BTreeMap<(String, u64), f64>,
    frame_budgets: &BTreeMap<(String, u64), f64>,
) {
    let Some(frame_values) = values.get(path) else {
        return;
    };
    let child_paths = children.get(path).map(Vec::as_slice).unwrap_or_default();
    let inclusive = frame_values
        .values()
        .map(|value| value.0 / 1_000.0)
        .collect::<Vec<_>>();
    let self_time = frame_values
        .iter()
        .map(|(key, value)| {
            let child_ns = child_paths
                .iter()
                .filter_map(|child| values.get(child)?.get(key))
                .map(|child| child.0)
                .sum::<f64>();
            if child_paths.is_empty() {
                value.1 / 1_000.0
            } else {
                (value.0 - child_ns).max(0.0) / 1_000.0
            }
        })
        .collect::<Vec<_>>();
    let mut frame_shares = Vec::new();
    let mut budget_shares = Vec::new();
    let mut parent_shares = Vec::new();
    let sampled_frames = frame_values.values().filter(|value| value.2 > 0).count();
    let frame_count = frame_values.len();
    let parent_path = path.rsplit_once('/').map(|(parent, _)| parent);
    let parent_values = parent_path.and_then(|parent| values.get(parent));
    for (key, value) in frame_values {
        if let Some(total) = frame_totals.get(key).filter(|total| **total > 0.0) {
            frame_shares.push(value.0 / total * 100.0);
        }
        if let Some(budget) = frame_budgets.get(key).filter(|budget| **budget > 0.0) {
            budget_shares.push(value.0 / budget * 100.0);
        }
        if let Some(parent) = parent_values
            .and_then(|values| values.get(key))
            .filter(|p| p.0 > 0.0)
        {
            parent_shares.push(value.0 / parent.0 * 100.0);
        }
    }
    let label = path.rsplit('/').next().unwrap_or(path);
    let own_time_label = if child_paths.is_empty() {
        "self"
    } else {
        "remainder"
    };
    println!(
        "  {}{}: inclusive_p50={:.2} µs inclusive_p95={:.2} µs {own_time_label}_p50={:.2} µs frame_share_p50={:.1}% budget_share_p50={} parent_share_p50={} sampled_frames={sampled_frames}/{frame_count}",
        "  ".repeat(depth),
        label,
        quantile(&inclusive, 0.5),
        quantile(&inclusive, 0.95),
        quantile(&self_time, 0.5),
        if frame_shares.is_empty() {
            0.0
        } else {
            quantile(&frame_shares, 0.5)
        },
        if budget_shares.is_empty() {
            "unavailable".to_owned()
        } else {
            format!("{:.1}%", quantile(&budget_shares, 0.5))
        },
        if parent_shares.is_empty() {
            "—".to_owned()
        } else {
            format!("{:.1}%", quantile(&parent_shares, 0.5))
        }
    );
    for child in child_paths {
        print_span_tree_node(
            child,
            depth + 1,
            children,
            values,
            frame_totals,
            frame_budgets,
        );
    }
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
                } else if metric.starts_with("trace_span.") {
                    values.push(0.0);
                }
                if metric.ends_with("_ns") && frame.total_ns > 0 {
                    shares.push(value.unwrap_or_default() / frame.total_ns as f64 * 100.0);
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
