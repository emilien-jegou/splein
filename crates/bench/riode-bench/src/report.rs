// Responsibility: Projects stored benchmark metrics into named reports.
//! Named report projections over stored distributions and declared timeseries.

use super::*;
use serde::Serialize;

#[derive(Clone, Default)]
pub(crate) struct ReportFrame {
    pub(super) record: FrameRecord,
    pub(super) metrics: BTreeMap<String, f64>,
}

pub(crate) fn run_report(
    session: &StoreSession,
    report: &Report,
    format: cli::OutputFormat,
) -> Result<(), String> {
    run_report_mode(session, report, format, false)
}

pub(crate) fn run_report_overview(session: &StoreSession, report: &Report) -> Result<(), String> {
    if report.overview_metrics.is_empty() {
        return Ok(());
    }
    run_report_mode(session, report, cli::OutputFormat::Text, true)
}

fn format_parameters(metadata: &session::MetadataView) -> Result<String, String> {
    metadata
        .scenario_parameters
        .iter()
        .map(|(name, value)| {
            serde_json::to_string(value)
                .map(|value| format!("{name}={value}"))
                .map_err(|error| error.to_string())
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|items| items.join(","))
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
        let metadata = session.metadata(run_id)?;
        if metadata.schema_version != 3 {
            excluded.push((
                run_id.to_string(),
                "unsupported run schema; expected 3".into(),
            ));
            continue;
        }
        let scenarios = &metadata.scenarios;
        let belongs = scenarios
            .iter()
            .any(|scenario| report.scenarios.iter().any(|id| id == scenario));
        if !belongs {
            continue;
        }
        let status = store.status(run_id)?;
        if status != "complete" {
            excluded.push((run_id.to_string(), format!("status={status}")));
            continue;
        }
        if let Err(reason) = validate_run_in_store(&store, run_id, false) {
            excluded.push((run_id.to_string(), format!("invalid run: {reason}")));
            continue;
        }
        let summary = session.summary(run_id)?;
        let events = timeseries_events_view(&summary);
        let mismatch = report
            .required_metadata
            .iter()
            .find_map(|(name, expected)| {
                let value = summary.metadata.get(name);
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
            .iter()
            .find(|scenario| report.scenarios.iter().any(|id| id == *scenario))
            .map(String::as_str)
            .unwrap_or("scenario=unknown");
        let parameters = || format_parameters(&metadata);
        let group = match report.group_by.as_str() {
            "scenario_parameters" => {
                let params = parameters()?;
                let params = if params.is_empty() { "none" } else { &params };
                format!("{scenario_name} [{params}]")
            }
            "scenario_cohort" => {
                let params = parameters()?;
                let commit = &metadata.git_sha;
                let dirty = metadata.dirty_tree;
                let catalog = &metadata.manifest_git_blob;
                format!(
                    "{scenario_name} [{}] commit={} dirty={dirty} catalog={}",
                    if params.is_empty() { "none" } else { &params },
                    &commit[..commit.len().min(8)],
                    &catalog[..catalog.len().min(8)]
                )
            }
            "scenario" => scenario_name.to_owned(),
            other => return Err(format!("unsupported report group_by {other:?}")),
        };
        let frames = timeseries_frames_view(&summary);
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

/// Per-run frames and events keyed by run label.
type GroupRuns = Vec<(String, Vec<ReportFrame>, Vec<EventRecord>)>;

fn project_report(
    report: &Report,
    groups: &BTreeMap<String, GroupRuns>,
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
                        .filter(|&_percentile| !values.is_empty())
                        .map(|percentile| {
                            (
                                format!("p{percentile}"),
                                quantile(&values, usize::from(*percentile), 100),
                            )
                        })
                        .collect();
                    // The metric's own unit, from the one place that defines it. Inferring `ns` from
                    // the id's prefix labelled every counted metric as a duration, so a report could
                    // read `frame.draw_calls: 214.00 ns` and a "share of the frame" derived from a
                    // count divided by a duration.
                    let unit =
                        config::MetricId::parse(&metric_id).map(|id| config::classify(id).0);
                    let frame_share_percentiles = if shares.is_empty() {
                        BTreeMap::new()
                    } else {
                        BTreeMap::from([
                            ("p50".into(), quantile(&shares, 1, 2)),
                            ("p95".into(), quantile(&shares, 95, 100)),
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
        print_text_table(&headings, &rows);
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
    print_text_table(&headings, &rows);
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

pub(crate) fn display_database_path(path: &str) -> String {
    std::env::var_os("HOME")
        .and_then(|home| std::path::Path::new(path).strip_prefix(home).ok())
        .map(|relative| format!("~/{}", relative.display()))
        .unwrap_or_else(|| path.to_owned())
}

fn timeseries_events_view(summary: &session::SummaryView) -> Vec<EventRecord> {
    let mut events: Vec<_> = summary
        .timeseries
        .iter()
        .filter(|(metric, _)| metric.starts_with("marker."))
        .flat_map(|(metric, points)| {
            points.iter().map(move |point| EventRecord {
                frame_id: point.frame_id,
                kind: "counter".into(),
                name: metric.clone(),
                value: Some(BenchValue::F64(point.value)),
                ..EventRecord::default()
            })
        })
        .collect();
    events.extend(
        summary
            .metadata
            .iter()
            .filter(|(name, _)| name.starts_with("backend_"))
            .map(|(name, value)| EventRecord {
                kind: "metadata".into(),
                name: name.clone(),
                value: Some(value.clone()),
                ..EventRecord::default()
            }),
    );
    events
}

fn timeseries_frames_view(summary: &session::SummaryView) -> Vec<ReportFrame> {
    let mut frames = BTreeMap::<u64, ReportFrame>::new();
    for (metric, points) in summary
        .timeseries
        .iter()
        .filter(|(metric, _)| metric.starts_with("frame."))
    {
        for point in points {
            let frame_id = point.frame_id;
            let value = point.value;
            let frame = frames.entry(frame_id).or_insert_with(|| ReportFrame {
                record: FrameRecord {
                    frame_id,
                    ..FrameRecord::default()
                },
                metrics: BTreeMap::new(),
            });
            frame.metrics.insert(metric.clone(), value);
            match metric.as_str() {
                "frame.total_ns" => frame.record.total_ns = whole(value),
                "frame.reactivity_ns" => frame.record.reactivity_ns = whole(value),
                "frame.layout_ns" => frame.record.layout_ns = whole(value),
                "frame.spatial_ns" => frame.record.spatial_ns = whole(value),
                "frame.compile_ns" => frame.record.compile_ns = whole(value),
                "frame.raster_ns" => frame.record.raster_ns = whole(value),
                "frame.present_ns" => frame.record.present_ns = whole(value),
                "frame.present_interval_ns" => {
                    frame.record.present_interval_ns = Some(whole(value))
                }
                "frame.scene_build_ns" => frame.record.scene_build_ns = Some(whole(value)),
                "frame.upload_cpu_ns" => frame.record.upload_cpu_ns = Some(whole(value)),
                "frame.encode_submit_cpu_ns" => {
                    frame.record.encode_submit_cpu_ns = Some(whole(value))
                }
                _ => {}
            }
        }
    }
    frames.into_values().collect()
}

pub(crate) fn bench_value_string(value: &BenchValue) -> String {
    match value {
        BenchValue::Bool(value) => value.to_string(),
        BenchValue::I64(value) => value.to_string(),
        BenchValue::U64(value) => value.to_string(),
        BenchValue::F64(value) => value.to_string(),
        BenchValue::String(value) => value.clone(),
    }
}

pub(crate) fn report_metric_values(
    metric: &str,
    runs: &[(String, Vec<ReportFrame>, Vec<EventRecord>)],
) -> (Vec<f64>, Vec<f64>) {
    match metric.strip_prefix("frame.") {
        Some(field) => frame_metric_values(metric, field, runs),
        None => event_metric_values(metric, runs),
    }
}

fn frame_metric_values(
    metric: &str,
    field: &str,
    runs: &[(String, Vec<ReportFrame>, Vec<EventRecord>)],
) -> (Vec<f64>, Vec<f64>) {
    let mut values = Vec::new();
    let mut shares = Vec::new();
    for (_, frames, events) in runs {
        if field == "present_ns" && renderer(events) == Some("wgpu") {
            continue;
        }
        for frame in frames {
            let Some(value) = frame.metrics.get(metric).copied() else {
                continue;
            };
            values.push(value);
            if let Some(share) = frame_share(field, value, frame) {
                shares.push(share);
            }
        }
    }
    (values, shares)
}

fn renderer(events: &[EventRecord]) -> Option<&str> {
    events.iter().find_map(|event| {
        (event.kind == "metadata" && event.name == "backend_renderer")
            .then_some(match event.value.as_ref() {
                Some(BenchValue::String(value)) => Some(value.as_str()),
                _ => None,
            })
            .flatten()
    })
}

fn frame_share(field: &str, value: f64, frame: &ReportFrame) -> Option<f64> {
    // Only a duration can be a share of the frame. `total_ns` is the whole it would be a share of,
    // and `present_interval_ns` is the gap between frames rather than time inside one — so both are
    // excluded, and so is every count: a triangle count over a frame duration is a number with no
    // meaning that still printed as a percentage beside the ones that have one.
    if !field.ends_with("_ns") || matches!(field, "total_ns" | "present_interval_ns") {
        return None;
    }
    frame
        .metrics
        .get("frame.total_ns")
        .filter(|total| **total > 0.0)
        .map(|total| value / total * 100.0)
}

fn event_metric_values(
    metric: &str,
    runs: &[(String, Vec<ReportFrame>, Vec<EventRecord>)],
) -> (Vec<f64>, Vec<f64>) {
    let mut values = Vec::new();
    let mut shares = Vec::new();
    for (_, frames, events) in runs {
        let by_frame = event_values_by_frame(metric, events);
        for frame in frames {
            let Some(value) = by_frame.get(&frame.record.frame_id).copied() else {
                continue;
            };
            values.push(value);
            if event_metric_is_duration(metric) {
                if let Some(total) = frame
                    .metrics
                    .get("frame.total_ns")
                    .filter(|total| **total > 0.0)
                {
                    shares.push(value / total * 100.0);
                }
            }
        }
    }
    (values, shares)
}

fn event_values_by_frame(metric: &str, events: &[EventRecord]) -> BTreeMap<u64, f64> {
    let mut by_frame = BTreeMap::<u64, f64>::new();
    for event in events {
        if event.kind != "counter" || event.name != metric {
            continue;
        }
        if let Some(value) = event_validation::numeric_event_value(event.value.as_ref()) {
            *by_frame.entry(event.frame_id).or_default() += value;
        }
    }
    by_frame
}

fn event_metric_is_duration(metric: &str) -> bool {
    metric.ends_with("_ns") || (metric.starts_with("marker.") && !metric.ends_with(".calls"))
}

pub(crate) fn quantile(values: &[f64], numerator: usize, denominator: usize) -> f64 {
    let mut values = values.to_vec();
    values.sort_by(f64::total_cmp);
    let index = sample_position(values.len(), numerator, denominator);
    values.get(index).copied().unwrap_or(f64::NAN)
}

fn report_duration_unit(metric: &ReportMetricProjection) -> Option<DurationUnit> {
    (metric.unit == Some("ns")).then(|| duration_unit(&[metric.max.unwrap_or_default()]))
}

fn format_report_value(metric: &str, value: f64, duration_unit: Option<DurationUnit>) -> String {
    if event_metric_is_duration(metric) {
        if let Some(unit) = duration_unit {
            format_duration_ns_with_unit(value, unit)
        } else {
            format!("{value:.2} ns")
        }
    } else if metric.ends_with("_bytes") {
        format!("{:.2} KiB", value / 1_024.0)
    } else {
        format!("{value:.2}")
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn report_quantiles_follow_summary_nearest_rank_policy() {
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 50, 100), 2.0);
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 95, 100), 4.0);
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
    fn only_a_duration_has_a_share_of_the_frame() {
        let frame = ReportFrame {
            record: FrameRecord::default(),
            metrics: BTreeMap::from([
                ("frame.total_ns".to_owned(), 16_000.0),
                ("frame.raster_ns".to_owned(), 4_000.0),
                ("frame.draw_calls".to_owned(), 214.0),
                ("frame.uploaded_bytes".to_owned(), 4_096.0),
            ]),
        };
        assert_eq!(frame_share("raster_ns", 4_000.0, &frame), Some(25.0));
        // The whole the share is taken of, the gap between frames, a count and a byte total: none
        // of them is time spent inside the frame.
        for field in ["total_ns", "present_interval_ns", "draw_calls", "uploaded_bytes"] {
            assert_eq!(frame_share(field, 1.0, &frame), None, "{field}");
        }
    }

    #[test]
    fn a_marker_call_count_is_not_rendered_as_a_duration() {
        assert_eq!(format_report_value("marker.text_cache.calls", 16.0, None), "16.00");
        assert_eq!(
            format_report_value("marker.text_cache", 900.0, None),
            "900.00 ns"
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
        let point = |sample_index: u64, frame_id: u64, value: f64| session::TimeseriesView {
            sample_index,
            frame_id,
            value,
        };
        let summary = session::SummaryView {
            timeseries: BTreeMap::from([
                (
                    "frame.total_ns".into(),
                    vec![point(0, 1, 10.0), point(1, 3, 30.0)],
                ),
                ("frame.layout_ns".into(), vec![point(0, 2, 7.0)]),
            ]),
            ..Default::default()
        };
        let frames = timeseries_frames_view(&summary);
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
