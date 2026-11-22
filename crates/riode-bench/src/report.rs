//! Named report projections over stored distributions and declared timeseries.

use super::*;
use serde::Serialize;

#[derive(Clone, Default)]
pub(super) struct ReportFrame {
    pub(super) record: FrameRecord,
    pub(super) metrics: BTreeMap<String, f64>,
}

pub(super) fn run_report(
    session: &StoreSession,
    report: &Report,
    format: cli::OutputFormat,
) -> Result<(), String> {
    run_report_mode(session, report, format, false)
}

pub(super) fn run_report_overview(session: &StoreSession, report: &Report) -> Result<(), String> {
    if report.overview_metrics.is_empty() {
        return Ok(());
    }
    run_report_mode(session, report, cli::OutputFormat::Text, true)
}

fn run_report_mode(
    session: &StoreSession,
    report: &Report,
    format: cli::OutputFormat,
    overview: bool,
) -> Result<(), String> {
    let store = session.store()?;
    let mut groups = BTreeMap::<String, Vec<(String, Vec<ReportFrame>, Vec<EventRecord>)>>::new();
    let mut excluded = Vec::new();

    for run_id in session.run_ids()?.iter() {
        let metadata: serde_json::Value =
            serde_json::from_slice(&store.metadata(run_id)?).map_err(|e| e.to_string())?;
        if metadata["schema_version"].as_u64() != Some(3) {
            excluded.push((
                run_id.to_string(),
                "unsupported run schema; expected 3".into(),
            ));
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
        let status = store.status(run_id)?;
        if status != "complete" {
            excluded.push((run_id.to_string(), format!("status={status}")));
            continue;
        }
        if let Err(reason) = super::validate_run_in_store(&store, run_id, false) {
            excluded.push((run_id.to_string(), format!("invalid run: {reason}")));
            continue;
        }
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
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
            excluded.push((
                run_id.to_string(),
                format!("incompatible environment: {reason}"),
            ));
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
            "scenario_parameters" => {
                let params = metadata["scenario_parameters"]
                    .as_object()
                    .map(|parameters| {
                        parameters
                            .iter()
                            .map(|(name, value)| format!("{name}={value}"))
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .filter(|parameters| !parameters.is_empty())
                    .unwrap_or_else(|| "none".into());
                format!("{scenario_name} [{params}]")
            }
            "scenario_cohort" => {
                let params = metadata["scenario_parameters"]
                    .as_object()
                    .map(|parameters| {
                        parameters
                            .iter()
                            .map(|(name, value)| format!("{name}={value}"))
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_else(|| "none".into());
                let commit = metadata["git_sha"].as_str().unwrap_or("unknown");
                let dirty = metadata["dirty_tree"].as_bool().unwrap_or(false);
                let catalog = metadata["manifest_git_blob"].as_str().unwrap_or("unknown");
                format!(
                    "{scenario_name} [{params}] commit={} dirty={dirty} catalog={}",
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
            .push((run_id.to_string(), frames, events));
    }

    let projection = project_report(report, &groups, &excluded, session.root());
    match format {
        cli::OutputFormat::Text if overview => render_report_overview(&projection, report),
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
    id: String,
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
    groups: &BTreeMap<String, Vec<(String, Vec<ReportFrame>, Vec<EventRecord>)>>,
    excluded: &[(String, String)],
    database: &std::path::Path,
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
        id: report.id.clone(),
        title: report.title.clone(),
        database: database.display().to_string(),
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
    println!("\n{} — {}", projection.id, projection.title);
    if !projection.excluded_runs.is_empty() {
        println!(
            "{} matching runs excluded by status, validation, or report filters.",
            projection.excluded_runs.len()
        );
    }
    if projection.groups.is_empty() {
        println!("No complete matching runs.");
        return;
    }
    for group in &projection.groups {
        println!("\n{} — {} runs", group.group, group.run_ids.len());
        let mut headings = vec!["Metric".to_owned(), "Samples".to_owned()];
        headings.extend(
            report
                .percentiles
                .iter()
                .map(|percentile| format!("p{percentile}")),
        );
        headings.extend(["Mean".into(), "Max".into(), "Frame share".into()]);
        let rows = group
            .metrics
            .iter()
            .map(|metric| {
                let duration_unit = report_duration_unit(metric);
                let mut row = vec![metric.metric_id.clone(), metric.sample_count.to_string()];
                row.extend(report.percentiles.iter().map(|percentile| {
                    metric
                        .percentiles
                        .get(&format!("p{percentile}"))
                        .map(|value| format_report_value(&metric.metric_id, *value, duration_unit))
                        .unwrap_or_else(|| "—".into())
                }));
                row.push(metric.mean.map_or_else(
                    || "—".into(),
                    |value| format_report_value(&metric.metric_id, value, duration_unit),
                ));
                row.push(metric.max.map_or_else(
                    || "—".into(),
                    |value| format_report_value(&metric.metric_id, value, duration_unit),
                ));
                row.push(
                    metric
                        .frame_share_mean
                        .map_or_else(|| "—".into(), |value| format!("{value:.2}%")),
                );
                row
            })
            .collect::<Vec<_>>();
        super::print_text_table(&headings, &rows);
    }
}

fn render_report_overview(projection: &ReportProjection, report: &Report) {
    let mut headings = vec![
        "Scenario".to_owned(),
        "Rows".to_owned(),
        "Metric".to_owned(),
    ];
    headings.extend(
        report
            .overview_percentiles
            .iter()
            .map(|percentile| format!("p{percentile}")),
    );
    let rows = projection
        .groups
        .iter()
        .flat_map(|group| {
            group
                .metrics
                .iter()
                .filter(|metric| report.overview_metrics.contains(&metric.metric_id))
                .map(move |metric| {
                    let unit = report_duration_unit(metric);
                    let (scenario, rows) = overview_scenario_and_rows(&group.group);
                    let mut row = vec![scenario, rows, metric.metric_id.clone()];
                    row.extend(report.overview_percentiles.iter().map(|percentile| {
                        metric
                            .percentiles
                            .get(&format!("p{percentile}"))
                            .map_or_else(
                                || "—".into(),
                                |value| format_report_value(&metric.metric_id, *value, unit),
                            )
                    }));
                    row
                })
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return;
    }
    println!("\n4. Report — {} | {}", projection.id, projection.title);
    super::print_text_table(&headings, &rows);
}

fn overview_scenario_and_rows(group: &str) -> (String, String) {
    let Some((scenario, details)) = group.split_once(" [") else {
        return (group.to_owned(), "—".into());
    };
    let rows = details
        .split_once(']')
        .map(|(parameters, _)| parameters)
        .filter(|parameters| !parameters.is_empty() && *parameters != "none")
        .unwrap_or("—");
    (scenario.to_owned(), rows.to_owned())
}

fn render_report_markdown(projection: &ReportProjection) {
    println!("# {} — {}", projection.id, projection.title);
    println!("\nDatabase: `{}`", projection.database);
    for excluded in &projection.excluded_runs {
        println!("\nExcluded `{}`: {}", excluded.run_id, excluded.reason);
    }
    for group in &projection.groups {
        println!("\n## {} ({} runs)", group.group, group.run_ids.len());
        println!("\n| Metric | Samples | Mean | Max | Percentiles | Frame share |");
        println!("|---|---:|---:|---:|---|---:|");
        for metric in &group.metrics {
            let duration_unit = report_duration_unit(metric);
            let pcts = metric
                .percentiles
                .iter()
                .map(|(name, value)| {
                    format!(
                        "{name}={}",
                        format_report_value(&metric.metric_id, *value, duration_unit)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let frame_share = metric
                .frame_share_mean
                .map_or_else(|| "—".into(), |value| format!("{value:.2}%"));
            println!(
                "| `{}` | {} | {} | {} | {} | {} |",
                metric.metric_id,
                metric.sample_count,
                metric.mean.map_or_else(
                    || "unavailable".into(),
                    |v| format_report_value(&metric.metric_id, v, duration_unit)
                ),
                metric.max.map_or_else(
                    || "unavailable".into(),
                    |v| format_report_value(&metric.metric_id, v, duration_unit)
                ),
                pcts,
                frame_share,
            );
        }
    }
}

pub(super) fn display_database_path(path: &str) -> String {
    std::env::var_os("HOME")
        .and_then(|home| std::path::Path::new(path).strip_prefix(home).ok())
        .map(|relative| format!("~/{}", relative.display()))
        .unwrap_or_else(|| path.to_owned())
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
    fn report_overview_separates_scenario_and_workload_rows() {
        assert_eq!(
            overview_scenario_and_rows(
                "scroll.scenario.virtual_scroll [virtual_logical_rows=1000] commit=abc"
            ),
            (
                "scroll.scenario.virtual_scroll".into(),
                "virtual_logical_rows=1000".into()
            )
        );
        assert_eq!(
            overview_scenario_and_rows("scroll.scenario.frame [none]"),
            ("scroll.scenario.frame".into(), "—".into())
        );
    }

    #[test]
    fn report_duration_values_share_an_adaptive_unit() {
        let metric = ReportMetricProjection {
            metric_id: "frame.total_ns".into(),
            unit: Some("ns"),
            sample_count: 2,
            mean: Some(1_000.0),
            max: Some(1_050.0),
            percentiles: BTreeMap::from([("p50".into(), 950.0), ("p95".into(), 1_050.0)]),
            frame_share_percentiles: BTreeMap::new(),
            frame_share_mean: None,
        };
        let unit = report_duration_unit(&metric);
        assert_eq!(
            format_report_value(&metric.metric_id, 950.0, unit),
            "0.95 µs"
        );
        assert_eq!(
            format_report_value(&metric.metric_id, 1_050.0, unit),
            "1.05 µs"
        );
    }

    #[test]
    fn report_treats_wgpu_present_duration_as_unavailable() {
        let frame = ReportFrame {
            record: FrameRecord {
                present_ns: 0,
                ..FrameRecord::default()
            },
            metrics: BTreeMap::from([("frame.present_ns".into(), 0.0)]),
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
    fn sparse_frame_series_do_not_turn_missing_samples_into_zeroes() {
        let summary = serde_json::json!({
            "timeseries": {
                "frame.total_ns": [
                    {"frame_id": 1, "value": 10.0},
                    {"frame_id": 3, "value": 30.0}
                ],
                "frame.layout_ns": [
                    {"frame_id": 2, "value": 7.0}
                ]
            }
        });
        let frames = timeseries_frames(&summary);
        let runs = vec![("run".into(), frames, vec![])];
        assert_eq!(
            report_metric_values("frame.total_ns", &runs).0,
            vec![10.0, 30.0]
        );
        assert_eq!(report_metric_values("frame.layout_ns", &runs).0, vec![7.0]);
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
            overview_metrics: vec![],
            overview_percentiles: vec![],
            percentiles: vec![50, 95],
        };
        let runs = BTreeMap::from([(
            "scene".into(),
            vec![(
                "run".into(),
                vec![
                    ReportFrame {
                        record: FrameRecord {
                            frame_id: 1,
                            total_ns: 10,
                            ..FrameRecord::default()
                        },
                        metrics: BTreeMap::from([
                            ("frame.total_ns".into(), 10.0),
                            ("frame.layout_ns".into(), 2.0),
                        ]),
                    },
                    ReportFrame {
                        record: FrameRecord {
                            frame_id: 2,
                            total_ns: 30,
                            ..FrameRecord::default()
                        },
                        metrics: BTreeMap::from([
                            ("frame.total_ns".into(), 30.0),
                            ("frame.layout_ns".into(), 6.0),
                        ]),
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
        assert_eq!(layout["mean"], 4.0);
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

pub(super) fn timeseries_frames(summary: &serde_json::Value) -> Vec<ReportFrame> {
    let mut frames = BTreeMap::<u64, ReportFrame>::new();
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
            let frame = frames.entry(frame_id).or_insert_with(|| ReportFrame {
                record: FrameRecord {
                    frame_id,
                    ..FrameRecord::default()
                },
                metrics: BTreeMap::new(),
            });
            frame.metrics.insert(metric.clone(), value);
            match metric.as_str() {
                "frame.total_ns" => frame.record.total_ns = value as u64,
                "frame.reactivity_ns" => frame.record.reactivity_ns = value as u64,
                "frame.layout_ns" => frame.record.layout_ns = value as u64,
                "frame.spatial_ns" => frame.record.spatial_ns = value as u64,
                "frame.compile_ns" => frame.record.compile_ns = value as u64,
                "frame.raster_ns" => frame.record.raster_ns = value as u64,
                "frame.present_ns" => frame.record.present_ns = value as u64,
                "frame.present_interval_ns" => {
                    frame.record.present_interval_ns = Some(value as u64)
                }
                "frame.scene_build_ns" => frame.record.scene_build_ns = Some(value as u64),
                "frame.upload_cpu_ns" => frame.record.upload_cpu_ns = Some(value as u64),
                "frame.encode_submit_cpu_ns" => {
                    frame.record.encode_submit_cpu_ns = Some(value as u64)
                }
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
    runs: &[(String, Vec<ReportFrame>, Vec<EventRecord>)],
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
                let value = frame.metrics.get(metric).copied();
                if let Some(value) = value {
                    values.push(value);
                    if field != "total_ns" && field != "present_interval_ns" {
                        if let Some(total) =
                            frame.metrics.get("frame.total_ns").filter(|v| **v > 0.0)
                        {
                            shares.push(value / total * 100.0);
                        }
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
                let value = by_frame.get(&frame.record.frame_id).copied();
                if let Some(value) = value {
                    values.push(value);
                    let duration_metric = metric.ends_with("_ns")
                        || (metric.starts_with("marker.") && !metric.ends_with(".calls"));
                    if duration_metric {
                        if let Some(total) =
                            frame.metrics.get("frame.total_ns").filter(|v| **v > 0.0)
                        {
                            shares.push(value / total * 100.0);
                        }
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

fn report_duration_unit(metric: &ReportMetricProjection) -> Option<DurationUnit> {
    (metric.unit == Some("ns")).then(|| super::duration_unit(&[metric.max.unwrap_or_default()]))
}

fn format_report_value(metric: &str, value: f64, duration_unit: Option<DurationUnit>) -> String {
    if metric.ends_with("_ns") || metric.starts_with("marker.") {
        if let Some(unit) = duration_unit {
            super::format_duration_ns_with_unit(value, unit)
        } else {
            format!("{value:.2} ns")
        }
    } else if metric.ends_with("_bytes") {
        format!("{:.2} KiB", value / 1_024.0)
    } else {
        format!("{value:.2}")
    }
}
