// Responsibility: Runs benchmark commands, reports, comparisons, and stored-run validation.

use clap::Parser;
mod cli;
use cli::{Cli, Command};
use riode_bench::{
    frame_metric_is_optional, frame_triangles, BenchStore, BenchValue, EventRecord, FrameRecord,
    TreatmentActionSeries,
};
mod config;
mod event_validation;
mod report;
mod session;
mod stats;
mod summary_validation;
use session::StoreSession;
use stats::*;
mod runner;
use config::{load_manifest_file, Manifest, Report, Scenario, Target};
use report::*;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    process::{Command as ProcessCommand, ExitCode},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy)]
struct CompareThresholds {
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    critical_pct: f64,
}

#[derive(Clone, Copy)]
struct ComparePolicy<'a> {
    thresholds: CompareThresholds,
    statistic: &'a str,
    directions: &'a MetricDirections,
}

#[derive(Clone, Copy)]
struct StatisticPolicy<'a> {
    noise_floor_percent: f64,
    statistic: &'a str,
    direction: config::MetricDirection,
}

/// The policy the tests mean when they name a noise floor and a direction: the paired estimate is
/// a median, so the statistic is `p50`. `metric_assessment` reads only the floor and the direction.
#[cfg(test)]
fn median_policy(
    noise_floor_percent: f64,
    direction: config::MetricDirection,
) -> StatisticPolicy<'static> {
    StatisticPolicy {
        noise_floor_percent,
        statistic: "p50",
        direction,
    }
}

#[derive(Clone, Copy)]
struct RunPair<'a> {
    baseline: &'a str,
    candidate: &'a str,
}

#[derive(Clone, Copy)]
struct CriticalPolicy<'a> {
    critical_pct: f64,
    directions: &'a MetricDirections,
}

struct CompareOptions {
    runs: Vec<String>,
    git_ref: Option<String>,
    exploratory: bool,
    noise_floor_percent: f64,
    metrics: Vec<String>,
    fail_on_regression: bool,
}

#[allow(clippy::too_many_lines)]
fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let Cli {
        manifest,
        store,
        command,
    } = cli;
    let session = StoreSession::new(store.unwrap_or_else(default_store_path));
    let manifest_file = manifest;
    let manifest = load_manifest_file(&manifest_file)
        .map_err(|error| format!("{}: {error}", manifest_file.display()))?;
    let directions = metric_directions(&manifest.metrics)?;

    match command {
        Command::List => print_manifest_list(&manifest),
        Command::Audit => audit_workspace(&manifest)?,
        Command::Scenarios => print_scenarios(&manifest),
        Command::Markers => print_markers(&manifest),
        Command::Runs => print_runs(&session)?,
        Command::Show {
            path,
            parameters,
            tags,
            json,
            diff,
            exploratory,
            noise_floor_percent,
            metrics,
            fail_on_regression,
        } => {
            run_show(
                &session,
                &manifest,
                &manifest_file,
                &directions,
                ShowOptions {
                    path,
                    parameters,
                    tags,
                    json,
                    diff,
                    exploratory,
                    noise_floor_percent,
                    metrics,
                    fail_on_regression,
                },
            )?;
        }
        Command::Prune { keep, apply } => {
            let store = session.store()?;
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
            let output = session.root().to_path_buf();
            if target == "all" {
                runner::record_all_targets(&manifest, &manifest_file, output)?;
            } else {
                runner::record_target(&manifest, &manifest_file, &target, output)?;
            }
        }
        Command::Climb { scenario } => {
            let output = session.root().to_path_buf();
            let outcome = runner::climb_scenario(&manifest, &manifest_file, &scenario, output)?;
            print_climb(&outcome)?;
        }
        Command::Climbs => print_climbs(&session)?,
        Command::Validate { run } => validate_run(&session, &run)?,
        Command::Compare {
            runs,
            git_ref,
            exploratory,
            noise_floor_percent,
            metrics,
            fail_on_regression,
        } => run_compare(
            &session,
            &manifest,
            &manifest_file,
            &directions,
            CompareOptions {
                runs,
                git_ref,
                exploratory,
                noise_floor_percent,
                metrics,
                fail_on_regression,
            },
        )?,
        Command::CompareRepeated {
            baseline,
            candidate,
            exploratory,
            noise_floor_percent,
            metrics,
            fail_on_regression,
        } => compare_repeated_runs(CompareRequest {
            session: &session,
            baseline_ids: &baseline,
            candidate_ids: &candidate,
            exploratory,
            noise_floor_percent,
            fail_on_regression,
            critical_pct: manifest.thresholds.critical_pct,
            requested_metrics: &metrics,
            statistic: "p50",
            directions: &directions,
        })?,
        Command::Scale {
            parameter,
            metric,
            runs,
            exploratory,
        } => scale_runs(&session, &parameter, &metric, &runs, exploratory)?,
    }
    Ok(())
}

fn print_manifest_list(manifest: &Manifest) {
    for target in &manifest.targets {
        println!("{} ({})", target.id, target.package);
        for scenario in manifest
            .scenarios
            .iter()
            .filter(|scenario| scenario.target == target.id)
        {
            println!(
                "  {} — {} (tags: [{}], parameters: {:?}, capture: {}, primary: {} {}; repetitions: {})",
                scenario.id,
                scenario.description,
                scenario.tags.join(", "),
                scenario.parameters,
                scenario.capture,
                scenario.primary_metric.metric.id(),
                scenario.primary_metric.statistic,
                scenario.repetitions,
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

fn print_scenarios(manifest: &Manifest) {
    for scenario in &manifest.scenarios {
        println!(
            "{} → {} | primary={} {} | warmup={} sample={} @ {}Hz | repetitions={} timeout={}s",
            scenario.id,
            scenario.target,
            scenario.primary_metric.metric.id(),
            scenario.primary_metric.statistic,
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
        println!("  tags: {:?}", scenario.tags);
        println!("  workload parameters: {:?}", scenario.parameters);
    }
}

fn print_markers(manifest: &Manifest) {
    for marker in &manifest.markers {
        println!("{}", marker.id());
    }
}

fn print_runs(session: &StoreSession) -> Result<(), String> {
    let run_ids = session.run_ids()?;
    let store = session.store()?;
    for run_id in run_ids.iter() {
        let status = store.status(run_id).unwrap_or_else(|_| "unknown".into());
        let metadata = store
            .metadata(run_id)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .unwrap_or_default();
        println!(
            "{run_id} [{status}] {}",
            metadata["target_id"].as_str().unwrap_or("unknown target")
        );
    }
    Ok(())
}

/// Print a finished ladder: every rung, then the frontier it exists to report.
///
/// A rung that could not run at all is shown with its error rather than dropped, because a ladder
/// that stopped on a crash and one that stopped on a slow frame are different findings.
fn print_climb(outcome: &runner::ClimbOutcome) -> Result<(), String> {
    let budget = format!(
        "{} {} ≤ {}",
        outcome.budget_metric,
        outcome.budget_statistic,
        if outcome.budget_metric.ends_with("_ns") {
            format_auto_duration_ns(outcome.budget_max)
        } else {
            format!("{:.2}", outcome.budget_max)
        }
    );
    println!(
        "Climbing {} on {} against {budget}",
        outcome.scenario, outcome.parameter
    );
    for step in &outcome.steps {
        let measured = match step.value {
            Some(value) if outcome.budget_metric.ends_with("_ns") => format_auto_duration_ns(value),
            Some(value) => format!("{value:.2}"),
            None => "-".to_owned(),
        };
        println!(
            "  {:>10}  {:>10}  {}  {}",
            step.load,
            measured,
            if step.passed { "pass" } else { "FAIL" },
            step.error.as_deref().unwrap_or("")
        );
    }
    // A ladder that never passed is a measurement — "this build cannot drive the cheapest rung" —
    // and not a command failure, so it reports a frontier of none and says why in its own line.
    let Some(frontier) = outcome.max_passing_load else {
        let first = outcome.steps.first();
        let why = match (
            first.and_then(|step| step.error.as_deref()),
            first.and_then(|step| step.value),
        ) {
            (Some(error), _) => format!("its cheapest rung could not run: {error}"),
            (None, Some(value)) => format!("its cheapest rung measured {value}"),
            (None, None) => "its cheapest rung recorded nothing".to_owned(),
        };
        println!("Load pass count: 0 rungs, frontier none (climb {})", outcome.climb_id);
        println!("  {why}");
        return Ok(());
    };
    let ladder = outcome
        .steps
        .iter()
        .filter(|step| step.passed)
        .count();
    println!(
        "Load pass count: {ladder} rungs, frontier {frontier} {} (climb {})",
        outcome.parameter, outcome.climb_id
    );
    Ok(())
}

/// Print every stored ladder's frontier: the level each build stopped coping at.
fn print_climbs(session: &StoreSession) -> Result<(), String> {
    let store = session.store()?;
    let climb_ids = store.list_climbs()?;
    if climb_ids.is_empty() {
        println!("No load climbs in this store.");
        return Ok(());
    }
    for climb_id in climb_ids {
        let record: serde_json::Value = serde_json::from_slice(&store.climb(&climb_id)?)
            .map_err(|error| format!("climb {climb_id} is not valid JSON: {error}"))?;
        println!(
            "{climb_id}  {}  {} frontier {}",
            record["scenario"].as_str().unwrap_or("?"),
            record["parameter"].as_str().unwrap_or("?"),
            record["max_passing_load"]
                .as_u64()
                .map_or_else(|| "none".to_owned(), |load| load.to_string()),
        );
    }
    Ok(())
}

fn run_compare(
    session: &StoreSession,
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    directions: &MetricDirections,
    options: CompareOptions,
) -> Result<(), String> {
    let CompareOptions {
        runs,
        git_ref,
        exploratory,
        noise_floor_percent,
        metrics,
        fail_on_regression,
    } = options;
    match (git_ref, runs.as_slice()) {
        (Some(git_ref), [scenario]) => compare_reference(ReferenceRequest {
            current_manifest: manifest,
            directions,
            current_manifest_file: manifest_file,
            session,
            git_ref: &git_ref,
            scenario_id: scenario,
            exploratory,
            noise_floor_percent,
            fail_on_regression,
            critical_pct: manifest.thresholds.critical_pct,
            requested_metrics: &metrics,
            selected_parameters: None,
        }),
        (Some(_), _) => Err("compare --ref requires exactly one scenario ID".into()),
        (None, [baseline, candidates @ ..]) if !candidates.is_empty() => {
            let policy = ComparePolicy {
                thresholds: CompareThresholds {
                    exploratory,
                    noise_floor_percent,
                    fail_on_regression,
                    critical_pct: manifest.thresholds.critical_pct,
                },
                statistic: "p50",
                directions,
            };
            if candidates.len() == 1 {
                compare_runs_selected(session, baseline, &candidates[0], policy, &metrics)
            } else {
                compare_matrix(session, baseline, candidates, policy, &metrics)
            }
        }
        (None, _) => Err(
            "compare requires a baseline and one or more candidates, or --ref <git-ref> <scenario>"
                .into(),
        ),
    }
}

struct ShowOptions {
    path: Vec<String>,
    parameters: Vec<String>,
    tags: Vec<String>,
    json: bool,
    diff: Option<String>,
    exploratory: bool,
    noise_floor_percent: f64,
    metrics: Vec<String>,
    fail_on_regression: bool,
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)]
fn run_show(
    session: &StoreSession,
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    directions: &MetricDirections,
    options: ShowOptions,
) -> Result<(), String> {
    let ShowOptions {
        path,
        parameters,
        tags,
        json,
        diff,
        exploratory,
        noise_floor_percent,
        metrics,
        fail_on_regression,
    } = options;
    let target = resolve_show_target(&path, manifest, session)?;
    let target = match target {
        ShowTarget::Run(run) => {
            show_run(
                session,
                &run,
                if json {
                    cli::OutputFormat::Json
                } else {
                    cli::OutputFormat::Text
                },
            )?;
            return Ok(());
        }
        target => target,
    };
    let target = match target {
        ShowTarget::Report(report_id) => {
            let report = manifest
                .reports
                .iter()
                .find(|report| report.id == report_id)
                .expect("resolved report exists");
            run_report(
                session,
                report,
                if json {
                    cli::OutputFormat::Json
                } else {
                    cli::OutputFormat::Text
                },
            )?;
            return Ok(());
        }
        target => target,
    };
    let (scenario, namespace, reports_only, include_reports) = match target {
        ShowTarget::Reports(namespace) => (None, Some(namespace), true, true),
        ShowTarget::View {
            scenario,
            namespace,
            include_reports,
        } => (scenario, namespace, false, include_reports),
        ShowTarget::Run(_) | ShowTarget::Report(_) => unreachable!(),
    };
    let action = || {
        run_show_action(ShowAction {
            session,
            manifest,
            manifest_file,
            directions,
            scenario: scenario.as_deref(),
            namespace: namespace.as_deref(),
            reports_only,
            include_reports,
            parameters: &parameters,
            tags: &tags,
            diff: diff.as_deref(),
            exploratory,
            noise_floor_percent,
            fail_on_regression,
            metrics,
        })
    };
    if json {
        let (_, output) = capture_stdout(action)?;
        match serde_json::from_str::<serde_json::Value>(&output) {
            Ok(value) => println!(
                "{}",
                serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?
            ),
            Err(_) => println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "type": "riode-bench-stats-text",
                    "output": output,
                }))
                .map_err(|error| error.to_string())?
            ),
        }
    } else {
        action()?;
    }

    Ok(())
}

struct ShowAction<'a> {
    session: &'a StoreSession,
    manifest: &'a Manifest,
    manifest_file: &'a std::path::Path,
    directions: &'a MetricDirections,
    scenario: Option<&'a str>,
    namespace: Option<&'a str>,
    reports_only: bool,
    include_reports: bool,
    parameters: &'a [String],
    tags: &'a [String],
    diff: Option<&'a str>,
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    metrics: Vec<String>,
}

fn run_show_action(action: ShowAction<'_>) -> Result<(), String> {
    let ShowAction {
        session,
        manifest,
        manifest_file,
        directions,
        scenario,
        namespace,
        reports_only,
        include_reports,
        parameters,
        tags,
        diff,
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        metrics,
    } = action;

    if reports_only {
        let reports = reports_for_namespace(manifest, namespace);
        if reports.is_empty() {
            return Err(format!(
                "no reports configured for namespace {:?}",
                namespace.unwrap_or_default()
            ));
        }
        for report in reports {
            run_report(session, report, cli::OutputFormat::Text)?;
        }
        return Ok(());
    }
    let requested_parameters = parse_parameter_selectors(parameters)?;
    let Some(scenario) = scenario else {
        return show_suite_overview(SuiteOverview {
            session,
            manifest,
            namespace,
            tags,
            requested_parameters: &requested_parameters,
            diff,
            include_reports,
            exploratory,
            noise_floor_percent,
            fail_on_regression,
            directions,
        });
    };
    show_named_scenario(NamedScenario {
        session,
        manifest,
        manifest_file,
        directions,
        scenario,
        requested_parameters: &requested_parameters,
        tags,
        diff,
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        metrics,
    })
}

struct NamedScenario<'a> {
    session: &'a StoreSession,
    manifest: &'a Manifest,
    manifest_file: &'a std::path::Path,
    directions: &'a MetricDirections,
    scenario: &'a str,
    requested_parameters: &'a BTreeMap<String, config::ParameterValue>,
    tags: &'a [String],
    diff: Option<&'a str>,
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    metrics: Vec<String>,
}

fn show_named_scenario(action: NamedScenario<'_>) -> Result<(), String> {
    let metrics_were_selected = !action.metrics.is_empty();
    let scenario_definition = action
        .manifest
        .scenarios
        .iter()
        .find(|item| item.id == action.scenario)
        .ok_or_else(|| {
            format!(
                "unknown scenario ID {:?}; use `scenarios` to list scenarios",
                action.scenario
            )
        })?;
    if !action
        .tags
        .iter()
        .all(|tag| scenario_definition.tags.contains(tag))
    {
        return Err(format!(
            "scenario {:?} does not match all requested tags",
            action.scenario
        ));
    }
    let parameter_combinations =
        selected_parameter_combinations(scenario_definition, action.requested_parameters)?;
    if parameter_combinations.len() != 1 {
        return show_multi_parameter_scenario(&action, scenario_definition);
    }
    let scenario_parameters = parameter_combinations[0].clone();
    let metrics = if action.metrics.is_empty() {
        let mut defaults = vec![scenario_definition.primary_metric.metric.id().to_owned()];
        let startup_metric = config::MetricId::SystemProcessStartToFirstRenderNs.id();
        if scenario_definition
            .demanded_metrics
            .iter()
            .any(|metric| metric.id() == startup_metric)
        {
            defaults.push(startup_metric.to_owned());
        }
        defaults
    } else {
        action.metrics.clone()
    };
    let mut action = action;
    action.metrics = metrics;
    show_single_parameter_scenario(
        action,
        scenario_definition,
        &scenario_parameters,
        metrics_were_selected,
    )
}

fn show_multi_parameter_scenario(
    action: &NamedScenario<'_>,
    scenario: &Scenario,
) -> Result<(), String> {
    if !action.metrics.is_empty() {
        return Err(
            "selecting custom metrics is not supported in a multi-parameter overview".into(),
        );
    }
    match action.diff {
        None => print_all_stats(
            action.session,
            std::slice::from_ref(scenario),
            action.requested_parameters,
        ),
        Some("@last") => print_all_stats_diff(
            action.session,
            std::slice::from_ref(scenario),
            action.requested_parameters,
            CompareThresholds {
                exploratory: action.exploratory,
                noise_floor_percent: action.noise_floor_percent,
                fail_on_regression: action.fail_on_regression,
                critical_pct: action.manifest.thresholds.critical_pct,
            },
            action.directions,
        ),
        Some(_) => {
            Err("multi-parameter scenario comparisons currently support only `--diff @last`".into())
        }
    }
}

fn show_single_parameter_scenario(
    action: NamedScenario<'_>,
    scenario_definition: &Scenario,
    scenario_parameters: &BTreeMap<String, config::ParameterValue>,
    metrics_were_selected: bool,
) -> Result<(), String> {
    let NamedScenario {
        session,
        manifest,
        manifest_file,
        directions,
        scenario,
        diff,
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        metrics,
        ..
    } = action;
    match diff {
        None => {
            let groups = complete_scenario_run_groups(session, scenario, scenario_parameters)?;
            let latest = groups.last().ok_or_else(|| {
                format!("no complete repetition group found for scenario {scenario:?}")
            })?;
            print_scenario_stats(ScenarioReport {
                session,
                scenario,
                run_ids: latest,
                requested_metrics: &metrics,
                primary_metric: &scenario_definition.primary_metric,
                scenario_parameters,
                metrics_were_selected,
            })?;
        }
        Some("@last") => {
            let groups = complete_scenario_run_groups(session, scenario, scenario_parameters)?;
            if groups.len() < 2 {
                return Err(format!(
                            "stats --diff @last needs two complete repetition groups for {scenario:?}; found {}",
                            groups.len()
                        ));
            }
            let candidate = groups[groups.len() - 1].clone();
            let baseline = groups[groups.len() - 2].clone();
            println!(
                "Scenario: {scenario} [{}] | primary metric {} ({})",
                display_parameters(scenario_parameters),
                scenario_definition.primary_metric.metric.id(),
                scenario_definition.primary_metric.statistic
            );
            if candidate.len() >= 3 {
                compare_repeated_runs(CompareRequest {
                    session,
                    baseline_ids: &baseline,
                    candidate_ids: &candidate,
                    exploratory,
                    noise_floor_percent,
                    fail_on_regression,
                    critical_pct: manifest.thresholds.critical_pct,
                    requested_metrics: &metrics,
                    statistic: scenario_definition.primary_metric.statistic.as_str(),
                    directions,
                })?;
            } else {
                compare_small_run_groups(
                    session,
                    &baseline,
                    &candidate,
                    ComparePolicy {
                        thresholds: CompareThresholds {
                            exploratory,
                            noise_floor_percent,
                            fail_on_regression,
                            critical_pct: manifest.thresholds.critical_pct,
                        },
                        statistic: scenario_definition.primary_metric.statistic.as_str(),
                        directions,
                    },
                    &metrics,
                )?;
            }
        }
        Some(other) => {
            compare_reference(ReferenceRequest {
                current_manifest: manifest,
                directions,
                current_manifest_file: manifest_file,
                session,
                git_ref: other,
                scenario_id: scenario,
                exploratory,
                noise_floor_percent,
                fail_on_regression,
                critical_pct: manifest.thresholds.critical_pct,
                requested_metrics: &metrics,
                selected_parameters: Some(vec![scenario_parameters.clone()]),
            })?;
        }
    }
    Ok(())
}

struct SuiteOverview<'a> {
    session: &'a StoreSession,
    manifest: &'a Manifest,
    namespace: Option<&'a str>,
    tags: &'a [String],
    requested_parameters: &'a BTreeMap<String, config::ParameterValue>,
    diff: Option<&'a str>,
    include_reports: bool,
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    directions: &'a MetricDirections,
}

fn show_suite_overview(overview: SuiteOverview<'_>) -> Result<(), String> {
    let SuiteOverview {
        session,
        manifest,
        namespace,
        tags,
        requested_parameters,
        diff,
        include_reports,
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        directions,
    } = overview;
    let selected: Vec<_> = manifest
        .scenarios
        .iter()
        .filter(|item| {
            namespace.is_none_or(|namespace| item.namespace.as_deref() == Some(namespace))
        })
        .filter(|item| {
            tags.iter()
                .all(|tag| item.tags.iter().any(|known| known == tag))
        })
        .filter(|item| {
            requested_parameters
                .keys()
                .all(|name| item.parameters.contains_key(name))
        })
        .cloned()
        .collect();
    if selected.is_empty() {
        return Err(format!("no scenarios match tags [{}]", tags.join(", ")));
    }
    if let Some(selector) = diff {
        if selector != "@last" {
            return Err(
                "suite-wide stats currently supports only `--diff @last`; compare a named scenario for a revision diff"
                    .into(),
            );
        }
        return print_all_stats_diff(
            session,
            &selected,
            requested_parameters,
            CompareThresholds {
                exploratory,
                noise_floor_percent,
                fail_on_regression,
                critical_pct: manifest.thresholds.critical_pct,
            },
            directions,
        );
    }
    print_all_stats(session, &selected, requested_parameters)?;
    if include_reports {
        for report in reports_for_namespace(manifest, namespace)
            .into_iter()
            .filter(|report| !report.overview_metrics.is_empty())
        {
            run_report_overview(session, report)?;
        }
    }
    Ok(())
}

/// The runs a stored ladder cites.
///
/// A climb's rungs are ordinary complete runs, so pruning would remove them like any other and leave
/// a frontier whose evidence is gone. They are the record's whole support, so they are not candidates.
fn climb_cited_runs(store: &BenchStore) -> Result<std::collections::BTreeSet<String>, String> {
    let mut cited = std::collections::BTreeSet::new();
    for climb_id in store.list_climbs()? {
        let record: serde_json::Value = serde_json::from_slice(&store.climb(&climb_id)?)
            .map_err(|error| format!("climb {climb_id} is not valid JSON: {error}"))?;
        for step in record["steps"].as_array().into_iter().flatten() {
            if let Some(run_id) = step["run_id"].as_str() {
                cited.insert(run_id.to_owned());
            }
        }
    }
    Ok(cited)
}

fn prune_candidates(store: &BenchStore, keep: usize) -> Result<Vec<String>, String> {
    let cited = climb_cited_runs(store)?;
    let mut completed = Vec::new();
    for run_id in store.list_runs()? {
        if store.status(&run_id)? != "complete" || cited.contains(&run_id) {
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

fn complete_scenario_run_groups(
    session: &StoreSession,
    scenario: &str,
    parameters: &BTreeMap<String, config::ParameterValue>,
) -> Result<Vec<Vec<String>>, String> {
    let parameter_key = serde_json::to_string(parameters).map_err(|error| error.to_string())?;
    let ledger = session.run_ledger()?;
    let selection = (scenario.to_owned(), parameter_key);
    let entries = ledger.by_selection.get(&selection);
    let mut groups =
        BTreeMap::<String, (u64, std::rc::Rc<serde_json::Value>, BTreeMap<u64, String>)>::new();
    for entry in entries.into_iter().flatten() {
        let metadata = &entry.metadata;
        let repetition = metadata["repetition_index"]
            .as_u64()
            .ok_or_else(|| format!("run {:?} has no repetition index", entry.run_id))?;
        let started = metadata["started_unix_ns"]
            .as_u64()
            .ok_or_else(|| format!("run {:?} has no valid started_unix_ns", entry.run_id))?;
        let group = groups
            .entry(entry.group_key.clone())
            .or_insert_with(|| (started, std::rc::Rc::clone(metadata), BTreeMap::new()));
        group.0 = group.0.min(started);
        if group.2.insert(repetition, entry.run_id.clone()).is_some() {
            return Err(format!(
                "duplicate repetition {repetition} in a completed run group"
            ));
        }
    }

    let mut complete = Vec::new();
    for (group_key, (started, metadata, runs)) in groups {
        let expected = metadata["repetitions"]
            .as_u64()
            .ok_or_else(|| "scenario run metadata has no repetition count".to_owned())?;
        if runs.len() as u64 == expected && (1..=expected).all(|index| runs.contains_key(&index)) {
            complete.push((
                started,
                group_key.clone(),
                runs.into_values().collect::<Vec<_>>(),
            ));
        }
    }
    // The grouped BTreeMap restores canonical-key tie order; stable sorting by
    // start preserves that order for equal timestamps.
    complete.sort_by_key(|(started, _, _)| *started);
    Ok(complete.into_iter().map(|(_, _, runs)| runs).collect())
}

#[derive(Default)]
struct SuiteMarkerAggregate {
    values_ns: Vec<f64>,
    budget_percent: Vec<f64>,
    work_percent: Vec<f64>,
}

#[derive(Default)]
struct SuiteMetrics {
    frame_metrics: BTreeMap<String, SuiteMarkerAggregate>,
    markers: BTreeMap<String, SuiteMarkerAggregate>,
    cpu_user_ns: f64,
    cpu_system_ns: f64,
    rss_peak_bytes: u64,
    rss_sum_bytes: f64,
    rss_sample_count: u64,
    gpu_utilization: Vec<f64>,
}

impl SuiteMetrics {
    fn collect_run(
        &mut self,
        session: &StoreSession,
        store: &BenchStore,
        run_id: &str,
    ) -> Result<(Option<f64>, Vec<f64>), String> {
        let startup_budget = startup_frame_budget_percent(store, run_id)?;
        let startup = session_metric_values(
            session,
            store,
            run_id,
            "system.process_start_to_first_render_ns",
        )?;
        let summary = session.summary(run_id)?;
        let pacing_hz = session.metadata(run_id)?.pacing_hz;
        let frame_times = run_frame_times(session, store, run_id)?;
        self.collect_frame_metrics(session, store, run_id, pacing_hz, &frame_times, &summary)?;
        self.collect_semantic_metrics(session, store, run_id, pacing_hz, &frame_times, &summary)?;
        self.collect_resources(session, store, run_id, &summary)?;
        Ok((startup_budget, startup))
    }

    #[allow(clippy::too_many_arguments)] // The three collectors read the same facts of one completed run.
    fn collect_frame_metrics(
        &mut self,
        session: &StoreSession,
        store: &BenchStore,
        run_id: &str,
        pacing_hz: u64,
        frame_times: &BTreeMap<String, BTreeMap<u64, f64>>,
        summary: &session::SummaryView,
    ) -> Result<(), String> {
        for metric in summary
            .metrics
            .keys()
            .filter(|metric| metric.ends_with("_ns"))
        {
            let values = session_metric_values(session, store, run_id, metric)?;
            let aggregate = self.frame_metrics.entry(metric.clone()).or_default();
            aggregate.values_ns.extend(values.iter().copied());
            if metric != "frame.present_interval_ns" && pacing_hz > 0 {
                aggregate.budget_percent.extend(
                    values
                        .iter()
                        .filter_map(|value| budget_percent(*value, Some(pacing_hz))),
                );
            }
            aggregate
                .work_percent
                .extend(work_share_values(frame_times, metric));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)] // The three collectors read the same facts of one completed run.
    fn collect_semantic_metrics(
        &mut self,
        session: &StoreSession,
        store: &BenchStore,
        run_id: &str,
        pacing_hz: u64,
        frame_times: &BTreeMap<String, BTreeMap<u64, f64>>,
        summary: &session::SummaryView,
    ) -> Result<(), String> {
        for metric in summary.semantic_metrics.keys() {
            let values = session_metric_values(session, store, run_id, metric)?;
            let aggregate = self.markers.entry(metric.clone()).or_default();
            aggregate.values_ns.extend(values.iter().copied());
            if pacing_hz > 0 {
                aggregate.budget_percent.extend(
                    values
                        .iter()
                        .filter_map(|value| budget_percent(*value, Some(pacing_hz))),
                );
            }
            aggregate
                .work_percent
                .extend(work_share_values(frame_times, metric));
        }
        Ok(())
    }

    fn collect_resources(
        &mut self,
        session: &StoreSession,
        store: &BenchStore,
        run_id: &str,
        summary: &session::SummaryView,
    ) -> Result<(), String> {
        for (metric, total) in [
            ("system.process_cpu_user_ns", &mut self.cpu_user_ns),
            ("system.process_cpu_system_ns", &mut self.cpu_system_ns),
        ] {
            if let Some(value) = session_metric_values(session, store, run_id, metric)?.first() {
                *total += *value;
            }
        }
        self.gpu_utilization.extend(session_metric_values(
            session,
            store,
            run_id,
            "system.gpu_utilization_pct",
        )?);
        self.rss_peak_bytes = self.rss_peak_bytes.max(
            summary
                .process_memory
                .as_ref()
                .map(|memory| memory.peak_bytes)
                .unwrap_or_default(),
        );
        let rss_samples = session_process_rss_samples(session, store, run_id)?;
        if !rss_samples.is_empty() {
            self.rss_sum_bytes += rss_samples.iter().sum::<f64>();
            self.rss_sample_count += rss_samples.len() as u64;
        } else if let Some(memory) = summary.process_memory.as_ref() {
            let sample_count = memory.sample_count as u64;
            self.rss_sum_bytes += memory.mean_bytes * sample_count as f64;
            self.rss_sample_count += sample_count;
        }
        Ok(())
    }
}

fn aggregate_timing_rows(
    aggregates: &BTreeMap<String, SuiteMarkerAggregate>,
    active_only: bool,
) -> Vec<Vec<String>> {
    let mut rows = aggregates
        .iter()
        .filter_map(|(metric, aggregate)| {
            if aggregate.values_ns.is_empty()
                || (active_only && !aggregate.values_ns.iter().any(|value| *value != 0.0))
            {
                return None;
            }
            let stats = distribution(&aggregate.values_ns);
            let unit = duration_unit(&[stats.max]);
            let budget = (!aggregate.budget_percent.is_empty())
                .then(|| distribution(&aggregate.budget_percent));
            let work =
                (!aggregate.work_percent.is_empty()).then(|| distribution(&aggregate.work_percent));
            Some(vec![
                metric.to_owned(),
                aggregate.values_ns.len().to_string(),
                format_duration_ns_with_unit(stats.mean, unit),
                format_duration_ns_with_unit(stats.p50, unit),
                format_duration_ns_with_unit(stats.p95, unit),
                format_duration_ns_with_unit(stats.max, unit),
                unit.label().to_owned(),
                budget.map_or_else(|| "—".into(), |value| work_percent_cell(Some(value.p50))),
                budget.map_or_else(|| "—".into(), |value| work_percent_cell(Some(value.p95))),
                work.map_or_else(|| "—".into(), |value| work_percent_cell(Some(value.p50))),
                work.map_or_else(|| "—".into(), |value| work_percent_cell(Some(value.p95))),
            ])
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| row.first().is_some_and(|metric| metric == "frame.total_ns"));
    rows
}

fn parse_parameter_selectors(
    selectors: &[String],
) -> Result<BTreeMap<String, config::ParameterValue>, String> {
    let mut result = BTreeMap::new();
    for selector in selectors {
        let (name, raw) = selector
            .split_once('=')
            .ok_or_else(|| format!("parameter selector must be NAME=VALUE, got {selector:?}"))?;
        let parsed = serde_json::from_str::<serde_json::Value>(raw)
            .unwrap_or_else(|_| serde_json::Value::String(raw.to_owned()));
        let value = match parsed {
            serde_json::Value::Bool(value) => config::ParameterValue::Bool(value),
            serde_json::Value::Number(value) if value.is_u64() => {
                config::ParameterValue::U64(value.as_u64().unwrap())
            }
            serde_json::Value::Number(value) if value.is_i64() => {
                config::ParameterValue::I64(value.as_i64().unwrap())
            }
            serde_json::Value::Number(value) => {
                config::ParameterValue::F64(value.as_f64().unwrap())
            }
            serde_json::Value::String(value) => config::ParameterValue::String(value),
            _ => return Err(format!("unsupported parameter value in {selector:?}")),
        };
        if result.insert(name.to_owned(), value).is_some() {
            return Err(format!("parameter {name:?} was selected more than once"));
        }
    }
    Ok(result)
}

fn selected_parameter_combinations(
    scenario: &Scenario,
    requested: &BTreeMap<String, config::ParameterValue>,
) -> Result<Vec<BTreeMap<String, config::ParameterValue>>, String> {
    for (name, value) in requested {
        let Some(values) = scenario.parameters.get(name) else {
            return Err(format!(
                "scenario {:?} has no workload parameter {name:?}",
                scenario.id
            ));
        };
        if !values.contains(value) {
            return Err(format!(
                "value {value} is not configured for parameter {name:?} in scenario {:?}",
                scenario.id
            ));
        }
    }
    Ok(config::parameter_combinations(&scenario.parameters)
        .into_iter()
        .filter(|combination| {
            requested
                .iter()
                .all(|(name, value)| combination.get(name) == Some(value))
        })
        .collect())
}

fn display_parameters(parameters: &BTreeMap<String, config::ParameterValue>) -> String {
    if parameters.is_empty() {
        return "no parameters".into();
    }
    parameters
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join(", ")
}

type MetricRuns = (Vec<Vec<f64>>, Vec<Vec<f64>>);

fn startup_pair_runs(
    session: &StoreSession,
    store: &BenchStore,
    baseline: &[String],
    candidate: &[String],
    exploratory: bool,
) -> Result<MetricRuns, String> {
    let mut before_runs = Vec::new();
    let mut after_runs = Vec::new();
    for (before_id, after_id) in baseline.iter().zip(candidate) {
        let before_run = load_run(session, before_id)?;
        let after_run = load_run(session, after_id)?;
        let mismatches = comparison_compatibility_mismatches(
            session,
            before_id,
            after_id,
            &before_run,
            &after_run,
        )?;
        let dirty =
            before_run.metadata["dirty_tree"] == true || after_run.metadata["dirty_tree"] == true;
        if (!mismatches.is_empty() || dirty) && !exploratory {
            return Err(if dirty {
                "dirty-tree recordings require --exploratory".into()
            } else {
                format!(
                    "incompatible runs ({} differ); pass --exploratory to compare anyway",
                    mismatches.join(", ")
                )
            });
        }
        before_runs.push(
            startup_frame_budget_percent(store, before_id)?
                .into_iter()
                .collect(),
        );
        after_runs.push(
            startup_frame_budget_percent(store, after_id)?
                .into_iter()
                .collect(),
        );
    }
    Ok((before_runs, after_runs))
}

fn startup_row(
    scenario_id: &str,
    parameters: &BTreeMap<String, config::ParameterValue>,
    summary: &PairedRunMedianSummary,
    critical_pct: f64,
) -> (Vec<String>, bool) {
    let percent = if summary.baseline_p50 == 0.0 {
        "n/a".to_owned()
    } else {
        format!("{:+.2}%", summary.delta_p50 / summary.baseline_p50 * 100.0)
    };
    let worsening_percent = if summary.baseline_p50 == 0.0 {
        0.0
    } else {
        summary.delta_p50 / summary.baseline_p50 * 100.0
    };
    let critical = summary.assessment.starts_with("regression") && worsening_percent > critical_pct;
    let delta_cell = format!("{:+.2} pp ({percent})", summary.delta_p50);
    let delta_cell = if summary.assessment.starts_with("regression") {
        paint(&delta_cell, "31")
    } else if summary.assessment.starts_with("improvement") {
        paint(&delta_cell, "32")
    } else {
        paint(&delta_cell, "33")
    };
    (
        vec![
            scenario_id.to_owned(),
            display_parameters(parameters),
            "Startup budget (mean first second)".into(),
            format!("{:.2}%", summary.baseline_p50),
            format!("{:.2}%", summary.candidate_p50),
            delta_cell,
            format!("{:+.2} … {:+.2} pp", summary.ci_low, summary.ci_high),
        ],
        critical,
    )
}

fn print_all_stats_diff(
    session: &StoreSession,
    scenarios: &[Scenario],
    requested_parameters: &BTreeMap<String, config::ParameterValue>,
    thresholds: CompareThresholds,
    _directions: &BTreeMap<String, config::MetricDirection>,
) -> Result<(), String> {
    let CompareThresholds {
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        critical_pct,
    } = thresholds;
    let mut compared = 0usize;
    let mut missing = Vec::new();
    let mut rows = Vec::new();
    let mut critical_regression = false;
    let mut startup_data_missing = false;
    for scenario in scenarios
        .iter()
        .filter(|scenario| scenario.resize_ramp.is_none())
    {
        for parameters in selected_parameter_combinations(scenario, requested_parameters)? {
            let groups = complete_scenario_run_groups(session, &scenario.id, &parameters)?;
            if groups.len() < 2 {
                missing.push(format!(
                    "{} [{}]",
                    scenario.id,
                    display_parameters(&parameters)
                ));
                continue;
            }
            let baseline = &groups[groups.len() - 2];
            let candidate = &groups[groups.len() - 1];
            let store = session.store()?;
            let metric = "startup.frame_budget_pct";
            let (before_runs, after_runs) =
                startup_pair_runs(session, &store, baseline, candidate, exploratory)?;
            let Some(summary) = paired_run_median_summary(
                metric,
                &before_runs,
                &after_runs,
                StatisticPolicy {
                    noise_floor_percent,
                    statistic: "mean",
                    direction: config::MetricDirection::Lower,
                },
            ) else {
                startup_data_missing = true;
                missing.push(format!(
                    "{} [{}]",
                    scenario.id,
                    display_parameters(&parameters)
                ));
                continue;
            };
            let (row, critical) = startup_row(&scenario.id, &parameters, &summary, critical_pct);
            rows.push(row);
            critical_regression |= critical;
            compared += 1;
        }
    }
    if compared == 0 {
        if startup_data_missing {
            return Err(
                "startup-frame samples are absent from these runs; re-record both groups with the updated benchmark recorder"
                    .into(),
            );
        }
        return Err(
            "stats --diff @last found no workload tiers with two complete repetition groups".into(),
        );
    }
    println!(
        "Suite comparison: previous complete group → latest complete group{}",
        if exploratory { " [exploratory]" } else { "" }
    );
    print_text_table(
        &[
            "Scenario".into(),
            "Rows".into(),
            "Metric".into(),
            "Previous".into(),
            "Latest".into(),
            "Δ (change)".into(),
            "95% CI".into(),
        ],
        &rows,
    );
    println!("\nCompared {compared} workload tiers.");
    if fail_on_regression && critical_regression {
        return Err("suite comparison found a critical regression".into());
    }
    if !missing.is_empty() {
        println!("No prior complete group (omitted): {}", missing.join(", "));
    }
    Ok(())
}

fn startup_frame_budget_percent(store: &BenchStore, run_id: &str) -> Result<Option<f64>, String> {
    let summary: serde_json::Value =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    let samples = summary["startup_frame_total_ns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_f64)
        .collect::<Vec<_>>();
    if samples.is_empty() {
        return Ok(None);
    }
    let run_metadata: serde_json::Value =
        serde_json::from_slice(&store.metadata(run_id)?).map_err(|error| error.to_string())?;
    let refresh_hz = summary["metadata"]["startup_frame_budget_hz"]
        .as_f64()
        .filter(|hz| *hz > 0.0)
        .or_else(|| run_metadata["pacing_hz"].as_f64())
        .filter(|hz| *hz > 0.0);
    let Some(refresh_hz) = refresh_hz else {
        return Ok(None);
    };
    let frame_budget_ns = 1_000_000_000.0 / refresh_hz;
    let mean_frame_ns = samples.iter().sum::<f64>() / samples.len() as f64;
    Ok(Some(mean_frame_ns / frame_budget_ns * 100.0))
}

#[allow(clippy::too_many_lines)]
fn print_all_stats(
    session: &StoreSession,
    scenarios: &[Scenario],
    requested_parameters: &BTreeMap<String, config::ParameterValue>,
) -> Result<(), String> {
    let report = collect_suite_overview(session, scenarios, requested_parameters)?;
    if report.rows.is_empty() {
        println!("No complete benchmark repetition groups found.");
        return Ok(());
    }
    let revision = if report.revisions.len() == 1 {
        let (revision, dirty) = report.revisions.first_key_value().unwrap();
        format!(
            "{}{}",
            &revision[..revision.len().min(8)],
            if *dirty { " - dirty" } else { "" }
        )
    } else {
        format!("{} revisions", report.revisions.len())
    };
    let displayed_scenarios = report.evaluated_scenarios.len();
    println!("Revision: @current ({revision})");
    println!(
        "{}",
        report
            .host_header
            .unwrap_or_else(|| "Host/display/backend: unavailable".into())
    );
    println!(
        "Database: {} ({} scenarios / {} workload tiers evaluated; {} sampled frames; resize ramp excluded)",
        display_database_path(&session.root().display().to_string()),
        displayed_scenarios,
        report.workload_tiers,
        report.total_frames
    );
    println!(
        "Startup budget: mean host frame time ÷ refresh budget, across the first display-rate frames."
    );

    println!("\n1. Executive Scenario Matrix");
    print_text_table(
        &[
            "Scenario ID".into(),
            "Rows".into(),
            "Startup Metric".into(),
            "Budget Used".into(),
            "First Render p95".into(),
        ],
        &report.rows,
    );

    for (heading, aggregates, active_only) in [
        (
            "2. Aggregate Frame Metrics",
            &report.metrics.frame_metrics,
            false,
        ),
        (
            "3. Aggregate Semantic Markers",
            &report.metrics.markers,
            true,
        ),
    ] {
        let rows = aggregate_timing_rows(aggregates, active_only);
        if rows.is_empty() {
            continue;
        }
        println!("\n{heading}");
        println!(
            "Pooled samples from latest complete repetition groups across selected scenarios/workloads."
        );
        println!(
            "B = pacing-budget share (normalized per run); W = same-frame share of frame.total_ns. Timings can overlap."
        );
        println!("Color bands: green <5%, cyan 5–20%, yellow 20–50%, red 50–100%, bold red >100%.");
        TextTable::new([
            "Metric", "Frames", "Mean", "p50", "p95", "Max", "Unit", "B.P50", "B.P95", "W.P50",
            "W.P95",
        ])
        .rows(rows)
        .print();
    }

    println!("\n4. Resource Footprint & System");
    let resource_rows = vec![
        vec![
            "Peak RSS Memory".into(),
            if report.metrics.rss_peak_bytes > 0 {
                format!(
                    "{:.1} MiB",
                    report.metrics.rss_peak_bytes as f64 / 1_048_576.0
                )
            } else {
                "unavailable".into()
            },
            "Peak".into(),
        ],
        vec![
            "Average RSS Memory".into(),
            if report.metrics.rss_sample_count > 0 {
                format!(
                    "{:.1} MiB",
                    report.metrics.rss_sum_bytes
                        / report.metrics.rss_sample_count as f64
                        / 1_048_576.0
                )
            } else {
                "unavailable".into()
            },
            "Sample mean".into(),
        ],
        vec![
            "Host CPU (User / Sys)".into(),
            format!(
                "{:.2}s / {:.2}s",
                report.metrics.cpu_user_ns / 1_000_000_000.0,
                report.metrics.cpu_system_ns / 1_000_000_000.0
            ),
            "—".into(),
        ],
        vec![
            "GPU Utilization (device-wide)".into(),
            if report.metrics.gpu_utilization.is_empty() {
                "unavailable".into()
            } else {
                format!(
                    "{:.2}%",
                    report.metrics.gpu_utilization.iter().sum::<f64>()
                        / report.metrics.gpu_utilization.len() as f64
                )
            },
            "Informational".into(),
        ],
        vec![
            "GPU Active Time / Frame".into(),
            "not collected".into(),
            "No process-attributed GPU timing".into(),
        ],
    ];
    print_text_table(
        &[
            "Metric".into(),
            "Observed Value".into(),
            "Target / Scope".into(),
        ],
        &resource_rows,
    );
    println!(
        "SUITE RESULT: VALID DATA ({displayed_scenarios}/{displayed_scenarios} scenarios; no absolute performance targets configured)"
    );
    Ok(())
}

struct SuiteOverviewReport {
    rows: Vec<Vec<String>>,
    total_frames: u64,
    revisions: BTreeMap<String, bool>,
    metrics: SuiteMetrics,
    host_header: Option<String>,
    workload_tiers: usize,
    evaluated_scenarios: std::collections::BTreeSet<String>,
}

fn collect_suite_overview(
    session: &StoreSession,
    scenarios: &[Scenario],
    requested_parameters: &BTreeMap<String, config::ParameterValue>,
) -> Result<SuiteOverviewReport, String> {
    let mut report = SuiteOverviewReport {
        rows: Vec::new(),
        total_frames: 0,
        revisions: BTreeMap::new(),
        metrics: SuiteMetrics::default(),
        host_header: None,
        workload_tiers: 0,
        evaluated_scenarios: std::collections::BTreeSet::new(),
    };
    for scenario in scenarios
        .iter()
        .filter(|scenario| scenario.resize_ramp.is_none())
    {
        for parameters in selected_parameter_combinations(scenario, requested_parameters)? {
            let groups = complete_scenario_run_groups(session, &scenario.id, &parameters)?;
            let Some(run_ids) = groups.last() else {
                continue;
            };
            let store = session.store()?;
            let first = load_run(session, &run_ids[0])?;
            let pacing_hz = first.metadata["pacing_hz"].as_u64().unwrap_or_default();
            for run_id in run_ids.iter() {
                report.total_frames = report
                    .total_frames
                    .saturating_add(recorded_frames(session, run_id)?);
            }
            report.workload_tiers += 1;
            report.evaluated_scenarios.insert(scenario.id.clone());
            report.revisions.insert(
                first.metadata["git_sha"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_owned(),
                first.metadata["dirty_tree"].as_bool().unwrap_or(false),
            );
            let backend = session_event_metadata_values(session, &run_ids[0])?;
            if report.host_header.is_none() {
                report.host_header = Some(suite_host_header(&first.metadata, &backend, pacing_hz));
            }
            report.rows.push(collect_suite_startup_row(
                SuiteStartupRow {
                    session,
                    store: &store,
                    run_ids,
                    scenario,
                    parameters: &parameters,
                },
                &mut report.metrics,
            )?);
        }
    }
    Ok(report)
}

fn suite_host_header(
    metadata: &serde_json::Value,
    backend: &BTreeMap<String, BenchValue>,
    pacing_hz: u64,
) -> String {
    let os = metadata["os"].as_str().unwrap_or("unknown OS");
    let cpu = metadata["cpu_model"].as_str().unwrap_or("unknown CPU");
    let backend_name = backend
        .get("backend_renderer")
        .map(bench_value_string)
        .unwrap_or_else(|| "unknown backend".into());
    let device = backend
        .get("backend_device")
        .map(bench_value_string)
        .unwrap_or_default();
    let surface = match (
        backend.get("backend_surface_width_px"),
        backend.get("backend_surface_height_px"),
    ) {
        (Some(width), Some(height)) => format!(
            "{}x{}",
            bench_value_string(width),
            bench_value_string(height)
        ),
        _ => "unknown display".into(),
    };
    format!("Host: {os} / {cpu} | Display: {surface} @ {pacing_hz} Hz | Backend: {backend_name} {device}")
}

struct SuiteStartupRow<'a> {
    session: &'a StoreSession,
    store: &'a BenchStore,
    run_ids: &'a [String],
    scenario: &'a Scenario,
    parameters: &'a BTreeMap<String, config::ParameterValue>,
}

fn collect_suite_startup_row(
    row: SuiteStartupRow<'_>,
    metrics: &mut SuiteMetrics,
) -> Result<Vec<String>, String> {
    let SuiteStartupRow {
        session,
        store,
        run_ids,
        scenario,
        parameters,
    } = row;
    let mut startup_budget_values = Vec::new();
    let mut startup_values = Vec::new();
    for run_id in run_ids {
        let (startup_budget, startup) = metrics.collect_run(session, store, run_id)?;
        if let Some(value) = startup_budget {
            startup_budget_values.push(value);
        }
        startup_values.extend(startup);
    }
    let startup_budget = if startup_budget_values.is_empty() {
        "unavailable".to_owned()
    } else {
        format!("{:.2}%", distribution(&startup_budget_values).p50)
    };
    let startup = if startup_values.is_empty() {
        "—".to_owned()
    } else {
        let summary = distribution(&startup_values);
        let unit = duration_unit(&[summary.max]);
        format_metric_value("system.process_start_to_first_render_ns", summary.p95, unit)
            .to_string()
    };
    Ok(vec![
        scenario.id.clone(),
        display_parameters(parameters),
        "Startup frame budget (mean)".into(),
        startup_budget,
        startup,
    ])
}

struct ScenarioReport<'a> {
    session: &'a StoreSession,
    scenario: &'a str,
    run_ids: &'a [String],
    requested_metrics: &'a [String],
    primary_metric: &'a config::PrimaryMetric,
    scenario_parameters: &'a BTreeMap<String, config::ParameterValue>,
    metrics_were_selected: bool,
}

struct ScenarioHeader<'a> {
    scenario: &'a str,
    repetitions: usize,
    sampled_frames: u64,
    pacing_hz: u64,
    vsync_budget_ns: Option<f64>,
    primary_metric: &'a config::PrimaryMetric,
    parameters: &'a BTreeMap<String, config::ParameterValue>,
    first: &'a serde_json::Value,
}

fn print_scenario_header(header: &ScenarioHeader<'_>) {
    let ScenarioHeader {
        scenario,
        repetitions,
        sampled_frames,
        pacing_hz,
        vsync_budget_ns,
        primary_metric,
        parameters,
        first,
    } = header;
    println!("Scenario: {scenario} [{}]", display_parameters(parameters));
    println!(
        "Runs: {repetitions} ({sampled_frames} sampled frames total) | Display V-Sync Target: {}",
        vsync_budget_ns
            .map(|budget| format!("{:.2} ms ({pacing_hz} Hz)", budget / 1_000_000.0))
            .unwrap_or_else(|| "unavailable".into())
    );
    println!(
        "Primary: {} ({})",
        primary_metric.metric.id(),
        primary_metric.statistic
    );
    println!(
        "Revision: {}{}",
        first["git_sha"].as_str().unwrap_or("unknown"),
        if first["dirty_tree"] == true {
            " [dirty]"
        } else {
            ""
        }
    );
}

fn select_frame_metrics<'a>(
    requested: &'a [String],
    demanded: &std::collections::HashSet<&str>,
    metrics_were_selected: bool,
) -> Vec<&'a str> {
    let candidates = [
        "frame.total_ns",
        "frame.raster_ns",
        "frame.present_interval_ns",
    ];
    if metrics_were_selected {
        requested
            .iter()
            .filter(|metric| candidates.contains(&metric.as_str()))
            .map(String::as_str)
            .collect()
    } else {
        candidates
            .iter()
            .copied()
            .filter(|metric| demanded.contains(metric))
            .collect()
    }
}

fn print_vsync_section(
    session: &StoreSession,
    store: &BenchStore,
    run_ids: &[String],
    budget: f64,
) -> Result<(), String> {
    let mut intervals = Vec::new();
    for run_id in run_ids {
        intervals.extend(session_metric_values(
            session,
            store,
            run_id,
            "frame.present_interval_ns",
        )?);
    }
    if intervals.is_empty() {
        return Ok(());
    }
    let missed = intervals.iter().filter(|value| **value > budget).count();
    let hard_limit = budget * 1.5;
    let hard_jank = intervals
        .iter()
        .filter(|value| **value > hard_limit)
        .count();
    // The denominator is the intervals, not the measured frames: a frame that presented nothing
    // contributes no interval, and a percentage over two populations understates itself.
    let interval_count = intervals.len() as f64;
    println!(
        "Missed V-Sync (> {:.2} ms): {missed} frames ({:.2}% of {} presents)",
        budget / 1_000_000.0,
        missed as f64 * 100.0 / interval_count,
        intervals.len()
    );
    println!(
        "Hard Jank (> {:.2} ms): {hard_jank} frames ({:.2}% of {} presents)",
        hard_limit / 1_000_000.0,
        hard_jank as f64 * 100.0 / interval_count,
        intervals.len()
    );
    Ok(())
}

fn select_markers(
    requested: &[String],
    first: &serde_json::Value,
    metrics_were_selected: bool,
) -> Vec<String> {
    if metrics_were_selected {
        return requested
            .iter()
            .filter(|metric| metric.starts_with("marker."))
            .cloned()
            .collect();
    }
    first["demanded_markers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(|marker| format!("marker.{marker}"))
        .collect()
}

fn collect_values(
    session: &StoreSession,
    store: &BenchStore,
    run_ids: &[String],
    metrics: &[String],
) -> Result<BTreeMap<String, Vec<f64>>, String> {
    let mut collected = BTreeMap::new();
    for metric in metrics {
        let mut values = Vec::new();
        for run_id in run_ids {
            values.extend(session_metric_values(session, store, run_id, metric)?);
        }
        if values.iter().any(|value| *value != 0.0) {
            collected.insert(metric.clone(), values);
        }
    }
    Ok(collected)
}

const SYSTEM_METRICS: &[&str] = &[
    "system.process_start_to_first_render_ns",
    "system.startup_logging_ns",
    "system.startup_window_ns",
    "system.startup_ui_build_ns",
    "system.startup_backend_ns",
    "system.startup_hot_reload_ns",
    "system.startup_wgpu_instance_surface_ns",
    "system.startup_adapter_selection_ns",
    "system.startup_device_request_ns",
    "system.startup_surface_setup_ns",
    "system.startup_renderer_pipelines_ns",
    "system.startup_renderer_resources_ns",
    "system.startup_renderer_pipelines_gpu_bytes",
    "system.startup_renderer_resources_gpu_bytes",
    "system.process_gpu_bytes",
    "system.process_cpu_user_ns",
    "system.process_cpu_system_ns",
    "system.process_cpu_utilization_pct",
    "system.gpu_utilization_pct",
    "system.pmu_instructions_per_frame",
    "system.pmu_branches_per_frame",
    "system.pmu_cycles_per_frame",
    "system.pmu_cache_misses_per_frame",
];

/// Peak RSS, peak PSS, and end USS across runs.
type MemorySeries = (Vec<f64>, Vec<f64>, Vec<f64>);

fn collect_memory_series(store: &BenchStore, run_ids: &[String]) -> Result<MemorySeries, String> {
    let mut peak_rss = Vec::new();
    let mut peak_pss = Vec::new();
    let mut end_uss = Vec::new();
    for run_id in run_ids {
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
        if let Some(value) = summary["process_memory"]["peak_bytes"].as_u64() {
            peak_rss.push(value as f64);
        }
        // Zero is not a measurement here: a kernel that reports no PSS/USS writes zero bytes, and
        // a zero pushed into the series becomes "Peak PSS Memory 0.0 MiB" — a claim about a
        // process's memory that no kernel ever made. A real reading is never zero bytes.
        if let Some(value) = summary["process_memory"]["proportional_peak_bytes"].as_u64() {
            if value > 0 {
                peak_pss.push(value as f64);
            }
        }
        if let Some(value) = summary["process_memory"]["unique_end_bytes"].as_u64() {
            if value > 0 {
                end_uss.push(value as f64);
            }
        }
    }
    Ok((peak_rss, peak_pss, end_uss))
}

fn print_hardware_footprint(system_values: &BTreeMap<String, Vec<f64>>, memory: &MemorySeries) {
    let (peak_rss, peak_pss, end_uss) = memory;
    println!("\n3. Hardware Footprint");
    for (metric, label) in [
        (
            "system.process_start_to_first_render_ns",
            "Process start → first render",
        ),
        ("system.startup_logging_ns", "Startup: logging"),
        ("system.startup_window_ns", "Startup: event loop + window"),
        ("system.startup_ui_build_ns", "Startup: initial UI build"),
        ("system.startup_backend_ns", "Startup: backend init"),
        ("system.startup_hot_reload_ns", "Startup: hot-reload setup"),
        (
            "system.startup_wgpu_instance_surface_ns",
            "Startup: WGPU instance + surface",
        ),
        (
            "system.startup_adapter_selection_ns",
            "Startup: adapter selection",
        ),
        (
            "system.startup_device_request_ns",
            "Startup: device request",
        ),
        ("system.startup_surface_setup_ns", "Startup: surface setup"),
        (
            "system.startup_renderer_pipelines_ns",
            "Startup: renderer pipelines",
        ),
        (
            "system.startup_renderer_resources_ns",
            "Startup: renderer resources",
        ),
        (
            "system.startup_renderer_pipelines_gpu_bytes",
            "Startup GPU: renderer pipelines",
        ),
        (
            "system.startup_renderer_resources_gpu_bytes",
            "Startup GPU: renderer resources",
        ),
        ("system.process_gpu_bytes", "Live GPU bytes"),
        ("system.process_cpu_user_ns", "Process CPU user time"),
        ("system.process_cpu_system_ns", "Process CPU system time"),
        (
            "system.process_cpu_utilization_pct",
            "Process CPU utilization",
        ),
        (
            "system.gpu_utilization_pct",
            "GPU utilization (device-wide)",
        ),
        (
            "system.pmu_instructions_per_frame",
            "CPU instructions / frame",
        ),
        ("system.pmu_branches_per_frame", "CPU branches / frame"),
        ("system.pmu_cycles_per_frame", "CPU cycles / frame"),
        (
            "system.pmu_cache_misses_per_frame",
            "CPU cache misses / frame",
        ),
    ] {
        let Some(values) = system_values.get(metric) else {
            continue;
        };
        let stats = distribution(values);
        let unit = if metric.ends_with("_pct") {
            "%"
        } else if metric.ends_with("_bytes") {
            "B"
        } else if metric.contains(".pmu_") {
            // The hardware counters are counts of work, not durations: the suffix says so, and a
            // `count` that was formatted as milliseconds would read as a very fast frame.
            "count"
        } else {
            "ms"
        };
        let value = if unit == "%" {
            format!("{:.2}%", stats.p50)
        } else if unit == "B" {
            format!("{:.1} MiB", stats.p50 / 1_048_576.0)
        } else if unit == "count" {
            format!("{:.0}", stats.p50)
        } else {
            format!("{:.2} ms", stats.p50 / 1_000_000.0)
        };
        println!("{label:<34} {value}");
    }
    if !peak_pss.is_empty() {
        println!(
            "Peak PSS Memory                  {:.1} MiB",
            distribution(peak_pss).p50 / 1_048_576.0
        );
    } else {
        println!("Peak PSS Memory                  unavailable: the kernel reported no PSS/USS");
    }
    if !end_uss.is_empty() {
        println!(
            "End USS Memory                   {:.1} MiB",
            distribution(end_uss).p50 / 1_048_576.0
        );
    } else {
        println!("End USS Memory                   unavailable: the kernel reported no PSS/USS");
    }
    if !peak_rss.is_empty() {
        let stats = distribution(peak_rss);
        println!(
            "Peak RSS Memory                  {:.1} MiB",
            stats.p50 / 1_048_576.0
        );
    }
}

fn print_scenario_stats(report: ScenarioReport<'_>) -> Result<(), String> {
    let ScenarioReport {
        session,
        scenario,
        run_ids,
        requested_metrics,
        primary_metric,
        scenario_parameters,
        metrics_were_selected,
    } = report;
    let store = session.store()?;
    let grouped_runs = repeated_run_group(session, run_ids)?;
    let ordered_run_ids = grouped_runs.values().cloned().collect::<Vec<_>>();
    let first = load_run(session, &ordered_run_ids[0])?;
    if metrics_were_selected {
        for metric in requested_metrics {
            if config::MetricId::parse(metric).is_none() {
                return Err(format!("unsupported metric ID {metric:?}"));
            }
        }
    }
    let repetitions = ordered_run_ids.len();
    let pacing_hz = first.metadata["pacing_hz"].as_u64().unwrap_or_default();
    let mut sampled_frames: u64 = 0;
    for run_id in &ordered_run_ids {
        sampled_frames = sampled_frames.saturating_add(recorded_frames(session, run_id)?);
    }
    let vsync_budget_ns = (pacing_hz > 0).then(|| 1_000_000_000.0 / pacing_hz as f64);
    print_scenario_header(&ScenarioHeader {
        scenario,
        repetitions,
        sampled_frames,
        pacing_hz,
        vsync_budget_ns,
        primary_metric,
        parameters: scenario_parameters,
        first: &first.metadata,
    });

    let demanded: std::collections::HashSet<_> = first.metadata["demanded_metrics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect();
    let frame_metrics = select_frame_metrics(requested_metrics, &demanded, metrics_were_selected);
    if !frame_metrics.is_empty() {
        println!("\n1. Frame Pacing & Display Latency");
        print_distribution_table(
            session,
            &store,
            &ordered_run_ids,
            &frame_metrics,
            &[
                ("frame.total_ns", "Total Frame Latency"),
                ("frame.raster_ns", "Raster Host Time"),
                ("frame.present_interval_ns", "Present Interval"),
            ],
        )?;
    }
    if let Some(budget) = vsync_budget_ns {
        print_vsync_section(session, &store, &ordered_run_ids, budget)?;
    }

    let markers = select_markers(requested_metrics, &first.metadata, metrics_were_selected);
    let marker_values = collect_values(session, &store, &ordered_run_ids, &markers)?;
    if !marker_values.is_empty() {
        println!("\n2. Demanded Semantic Markers");
        print_named_distribution_table(&marker_values);
    }

    let system_values = collect_values(
        session,
        &store,
        &ordered_run_ids,
        &SYSTEM_METRICS
            .iter()
            .map(|metric| (*metric).to_owned())
            .collect::<Vec<_>>(),
    )?;
    let memory = collect_memory_series(&store, &ordered_run_ids)?;
    if !system_values.is_empty() || !memory.0.is_empty() {
        print_hardware_footprint(&system_values, &memory);
    }
    Ok(())
}

fn print_distribution_table(
    session: &StoreSession,
    store: &BenchStore,
    run_ids: &[String],
    metrics: &[&str],
    labels: &[(&str, &str)],
) -> Result<(), String> {
    let mut rows = Vec::new();
    for metric in metrics {
        let mut values = Vec::new();
        for run_id in run_ids {
            values.extend(session_metric_values(session, store, run_id, metric)?);
        }
        if values.is_empty() {
            continue;
        }
        let summary = distribution(&values);
        let unit = duration_unit(&[summary.max]);
        let label = labels
            .iter()
            .find(|(id, _)| id == metric)
            .map(|(_, label)| *label)
            .unwrap_or(metric);
        rows.push(vec![
            label.to_owned(),
            format_metric_value(metric, summary.p50, unit),
            format_metric_value(metric, summary.p90, unit),
            format_metric_value(metric, summary.p95, unit),
            format_metric_value(metric, summary.p99, unit),
            format_metric_value(metric, summary.max, unit),
            unit.label().to_owned(),
        ]);
    }
    print_text_table(
        &[
            "Metric".into(),
            "p50".into(),
            "p90".into(),
            "p95".into(),
            "p99".into(),
            "Max".into(),
            "Unit".into(),
        ],
        &rows,
    );
    Ok(())
}

fn print_named_distribution_table(metrics: &BTreeMap<String, Vec<f64>>) {
    let rows: Vec<_> = metrics
        .iter()
        .map(|(metric, values)| {
            let summary = distribution(values);
            let unit = duration_unit(&[summary.max]);
            vec![
                metric.to_owned(),
                format_metric_value(metric, summary.p50, unit),
                format_metric_value(metric, summary.p90, unit),
                format_metric_value(metric, summary.p95, unit),
                format_metric_value(metric, summary.p99, unit),
                format_metric_value(metric, summary.max, unit),
                unit.label().to_owned(),
            ]
        })
        .collect();
    print_text_table(
        &[
            "Marker".into(),
            "p50".into(),
            "p90".into(),
            "p95".into(),
            "p99".into(),
            "Max".into(),
            "Unit".into(),
        ],
        &rows,
    );
}

fn print_text_table(headings: &[String], rows: &[Vec<String>]) {
    TextTable::new(headings.iter().cloned())
        .rows(rows.iter().cloned())
        .print();
}

/// Shared terminal table renderer. Commands provide column names and rows;
/// width calculation, heading styling, and alignment stay centralized here.
struct TextTable {
    headings: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl TextTable {
    fn new(headings: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            headings: headings.into_iter().map(Into::into).collect(),
            rows: Vec::new(),
        }
    }

    fn row(mut self, cells: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.rows.push(cells.into_iter().map(Into::into).collect());
        self
    }

    fn rows(mut self, rows: impl IntoIterator<Item = Vec<String>>) -> Self {
        for row in rows {
            self = self.row(row);
        }
        self
    }

    fn print(&self) {
        let widths: Vec<_> = self
            .headings
            .iter()
            .enumerate()
            .map(|(index, heading)| {
                self.rows
                    .iter()
                    .filter_map(|row| row.get(index))
                    .map(|cell| cell.chars().count())
                    .fold(heading.chars().count(), usize::max)
            })
            .collect();
        let rule_width = widths.iter().sum::<usize>() + widths.len().saturating_sub(1) * 2;
        let rule = "─".repeat(rule_width);
        println!("{}", paint(&rule, "90"));
        self.print_row(
            &self
                .headings
                .iter()
                .map(|heading| paint(heading, "1;36"))
                .collect::<Vec<_>>(),
            &widths,
        );
        println!("{}", paint(&rule, "90"));
        for row in &self.rows {
            self.print_row(row, &widths);
        }
        println!("{}", paint(&rule, "90"));
    }

    fn print_row(&self, cells: &[String], widths: &[usize]) {
        for (index, (cell, width)) in cells.iter().zip(widths).enumerate() {
            if index > 0 {
                print!("  ");
            }
            print!("{cell}");
            let visible_width = strip_ansi(cell).chars().count();
            if *width > visible_width {
                print!("{:width$}", "", width = *width - visible_width);
            }
        }
        println!();
    }
}

fn paint(text: &str, style: &str) -> String {
    use std::io::IsTerminal;
    if std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() {
        format!("\x1b[{style}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

fn strip_ansi(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for code in chars.by_ref() {
                if ('@'..='~').contains(&code) {
                    break;
                }
            }
        } else {
            plain.push(ch);
        }
    }
    plain
}

fn show_run_markdown(
    store: &BenchStore,
    run_id: &str,
    metadata: &serde_json::Value,
    summary: &serde_json::Value,
) -> Result<(), String> {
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
    println!("\n| Metric | Count | Mean | p50 | p95 | Max |\n|---|---:|---:|---:|---:|---:|");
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
    Ok(())
}

fn run_metric_rows(
    summary: &serde_json::Value,
    frame_times: &BTreeMap<String, BTreeMap<u64, f64>>,
    pacing_hz: Option<u64>,
) -> Vec<Vec<String>> {
    let rows = Vec::new();
    let mut metric_rows = Vec::new();
    for (metric, distribution) in summary["metrics"].as_object().into_iter().flatten() {
        let count = distribution["count"].as_u64().unwrap_or(0);
        let mean = distribution["mean"].as_f64().unwrap_or_default();
        let p50 = distribution["p50"].as_f64().unwrap_or_default();
        let p95 = distribution["p95"].as_f64().unwrap_or_default();
        let max = distribution["max"].as_f64().unwrap_or_default();
        let unit = duration_unit(&[max]);
        let work = work_share_distribution(frame_times, metric);
        let unit_label = if metric.ends_with("_ns") {
            unit.label()
        } else if metric.ends_with("_pct") {
            "%"
        } else if metric.ends_with("_bytes") {
            "bytes"
        } else {
            "value"
        };
        metric_rows.push(vec![
            metric.to_owned(),
            count.to_string(),
            format_run_metric_value(metric, mean, unit),
            format_run_metric_value(metric, p50, unit),
            format_run_metric_value(metric, p95, unit),
            format_run_metric_value(metric, max, unit),
            unit_label.to_owned(),
            budget_percent_cell(metric, p50, pacing_hz),
            budget_percent_cell(metric, p95, pacing_hz),
            work_percent_cell(work.map(|value| value.p50)),
            work_percent_cell(work.map(|value| value.p95)),
        ]);
    }
    rows
}

fn run_marker_rows(
    summary: &serde_json::Value,
    frame_times: &BTreeMap<String, BTreeMap<u64, f64>>,
    pacing_hz: Option<u64>,
) -> Vec<Vec<String>> {
    let rows = Vec::new();
    let mut marker_rows = Vec::new();
    for (metric, details) in summary["semantic_metrics"]
        .as_object()
        .into_iter()
        .flatten()
    {
        let distribution = &details["distribution"];
        let count = distribution["count"].as_u64().unwrap_or(0);
        let mean = distribution["mean"].as_f64().unwrap_or_default();
        let p50 = distribution["p50"].as_f64().unwrap_or_default();
        let p95 = distribution["p95"].as_f64().unwrap_or_default();
        let max = distribution["max"].as_f64().unwrap_or_default();
        let unit = duration_unit(&[max]);
        let work = work_share_distribution(frame_times, metric);
        marker_rows.push(vec![
            metric.to_owned(),
            count.to_string(),
            format_duration_ns_with_unit(mean, unit),
            format_duration_ns_with_unit(p50, unit),
            format_duration_ns_with_unit(p95, unit),
            format_duration_ns_with_unit(max, unit),
            unit.label().to_owned(),
            budget_percent_cell("marker.duration_ns", p50, pacing_hz),
            budget_percent_cell("marker.duration_ns", p95, pacing_hz),
            work_percent_cell(work.map(|value| value.p50)),
            work_percent_cell(work.map(|value| value.p95)),
        ]);
    }
    rows
}

fn show_run_secondary_tables(summary: &serde_json::Value) {
    let availability_rows = summary["marker_availability"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(marker, details)| {
            vec![
                marker.to_owned(),
                details["status"].as_str().unwrap_or("unknown").to_owned(),
                details["reason"].as_str().unwrap_or("—").to_owned(),
            ]
        })
        .collect::<Vec<_>>();
    if !availability_rows.is_empty() {
        println!("\nMarker availability");
        TextTable::new(["Marker", "Status", "Details"])
            .rows(availability_rows)
            .print();
    }
    let mut milestone_rows = Vec::new();
    for (milestone, details) in summary["milestones"].as_object().into_iter().flatten() {
        let elapsed_ns = details["elapsed_ns"].as_u64().unwrap_or_default();
        milestone_rows.push(vec![
            milestone.to_owned(),
            format_auto_duration_ns(elapsed_ns as f64),
            details["origin"].as_str().unwrap_or("unknown").to_owned(),
        ]);
    }
    if summary["milestones"].get("window_appeared").is_none() {
        if let Some(status) = summary["metadata"]["window_appeared_status"]["String"].as_str() {
            milestone_rows.push(vec!["window_appeared".into(), "—".into(), status.into()]);
        }
    }
    if !milestone_rows.is_empty() {
        println!("\nMilestones");
        TextTable::new(["Milestone", "Elapsed", "Origin / status"])
            .rows(milestone_rows)
            .print();
    }
    let timeseries_rows = summary["timeseries"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(metric, points)| {
            vec![
                metric.to_owned(),
                points.as_array().map_or(0, Vec::len).to_string(),
            ]
        })
        .collect::<Vec<_>>();
    if !timeseries_rows.is_empty() {
        println!("\nRetained time series");
        TextTable::new(["Metric", "Points"])
            .rows(timeseries_rows)
            .print();
    }
}

fn show_run(session: &StoreSession, run_id: &str, format: cli::OutputFormat) -> Result<(), String> {
    validate_run_quiet(session, run_id)?;
    let store = session.store()?;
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
            let pacing_hz = metadata["pacing_hz"]
                .as_u64()
                .filter(|pacing_hz| *pacing_hz > 0);
            let frame_times = run_frame_times(session, &store, run_id)?;
            println!("{run_id} [{}]", store.status(run_id)?);
            println!(
                "Target: {} | Scenario: {} | Revision: {}{}",
                metadata["target_id"].as_str().unwrap_or("unknown"),
                metadata["scenarios"]
                    .as_array()
                    .map(|items| items
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(|scenario| scenario
                            .strip_prefix("scroll.scenario.")
                            .unwrap_or(scenario))
                        .collect::<Vec<_>>()
                        .join(", "))
                    .unwrap_or_else(|| "unknown".into()),
                metadata["git_sha"].as_str().unwrap_or("unknown"),
                if metadata["dirty_tree"].as_bool().unwrap_or(false) {
                    " (dirty)".to_owned()
                } else {
                    String::new()
                },
            );
            let mut metric_rows = run_metric_rows(&summary, &frame_times, pacing_hz);
            metric_rows
                .sort_by_key(|row| row.first().is_some_and(|metric| metric == "frame.total"));
            if !metric_rows.is_empty() {
                println!("\nFrame metrics");
                if let Some(pacing_hz) = pacing_hz {
                    println!(
                        "B = percent of {:.2} ms pacing budget at {pacing_hz} Hz. W = action time / total frame CPU time, paired per frame.",
                        1_000.0 / pacing_hz as f64
                    );
                    println!(
                        "Color bands: green <5%, cyan 5–20%, yellow 20–50%, red 50–100%, bold red >100%."
                    );
                }
                println!("Inclusive timings may overlap, so W percentages are per-action ratios and must not be summed.");
                TextTable::new([
                    "Metric", "Frames", "Mean", "p50", "p95", "Max", "Unit", "B.P50", "B.P95",
                    "W.P50", "W.P95",
                ])
                .rows(metric_rows)
                .print();
            }

            let marker_rows = run_marker_rows(&summary, &frame_times, pacing_hz);
            if !marker_rows.is_empty() {
                println!("\nSemantic markers");
                if pacing_hz.is_some() {
                    println!("B = pacing-budget share; W = same-frame marker time / frame.total_ns. Markers can overlap.");
                }
                TextTable::new([
                    "Marker", "Frames", "Mean", "p50", "p95", "Max", "Unit", "B.P50", "B.P95",
                    "W.P50", "W.P95",
                ])
                .rows(marker_rows)
                .print();
            }

            show_run_secondary_tables(&summary);
        }
        cli::OutputFormat::Markdown => {
            show_run_markdown(&store, run_id, &metadata, &summary)?;
        }
    }
    Ok(())
}

fn run_frame_times(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
) -> Result<BTreeMap<String, BTreeMap<u64, f64>>, String> {
    let view = session.run_view(run_id);
    if let Some(frame_times) = view.frame_times.get() {
        return Ok(frame_times.as_ref().clone());
    }
    let _metadata = session.metadata(run_id)?;
    let frame_times = match view.shape.get().copied() {
        Some(session::RunDataShape::SummaryOnly) => {
            let summary = session.summary(run_id)?;
            let mut frame_times = BTreeMap::<String, BTreeMap<u64, f64>>::new();
            for (metric, points) in &summary.timeseries {
                for point in points {
                    frame_times
                        .entry(metric.clone())
                        .or_default()
                        .insert(point.frame_id, point.value);
                }
            }
            frame_times
        }
        Some(session::RunDataShape::RawChunks) => {
            legacy_run_data(session, store, run_id)?.frame_times.clone()
        }
        None => unreachable!("metadata read did not classify the run shape"),
    };
    drop(view.frame_times.set(std::rc::Rc::new(frame_times)));
    Ok(view
        .frame_times
        .get()
        .expect("frame times were just cached")
        .as_ref()
        .clone())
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

#[cfg(test)]
fn compare_runs(
    session: &StoreSession,
    baseline_id: &str,
    candidate_id: &str,
    exploratory: bool,
    noise_floor_percent: f64,
) -> Result<(), String> {
    compare_runs_selected(
        session,
        baseline_id,
        candidate_id,
        ComparePolicy {
            thresholds: CompareThresholds {
                exploratory,
                noise_floor_percent,
                fail_on_regression: false,
                critical_pct: 5.0,
            },
            statistic: "p50",
            directions: &MetricDirections::new(),
        },
        &[],
    )
}

struct FrameCompare<'a> {
    session: &'a StoreSession,
    store: &'a BenchStore,
    baseline_id: &'a str,
    candidate_id: &'a str,
    metrics: &'a [String],
    noise_floor_percent: f64,
    directions: &'a MetricDirections,
}

fn print_frame_metrics(compare: FrameCompare<'_>) {
    let FrameCompare {
        session,
        store,
        baseline_id,
        candidate_id,
        metrics,
        noise_floor_percent,
        directions,
    } = compare;
    for metric in metrics.iter().filter(|metric| metric.starts_with("frame.")) {
        let baseline_values = match session_metric_values(session, store, baseline_id, metric) {
            Ok(values) => values,
            Err(_) => continue,
        };
        let candidate_values = match session_metric_values(session, store, candidate_id, metric) {
            Ok(values) => values,
            Err(_) => continue,
        };
        if baseline_values.is_empty() || candidate_values.is_empty() {
            continue;
        }
        let before = match session_metric_distribution(session, store, baseline_id, metric) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let after = match session_metric_distribution(session, store, candidate_id, metric) {
            Ok(value) => value,
            Err(_) => continue,
        };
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
            (ci_low, ci_high),
            StatisticPolicy {
                noise_floor_percent,
                statistic: "p50",
                direction: direction_for_metric(directions, metric),
            },
        );
        let unit = duration_unit(&[
            before.p50, after.p50, delta, before.p95, after.p95, ci_low, ci_high,
        ]);
        println!(
            "{:<26} p50 {} → {} | Δ {} ({percent}) | p95 {} → {} | 95% within-run CI [{}, {}] ({assessment}; noise floor {:.2}%) | n={} → {}",
            comparison_metric_name(metric),
            format_metric_value(metric, before.p50, unit),
            format_metric_value(metric, after.p50, unit),
            format_metric_value(metric, delta, unit),
            format_metric_value(metric, before.p95, unit),
            format_metric_value(metric, after.p95, unit),
            format_metric_value(metric, ci_low, unit),
            format_metric_value(metric, ci_high, unit),
            noise_floor_percent,
            baseline_values.len(),
            candidate_values.len(),
        );
    }
}

fn validate_compare_metrics(
    session: &StoreSession,
    store: &BenchStore,
    baseline_id: &str,
    candidate_id: &str,
    metrics: &[String],
) -> Result<(), String> {
    let mut unique = std::collections::HashSet::new();
    for metric in metrics {
        if config::MetricId::parse(metric).is_none() {
            return Err(format!(
                "unsupported metric ID {metric:?}; use a qualified ID such as frame.total_ns"
            ));
        }
        if !unique.insert(metric) {
            return Err(format!("metric {metric:?} was selected more than once"));
        }
        let baseline_values = session_metric_values(session, store, baseline_id, metric)?;
        let candidate_values = session_metric_values(session, store, candidate_id, metric)?;
        if baseline_values.is_empty() || candidate_values.is_empty() {
            let missing_run = if baseline_values.is_empty() {
                baseline_id
            } else {
                candidate_id
            };
            let reason = session_metric_unavailable_reason(session, missing_run, metric)?
                .map(|reason| format!(": {reason}"))
                .unwrap_or_default();
            return Err(format!(
                "selected metric {metric:?} is unavailable in run {missing_run:?}{reason}"
            ));
        }
    }
    Ok(())
}

fn print_counter_metrics(
    session: &StoreSession,
    store: &BenchStore,
    baseline_id: &str,
    candidate_id: &str,
    selected_metrics: &[String],
) {
    let Ok(baseline_counters) = session_counter_values(session, store, baseline_id) else {
        return;
    };
    let Ok(candidate_counters) = session_counter_values(session, store, candidate_id) else {
        return;
    };
    for (name, before_values) in &baseline_counters {
        if name.starts_with("system.") || !selected_metrics.contains(name) {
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
        let unit = duration_unit(&[
            before.p50, after.p50, delta, before.p95, after.p95, ci_low, ci_high,
        ]);
        println!(
            "{:<26} p50 {} → {} | Δ {} | p95 {} → {} | 95% within-run CI [{}, {}] | n={} → {}",
            comparison_metric_name(name),
            format_duration_ns_with_unit(before.p50, unit),
            format_duration_ns_with_unit(after.p50, unit),
            format_duration_ns_with_unit(delta, unit),
            format_duration_ns_with_unit(before.p95, unit),
            format_duration_ns_with_unit(after.p95, unit),
            format_duration_ns_with_unit(ci_low, unit),
            format_duration_ns_with_unit(ci_high, unit),
            before_values.len(),
            after_values.len(),
        );
    }
}

struct RunTail<'a> {
    session: &'a StoreSession,
    store: &'a BenchStore,
    baseline_id: &'a str,
    candidate_id: &'a str,
    selected_metrics: &'a [String],
    fail_on_regression: bool,
    critical_pct: f64,
    directions: &'a MetricDirections,
}

fn print_run_tail(tail: RunTail<'_>) -> Result<(), String> {
    let RunTail {
        session,
        store,
        baseline_id,
        candidate_id,
        selected_metrics,
        fail_on_regression,
        critical_pct,
        directions,
    } = tail;
    let (baseline_durations, baseline_present) =
        session_action_values(session, store, baseline_id)?;
    let (candidate_durations, candidate_present) =
        session_action_values(session, store, candidate_id)?;
    print_action_comparison("duration", &baseline_durations, &candidate_durations);
    print_action_comparison(
        "action-end → next-present latency",
        &baseline_present,
        &candidate_present,
    );
    report_treatment_actions(session, store, baseline_id)?;
    report_treatment_actions(session, store, candidate_id)?;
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
            session,
            store,
            RunPair {
                baseline: baseline_id,
                candidate: candidate_id,
            },
            selected_metrics,
            CriticalPolicy {
                critical_pct,
                directions,
            },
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

fn compare_runs_selected(
    session: &StoreSession,
    baseline_id: &str,
    candidate_id: &str,
    policy: ComparePolicy<'_>,
    requested_metrics: &[String],
) -> Result<(), String> {
    let ComparePolicy {
        thresholds,
        statistic: _,
        directions,
    } = policy;
    let CompareThresholds {
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        critical_pct,
    } = thresholds;
    validate_noise_floor(noise_floor_percent)?;
    validate_run(session, baseline_id)?;
    validate_run(session, candidate_id)?;
    let store = session.store()?;
    let baseline = load_run(session, baseline_id)?;
    let candidate = load_run(session, candidate_id)?;
    let mismatches = comparison_compatibility_mismatches(
        session,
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
    validate_compare_metrics(
        session,
        &store,
        baseline_id,
        candidate_id,
        &selected_metrics,
    )?;
    print_frame_metrics(FrameCompare {
        session,
        store: &store,
        baseline_id,
        candidate_id,
        metrics: &selected_metrics,
        noise_floor_percent,
        directions,
    });
    print_counter_metrics(
        session,
        &store,
        baseline_id,
        candidate_id,
        &selected_metrics,
    );
    print_run_tail(RunTail {
        session,
        store: &store,
        baseline_id,
        candidate_id,
        selected_metrics: &selected_metrics,
        fail_on_regression,
        critical_pct,
        directions,
    })?;
    Ok(())
}

fn critical_regression_metrics(
    session: &StoreSession,
    store: &BenchStore,
    pair: RunPair<'_>,
    metrics: &[String],
    policy: CriticalPolicy<'_>,
) -> Result<Vec<String>, String> {
    let RunPair {
        baseline: baseline_id,
        candidate: candidate_id,
    } = pair;
    let CriticalPolicy {
        critical_pct,
        directions,
    } = policy;
    let mut critical = Vec::new();
    for metric in metrics {
        let baseline = session_metric_values(session, store, baseline_id, metric)?;
        let candidate = session_metric_values(session, store, candidate_id, metric)?;
        if baseline.is_empty() || candidate.is_empty() {
            return Err(format!("selected metric {metric:?} is unavailable"));
        }
        let baseline_p50 = distribution(&baseline).p50;
        let candidate_p50 = distribution(&candidate).p50;
        if is_critical_regression(
            baseline_p50,
            candidate_p50,
            critical_pct,
            direction_for_metric(directions, metric),
        ) {
            critical.push(metric.clone());
        }
    }
    Ok(critical)
}

type MetricDirections = BTreeMap<String, config::MetricDirection>;

fn metric_directions(definitions: &[config::MetricDefinition]) -> Result<MetricDirections, String> {
    definitions
        .iter()
        .map(|definition| {
            let direction =
                config::MetricDirection::parse(&definition.direction).ok_or_else(|| {
                    format!(
                        "metric {} has unknown direction {:?}",
                        definition.id.id(),
                        definition.direction
                    )
                })?;
            Ok((definition.id.id().to_owned(), direction))
        })
        .collect()
}

fn is_critical_regression(
    baseline: f64,
    candidate: f64,
    critical_pct: f64,
    direction: config::MetricDirection,
) -> bool {
    if direction == config::MetricDirection::Informational
        || baseline <= 0.0
        || !candidate.is_finite()
    {
        return false;
    }
    let worsening_delta = match direction {
        config::MetricDirection::Lower => candidate - baseline,
        config::MetricDirection::Higher => baseline - candidate,
        config::MetricDirection::Informational => return false,
    };
    worsening_delta / baseline * 100.0 > critical_pct
}

fn direction_for_metric(directions: &MetricDirections, metric: &str) -> config::MetricDirection {
    directions
        .get(metric)
        .copied()
        .unwrap_or(config::MetricDirection::Lower)
}

fn comparison_metric_name(metric: &str) -> String {
    match metric {
        "frame.total_ns" => "Frame total".into(),
        "frame.reactivity_ns" => "Frame reactivity".into(),
        "frame.motion_ns" => "Frame layout motion".into(),
        "frame.drain_ns" => "Frame reactive drain".into(),
        "frame.input_ns" => "Frame input delivery".into(),
        "frame.overlay_ns" => "Frame overlay injection".into(),
        "frame.unattributed_ns" => "Frame unattributed".into(),
        "frame.dirtied_nodes" => "Nodes dirtied".into(),
        "frame.reactive_bindings" => "Reactive bindings".into(),
        "frame.paint_bindings" => "Paint bindings".into(),
        "frame.damage_nodes" => "Damage walk nodes".into(),
        "frame.layout_visits" => "Layout regions reported".into(),
        "frame.layout_nodes" => "Layout nodes evaluated".into(),
        "frame.layout_ns" => "Frame layout".into(),
        "frame.post_layout_ns" => "Frame post-layout callbacks".into(),
        "frame.spatial_ns" => "Frame spatial".into(),
        "frame.compile_ns" => "Frame compile".into(),
        "frame.raster_ns" => "Frame raster".into(),
        "frame.present_ns" => "Frame present".into(),
        "frame.present_interval_ns" => "Present interval".into(),
        // The pacing pair: the gap between presents, and the part of it that was late against the
        // interval the run asked for. The second is what a tail statistic can be read from.
        "frame.present_overrun_ns" => "Overrun past the frame budget".into(),
        "frame.missed_deadline" => "Frames that overran (mean = fraction)".into(),
        // Counts a frame cannot report as a duration: input delivery and reconciler depth.
        "frame.input_events" => "Input events dispatched".into(),
        "frame.reconcile_depth" => "Reconciler depth reached".into(),
        "frame.allocations" => "Allocations".into(),
        "frame.allocated_bytes" => "Bytes allocated".into(),
        "frame.layers" => "Isolation layers opened".into(),
        "frame.cached_chunks" => "Chunks reused from the previous frame".into(),
        "frame.scene_build_ns" => "Renderer scene build CPU".into(),
        "frame.upload_cpu_ns" => "Renderer upload CPU".into(),
        "frame.encode_submit_cpu_ns" => "Renderer encode/submit CPU".into(),
        "frame.submit_cpu_ns" => "Renderer queue.submit CPU".into(),
        "frame.acquire_cpu_ns" => "Swapchain acquire wait".into(),
        // The backend's fixed floor, split: the three spans `frame.raster_ns` held with no name.
        "frame.pre_encode_ns" => "Renderer pre-encode CPU".into(),
        "frame.plan_ns" => "Renderer batch plan CPU".into(),
        "frame.view_ns" => "Surface view creation CPU".into(),
        "frame.present_call_ns" => "Renderer present call CPU".into(),
        // The work counters: counted, not timed, and labelled as work for that reason.
        "frame.passes" => "Render passes".into(),
        "frame.draw_calls" => "Draw calls".into(),
        "frame.scene_ops" => "Scene ops".into(),
        "frame.triangles" => "Triangles submitted".into(),
        "frame.uploaded_bytes" => "Bytes uploaded".into(),
        "frame.compositions" => "Pipelines built".into(),
        // The attribution half: what stopped doing the work the counts above report.
        "frame.merged_draws" => "Draws merged".into(),
        "frame.texture_blocked" => "Draws a bindless lane would merge".into(),
        "frame.instance_blocked" => "Draws an instance lane would merge".into(),
        "frame.culled_draws" => "Draws culled".into(),
        "frame.replayed_vertices" => "Vertices replayed".into(),
        "frame.gpu_scene_ns" => "GPU Scene pass".into(),
        "frame.gpu_layer_ns" => "GPU Layer pass".into(),
        "frame.gpu_chain_ns" => "GPU Chain pass".into(),
        "frame.gpu_composite_ns" => "GPU Composite pass".into(),
        "frame.gpu_restore_ns" => "GPU Retained restore".into(),
        "frame.gpu_backdrop_ns" => "GPU Backdrop mip".into(),
        "frame.gpu_overlay_ns" => "GPU Damage overlay".into(),
        "frame.gpu_blit_ns" => "GPU Blit".into(),
        "marker.text_cache" => "markers.text_cache".into(),
        "marker.text_shape" => "markers.text_shape".into(),
        "marker.reactive_update" => "markers.reactive_update".into(),
        "marker.layout_resolve" => "markers.layout_resolve".into(),
        "marker.ticker_advance" => "markers.ticker_advance".into(),
        "marker.post_layout" => "markers.post_layout".into(),
        "marker.raster_batch" => "markers.raster_batch".into(),
        "marker.glyph_raster" => "markers.glyph_raster".into(),
        "marker.gpu_upload" => "markers.gpu_upload".into(),
        "marker.event_dispatch" => "markers.event_dispatch".into(),
        other => other.to_owned(),
    }
}

#[derive(Clone, Copy)]
enum DurationUnit {
    Nanoseconds,
    Microseconds,
    Milliseconds,
}

impl DurationUnit {
    fn label(self) -> &'static str {
        match self {
            Self::Nanoseconds => "ns",
            Self::Microseconds => "µs",
            Self::Milliseconds => "ms",
        }
    }
}

fn duration_unit(values: &[f64]) -> DurationUnit {
    let magnitude = values
        .iter()
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    if magnitude >= 1_000_000.0 {
        DurationUnit::Milliseconds
    } else if magnitude >= 1_000.0 {
        DurationUnit::Microseconds
    } else {
        DurationUnit::Nanoseconds
    }
}

fn format_duration_ns_with_unit(value: f64, unit: DurationUnit) -> String {
    match unit {
        DurationUnit::Milliseconds => format!("{:.2} ms", value / 1_000_000.0),
        DurationUnit::Microseconds => format!("{:.2} µs", value / 1_000.0),
        DurationUnit::Nanoseconds if value.abs() < 1.0 && value != 0.0 => {
            format!("{value:.2} ns")
        }
        DurationUnit::Nanoseconds => format!("{value:.0} ns"),
    }
}

fn format_auto_duration_ns(value: f64) -> String {
    format_duration_ns_with_unit(value, duration_unit(&[value]))
}

fn format_metric_value(metric: &str, value: f64, duration_unit: DurationUnit) -> String {
    if metric.ends_with("_pct") || metric.ends_with("_utilization_pct") {
        format!("{value:.2}%")
    } else if metric.ends_with("_bytes") {
        format_memory_bytes(value)
    } else {
        format_duration_ns_with_unit(value, duration_unit)
    }
}

fn format_run_metric_value(metric: &str, value: f64, duration_unit: DurationUnit) -> String {
    if metric.ends_with("_ns") {
        format_duration_ns_with_unit(value, duration_unit)
    } else if metric.ends_with("_pct") || metric.ends_with("_utilization_pct") {
        format!("{value:.2}%")
    } else if metric.ends_with("_bytes") {
        format_memory_bytes(value)
    } else {
        format!("{value:.2}")
    }
}

fn format_memory_bytes(value: f64) -> String {
    if value.abs() >= 1_048_576.0 {
        format!("{:.1} MiB", value / 1_048_576.0)
    } else if value.abs() >= 1024.0 {
        format!("{:.1} KiB", value / 1024.0)
    } else {
        format!("{value:.0} B")
    }
}

fn budget_percent_cell(metric: &str, duration_ns: f64, pacing_hz: Option<u64>) -> String {
    if !metric.ends_with("_ns") || metric == "frame.present_interval_ns" {
        return "—".into();
    }
    let Some(percent) = budget_percent(duration_ns, pacing_hz) else {
        return "—".into();
    };
    let label = if percent > 0.0 && percent < 0.01 {
        "<0.01%".to_owned()
    } else {
        format!("{percent:.2}%")
    };
    paint(&label, budget_percent_color(percent))
}

fn budget_percent_color(percent: f64) -> &'static str {
    match percent {
        p if p > 100.0 => "1;31",
        p if p >= 50.0 => "31",
        p if p >= 20.0 => "33",
        p if p >= 5.0 => "36",
        _ => "32",
    }
}

fn budget_percent(duration_ns: f64, pacing_hz: Option<u64>) -> Option<f64> {
    let pacing_hz = pacing_hz.filter(|pacing_hz| *pacing_hz > 0)?;
    Some(duration_ns * pacing_hz as f64 / 10_000_000.0)
}

fn work_percent_cell(percent: Option<f64>) -> String {
    let Some(percent) = percent else {
        return "—".into();
    };
    let label = if percent > 0.0 && percent < 0.01 {
        "<0.01%".to_owned()
    } else {
        format!("{percent:.2}%")
    };
    paint(&label, budget_percent_color(percent))
}

fn work_share_distribution(
    frame_times: &BTreeMap<String, BTreeMap<u64, f64>>,
    metric: &str,
) -> Option<Distribution> {
    let ratios = work_share_values(frame_times, metric);
    (!ratios.is_empty()).then(|| distribution(&ratios))
}

fn work_share_values(frame_times: &BTreeMap<String, BTreeMap<u64, f64>>, metric: &str) -> Vec<f64> {
    // A share of the frame is a statement about a duration. A count divided by a duration is not a
    // share of anything, and the interval is a population of its own beside the frames.
    if metric == "frame.present_interval_ns"
        || !(metric.ends_with("_ns") || metric.starts_with("marker."))
    {
        return Vec::new();
    }
    let Some(total_times) = frame_times.get("frame.total_ns") else {
        return Vec::new();
    };
    let Some(action_times) = frame_times.get(metric) else {
        return Vec::new();
    };
    let mut ratios = Vec::new();
    for (frame_id, total_ns) in total_times {
        if *total_ns <= 0.0 {
            continue;
        }
        if let Some(action_ns) = action_times.get(frame_id) {
            ratios.push(*action_ns * 100.0 / *total_ns);
        }
    }
    ratios
}

fn frame_timing_ns(frame: &FrameRecord, metric: &str) -> Option<f64> {
    Some(match metric {
        "frame.total_ns" => frame.total_ns as f64,
        "frame.reactivity_ns" => frame.reactivity_ns as f64,
        "frame.motion_ns" => frame.motion_ns as f64,
        "frame.drain_ns" => frame.drain_ns as f64,
        "frame.input_ns" => frame.input_ns as f64,
        "frame.overlay_ns" => frame.overlay_ns as f64,
        "frame.unattributed_ns" => frame.unattributed_ns as f64,
        "frame.dirtied_nodes" => frame.dirtied_nodes as f64,
        "frame.reactive_bindings" => frame.reactive_bindings as f64,
        "frame.paint_bindings" => frame.paint_bindings as f64,
        "frame.damage_nodes" => frame.damage_nodes as f64,
        "frame.layout_visits" => frame.layout_visits as f64,
        "frame.layout_nodes" => frame.layout_nodes as f64,
        "frame.layout_ns" => frame.layout_ns as f64,
        "frame.post_layout_ns" => frame.post_layout_ns as f64,
        "frame.spatial_ns" => frame.spatial_ns as f64,
        "frame.compile_ns" => frame.compile_ns as f64,
        "frame.raster_ns" => frame.raster_ns as f64,
        "frame.present_ns" => frame.present_ns as f64,
        "frame.scene_build_ns" => frame.scene_build_ns? as f64,
        "frame.upload_cpu_ns" => frame.upload_cpu_ns? as f64,
        "frame.encode_submit_cpu_ns" => frame.encode_submit_cpu_ns? as f64,
        "frame.submit_cpu_ns" => frame.renderer_submit_cpu_ns? as f64,
        "frame.acquire_cpu_ns" => frame.renderer_acquire_cpu_ns? as f64,
        "frame.pre_encode_ns" => frame.renderer_pre_encode_cpu_ns? as f64,
        "frame.plan_ns" => frame.renderer_plan_cpu_ns? as f64,
        "frame.view_ns" => frame.renderer_view_cpu_ns? as f64,
        "frame.present_call_ns" => frame.renderer_present_call_cpu_ns? as f64,
        "frame.compose_cpu_ns" => frame.compose_cpu_ns? as f64,
        // A count, not a duration: the geometry workload read out of the three vertex counters.
        "frame.triangles" => frame_triangles(frame)? as f64,
        // The work counters: what the frame did, counted. These read the same on a busy host as an
        // idle one, which is the whole reason they exist beside the timings.
        "frame.passes" => frame.renderer_passes? as f64,
        "frame.draw_calls" => frame.renderer_draw_calls? as f64,
        "frame.scene_ops" => frame.renderer_scene_ops? as f64,
        "frame.uploaded_bytes" => frame.renderer_uploaded_bytes? as f64,
        "frame.compositions" => frame.renderer_compositions? as f64,
        "frame.merged_draws" => frame.renderer_merged_draws? as f64,
        "frame.texture_blocked" => frame.renderer_texture_blocked? as f64,
        "frame.instance_blocked" => frame.renderer_instance_blocked? as f64,
        "frame.culled_draws" => frame.renderer_culled_draws? as f64,
        "frame.replayed_vertices" => frame.renderer_replayed_vertices? as f64,
        "frame.gpu_scene_ns" => frame.gpu_scene_ns? as f64,
        "frame.gpu_layer_ns" => frame.gpu_layer_ns? as f64,
        "frame.gpu_chain_ns" => frame.gpu_chain_ns? as f64,
        "frame.gpu_composite_ns" => frame.gpu_composite_ns? as f64,
        "frame.gpu_restore_ns" => frame.gpu_restore_ns? as f64,
        "frame.gpu_backdrop_ns" => frame.gpu_backdrop_ns? as f64,
        "frame.gpu_overlay_ns" => frame.gpu_overlay_ns? as f64,
        "frame.gpu_blit_ns" => frame.gpu_blit_ns? as f64,
        _ => return None,
    })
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

fn metric_distributions(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
    metrics: &[String],
) -> Result<BTreeMap<String, Distribution>, String> {
    let mut distributions = BTreeMap::new();
    for metric in metrics {
        let values = session_metric_values(session, store, run_id, metric)?;
        if values.is_empty() {
            return Err(format!(
                "selected metric {metric:?} is missing from run {run_id:?}"
            ));
        }
        distributions.insert(metric.clone(), distribution(&values));
    }
    Ok(distributions)
}

fn matrix_critical(
    metrics: &[String],
    baseline: &BTreeMap<String, Distribution>,
    candidates: &[(&str, BTreeMap<String, Distribution>)],
    policy: CriticalPolicy<'_>,
) -> Vec<String> {
    metrics
        .iter()
        .flat_map(|metric| {
            let base = baseline[metric].p50;
            candidates.iter().filter_map(move |(candidate_id, values)| {
                let candidate = values[metric].p50;
                is_critical_regression(
                    base,
                    candidate,
                    policy.critical_pct,
                    direction_for_metric(policy.directions, metric),
                )
                .then(|| format!("{candidate_id}:{metric}"))
            })
        })
        .collect()
}

fn compare_matrix(
    session: &StoreSession,
    baseline_id: &str,
    candidate_ids: &[String],
    policy: ComparePolicy<'_>,
    requested_metrics: &[String],
) -> Result<(), String> {
    let ComparePolicy {
        thresholds,
        statistic: _,
        directions,
    } = policy;
    let CompareThresholds {
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        critical_pct,
    } = thresholds;
    validate_noise_floor(noise_floor_percent)?;
    if candidate_ids.len() < 2 {
        return Err("candidate matrix requires at least two candidate runs".into());
    }
    validate_run_quiet(session, baseline_id)?;
    let mut seen_runs = std::collections::HashSet::from([baseline_id]);
    for candidate_id in candidate_ids {
        if !seen_runs.insert(candidate_id.as_str()) {
            return Err(format!(
                "run {candidate_id:?} appears more than once in matrix"
            ));
        }
        validate_run_quiet(session, candidate_id)?;
    }
    let store = session.store()?;
    let baseline = load_run(session, baseline_id)?;
    let metrics = resolve_metric_selection(&baseline.metadata, requested_metrics)?;
    let mut candidates = Vec::with_capacity(candidate_ids.len());
    for candidate_id in candidate_ids {
        let candidate = load_run(session, candidate_id)?;
        let mismatches = comparison_compatibility_mismatches(
            session,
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
        let metric_distributions = metric_distributions(session, &store, candidate_id, &metrics)?;
        candidates.push((candidate_id.as_str(), metric_distributions));
    }
    let baseline_distributions = metric_distributions(session, &store, baseline_id, &metrics)?;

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
        let critical = matrix_critical(
            &metrics,
            &baseline_distributions,
            &candidates,
            CriticalPolicy {
                critical_pct,
                directions,
            },
        );
        if !critical.is_empty() {
            return Err(format!(
                "critical regression threshold exceeded for {}",
                critical.join(", ")
            ));
        }
    }
    Ok(())
}

fn small_group_metrics(
    session: &StoreSession,
    requested: &[String],
    baseline: &BTreeMap<u64, String>,
) -> Result<Vec<String>, String> {
    if !requested.is_empty() {
        return Ok(requested.to_vec());
    }
    Ok(load_run(
        session,
        baseline.values().next().expect("group is non-empty"),
    )?
    .metadata["demanded_metrics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect())
}

fn compare_small_run_groups(
    session: &StoreSession,
    baseline_ids: &[String],
    candidate_ids: &[String],
    policy: ComparePolicy<'_>,
    requested_metrics: &[String],
) -> Result<(), String> {
    let ComparePolicy {
        thresholds,
        statistic,
        directions,
    } = policy;
    let CompareThresholds {
        exploratory,
        fail_on_regression,
        critical_pct,
        ..
    } = thresholds;
    if baseline_ids.is_empty() || baseline_ids.len() != candidate_ids.len() {
        return Err("small-run comparison requires equal, non-empty repetition groups".into());
    }
    let store = session.store()?;
    let baseline = repeated_run_group(session, baseline_ids)?;
    let candidate = repeated_run_group(session, candidate_ids)?;
    if baseline.keys().ne(candidate.keys()) {
        return Err(
            "baseline and candidate groups must contain the same repetition indices".into(),
        );
    }
    let indices: Vec<_> = baseline.keys().copied().collect();
    let (mut exploratory_differences, dirty_tree) =
        check_compatibility(session, &baseline, &candidate, &indices, exploratory)?;
    exploratory_differences.sort_unstable();
    exploratory_differences.dedup();
    println!(
        "Descriptive paired comparison: {} repetition(s); too few runs for across-run confidence intervals.{}{}",
        baseline.len(),
        if exploratory_differences.is_empty() {
            String::new()
        } else {
            format!(" [exploratory: {}]", exploratory_differences.join(", "))
        },
        if dirty_tree { " [dirty-tree]" } else { "" }
    );

    let metrics = small_group_metrics(session, requested_metrics, &baseline)?;
    let mut critical = Vec::new();
    for metric in &metrics {
        if config::MetricId::parse(metric).is_none() {
            return Err(format!("unsupported metric ID {metric:?}"));
        }
        let mut baseline_stats = Vec::with_capacity(baseline.len());
        let mut candidate_stats = Vec::with_capacity(candidate.len());
        let mut deltas = Vec::with_capacity(baseline.len());
        for (repetition, baseline_id) in &baseline {
            let candidate_id = &candidate[repetition];
            let before = distribution_value(
                &session_metric_values(session, &store, baseline_id, metric)?,
                statistic,
            )?;
            let after = distribution_value(
                &session_metric_values(session, &store, candidate_id, metric)?,
                statistic,
            )?;
            baseline_stats.push(before);
            candidate_stats.push(after);
            deltas.push(after - before);
        }
        let before = distribution(&baseline_stats).p50;
        let after = distribution(&candidate_stats).p50;
        let delta = distribution(&deltas).p50;
        let percent = if before > 0.0 {
            format!("{:+.2}%", delta / before * 100.0)
        } else {
            "n/a".into()
        };
        let unit = duration_unit(&[before, after, delta]);
        println!(
            "{:<26} run-{statistic} median {} → {}; paired Δ {} ({percent})",
            comparison_metric_name(metric),
            format_metric_value(metric, before, unit),
            format_metric_value(metric, after, unit),
            format_metric_value(metric, delta, unit),
        );
        if is_critical_regression(
            before,
            after,
            critical_pct,
            direction_for_metric(directions, metric),
        ) {
            critical.push(metric.clone());
        }
    }
    if fail_on_regression && !critical.is_empty() {
        return Err(format!(
            "critical regression threshold exceeded for {}",
            critical.join(", ")
        ));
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
    _ = write!(output, "metric | {baseline_id}");
    for (candidate_id, _) in candidates {
        _ = write!(output, " | {candidate_id}");
    }
    output.push('\n');
    for metric in metrics {
        let base = baseline[metric].p50;
        let values: Vec<_> = candidates
            .iter()
            .map(|(_, candidate_metrics)| candidate_metrics[metric].p50)
            .collect();
        let mut durations = vec![base];
        durations.extend(values.iter().copied());
        durations.extend(values.iter().map(|value| value - base));
        let unit = duration_unit(&durations);
        _ = write!(
            output,
            "{metric} | {}",
            format_metric_value(metric, base, unit)
        );
        for value in values {
            let delta_value = value - base;
            let value = format_metric_value(metric, value, unit);
            let delta = format_metric_value(metric, delta_value, unit);
            if base == 0.0 {
                _ = write!(output, " | {value} (Δ {delta}; % n/a)");
            } else {
                let percent = delta_value / base * 100.0;
                let floor_annotation = if percent.abs() < noise_floor_percent {
                    "; below noise floor"
                } else {
                    ""
                };
                _ = write!(
                    output,
                    " | {value} (Δ {delta}; {percent:+.2}%{floor_annotation})"
                );
            }
        }
        output.push('\n');
    }
    output
}

fn comparison_compatibility_mismatches(
    session: &StoreSession,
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
        ("sample_frames", "sample cap"),
        ("sample_seconds", "sample window"),
        ("scenario_parameters", "scenario workload parameters"),
        ("tags", "scenario tags"),
        ("repetitions", "repetition count"),
        ("repetition_index", "repetition index"),
        ("target_environment", "legacy target environment controls"),
    ];
    let mut mismatches: Vec<_> = compatibility
        .iter()
        .filter_map(|(field, label)| {
            (baseline.metadata[*field] != candidate.metadata[*field]).then_some(*label)
        })
        .collect();
    let baseline_backend = session_event_metadata_values(session, baseline_id)?;
    let candidate_backend = session_event_metadata_values(session, candidate_id)?;
    mismatches.extend(backend_metadata_mismatches(
        &baseline_backend,
        &candidate_backend,
    ));
    Ok(mismatches)
}

const DEFAULT_COMPARISON_METRICS: &[&str] = &[
    "frame.total_ns",
    "frame.reactivity_ns",
    "frame.layout_ns",
    "frame.spatial_ns",
    "frame.compile_ns",
    "frame.raster_ns",
    "frame.present_ns",
    "frame.present_interval_ns",
];

struct CompareRequest<'a> {
    session: &'a StoreSession,
    baseline_ids: &'a [String],
    candidate_ids: &'a [String],
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    critical_pct: f64,
    requested_metrics: &'a [String],
    statistic: &'a str,
    directions: &'a MetricDirections,
}

fn select_comparison_metrics(
    session: &StoreSession,
    requested_metrics: &[String],
    first_run_id: &str,
) -> Result<Vec<String>, String> {
    if !requested_metrics.is_empty() {
        return Ok(requested_metrics.to_vec());
    }
    let metadata = load_run(session, first_run_id)?.metadata;
    let mut metrics = metadata["demanded_metrics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect::<Vec<_>>();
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
    if metrics.is_empty() {
        metrics = DEFAULT_COMPARISON_METRICS
            .iter()
            .map(|metric| (*metric).to_owned())
            .collect();
    }
    Ok(metrics)
}

fn validate_comparison_metrics(
    session: &StoreSession,
    store: &BenchStore,
    baseline: &BTreeMap<u64, String>,
    candidate: &BTreeMap<u64, String>,
    metrics: &[String],
) -> Result<(), String> {
    let mut selected = std::collections::HashSet::new();
    for metric in metrics {
        if config::MetricId::parse(metric).is_none() {
            return Err(format!(
                "unsupported metric ID {metric:?}; use a qualified ID such as frame.total_ns"
            ));
        }
        if !selected.insert(metric) {
            return Err(format!("metric {metric:?} was selected more than once"));
        }
        for (repetition, baseline_id) in baseline {
            let candidate_id = &candidate[repetition];
            let baseline_values = session_metric_values(session, store, baseline_id, metric)?;
            let candidate_values = session_metric_values(session, store, candidate_id, metric)?;
            if baseline_values.is_empty() || candidate_values.is_empty() {
                let missing_id = if baseline_values.is_empty() {
                    baseline_id
                } else {
                    candidate_id
                };
                let reason = session_metric_unavailable_reason(session, missing_id, metric)?
                    .map(|reason| format!(": {reason}"))
                    .unwrap_or_default();
                return Err(format!(
                    "selected metric {metric:?} is unavailable in repetition {repetition}{reason}"
                ));
            }
        }
    }
    Ok(())
}

fn check_compatibility(
    session: &StoreSession,
    baseline: &BTreeMap<u64, String>,
    candidate: &BTreeMap<u64, String>,
    indices: &[u64],
    exploratory: bool,
) -> Result<(Vec<&'static str>, bool), String> {
    let mut differences = Vec::new();
    let mut dirty_run = false;
    for repetition in indices {
        let baseline_id = &baseline[repetition];
        let candidate_id = &candidate[repetition];
        let before = load_run(session, baseline_id)?;
        let after = load_run(session, candidate_id)?;
        let mismatches = comparison_compatibility_mismatches(
            session,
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
        differences.extend(mismatches);
    }
    differences.sort_unstable();
    differences.dedup();
    Ok((differences, dirty_run))
}

struct Comparer<'a> {
    session: &'a StoreSession,
    store: &'a BenchStore,
    baseline: &'a BTreeMap<u64, String>,
    candidate: &'a BTreeMap<u64, String>,
    indices: &'a [u64],
    noise_floor_percent: f64,
    statistic: &'a str,
    directions: &'a MetricDirections,
}

impl Comparer<'_> {
    fn report_frames(&self, metrics: &[String]) -> Result<(), String> {
        for metric in metrics.iter().filter(|metric| metric.starts_with("frame.")) {
            let mut before_runs = Vec::with_capacity(self.indices.len());
            let mut after_runs = Vec::with_capacity(self.indices.len());
            for repetition in self.indices {
                let before = session_metric_values(
                    self.session,
                    self.store,
                    &self.baseline[repetition],
                    metric,
                )?;
                let after = session_metric_values(
                    self.session,
                    self.store,
                    &self.candidate[repetition],
                    metric,
                )?;
                if before.is_empty() || after.is_empty() {
                    before_runs.clear();
                    break;
                }
                before_runs.push(before);
                after_runs.push(after);
            }
            if !before_runs.is_empty() {
                report_paired_run_medians(
                    metric,
                    &before_runs,
                    &after_runs,
                    StatisticPolicy {
                        noise_floor_percent: self.noise_floor_percent,
                        statistic: self.statistic,
                        direction: direction_for_metric(self.directions, metric),
                    },
                );
            }
        }
        Ok(())
    }

    fn report_counters(&self, selected: &[String]) -> Result<(), String> {
        let baseline = self
            .indices
            .iter()
            .map(|index| session_counter_values(self.session, self.store, &self.baseline[index]))
            .collect::<Result<Vec<_>, _>>()?;
        let candidate = self
            .indices
            .iter()
            .map(|index| session_counter_values(self.session, self.store, &self.candidate[index]))
            .collect::<Result<Vec<_>, _>>()?;
        let Some(first) = baseline.first() else {
            return Ok(());
        };
        for name in first.keys() {
            if !selected.contains(name)
                || !baseline.iter().all(|run| run.contains_key(name))
                || !candidate.iter().all(|run| run.contains_key(name))
            {
                continue;
            }
            let before_runs: Vec<_> = baseline.iter().map(|run| run[name].clone()).collect();
            let after_runs: Vec<_> = candidate.iter().map(|run| run[name].clone()).collect();
            report_paired_run_medians(
                name,
                &before_runs,
                &after_runs,
                StatisticPolicy {
                    noise_floor_percent: self.noise_floor_percent,
                    statistic: self.statistic,
                    direction: direction_for_metric(self.directions, name),
                },
            );
        }
        Ok(())
    }

    fn report_actions(&self) -> Result<(), String> {
        let baseline = self
            .indices
            .iter()
            .map(|index| session_action_values(self.session, self.store, &self.baseline[index]))
            .collect::<Result<Vec<_>, _>>()?;
        let candidate = self
            .indices
            .iter()
            .map(|index| session_action_values(self.session, self.store, &self.candidate[index]))
            .collect::<Result<Vec<_>, _>>()?;
        let Some((durations, present)) = baseline.first() else {
            return Ok(());
        };
        for action in durations.keys() {
            if !baseline
                .iter()
                .all(|(durations, _)| durations.contains_key(action))
                || !candidate
                    .iter()
                    .all(|(durations, _)| durations.contains_key(action))
            {
                continue;
            }
            let before_runs: Vec<_> = baseline
                .iter()
                .map(|(durations, _)| durations[action].clone())
                .collect();
            let after_runs: Vec<_> = candidate
                .iter()
                .map(|(durations, _)| durations[action].clone())
                .collect();
            report_paired_run_medians(
                &format!("action.{action}.duration_ns"),
                &before_runs,
                &after_runs,
                StatisticPolicy {
                    noise_floor_percent: self.noise_floor_percent,
                    statistic: "p50",
                    direction: config::MetricDirection::Lower,
                },
            );
        }
        for action in present.keys() {
            if !baseline
                .iter()
                .all(|(_, present)| present.contains_key(action))
                || !candidate
                    .iter()
                    .all(|(_, present)| present.contains_key(action))
            {
                continue;
            }
            let before_runs: Vec<_> = baseline
                .iter()
                .map(|(_, present)| present[action].clone())
                .collect();
            let after_runs: Vec<_> = candidate
                .iter()
                .map(|(_, present)| present[action].clone())
                .collect();
            report_paired_run_medians(
                &format!("action.{action}.end_to_present_ns"),
                &before_runs,
                &after_runs,
                StatisticPolicy {
                    noise_floor_percent: self.noise_floor_percent,
                    statistic: "p50",
                    direction: config::MetricDirection::Lower,
                },
            );
        }
        Ok(())
    }

    fn critical_regressions(
        &self,
        metrics: &[String],
        critical_pct: f64,
    ) -> Result<Vec<String>, String> {
        let mut critical = Vec::new();
        for metric in metrics {
            let mut baseline_medians = Vec::with_capacity(self.indices.len());
            let mut candidate_medians = Vec::with_capacity(self.indices.len());
            for repetition in self.indices {
                baseline_medians.push(distribution_value(
                    &session_metric_values(
                        self.session,
                        self.store,
                        &self.baseline[repetition],
                        metric,
                    )?,
                    self.statistic,
                )?);
                candidate_medians.push(distribution_value(
                    &session_metric_values(
                        self.session,
                        self.store,
                        &self.candidate[repetition],
                        metric,
                    )?,
                    self.statistic,
                )?);
            }
            let baseline_p50 = distribution(&baseline_medians).p50;
            let candidate_p50 = distribution(&candidate_medians).p50;
            if is_critical_regression(
                baseline_p50,
                candidate_p50,
                critical_pct,
                direction_for_metric(self.directions, metric),
            ) {
                critical.push(metric.clone());
            }
        }
        Ok(critical)
    }
}

fn compare_repeated_runs(request: CompareRequest<'_>) -> Result<(), String> {
    let CompareRequest {
        session,
        baseline_ids,
        candidate_ids,
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        critical_pct,
        requested_metrics,
        statistic,
        directions,
    } = request;
    validate_noise_floor(noise_floor_percent)?;
    if baseline_ids.len() < 3 || candidate_ids.len() < 3 {
        return Err("compare-repeated requires at least three baseline and candidate runs".into());
    }
    if baseline_ids.len() != candidate_ids.len() {
        return Err("baseline and candidate repetition counts must match".into());
    }
    let store = session.store()?;
    let baseline = repeated_run_group(session, baseline_ids)?;
    let candidate = repeated_run_group(session, candidate_ids)?;
    let indices: Vec<_> = baseline.keys().copied().collect();
    if indices != candidate.keys().copied().collect::<Vec<_>>() {
        return Err("baseline and candidate runs must contain the same repetition indices".into());
    }
    let metrics = select_comparison_metrics(session, requested_metrics, &baseline[&indices[0]])?;
    validate_comparison_metrics(session, &store, &baseline, &candidate, &metrics)?;
    let (differences, dirty_run) =
        check_compatibility(session, &baseline, &candidate, &indices, exploratory)?;
    println!(
        "Across-run comparison: {} paired independent repetitions; confidence intervals resample run-level statistics.{}{}",
        indices.len(),
        if differences.is_empty() {
            String::new()
        } else {
            format!(" [exploratory: {}]", differences.join(", "))
        },
        if dirty_run { " [dirty-tree]" } else { "" }
    );
    let comparer = Comparer {
        session,
        store: &store,
        baseline: &baseline,
        candidate: &candidate,
        indices: &indices,
        noise_floor_percent,
        statistic,
        directions,
    };
    comparer.report_frames(&metrics)?;
    comparer.report_counters(&metrics)?;
    comparer.report_actions()?;
    if fail_on_regression {
        let critical = comparer.critical_regressions(&metrics, critical_pct)?;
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
    policy: StatisticPolicy<'_>,
) {
    let StatisticPolicy {
        noise_floor_percent,
        statistic,
        direction,
    } = policy;
    let summary = paired_run_median_summary(
        name,
        before_runs,
        after_runs,
        StatisticPolicy {
            noise_floor_percent,
            statistic,
            direction,
        },
    );
    let Some(summary) = summary else {
        return;
    };
    let percent = if summary.baseline_p50 == 0.0 {
        "n/a".to_owned()
    } else {
        format!("{:+.2}%", summary.delta_p50 / summary.baseline_p50 * 100.0)
    };
    let duration_unit = duration_unit(&[
        summary.baseline_p50,
        summary.candidate_p50,
        summary.delta_p50,
        summary.ci_low,
        summary.ci_high,
    ]);
    println!(
        "  {name}: run-{statistic} {} → {}; paired delta {} ({percent}), 95% across-run bootstrap CI [{}, {}] ({}, n={})",
        format_metric_value(name, summary.baseline_p50, duration_unit),
        format_metric_value(name, summary.candidate_p50, duration_unit),
        format_metric_value(name, summary.delta_p50, duration_unit),
        format_metric_value(name, summary.ci_low, duration_unit),
        format_metric_value(name, summary.ci_high, duration_unit),
        summary.assessment,
        before_runs.len()
    );
}

fn distribution_value(values: &[f64], statistic: &str) -> Result<f64, String> {
    if values.is_empty() {
        return Err("cannot summarize an empty metric sample".into());
    }
    let summary = distribution(values);
    match statistic {
        "mean" => Ok(summary.mean),
        "p50" => Ok(summary.p50),
        "p95" => Ok(summary.p95),
        "p99" => Ok(summary.p99),
        "max" => Ok(summary.max),
        other => Err(format!("unsupported metric statistic {other:?}")),
    }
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
    policy: StatisticPolicy<'_>,
) -> Option<PairedRunMedianSummary> {
    let StatisticPolicy {
        noise_floor_percent,
        statistic,
        direction,
    } = policy;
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
        .map(|values| distribution_value(values, statistic).ok())
        .collect::<Option<Vec<_>>>()?;
    let candidate_medians: Vec<_> = after_runs
        .iter()
        .map(|values| distribution_value(values, statistic).ok())
        .collect::<Option<Vec<_>>>()?;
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
    let (directional_low, directional_high) = match direction {
        config::MetricDirection::Lower => (low, high),
        config::MetricDirection::Higher => (-high, -low),
        config::MetricDirection::Informational => (0.0, 0.0),
    };
    let assessment = if direction == config::MetricDirection::Informational {
        "informational metric"
    } else if delta_percent.is_some_and(|percent| percent.abs() < noise_floor_percent) {
        "below descriptive noise floor"
    } else if directional_low > 0.0 {
        "regression; interval excludes zero"
    } else if directional_high < 0.0 {
        "improvement; interval excludes zero"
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
    session: &StoreSession,
    run_ids: &[String],
) -> Result<BTreeMap<u64, String>, String> {
    let mut runs = BTreeMap::new();
    let mut reference_metadata: Option<serde_json::Value> = None;
    let mut reference_backend: Option<BTreeMap<String, BenchValue>> = None;
    let mut expected_repetitions = None;
    for run_id in run_ids {
        validate_run_with_output(session, run_id, false)?;
        let metadata = load_run(session, run_id)?.metadata;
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
        let backend = session_event_metadata_values(session, run_id)?;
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
    confidence: (f64, f64),
    policy: StatisticPolicy<'_>,
) -> &'static str {
    let (ci_low, ci_high) = confidence;
    let noise_floor_percent = policy.noise_floor_percent;
    let direction = policy.direction;
    let Some(delta_percent) = delta_percent else {
        return "inconclusive (zero baseline)";
    };
    if direction == config::MetricDirection::Informational {
        return "informational metric";
    }
    if delta_percent.abs() < noise_floor_percent {
        return "below noise floor";
    }
    match direction {
        config::MetricDirection::Lower if ci_low > 0.0 && delta > 0.0 => {
            "regression candidate (within-run separation only)"
        }
        config::MetricDirection::Lower if ci_high < 0.0 && delta < 0.0 => {
            "improvement candidate (within-run separation only)"
        }
        config::MetricDirection::Higher if ci_high < 0.0 && delta < 0.0 => {
            "regression candidate (within-run separation only)"
        }
        config::MetricDirection::Higher if ci_low > 0.0 && delta > 0.0 => {
            "improvement candidate (within-run separation only)"
        }
        config::MetricDirection::Informational => "informational metric",
        _ => "inconclusive",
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
            "process RSS {label}: {:.1} → {:.1} MiB (Δ {:+.1} MiB)",
            before as f64 / (1024.0 * 1024.0),
            after as f64 / (1024.0 * 1024.0),
            (after as f64 - before as f64) / (1024.0 * 1024.0),
        );
    }
}

struct ReferenceRequest<'a> {
    current_manifest: &'a Manifest,
    directions: &'a MetricDirections,
    current_manifest_file: &'a std::path::Path,
    session: &'a StoreSession,
    git_ref: &'a str,
    scenario_id: &'a str,
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    critical_pct: f64,
    requested_metrics: &'a [String],
    selected_parameters: Option<Vec<BTreeMap<String, config::ParameterValue>>>,
}

struct ReferenceRuns<'a> {
    session: &'a StoreSession,
    reference_manifest: &'a Manifest,
    reference_manifest_file: &'a std::path::Path,
    reference_target: &'a Target,
    reference_scenario: &'a Scenario,
    current_manifest: &'a Manifest,
    current_manifest_file: &'a std::path::Path,
    current_target: &'a Target,
    current_scenario: &'a Scenario,
    store_root: &'a std::path::Path,
    worktree: &'a std::path::Path,
    reference_target_dir: &'a std::path::Path,
    current_target_dir: &'a std::path::Path,
    reference_sha: &'a str,
    scenario_parameters: &'a BTreeMap<String, config::ParameterValue>,
    current_directory: &'a std::path::Path,
}

fn record_reference_runs(runs: ReferenceRuns<'_>) -> Result<(Vec<String>, Vec<String>), String> {
    let ReferenceRuns {
        session,
        reference_manifest,
        reference_manifest_file,
        reference_target,
        reference_scenario,
        current_manifest,
        current_manifest_file,
        current_target,
        current_scenario,
        store_root,
        worktree,
        reference_target_dir,
        current_target_dir,
        reference_sha,
        scenario_parameters,
        current_directory,
    } = runs;
    // Recording opens its own `BenchStore` in this process; drop the
    // session's exclusive handle before handing the store to the runner.
    session.close();
    // A repetition count is a capacity, so a count past `usize` reserves what it
    // can and grows; the runs still happen either way.
    let repetitions = usize::try_from(current_scenario.repetitions).unwrap_or_default();
    let mut reference_runs = Vec::with_capacity(repetitions);
    let mut candidate_runs = Vec::with_capacity(repetitions);
    let group_nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let reference_group = format!("reference-{reference_sha}-{group_nonce}");
    let candidate_group = format!("candidate-{group_nonce}");
    for repetition in 1..=current_scenario.repetitions {
        println!(
                "Recording reference {reference_sha} in isolated worktree [{}] (repetition {repetition}/{})",
                display_parameters(scenario_parameters),
                current_scenario.repetitions
            );
        let reference_run = runner::record_scenario(runner::ScenarioRun {
            manifest: reference_manifest,
            manifest_file: reference_manifest_file,
            target: reference_target,
            scenario: reference_scenario,
            scenario_parameters: scenario_parameters.clone(),
            repetition_index: repetition,
            repetitions: current_scenario.repetitions,
            run_group_id: reference_group.clone(),
            store_root: store_root.to_path_buf(),
            working_directory: worktree,
            cargo_target_dir: Some(reference_target_dir),
        })?;
        reference_runs.push(reference_run.clone());
        println!(
            "Recording current candidate {} repetition {repetition}",
            current_target.id
        );
        let candidate_run = runner::record_scenario(runner::ScenarioRun {
            manifest: current_manifest,
            manifest_file: current_manifest_file,
            target: current_target,
            scenario: current_scenario,
            scenario_parameters: scenario_parameters.clone(),
            repetition_index: repetition,
            repetitions: current_scenario.repetitions,
            run_group_id: candidate_group.clone(),
            store_root: store_root.to_path_buf(),
            working_directory: current_directory,
            cargo_target_dir: Some(current_target_dir),
        })?;
        candidate_runs.push(candidate_run.clone());
    }
    Ok((reference_runs, candidate_runs))
}

struct ReferenceSetup {
    current_directory: PathBuf,
    worktree: PathBuf,
    reference_target_dir: PathBuf,
    current_target_dir: PathBuf,
    reference_sha: String,
    reference_manifest_file: PathBuf,
    reference_manifest: Manifest,
    guard: WorktreeGuard,
}

struct ReferenceCompare<'a> {
    session: &'a StoreSession,
    reference_runs: &'a [String],
    candidate_runs: &'a [String],
    scenario: &'a Scenario,
    exploratory: bool,
    noise_floor_percent: f64,
    fail_on_regression: bool,
    critical_pct: f64,
    requested_metrics: &'a [String],
    directions: &'a MetricDirections,
}

fn compare_recorded_reference(compare: ReferenceCompare<'_>) -> Result<(), String> {
    let ReferenceCompare {
        session,
        reference_runs,
        candidate_runs,
        scenario,
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        critical_pct,
        requested_metrics,
        directions,
    } = compare;
    if scenario.repetitions >= 3 {
        compare_repeated_runs(CompareRequest {
            session,
            baseline_ids: reference_runs,
            candidate_ids: candidate_runs,
            exploratory,
            noise_floor_percent,
            fail_on_regression,
            critical_pct,
            requested_metrics,
            statistic: scenario.primary_metric.statistic.as_str(),
            directions,
        })?;
    } else {
        compare_small_run_groups(
            session,
            reference_runs,
            candidate_runs,
            ComparePolicy {
                thresholds: CompareThresholds {
                    exploratory,
                    noise_floor_percent,
                    fail_on_regression,
                    critical_pct,
                },
                statistic: scenario.primary_metric.statistic.as_str(),
                directions,
            },
            requested_metrics,
        )?;
    }
    Ok(())
}

fn check_reference_consistency(
    current_directory: &std::path::Path,
    current_manifest_absolute: &std::path::Path,
    worktree: &std::path::Path,
    reference_manifest_file: &std::path::Path,
    exploratory: bool,
) -> Result<(), String> {
    if !exploratory {
        let current_manifest_blob =
            runner::manifest_git_fingerprint(current_directory, current_manifest_absolute)?;
        let reference_manifest_blob =
            runner::manifest_git_fingerprint(worktree, reference_manifest_file)?;
        if current_manifest_blob != reference_manifest_blob {
            return Err(
                "reference and candidate manifests differ; pass --exploratory to compare".into(),
            );
        }
        let current_lock = git_output_at(current_directory, &["hash-object", "Cargo.lock"])?;
        let reference_lock = git_output_at(worktree, &["hash-object", "Cargo.lock"])?;
        if current_lock != reference_lock {
            return Err(
                "reference and candidate Cargo.lock files differ; pass --exploratory to compare"
                    .into(),
            );
        }
    }

    Ok(())
}

fn prepare_reference(request: &ReferenceRequest<'_>) -> Result<ReferenceSetup, String> {
    let ReferenceRequest {
        current_manifest,
        current_manifest_file,
        git_ref,
        scenario_id,
        exploratory,
        ..
    } = request;
    let current_directory =
        std::env::current_dir().map_err(|error| format!("read current directory: {error}"))?;
    let repository_root = fs::canonicalize(git_output_at(
        &current_directory,
        &["rev-parse", "--show-toplevel"],
    )?)
    .map_err(|error| format!("resolve repository root: {error}"))?;
    let (current_target, _current_scenario) = find_scenario(current_manifest, scenario_id)?;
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
    let reference_manifest = load_manifest_file(&reference_manifest_file)
        .map_err(|error| format!("invalid reference manifest: {error}"))?;
    let (reference_target, _reference_scenario) = find_scenario(&reference_manifest, scenario_id)?;
    if current_target.id != reference_target.id {
        return Err(format!(
            "scenario {scenario_id:?} maps to target {:?} at candidate and {:?} at reference",
            current_target.id, reference_target.id
        ));
    }
    check_reference_consistency(
        &current_directory,
        &current_manifest_absolute,
        &worktree,
        &reference_manifest_file,
        *exploratory,
    )?;

    Ok(ReferenceSetup {
        current_directory,
        worktree,
        reference_target_dir,
        current_target_dir,
        reference_sha,
        reference_manifest_file,
        reference_manifest,
        guard: _worktree_guard,
    })
}

fn compare_reference(request: ReferenceRequest<'_>) -> Result<(), String> {
    let setup = prepare_reference(&request)?;
    let ReferenceRequest {
        current_manifest,
        directions,
        current_manifest_file,
        session,
        git_ref: _,
        scenario_id,
        exploratory,
        noise_floor_percent,
        fail_on_regression,
        critical_pct,
        requested_metrics,
        selected_parameters,
    } = request;
    validate_noise_floor(noise_floor_percent)?;
    let current_directory = &setup.current_directory;
    let worktree = &setup.worktree;
    let reference_target_dir = &setup.reference_target_dir;
    let current_target_dir = &setup.current_target_dir;
    let reference_sha = &setup.reference_sha;
    let reference_manifest_file = &setup.reference_manifest_file;
    let reference_manifest = &setup.reference_manifest;
    let _worktree_guard = &setup.guard;
    let (current_target, current_scenario) = find_scenario(current_manifest, scenario_id)?;
    let (reference_target, reference_scenario) = find_scenario(reference_manifest, scenario_id)?;

    let store_root = if session.root().is_absolute() {
        session.root().to_path_buf()
    } else {
        current_directory.join(session.root())
    };
    let parameters = selected_parameters
        .unwrap_or_else(|| config::parameter_combinations(&current_scenario.parameters));
    for scenario_parameters in parameters {
        let (reference_runs, candidate_runs) = record_reference_runs(ReferenceRuns {
            session,
            reference_manifest,
            reference_manifest_file,
            reference_target,
            reference_scenario,
            current_manifest,
            current_manifest_file,
            current_target,
            current_scenario,
            store_root: &store_root,
            worktree,
            reference_target_dir,
            current_target_dir,
            reference_sha,
            scenario_parameters: &scenario_parameters,
            current_directory,
        })?;
        compare_recorded_reference(ReferenceCompare {
            session,
            reference_runs: &reference_runs,
            candidate_runs: &candidate_runs,
            scenario: current_scenario,
            exploratory,
            noise_floor_percent,
            fail_on_regression,
            critical_pct,
            requested_metrics,
            directions,
        })?;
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

fn find_report_selector<'a>(manifest: &'a Manifest, selector: &str) -> Option<&'a Report> {
    manifest.reports.iter().find(|report| report.id == selector)
}

enum ShowTarget {
    Run(String),
    Report(String),
    Reports(String),
    View {
        scenario: Option<String>,
        namespace: Option<String>,
        include_reports: bool,
    },
}

fn reports_for_namespace<'a>(manifest: &'a Manifest, namespace: Option<&str>) -> Vec<&'a Report> {
    manifest
        .reports
        .iter()
        .filter(|report| {
            namespace.is_none_or(|namespace| report.id.starts_with(&format!("{namespace}.report.")))
        })
        .collect()
}

fn resolve_show_target(
    path: &[String],
    manifest: &Manifest,
    session: &StoreSession,
) -> Result<ShowTarget, String> {
    match path {
        [] => {
            return Ok(ShowTarget::View {
                scenario: None,
                namespace: None,
                include_reports: true,
            });
        }
        [only] if only == "all" => {
            return Ok(ShowTarget::View {
                scenario: None,
                namespace: None,
                include_reports: true,
            });
        }
        [run, id] if run == "run" => return Ok(ShowTarget::Run(id.clone())),
        _ => {}
    }
    if let [only] = path {
        if session.status(only).is_ok() {
            return Ok(ShowTarget::Run(only.clone()));
        }
    }

    if let [selector] = path {
        if let Some(report) = find_report_selector(manifest, selector) {
            return Ok(ShowTarget::Report(report.id.clone()));
        }
        if let Some(namespace) = selector.strip_suffix(".report") {
            if namespace_exists(manifest, namespace) {
                return Ok(ShowTarget::Reports(namespace.to_owned()));
            }
        }
        if let Some(namespace) = selector.strip_suffix(".stats") {
            if namespace_exists(manifest, namespace) {
                return Ok(ShowTarget::View {
                    scenario: None,
                    namespace: Some(namespace.to_owned()),
                    include_reports: false,
                });
            }
        }
        if namespace_exists(manifest, selector) {
            return Ok(ShowTarget::View {
                scenario: None,
                namespace: Some(selector.clone()),
                include_reports: true,
            });
        }
        if manifest
            .scenarios
            .iter()
            .any(|scenario| scenario.id == *selector)
        {
            return Ok(ShowTarget::View {
                scenario: Some(selector.clone()),
                namespace: selector.split('.').next().map(str::to_owned),
                include_reports: false,
            });
        }
    }

    Err(format!(
        "unknown show path {:?}; use `list` to inspect namespaces, scenarios, reports, and runs",
        path.join(" ")
    ))
}

fn namespace_exists(manifest: &Manifest, namespace: &str) -> bool {
    manifest
        .scenarios
        .iter()
        .any(|scenario| scenario.namespace.as_deref() == Some(namespace))
        || !reports_for_namespace(manifest, Some(namespace)).is_empty()
}

struct WorktreeGuard {
    repository_root: PathBuf,
    path: PathBuf,
}

impl Drop for WorktreeGuard {
    fn drop(&mut self) {
        drop(
            ProcessCommand::new("git")
                .current_dir(&self.repository_root)
                .args(["worktree", "remove"])
                .arg(&self.path)
                .output(),
        );
    }
}

struct ScaleCompat<'a> {
    run_id: &'a str,
    metadata: &'a serde_json::Value,
    backend: &'a BTreeMap<String, BenchValue>,
    reference_metadata: &'a mut Option<serde_json::Value>,
    reference_backend: &'a mut Option<BTreeMap<String, BenchValue>>,
    exploratory: bool,
}

fn check_scale_compatibility(compat: ScaleCompat<'_>) -> Result<(), String> {
    let ScaleCompat {
        run_id,
        metadata,
        backend,
        reference_metadata,
        reference_backend,
        exploratory,
    } = compat;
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
            "manifest_schema_version",
            "manifest_git_blob",
            "pacing_hz",
            "warmup_frames",
            "sample_frames",
            "sample_seconds",
            "repetitions",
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
            != reference_backend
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
        *reference_metadata = Some(metadata.clone());
        *reference_backend = Some(backend.clone());
    }

    Ok(())
}

fn scale_runs(
    session: &StoreSession,
    parameter: &str,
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
        validate_run(session, run_id)?;
    }
    let store = session.store()?;
    let mut points = Vec::with_capacity(run_ids.len());
    let mut reference_metadata: Option<serde_json::Value> = None;
    let mut reference_backend: Option<BTreeMap<String, BenchValue>> = None;
    for run_id in run_ids {
        let metadata = load_run(session, run_id)?.metadata;
        let backend = session_event_metadata_values(session, run_id)?;
        check_scale_compatibility(ScaleCompat {
            run_id,
            metadata: &metadata,
            backend: &backend,
            reference_metadata: &mut reference_metadata,
            reference_backend: &mut reference_backend,
            exploratory,
        })?;

        let size = scenario_parameter_number(&metadata, parameter)?;
        let values = session_metric_values(session, &store, run_id, metric)?;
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
        "Scalability curve: {metric} median vs parameter {parameter}{}",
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

#[cfg(test)]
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

fn scenario_parameter_number(metadata: &serde_json::Value, parameter: &str) -> Result<f64, String> {
    metadata["scenario_parameters"][parameter]
        .as_f64()
        .ok_or_else(|| format!("scenario parameter {parameter:?} is missing or non-numeric"))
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
        let delta = after.p50 - before.p50;
        let unit = duration_unit(&[
            before.p50, after.p50, delta, before.p95, after.p95, ci_low, ci_high,
        ]);
        println!(
            "action {name} {metric}: p50 {} → {} (Δ {}); p95 {} → {}; 95% within-run CI [{}, {}]; n={} → {}",
            format_duration_ns_with_unit(before.p50, unit),
            format_duration_ns_with_unit(after.p50, unit),
            format_duration_ns_with_unit(delta, unit),
            format_duration_ns_with_unit(before.p95, unit),
            format_duration_ns_with_unit(after.p95, unit),
            format_duration_ns_with_unit(ci_low, unit),
            format_duration_ns_with_unit(ci_high, unit),
            before_values.len(),
            after_values.len(),
        );
    }
}

/// Present and absent action series returned by the summarizers.
type ActionSeries = (BTreeMap<String, Vec<f64>>, BTreeMap<String, Vec<f64>>);

fn action_values(store: &BenchStore, run_id: &str) -> Result<ActionSeries, String> {
    let summary: session::SummaryView =
        serde_json::from_slice(&store.summary(run_id)?).map_err(|error| error.to_string())?;
    Ok((summary.action_samples, summary.action_present_samples))
}

fn session_action_values(
    session: &StoreSession,
    _store: &BenchStore,
    run_id: &str,
) -> Result<ActionSeries, String> {
    let view = session.run_view(run_id);
    if let Some(actions) = view.actions.get() {
        return Ok(actions.as_ref().clone());
    }
    let summary = session.summary(run_id)?;
    let values = (
        summary.action_samples.clone(),
        summary.action_present_samples.clone(),
    );
    drop(view.actions.set(std::rc::Rc::new(values.clone())));
    Ok(values)
}

type TreatmentActionSamples = BTreeMap<(String, String, String), Vec<f64>>;

fn session_treatment_action_values(
    session: &StoreSession,
    _store: &BenchStore,
    run_id: &str,
) -> Result<TreatmentActionSamples, String> {
    let view = session.run_view(run_id);
    if let Some(samples) = view.treatment_actions.get() {
        return Ok(samples.as_ref().clone());
    }
    let summary = session.summary(run_id)?;
    let mut samples = TreatmentActionSamples::new();
    for retained in &summary.treatment_action_samples {
        samples.insert(
            (
                retained.treatment.clone(),
                retained.value.clone(),
                retained.action.clone(),
            ),
            retained.samples.clone(),
        );
    }
    drop(
        view.treatment_actions
            .set(std::rc::Rc::new(samples.clone())),
    );
    Ok(samples)
}

fn report_treatment_actions(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
) -> Result<(), String> {
    let samples = session_treatment_action_values(session, store, run_id)?;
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
    let lower = RESAMPLES.saturating_mul(25) / 1_000;
    let upper = RESAMPLES
        .saturating_mul(975)
        .div_ceil(1_000)
        .saturating_sub(1);
    let lower = lower.min(RESAMPLES - 1);
    let upper = upper.min(RESAMPLES - 1);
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

fn session_event_metadata_values(
    session: &StoreSession,
    run_id: &str,
) -> Result<BTreeMap<String, BenchValue>, String> {
    let view = session.run_view(run_id);
    if let Some(backend) = view.backend.get() {
        return Ok(backend.as_ref().clone());
    }
    let summary = session.summary(run_id)?;
    let values: BTreeMap<String, BenchValue> = summary
        .metadata
        .iter()
        .filter(|(name, _)| name.starts_with("backend_"))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    drop(view.backend.set(std::rc::Rc::new(values.clone())));
    Ok(values)
}

fn session_counter_values(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
) -> Result<BTreeMap<String, Vec<f64>>, String> {
    let view = session.run_view(run_id);
    if let Some(counters) = view.counters.get() {
        return Ok(counters.as_ref().clone());
    }
    let summary = session.summary(run_id)?;
    let mut counters = BTreeMap::<String, Vec<f64>>::new();
    for (metric, points) in &summary.timeseries {
        if metric.starts_with("marker.") {
            counters.insert(
                metric.clone(),
                points.iter().map(|point| point.value).collect(),
            );
        }
    }
    let _ = session.metadata(run_id)?;
    if view.shape.get() == Some(&session::RunDataShape::RawChunks) {
        for (name, values) in &legacy_run_data(session, store, run_id)?.counters {
            if name.starts_with("marker.") && counters.contains_key(name) {
                continue;
            }
            counters.entry(name.clone()).or_default().extend(values);
        }
    }
    drop(view.counters.set(std::rc::Rc::new(counters)));
    Ok(view
        .counters
        .get()
        .expect("counters were just cached")
        .as_ref()
        .clone())
}

struct LoadedRun {
    metadata: serde_json::Value,
}

/// The frames a run actually recorded.
///
/// Not `sample_frames` from its metadata: that is the window's cap, and a window that closed on its
/// duration recorded fewer. Reading the summary is the only way to report a total that is true, and
/// it is the same number the store validated the frames against.
fn recorded_frames(session: &StoreSession, run_id: &str) -> Result<u64, String> {
    Ok(u64::try_from(session.summary(run_id)?.frame_count).unwrap_or(u64::MAX))
}

fn load_run(session: &StoreSession, run_id: &str) -> Result<LoadedRun, String> {
    Ok(LoadedRun {
        metadata: session.metadata_value(run_id)?.as_ref().clone(),
    })
}

/// Session-backed fast path for modern summaries. Values are copied into the
/// per-run cache once and shared by subsequent statistics kernels.
fn session_metric_values(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
    metric: &str,
) -> Result<Vec<f64>, String> {
    let view = session.run_view(run_id);
    if let Some(values) = view.values.borrow().get(metric) {
        return Ok(values.as_ref().clone());
    }
    let summary = session.summary(run_id)?;
    let values = if metric.starts_with("system.") {
        summary
            .system_metrics
            .get(metric)
            .map(|distribution| vec![distribution.mean])
            .unwrap_or_default()
    } else {
        let key = if metric.starts_with("frame.") || metric.starts_with("marker.") {
            metric.to_owned()
        } else {
            format!("frame.{metric}")
        };
        if key == "frame.present_ns"
            && metric_unavailable_reason(
                &key,
                session_event_metadata_values(session, run_id)?.get("backend_renderer"),
            )
            .is_some()
        {
            Vec::new()
        } else {
            let _metadata = session.metadata(run_id)?;
            match view.shape.get().copied() {
                Some(session::RunDataShape::SummaryOnly) => summary
                    .timeseries
                    .get(&key)
                    .map(|points| points.iter().map(|point| point.value).collect())
                    .unwrap_or_default(),
                Some(session::RunDataShape::RawChunks) => {
                    let legacy = legacy_run_data(session, store, run_id)?;
                    legacy.values.get(&key).cloned().unwrap_or_default()
                }
                None => unreachable!("metadata read did not classify the run shape"),
            }
        }
    };
    view.values
        .borrow_mut()
        .insert(metric.to_owned(), std::rc::Rc::new(values.clone()));
    Ok(values)
}

fn session_metric_distribution(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
    metric: &str,
) -> Result<Distribution, String> {
    let view = session.run_view(run_id);
    if let Some(distribution) = view.distributions.borrow().get(metric) {
        return Ok(*distribution);
    }
    let values = session_metric_values(session, store, run_id, metric)?;
    let distribution = distribution(&values);
    view.distributions
        .borrow_mut()
        .insert(metric.to_owned(), distribution);
    Ok(distribution)
}

/// Decode retained raw chunks once and retain every frame metric and marker
/// counter needed by subsequent metric reads for this run.
fn legacy_run_data(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
) -> Result<std::rc::Rc<session::LegacyRunData>, String> {
    let view = session.run_view(run_id);
    if let Some(data) = view.legacy_data.get() {
        return Ok(std::rc::Rc::clone(data));
    }
    let mut frames = BTreeMap::<&'static str, Vec<f64>>::new();
    let mut frame_times = BTreeMap::<String, BTreeMap<u64, f64>>::new();
    store.for_each_frame_chunk::<FrameRecord>(run_id, |chunk| {
        for frame in chunk {
            collect_frame_samples(&frame, &mut frames);
            for metric in [
                "frame.total_ns",
                "frame.reactivity_ns",
                "frame.motion_ns",
                "frame.drain_ns",
                "frame.input_ns",
                "frame.overlay_ns",
                "frame.unattributed_ns",
                "frame.layout_ns",
                "frame.post_layout_ns",
                "frame.spatial_ns",
                "frame.compile_ns",
                "frame.raster_ns",
                "frame.present_ns",
                "frame.scene_build_ns",
                "frame.upload_cpu_ns",
                "frame.encode_submit_cpu_ns",
                "frame.gpu_scene_ns",
                "frame.gpu_layer_ns",
                "frame.gpu_chain_ns",
                "frame.gpu_composite_ns",
                "frame.gpu_restore_ns",
                "frame.gpu_backdrop_ns",
                "frame.gpu_overlay_ns",
                "frame.gpu_blit_ns",
            ] {
                if let Some(value) = frame_timing_ns(&frame, metric) {
                    frame_times
                        .entry(metric.to_owned())
                        .or_default()
                        .insert(frame.frame_id, value);
                }
            }
        }
        Ok(())
    })?;
    // Keyed by metric id, like the summary path: these samples are read back by the id a scenario
    // demands (`frame.draw_calls`), and the frame column they were collected from is spelled
    // `renderer_draw_calls`. Without the aliasing, every work counter of a legacy run reads as
    // missing while the numbers sit in the chunk beside it.
    let mut values = frames
        .into_iter()
        .map(|(name, values)| {
            (
                format!("frame.{}", riode_bench::metric_id_name(name)),
                values,
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut counters = BTreeMap::<String, Vec<f64>>::new();
    let mut process_rss = Vec::new();
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            if event.kind != "counter" {
                continue;
            }
            if let Some(value) = event_validation::numeric_event_value(event.value.as_ref()) {
                if event.name == "process_rss_bytes" {
                    if value >= 0.0 {
                        process_rss.push(value);
                    }
                } else {
                    counters.entry(event.name.clone()).or_default().push(value);
                }
                if event.name.starts_with("marker.") {
                    values.entry(event.name.clone()).or_default().push(value);
                    if !event.name.ends_with(".calls") {
                        frame_times
                            .entry(event.name.clone())
                            .or_default()
                            .insert(event.frame_id, value);
                    }
                }
            }
        }
        Ok(())
    })?;
    let data = std::rc::Rc::new(session::LegacyRunData {
        values,
        frame_times,
        counters,
        process_rss,
    });
    drop(view.legacy_data.set(data));
    Ok(std::rc::Rc::clone(
        view.legacy_data.get().expect("legacy data was just cached"),
    ))
}

fn session_process_rss_samples(
    session: &StoreSession,
    store: &BenchStore,
    run_id: &str,
) -> Result<Vec<f64>, String> {
    let view = session.run_view(run_id);
    if let Some(samples) = view.process_rss.get() {
        return Ok(samples.as_ref().clone());
    }
    let _ = session.metadata(run_id)?;
    let samples = if view.shape.get() == Some(&session::RunDataShape::RawChunks) {
        legacy_run_data(session, store, run_id)?.process_rss.clone()
    } else {
        Vec::new()
    };
    drop(view.process_rss.set(std::rc::Rc::new(samples.clone())));
    Ok(samples)
}

fn metric_unavailable_reason(metric: &str, renderer: Option<&BenchValue>) -> Option<&'static str> {
    match (metric, renderer) {
        ("frame.present_ns", Some(BenchValue::String(renderer))) if renderer == "wgpu" => {
            Some("the wgpu backend does not measure host present duration")
        }
        _ => None,
    }
}

fn session_metric_unavailable_reason(
    session: &StoreSession,
    run_id: &str,
    metric: &str,
) -> Result<Option<String>, String> {
    if metric.starts_with("system.") {
        // The counters answer to two keys: `pmu_measurement` is what happened in the window that
        // produced (or failed to produce) the number, and `pmu_status` is whether the host allows a
        // measurement at all. A report shows the window's sentence when there is one, because "the
        // kernel refused the attach" and "this window got nothing back" are different repairs.
        if metric.starts_with("system.pmu_") {
            let summary = session.summary(run_id)?;
            for key in ["pmu_measurement", "pmu_status"] {
                if let Some(BenchValue::String(reason)) = summary.metadata.get(key) {
                    return Ok(Some(reason.clone()));
                }
            }
            return Ok(None);
        }
        let key = if metric == "system.gpu_utilization_pct" {
            "gpu_telemetry_status"
        } else if metric == "system.process_start_to_first_render_ns" {
            "process_startup_status"
        } else {
            "process_cpu_status"
        };
        let summary = session.summary(run_id)?;
        return Ok(summary.metadata.get(key).and_then(|value| match value {
            BenchValue::String(reason) => Some(reason.clone()),
            _ => None,
        }));
    }
    if metric == "frame.present_ns" {
        let backend = session_event_metadata_values(session, run_id)?;
        return Ok(
            metric_unavailable_reason(metric, backend.get("backend_renderer")).map(str::to_owned),
        );
    }
    Ok(None)
}

/// One frame's contribution to the summary, unfiltered.
///
/// Delegates to the recorder's exhaust rather than keeping a second copy of it: the copy this used to
/// be had lost eighteen columns — the invalidation counters, the two CPU-span splits and the three
/// fixed-floor spans among them — so a run whose summary held them could not be recomputed, and only
/// runs that demanded a narrower set agreed. See `riode_bench::collect_frame_metrics`.
fn collect_frame_samples(frame: &FrameRecord, samples: &mut BTreeMap<&'static str, Vec<f64>>) {
    riode_bench::collect_frame_metrics(frame, samples, None);
}

/// The same, filtered to the columns a run declared — the shape the recorder summarized with.
fn collect_demanded_frame_samples(
    frame: &FrameRecord,
    samples: &mut BTreeMap<&'static str, Vec<f64>>,
    demanded: Option<&std::collections::BTreeSet<&'static str>>,
) {
    riode_bench::collect_frame_metrics(frame, samples, demanded);
}

fn validate_frame_summary_samples(
    stored: &serde_json::Value,
    samples: &BTreeMap<&'static str, Vec<f64>>,
) -> Result<(), String> {
    // A summary is keyed by metric *id*, not by the column the record holds (`frame.draw_calls`
    // against `renderer_draw_calls`), so the recomputation is renamed the same way the writer renamed
    // it. Without this every aliased work counter reads as missing from the summary that holds it.
    let samples: BTreeMap<String, Vec<f64>> = samples
        .iter()
        .map(|(name, values)| {
            (
                format!("frame.{}", riode_bench::metric_id_name(name)),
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

fn validate_run(session: &StoreSession, run_id: &str) -> Result<(), String> {
    validate_run_with_output(session, run_id, true)
}

fn validate_run_quiet(session: &StoreSession, run_id: &str) -> Result<(), String> {
    validate_run_with_output(session, run_id, false)
}

fn validate_run_with_output(
    session: &StoreSession,
    run_id: &str,
    print_success: bool,
) -> Result<(), String> {
    let store = session.store()?;
    validate_run_in_store(&store, run_id, print_success)
}

#[allow(clippy::too_many_lines)]
fn validate_run_in_store(
    store: &BenchStore,
    run_id: &str,
    print_success: bool,
) -> Result<(), String> {
    if store.status(run_id)? != "complete" {
        return Err(format!("run {run_id:?} is not marked complete"));
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.metadata(run_id)?).map_err(|error| error.to_string())?;
    if metadata["timeseries"].is_array() {
        return validate_summary_only_run(store, run_id, &metadata, print_success);
    }
    if metadata["schema_version"].as_u64() != Some(3) {
        return Err("unsupported or missing run schema_version; expected 3".into());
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
    // The declared count is a cap, not a promise: a window can also close on its duration, so what
    // the frames have to respect is the cap, and what the summary has to agree with is the frames
    // that were actually recorded.
    let frame_cap = metadata["sample_frames"]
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
    // Zero is uncapped, which is a declared mode and not a missing number: a run that asked for no
    // cap has no deadline to compare against, and that is what the field says.
    if metadata["pacing_hz"].as_u64().is_none() {
        return Err("run metadata has no pacing_hz (0 is uncapped)".into());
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
    let demanded_markers =
        validate_metadata_name_list(&metadata["demanded_markers"], "demanded_markers")?;
    let demanded_metrics =
        validate_metadata_name_list(&metadata["demanded_metrics"], "demanded_metrics")?;
    let scenario_parameters = metadata["scenario_parameters"]
        .as_object()
        .ok_or("run metadata has no scenario_parameters object")?;
    for (name, value) in scenario_parameters {
        if !config::is_canonical_id(name) || value.is_null() {
            return Err(format!(
                "run metadata has invalid workload parameter {name:?}"
            ));
        }
    }
    let mut frame_count = 0usize;
    let mut previous_frame_id = None;
    let mut sampled_frame_ids = std::collections::BTreeSet::new();
    let mut frame_samples = BTreeMap::<&'static str, Vec<f64>>::new();
    // Compare like with like: the summary holds the columns the run *demanded*, so the recomputation
    // has to be filtered by the same answer or every declared run looks short.
    let demanded_columns = (!demanded_metrics.is_empty())
        .then(|| riode_bench::demanded_columns(demanded_metrics.iter().copied()));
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
            collect_demanded_frame_samples(&frame, &mut frame_samples, demanded_columns.as_ref());
        }
        Ok(())
    })?;
    if frame_count == 0 {
        return Err("run contains no frame records".into());
    }
    if frame_count as u64 > frame_cap {
        return Err(format!(
            "run contains {frame_count} frames; the declared window cap is {frame_cap}"
        ));
    }

    let event_report = event_validation::validate(
        store,
        run_id,
        event_validation::EventPolicy {
            expected_scenarios: expected_scenarios
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            required_metadata: required_metadata
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            required_actions: required_actions
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            demanded_markers: demanded_markers
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            scenario_parameters: scenario_parameters.clone(),
        },
    )?;
    let event_count = event_report.event_count;

    summary_validation::validate(summary_validation::SummaryInputs {
        store,
        run_id,
        frame_count,
        frame_samples: &frame_samples,
        sampled_frame_ids: &sampled_frame_ids,
        metadata: &metadata,
        demanded_metrics: &demanded_metrics,
        demanded_markers: &demanded_markers,
        events: &event_report,
    })?;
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
    let (summary, expected_frames) = validate_summary_header(store, run_id, metadata)?;
    let required_actions = validate_summary_progress(metadata, &summary)?;
    validate_summary_actions(&summary, expected_frames, &required_actions)?;
    validate_summary_markers_metrics(metadata, &summary, expected_frames)?;
    validate_summary_timeseries(metadata, &summary, expected_frames)?;
    validate_summary_parameters(metadata, &summary)?;
    if print_success {
        println!(
            "Valid run {run_id}: {expected_frames} frames, {} events summarized, commit {}",
            summary["event_count"].as_u64().unwrap_or(0),
            metadata["git_sha"].as_str().unwrap_or("unknown")
        );
    }
    Ok(())
}

fn validate_summary_header(
    store: &BenchStore,
    run_id: &str,
    metadata: &serde_json::Value,
) -> Result<(serde_json::Value, u64), String> {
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
    let frame_cap = metadata["sample_frames"]
        .as_u64()
        .filter(|count| *count > 0)
        .ok_or("run metadata has no positive sample_frames count")?;
    // A window closes on its frame cap or on its duration, so the count it reports is its own; what
    // has to hold is that it is a window at all and that it stayed inside the cap.
    let expected_frames = summary["frame_count"]
        .as_u64()
        .filter(|count| *count > 0 && *count <= frame_cap)
        .ok_or_else(|| {
            format!(
                "summary reports {} sampled frames; the declared window cap is {frame_cap}",
                summary["frame_count"]
            )
        })?;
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
    Ok((summary, expected_frames))
}

fn validate_summary_progress<'a>(
    metadata: &'a serde_json::Value,
    summary: &serde_json::Value,
) -> Result<std::collections::HashSet<&'a str>, String> {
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
    validate_metadata_name_list(&metadata["required_actions"], "required_actions")
}

fn validate_summary_actions(
    summary: &serde_json::Value,
    expected_frames: u64,
    required_actions: &std::collections::HashSet<&str>,
) -> Result<(), String> {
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
    if action_samples
        .keys()
        .any(|action| !required_actions.contains(action.as_str()))
        || action_present_samples
            .keys()
            .any(|action| !required_actions.contains(action.as_str()))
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
            .get(*action)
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
    Ok(())
}

fn validate_summary_markers_metrics(
    metadata: &serde_json::Value,
    summary: &serde_json::Value,
    expected_frames: u64,
) -> Result<(), String> {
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
        } else if metric.starts_with("system.") {
            "system_metrics"
        } else {
            "metrics"
        };
        if summary[section].get(metric).is_none() {
            if metric.starts_with("system.") {
                let status_key = if metric == "system.gpu_utilization_pct" {
                    "gpu_telemetry_status"
                } else if metric == "system.process_start_to_first_render_ns" {
                    "process_startup_status"
                } else if metric.starts_with("system.pmu_") {
                    // A counter the kernel refuses has no measurement, only the window's answer and
                    // the host's. Reading `process_cpu_status` here instead is how a host with
                    // `perf_event_paranoid=3` came to have every PMU-demanding run rejected while
                    // the refusal sentence sat in the store beside it.
                    "pmu_measurement"
                } else {
                    "process_cpu_status"
                };
                let read = |key: &str| {
                    summary["metadata"][key]["String"]
                        .as_str()
                        .or_else(|| summary["metadata"][key].as_str())
                };
                let status = read(status_key).or_else(|| {
                    metric
                        .starts_with("system.pmu_")
                        .then(|| read("pmu_status"))
                        .flatten()
                });
                if status.is_some_and(|value| {
                    value.starts_with("unavailable:") || value.starts_with("interrupted:")
                }) {
                    continue;
                }
                return Err(format!(
                    "run is missing demanded system metric {metric:?} without an unavailable status ({status_key})"
                ));
            }
            // A demanded frame metric that can be absent is a demand to *record* it, not a promise
            // that the work happens: a workload that never built a pipeline, never merged a draw or
            // never re-shaped a glyph is telling the truth when the key is not there. The timeseries
            // path already accepts fewer points than frames for exactly these (see
            // `frame_metric_is_optional`); the demand check refusing them anyway is how a truthful
            // run at a cheap rung was rejected as invalid.
            if frame_metric_is_optional(metric) {
                continue;
            }
            return Err(format!("run is missing demanded metric {metric:?}"));
        }
    }
    Ok(())
}

fn validate_summary_timeseries(
    metadata: &serde_json::Value,
    summary: &serde_json::Value,
    expected_frames: u64,
) -> Result<(), String> {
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
        .filter(|metric| !metric.starts_with("system."))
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
    )
}

fn validate_summary_parameters(
    metadata: &serde_json::Value,
    summary: &serde_json::Value,
) -> Result<(), String> {
    if let Some(parameters) = metadata["scenario_parameters"].as_object() {
        for (name, expected) in parameters {
            let actual = summary["metadata"]
                .get(name)
                .ok_or_else(|| format!("run summary is missing workload parameter {name:?}"))?;
            let actual = canonical_metadata_value(actual);
            if &actual != expected {
                return Err(format!(
                    "workload parameter metadata {name:?} is {actual}; expected {expected}"
                ));
            }
        }
    }
    Ok(())
}

fn bench_value_json(value: &BenchValue) -> serde_json::Value {
    match value {
        BenchValue::Bool(value) => serde_json::json!(value),
        BenchValue::I64(value) => serde_json::json!(value),
        BenchValue::U64(value) => serde_json::json!(value),
        BenchValue::F64(value) => serde_json::json!(value),
        BenchValue::String(value) => serde_json::json!(value),
    }
}

fn canonical_metadata_value(value: &serde_json::Value) -> serde_json::Value {
    serde_json::from_value::<BenchValue>(value.clone())
        .map(|value| bench_value_json(&value))
        .unwrap_or_else(|_| value.clone())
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
            .and_then(|max| usize::try_from(max).ok())
            .ok_or_else(|| format!("timeseries {metric:?} has invalid max_points"))?;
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
        let sampled = u64::try_from(sampled_frame_ids.len()).unwrap_or(u64::MAX);
        let expected_count = sampled / every_frames;
        let expected_count =
            usize::try_from(expected_count.min(u64::try_from(max_points).unwrap_or(u64::MAX)))
                .unwrap_or(usize::MAX);
        // An `Option`-backed frame metric is absent on every frame that did no such work — no
        // damage means no present, an unchanged frame submits no encode — so the window holds
        // fewer points than it sampled frames, at any sample and not only the first one.
        let sparse = frame_metric_is_optional(metric);
        let valid_count =
            points.len() == expected_count || (sparse && points.len() < expected_count);
        if !valid_count {
            return Err(format!(
                "stored timeseries {metric:?} has {} points; expected {expected_count}{} for its sampling resolution",
                points.len(),
                if sparse { " or fewer".to_owned() } else { String::new() },
            ));
        }
        let mut previous_frame_id = None;
        for (index, point) in points.iter().enumerate() {
            let frame_id = point["frame_id"]
                .as_u64()
                .ok_or_else(|| format!("timeseries {metric:?} has invalid frame_id"))?;
            let sample_index = point["sample_index"]
                .as_u64()
                .ok_or_else(|| format!("timeseries {metric:?} has invalid sample_index"))?;
            // `sample_index` is the frame the point came from, so a sparse metric's points are any
            // multiples of the resolution inside the window — not the point ordinal, which is what
            // the dense branch computes.
            let valid_sample_index = if sparse {
                sample_index > 0
                    && sample_index <= sampled
                    && sample_index.is_multiple_of(every_frames)
            } else {
                sample_index == (index as u64 + 1) * every_frames
            };
            if !valid_sample_index {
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
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata omitted packages")?;
    let mut used_packages = std::collections::BTreeSet::new();
    let mut runnable_count = 0usize;
    for package_name in manifest.scenarios.iter().map(|scenario| &scenario.target) {
        if !used_packages.insert(package_name) {
            continue;
        }
        let package = packages
            .iter()
            .find(|package| package["name"].as_str() == Some(package_name.as_str()))
            .ok_or_else(|| {
                format!("scenario target package {package_name:?} is missing from Cargo metadata")
            })?;
        let runnable = package["targets"]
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
            .collect::<Vec<_>>();
        if runnable.is_empty() {
            return Err(format!(
                "scenario target package {package_name:?} has no Cargo binary or example target"
            ));
        }
        let default_run = package["default_run"].as_str();
        if runnable.len() > 1
            && !default_run.is_some_and(|default| {
                runnable
                    .iter()
                    .any(|target| target["name"].as_str() == Some(default))
            })
        {
            return Err(format!(
                "scenario target package {package_name:?} has multiple runnable Cargo targets and no matching package default-run"
            ));
        }
        runnable_count += if runnable.len() > 1 {
            1
        } else {
            runnable.len()
        };
    }
    println!(
        "Benchmark catalog resolves {} scenario packages to {runnable_count} runnable Cargo targets.",
        used_packages.len()
    );
    Ok(())
}

#[cfg(unix)]
fn capture_stdout<T>(action: impl FnOnce() -> Result<T, String>) -> Result<(T, String), String> {
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;

    let mut pipe_fds = [0; 2];
    // SAFETY: `pipe_fds` is a valid two-element buffer for `pipe`.
    if unsafe { libc::pipe(pipe_fds.as_mut_ptr()) } != 0 {
        return Err(format!(
            "create stdout capture pipe: {}",
            std::io::Error::last_os_error()
        ));
    }
    // SAFETY: duplicates the process's own stdout fd.
    let saved_stdout = unsafe { libc::dup(libc::STDOUT_FILENO) };
    if saved_stdout < 0 {
        // SAFETY: both descriptors came from the successful `pipe` call.
        #[allow(clippy::multiple_unsafe_ops_per_block)]
        unsafe {
            libc::close(pipe_fds[0]);
            libc::close(pipe_fds[1]);
        }
        return Err(format!(
            "duplicate stdout: {}",
            std::io::Error::last_os_error()
        ));
    }
    let reader = std::thread::spawn(move || {
        // SAFETY: the read end is owned by this thread and closed on drop.
        let mut file = unsafe { fs::File::from_raw_fd(pipe_fds[0]) };
        let mut output = String::new();
        file.read_to_string(&mut output).map(|_| output) // riode-lint: allow(unbounded-read): a file the harness opened itself, not a peer
    });
    // SAFETY: redirects the still-owned pipe write end onto stdout.
    let redirected = unsafe { libc::dup2(pipe_fds[1], libc::STDOUT_FILENO) };
    // SAFETY: the duplicate write end is no longer needed after redirection.
    unsafe {
        libc::close(pipe_fds[1]);
    }
    if redirected < 0 {
        // SAFETY: restores the previously saved stdout and releases it.
        #[allow(clippy::multiple_unsafe_ops_per_block)]
        unsafe {
            libc::dup2(saved_stdout, libc::STDOUT_FILENO);
            libc::close(saved_stdout);
        }
        drop(reader.join());
        return Err(format!(
            "redirect stdout: {}",
            std::io::Error::last_os_error()
        ));
    }

    let result = action();
    drop(std::io::stdout().flush());
    // SAFETY: restores the saved stdout descriptor.
    let restored = unsafe { libc::dup2(saved_stdout, libc::STDOUT_FILENO) };
    // SAFETY: the saved descriptor is no longer needed after restoration.
    unsafe {
        libc::close(saved_stdout);
    }
    if restored < 0 {
        drop(reader.join());
        return Err(format!(
            "restore stdout: {}",
            std::io::Error::last_os_error()
        ));
    }
    let output = reader
        .join()
        .map_err(|_| "stdout capture thread panicked".to_owned())?
        .map_err(|error| format!("read captured stdout: {error}"))?;
    result.map(|value| (value, output))
}

#[cfg(not(unix))]
fn capture_stdout<T>(_action: impl FnOnce() -> Result<T, String>) -> Result<(T, String), String> {
    Err("JSON stats output is currently supported only on Unix".to_owned())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(root: &std::path::Path) -> StoreSession {
        StoreSession::new(root.to_path_buf())
    }

    #[test]
    fn frame_budget_percent_uses_the_pacing_period() {
        let percent = budget_percent(2_833_333.0, Some(60)).unwrap();
        assert!((percent - 17.0).abs() < 0.001);
        assert_eq!(budget_percent(1_000_000.0, Some(0)), None);
        assert_eq!(budget_percent(1_000_000.0, None), None);
        assert_eq!(budget_percent_color(4.99), "32");
        assert_eq!(budget_percent_color(5.0), "36");
        assert_eq!(budget_percent_color(20.0), "33");
        assert_eq!(budget_percent_color(50.0), "31");
        assert_eq!(budget_percent_color(100.0), "31");
        assert_eq!(budget_percent_color(100.01), "1;31");
    }

    #[test]
    fn work_share_uses_paired_frame_samples() {
        let samples = BTreeMap::from([
            (
                "frame.total_ns".to_owned(),
                BTreeMap::from([(1, 100.0), (2, 200.0)]),
            ),
            (
                "frame.compile_ns".to_owned(),
                BTreeMap::from([(1, 20.0), (2, 100.0)]),
            ),
            (
                "marker.text_cache".to_owned(),
                BTreeMap::from([(1, 30.0), (2, 0.0)]),
            ),
        ]);

        let compile = work_share_distribution(&samples, "frame.compile_ns").unwrap();
        assert_eq!(compile.p50, 20.0);
        assert_eq!(compile.p95, 50.0);

        let text = work_share_distribution(&samples, "marker.text_cache").unwrap();
        assert_eq!(text.p50, 0.0);
        assert_eq!(text.p95, 30.0);

        let total = work_share_distribution(&samples, "frame.total_ns").unwrap();
        assert_eq!(total.p50, 100.0);
        assert_eq!(total.p95, 100.0);
        assert!(work_share_values(&samples, "frame.present_interval_ns").is_empty());
    }

    #[test]
    fn automatic_duration_format_scales_milestones() {
        assert_eq!(format_auto_duration_ns(329_960_498.0), "329.96 ms");
        assert_eq!(format_auto_duration_ns(12_500.0), "12.50 µs");
        assert_eq!(format_auto_duration_ns(42.0), "42 ns");
    }

    #[test]
    fn summary_only_runs_validate_complete_and_reject_incomplete_status() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-summary-only-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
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
            "metrics": {"frame.total_ns": {
                "count": 1, "mean": 100.0, "min": 100.0, "p50": 100.0,
                "p90": 100.0, "p95": 100.0, "p99": 100.0, "max": 100.0
            }},
            "startup_frame_total_ns": [],
            "actions": {},
            "action_to_present": {},
            "action_samples": {},
            "action_present_samples": {},
            "treatment_action_samples": [],
            "process_memory": null,
            "system_metrics": {},
            "semantic_metrics": {"marker.text_cache": {"distribution": {
                "count": 1, "mean": 5.0, "min": 5.0, "p50": 5.0,
                "p90": 5.0, "p95": 5.0, "p99": 5.0, "max": 5.0
            }}},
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
        let session = session(&root);
        assert!(validate_run(&session, "summary-complete").is_ok());

        let store = session.store().unwrap();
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
        assert!(validate_run(&session, "summary-incomplete")
            .unwrap_err()
            .contains("not marked complete"));
        fs::remove_dir_all(root).unwrap();
    }

    /// A demanded metric that the frame may legitimately never produce is a demand to *record* it.
    ///
    /// Found by running the ladder: `proportion.scenario.size` at 500 rows was rejected as invalid
    /// for missing `frame.compositions`, because on that run nothing built a pipeline. The frame was
    /// being truthful and the store called it a lie — and the same reasoning covers every optional
    /// work counter, which is why the check consults the same table the timeseries path does.
    #[test]
    fn a_demanded_optional_frame_metric_may_be_absent() {
        let metadata = serde_json::json!({
            "demanded_markers": [],
            "demanded_metrics": ["frame.total_ns", "frame.compositions"]
        });
        let summary = serde_json::json!({
            "metrics": {"frame.total_ns": {"count": 1}},
            "semantic_metrics": {},
            "marker_availability": {},
            "timeseries": {}
        });
        assert!(validate_summary_markers_metrics(&metadata, &summary, 1).is_ok());

        // A metric every frame produces is still demanded for a reason: absence there is a defect,
        // not a quiet frame.
        let metadata = serde_json::json!({
            "demanded_markers": [],
            "demanded_metrics": ["frame.total_ns", "frame.layout_ns"]
        });
        assert!(validate_summary_markers_metrics(&metadata, &summary, 1)
            .unwrap_err()
            .contains("missing demanded metric"));
    }

    #[test]
    fn report_marker_zeros_are_values_but_missing_custom_counters_stay_missing() {
        let runs = vec![(
            "run".to_owned(),
            vec![
                ReportFrame {
                    record: FrameRecord {
                        frame_id: 1,
                        total_ns: 100,
                        ..FrameRecord::default()
                    },
                    metrics: BTreeMap::from([("frame.total_ns".into(), 100.0)]),
                },
                ReportFrame {
                    record: FrameRecord {
                        frame_id: 2,
                        total_ns: 200,
                        ..FrameRecord::default()
                    },
                    metrics: BTreeMap::from([("frame.total_ns".into(), 200.0)]),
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
    fn typed_benchmark_values_match_plain_workload_parameters() {
        let expected = serde_json::json!(1000);
        let event_value = BenchValue::U64(1000);
        assert_eq!(bench_value_json(&event_value), expected);

        let summary_value = serde_json::to_value(&event_value).unwrap();
        assert_eq!(canonical_metadata_value(&summary_value), expected);
        assert_eq!(
            canonical_metadata_value(&serde_json::json!("virtual")),
            serde_json::json!("virtual")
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
    fn timeseries_validation_accepts_the_unavailable_initial_present_interval() {
        let declarations = serde_json::json!([{
            "metric": "frame.present_interval_ns",
            "every_frames": 1,
            "max_points": 60
        }]);
        let points = (2..=60)
            .map(|sample_index| {
                serde_json::json!({
                    "sample_index": sample_index,
                    "frame_id": sample_index + 10,
                    "value": 16_000_000.0
                })
            })
            .collect::<Vec<_>>();
        let stored = serde_json::json!({
            "frame.present_interval_ns": points
        });
        let sampled_frame_ids = (1..=60).collect();
        assert!(validate_declared_timeseries(&declarations, &stored, &sampled_frame_ids).is_ok());

        let points = (1..=60)
            .map(|sample_index| {
                serde_json::json!({
                    "sample_index": sample_index,
                    "frame_id": sample_index + 10,
                    "value": 16_000_000.0
                })
            })
            .collect::<Vec<_>>();
        let stored = serde_json::json!({
            "frame.present_interval_ns": points
        });
        assert!(validate_declared_timeseries(&declarations, &stored, &sampled_frame_ids).is_ok());

        let points = (1..=58)
            .chain(std::iter::once(60))
            .map(|sample_index| {
                serde_json::json!({
                    "sample_index": sample_index,
                    "frame_id": sample_index + 10,
                    "value": 16_000_000.0
                })
            })
            .collect::<Vec<_>>();
        let stored = serde_json::json!({
            "frame.present_interval_ns": points
        });
        assert!(validate_declared_timeseries(&declarations, &stored, &sampled_frame_ids).is_ok());
    }

    /// A series sampled every second frame stores one point per two frames, and its `sample_index`
    /// is the frame it came from — so a sparse metric's points run to the window's length, not to the
    /// number of points. Reading the ordinal instead refused every such run with a count error.
    #[test]
    fn timeseries_validation_reads_a_sparse_point_index_as_a_frame_number() {
        let declarations = serde_json::json!([{
            "metric": "frame.encode_submit_cpu_ns",
            "every_frames": 2,
            "max_points": 30
        }]);
        let points = (1..=30)
            .map(|point| {
                let frame = point * 2;
                serde_json::json!({
                    "sample_index": frame,
                    "frame_id": frame,
                    "value": 900.0
                })
            })
            .collect::<Vec<_>>();
        let stored = serde_json::json!({ "frame.encode_submit_cpu_ns": points });
        let sampled_frame_ids = (1..=60).collect();
        assert!(validate_declared_timeseries(&declarations, &stored, &sampled_frame_ids).is_ok());

        // A point off the resolution is still a defect: the recorder never stores one.
        let mut off_resolution = stored.clone();
        off_resolution["frame.encode_submit_cpu_ns"][0]["sample_index"] = serde_json::json!(3);
        assert!(validate_declared_timeseries(&declarations, &off_resolution, &sampled_frame_ids)
            .unwrap_err()
            .contains("sampling resolution"));
    }

    /// The metadata fixture for a complete validation run: one scenario, one
    /// required action and metadata field, no retention contract.
    fn validation_metadata() -> serde_json::Value {
        serde_json::json!({
            "schema_version": 3,
            "manifest_schema_version": 6,
            "manifest_git_blob": "manifest",
            "git_sha": "abc",
            "git_branch": "branch",
            "dirty_tree": false,
            "warmup_frames": 0,
            "sample_frames": 1,
            "pacing_hz": 60,
            "started_unix_ns": 123,
            "repetitions": 1,
            "repetition_index": 1,
            "run_group_id": "group",
            "scenario_parameters": {"logical_rows": 250},
            "target_environment": {},
            "tags": ["scale"],
            // No retention contract, so the run's raw chunks are authoritative and the counters
            // are read from its events rather than from a summary the recorder would have kept.
            "timeseries": [],
            "timeout_seconds": 600,
            "target_id": "test",
            "package": "test",
            "binary": null,
            "os": "test",
            "kernel": null,
            "arch": "test",
            "cpu_model": null,
            "logical_cpu_count": null,
            "memory_total_bytes": null,
            "target_triple": "test",
            "rustc": "test",
            "cargo_version": "test",
            "cargo_lock_git_blob": "lock",
            "profile": "test",
            "features": "",
            "launch": "test",
            "scenarios": ["scene"],
            "required_metadata": ["logical_rows"],
            "required_actions": ["scroll"],
            // A demanded marker or metric needs a retained timeseries declaration, and this run
            // retains none: its counters are events, read from the raw chunks.
            "demanded_markers": [],
            "demanded_metrics": []
        })
    }

    /// The eleven events of a complete scenario: lifecycle, one scroll action,
    /// its metadata and counter, a presented frame, and marker status.
    fn validation_events() -> Vec<EventRecord> {
        vec![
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
        ]
    }

    /// Writes one complete run (frame + events + finish summary) into `store`,
    /// with the workload scaled by `logical_rows` so comparison cases can tell
    /// two runs apart.
    fn write_complete_run(
        store: &BenchStore,
        run_id: &str,
        logical_rows: u64,
        started_unix_ns: i64,
    ) {
        let mut metadata = validation_metadata();
        metadata["started_unix_ns"] = serde_json::json!(started_unix_ns);
        metadata["scenario_parameters"]["logical_rows"] = serde_json::json!(logical_rows);
        store.ensure_run(run_id).unwrap();
        store
            .put_metadata(run_id, &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        // A presented frame, because a comparison asks every selected metric to be available.
        let frame = FrameRecord {
            frame_id: 1,
            present_interval_ns: Some(16_666_667),
            ..Default::default()
        };
        let mut frame_samples = BTreeMap::new();
        collect_frame_samples(&frame, &mut frame_samples);
        store.write_frame_chunk(run_id, 0, &[frame]).unwrap();
        let mut events = validation_events();
        events
            .iter_mut()
            .find(|event| event.kind == "metadata" && event.name == "logical_rows")
            .unwrap()
            .value = Some(BenchValue::U64(logical_rows));
        store.write_event_chunk(run_id, 0, &events).unwrap();
        let action_summaries = BTreeMap::from([("scroll".to_owned(), vec![100.0])]);
        store
            .finish_run(
                run_id,
                &serde_json::to_vec(&serde_json::json!({
                    "schema_version": 2,
                    "dropped_records": 0,
                    "frame_count": 1,
                    "event_count": 11,
                    "incomplete_actions": 0,
                    "active_treatments": [],
                    "scenarios_started": ["scene"],
                    "scenarios_ended": ["scene"],
                    "startup_frame_total_ns": [],
                    "process_memory": null,
                    "system_metrics": {},
                    "metrics": frame_summary_json(&frame_samples),
                    "actions": named_summary_json(&action_summaries),
                    "action_to_present": named_summary_json(&action_summaries),
                    "action_samples": {"scroll": [100.0]},
                    "action_present_samples": {"scroll": [100.0]},
                    "treatment_action_samples": [{
                        "treatment": "rendering_strategy",
                        "value": "\"fine\"",
                        "action": "scroll",
                        "samples": [100.0]
                    }],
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
                    "milestones": {},
                    "timeseries": {},
                    "metadata": {"logical_rows": {"U64": logical_rows}}
                }))
                .unwrap(),
                0,
            )
            .unwrap();
    }

    fn a_fresh_validation_dir(name: &str) -> PathBuf {
        let run = std::env::temp_dir().join(format!(
            "{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&run).unwrap();
        run
    }

    #[test]
    fn a_complete_run_validates_and_compares() {
        let run = a_fresh_validation_dir("riode-bench-validation");
        let store = BenchStore::open(&run).unwrap();
        write_complete_run(&store, "test-run", 250, 123);
        write_complete_run(&store, "large-run", 500, 456);
        let (durations, present_latencies) = action_values(&store, "test-run").unwrap();
        assert_eq!(durations["scroll"], [100.0]);
        assert_eq!(present_latencies["scroll"], [100.0]);
        assert_eq!(
            metadata_number(&store, "large-run", "logical_rows").unwrap(),
            500.0
        );
        drop(store);

        let session = session(&run);
        // Treatment series and counters are run-view reads, so they need the session: the
        // counters come from the raw event chunks the run already holds.
        let store = session.store().unwrap();
        let treatment_samples =
            session_treatment_action_values(&session, &store, "test-run").unwrap();
        assert_eq!(
            treatment_samples[&(
                "rendering_strategy".into(),
                "\"fine\"".into(),
                "scroll".into()
            )],
            [100.0]
        );
        assert_eq!(
            session_counter_values(&session, &store, "test-run").unwrap()["visible_rows"],
            [20.0]
        );
        drop(store);
        let validation = validate_run(&session, "test-run");
        assert!(validation.is_ok(), "{validation:?}");
        let comparison = compare_runs(&session, "test-run", "test-run", false, 5.0);
        assert!(comparison.is_ok(), "{comparison:?}");
        assert!(compare_runs(&session, "test-run", "large-run", false, 5.0)
            .unwrap_err()
            .contains("scenario workload parameters"));
        scale_runs(
            &session,
            "logical_rows",
            "frame.total_ns",
            &["test-run".into(), "large-run".into()],
            false,
        )
        .unwrap();
        fs::remove_dir_all(run).unwrap();
    }

    #[test]
    fn validation_names_what_it_misses() {
        let run = a_fresh_validation_dir("riode-bench-validation-miss");
        let store = BenchStore::open(&run).unwrap();
        write_complete_run(&store, "test-run", 250, 123);
        write_complete_run(&store, "large-run", 500, 456);
        drop(store);

        let session = session(&run);
        let metadata = validation_metadata();
        let store = session.store().unwrap();
        let mut mismatched_parameter = metadata.clone();
        mismatched_parameter["scenario_parameters"]["logical_rows"] = serde_json::json!(251);
        store
            .put_metadata(
                "test-run",
                &serde_json::to_vec(&mismatched_parameter).unwrap(),
            )
            .unwrap();
        store.flush().unwrap();
        drop(store);
        let mismatch_validation = validate_run(&session, "test-run").unwrap_err();
        assert!(
            mismatch_validation.contains("expected 251"),
            "{mismatch_validation}"
        );
        let store = session.store().unwrap();
        store
            .put_metadata("test-run", &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        store.flush().unwrap();
        let mut unmet_metadata = metadata.clone();
        unmet_metadata["required_metadata"] = serde_json::json!(["absent_field"]);
        store
            .put_metadata("test-run", &serde_json::to_vec(&unmet_metadata).unwrap())
            .unwrap();
        store.flush().unwrap();
        drop(store);
        assert!(validate_run(&session, "test-run")
            .unwrap_err()
            .contains("absent_field"));
        let store = session.store().unwrap();
        store
            .put_metadata("test-run", &serde_json::to_vec(&metadata).unwrap())
            .unwrap();
        store.flush().unwrap();
        let mut unmet_action = metadata.clone();
        unmet_action["required_actions"] = serde_json::json!(["scroll", "missing_action"]);
        store
            .put_metadata("test-run", &serde_json::to_vec(&unmet_action).unwrap())
            .unwrap();
        store.flush().unwrap();
        drop(store);
        let action_validation = validate_run(&session, "test-run").unwrap_err();
        assert!(
            action_validation.contains("missing_action"),
            "{action_validation}"
        );
        let store = session.store().unwrap();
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
        // A comparison reads the cached typed metadata, which is the right thing for a command
        // that opens the store once; a test that writes behind the session has to say so.
        session.close();
        assert!(compare_runs(&session, "test-run", "test-run", false, 5.0)
            .unwrap_err()
            .contains("dirty-tree"));
        assert!(compare_runs(&session, "test-run", "test-run", true, 5.0).is_ok());
        let store = session.store().unwrap();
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
        assert!(validate_run(&session, "partial-run")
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
            "scroll.scenario.frame",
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
                && runs[0] == "scroll.scenario.frame"
        ));
    }

    #[test]
    fn run_cli_is_primary_and_record_remains_a_compatibility_alias() {
        for spelling in ["run", "record"] {
            let cli = Cli::try_parse_from(["riode-bench", spelling, "scroll.scenario.resize_ramp"])
                .unwrap();
            assert!(matches!(
                cli.command,
                Command::Run { ref target } if target == "scroll.scenario.resize_ramp"
            ));
        }
    }

    #[test]
    fn show_cli_accepts_scenario_diff_selector_and_failure_flag() {
        let latest =
            Cli::try_parse_from(["riode-bench", "show", "scroll.scenario.virtual_scroll"]).unwrap();
        assert!(matches!(
            latest.command,
            Command::Show {
                ref path,
                diff: None,
                ..
            } if path == &["scroll.scenario.virtual_scroll"]
        ));

        let stats = Cli::try_parse_from([
            "riode-bench",
            "show",
            "scroll.scenario.virtual_scroll",
            "--param",
            "virtual_logical_rows=10000",
            "--diff",
            "@last",
            "--metric",
            "frame.total_ns",
            "--fail-on-regression",
        ])
        .unwrap();
        assert!(matches!(
            stats.command,
            Command::Show {
                ref path,
                ref parameters,
                ref diff,
                ref metrics,
                fail_on_regression: true,
                ..
            } if path == &["scroll.scenario.virtual_scroll"]
                && diff.as_deref() == Some("@last")
                && parameters == &["virtual_logical_rows=10000"]
                && metrics == &["frame.total_ns"]
        ));
        let overview = Cli::try_parse_from(["riode-bench", "show"]).unwrap();
        assert!(matches!(
            overview.command,
            Command::Show { ref path, .. } if path.is_empty()
        ));
        let json = Cli::try_parse_from(["riode-bench", "show", "--json"]).unwrap();
        assert!(matches!(json.command, Command::Show { json: true, .. }));
        let run = Cli::try_parse_from(["riode-bench", "show", "run", "run-1"]).unwrap();
        assert!(matches!(
            run.command,
            Command::Show { ref path, .. } if path == &["run", "run-1"]
        ));
        let revision = Cli::try_parse_from([
            "riode-bench",
            "show",
            "scroll.scenario.virtual_scroll",
            "--diff",
            "origin/main",
        ])
        .unwrap();
        assert!(matches!(
            revision.command,
            Command::Show {
                ref diff,
                ..
            } if diff.as_deref() == Some("origin/main")
        ));

        {
            let selector = "scroll.report.frame_attribution";
            let report = Cli::try_parse_from(["riode-bench", "show", selector]).unwrap();
            assert!(matches!(
                report.command,
                Command::Show { ref path, .. }
                    if path == &[selector]
            ));
        }
    }

    #[test]
    fn namespaced_show_paths_resolve_to_scenarios_and_reports() {
        let manifest = load_manifest_file(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../bench/benchmark.ron"
        )))
        .unwrap();
        let store = std::env::temp_dir().join(format!(
            "riode-bench-show-paths-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let selector = "scroll.report.frame_attribution";
            assert_eq!(
                find_report_selector(&manifest, selector).unwrap().id,
                "scroll.report.frame_attribution"
            );
        }
        assert!(matches!(
            resolve_show_target(&["scroll".into()], &manifest, &session(&store)).unwrap(),
            ShowTarget::View {
                namespace: Some(namespace),
                include_reports: true,
                ..
            } if namespace == "scroll"
        ));
        assert!(matches!(
            resolve_show_target(&["scroll.stats".into()], &manifest, &session(&store)).unwrap(),
            ShowTarget::View {
                namespace: Some(namespace),
                include_reports: false,
                ..
            } if namespace == "scroll"
        ));
        assert!(matches!(
            resolve_show_target(&["scroll.report".into()], &manifest, &session(&store)).unwrap(),
            ShowTarget::Reports(namespace) if namespace == "scroll"
        ));
        assert!(matches!(
            resolve_show_target(
                &["scroll.scenario.virtual_scroll".into()],
                &manifest,
                &session(&store)
            )
            .unwrap(),
            ShowTarget::View {
                scenario: Some(scenario),
                ..
            } if scenario == "scroll.scenario.virtual_scroll"
        ));
        fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn compare_cli_accepts_pair_and_candidate_matrix_with_metric_selection() {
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
        assert!(matrix.contains("frame.total_ns | 100 ns | 80 ns"));
        assert!(matrix.contains("marker.text_cache | 20 ns | 20 ns"));
        assert!(matrix.contains("below noise floor"));
        assert_eq!(matrix.lines().count(), 4);
    }

    #[test]
    fn show_cli_accepts_legacy_run_path_and_json() {
        let cli = Cli::try_parse_from(["riode-bench", "show", "run-1", "--json"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Show {
                ref path,
                json: true,
                ..
            } if path == &["run-1"]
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
        let summary = paired_run_median_summary(
            "total_ns",
            &baseline,
            &candidate,
            median_policy(5.0, config::MetricDirection::Lower),
        )
        .unwrap();
        assert_eq!(summary.baseline_p50, 20.0);
        assert_eq!(summary.candidate_p50, 30.0);
        assert_eq!(summary.delta_p50, 10.0);
        assert!(summary.ci_low > 0.0);
        assert_eq!(summary.assessment, "regression; interval excludes zero");
    }

    #[test]
    fn analyzer_identifies_injected_phase_delta_across_repetitions() {
        let baseline = vec![vec![1_000.0; 40], vec![1_010.0; 40], vec![990.0; 40]];
        let candidate = vec![vec![1_250.0; 40], vec![1_260.0; 40], vec![1_240.0; 40]];
        let result = paired_run_median_summary(
            "layout_ns",
            &baseline,
            &candidate,
            median_policy(5.0, config::MetricDirection::Lower),
        )
        .unwrap();
        assert_eq!(result.delta_p50, 250.0);
        assert!(result.ci_low > 0.0);
        assert_eq!(result.assessment, "regression; interval excludes zero");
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
        assert!(validate_frame_summary_samples(&summary, &samples).is_ok());
        let mut corrupted = summary;
        corrupted["frame.layout_ns"]["p50"] = serde_json::json!(999);
        assert!(validate_frame_summary_samples(&corrupted, &samples)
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
    fn stats_group_resolution_uses_latest_two_complete_groups() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-stats-groups-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = BenchStore::open(&root).unwrap();
        let add_run = |id: &str, group: &str, repetition: u64, started: u64, rows: u64| {
            let metadata = serde_json::json!({
                "schema_version": 3,
                "manifest_schema_version": 6,
                "manifest_git_blob": "manifest",
                "target_id": "demo",
                "package": "demo",
                "binary": null,
                "scenarios": ["demo.scenario"],
                "tags": [],
                "required_metadata": [],
                "required_actions": [],
                "demanded_markers": [],
                "demanded_metrics": [],
                "timeseries": [],
                "started_unix_ns": started,
                "repetition_index": repetition,
                "repetitions": 2,
                "run_group_id": group,
                "scenario_parameters": {"virtual_logical_rows": rows},
                "warmup_frames": 0,
                "sample_frames": 1,
                "pacing_hz": 60,
                "timeout_seconds": 10,
                "target_environment": {},
                "git_sha": "commit",
                "git_branch": "branch",
                "dirty_tree": false,
                "os": "test",
                "kernel": null,
                "arch": "test",
                "cpu_model": null,
                "logical_cpu_count": null,
                "memory_total_bytes": null,
                "rustc": "test",
                "cargo_version": "test",
                "target_triple": "test",
                "cargo_lock_git_blob": "lock",
                "profile": "test",
                "features": "",
                "launch": "test",
            });
            store.ensure_run(id).unwrap();
            store
                .put_metadata(id, &serde_json::to_vec(&metadata).unwrap())
                .unwrap();
            store
                .finish_run(id, br#"{"dropped_records":0}"#, 0)
                .unwrap();
        };
        add_run("old-1", "old", 1, 10, 10000);
        add_run("old-2", "old", 2, 11, 10000);
        add_run("new-1", "new", 1, 20, 10000);
        add_run("new-2", "new", 2, 21, 10000);
        add_run("other-size-1", "other-size", 1, 30, 1000);
        add_run("other-size-2", "other-size", 2, 31, 1000);
        add_run("partial-1", "partial", 1, 40, 10000);

        drop(store);
        let groups = complete_scenario_run_groups(
            &session(&root),
            "demo.scenario",
            &BTreeMap::from([(
                "virtual_logical_rows".into(),
                config::ParameterValue::U64(10000),
            )]),
        )
        .unwrap();
        assert_eq!(groups, vec![vec!["old-1", "old-2"], vec!["new-1", "new-2"]]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn manifest_parameter_dimensions_must_be_nonempty_and_unique() {
        let make_manifest = |values: Vec<u64>| Manifest {
            schema_version: 6,
            thresholds: config::Thresholds {
                noticeable_pct: 2.0,
                critical_pct: 5.0,
            },
            markers: vec![
                config::Marker::TextCache,
                config::Marker::ReactiveUpdate,
                config::Marker::LayoutResolve,
                config::Marker::TickerAdvance,
                config::Marker::PostLayout,
                config::Marker::RasterBatch,
                config::Marker::GlyphRaster,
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
            capture_profiles: Vec::new(),
            imports: Vec::new(),
            namespace: String::new(),
            reports: Vec::new(),
            targets: vec![Target {
                id: "demo".into(),
                package: "demo".into(),
            }],
            scenarios: vec![Scenario {
                id: "demo.scale".into(),
                namespace: None,
                target: "demo".into(),
                description: "scale".into(),
                tags: vec!["scale".into()],
                capture: "frame".into(),
                primary_metric: config::PrimaryMetric {
                    metric: config::MetricId::FrameTotalNs,
                    statistic: config::Statistic::P50,
                },
                warmup_frames: 1,
                sample_frames: 2,
                sample_seconds: None,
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
                parameters: BTreeMap::from([(
                    "rows".into(),
                    values
                        .into_iter()
                        .map(config::ParameterValue::U64)
                        .collect(),
                )]),
                resize_ramp: None,
                climb: None,
            }],
        };
        assert!(config::validate_manifest(&make_manifest(vec![100, 1_000, 10_000])).is_ok());
        assert!(config::validate_manifest(&make_manifest(vec![100, 100])).is_err());
        assert!(config::validate_manifest(&make_manifest(vec![])).is_err());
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
    fn declared_metric_statistics_are_selected_from_frame_distributions() {
        let values = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(distribution_value(&values, "mean").unwrap(), 2.5);
        assert_eq!(distribution_value(&values, "p50").unwrap(), 2.0);
        assert_eq!(distribution_value(&values, "p95").unwrap(), 4.0);
        assert_eq!(distribution_value(&values, "p99").unwrap(), 4.0);
        assert_eq!(distribution_value(&values, "max").unwrap(), 4.0);
    }

    #[test]
    fn comparison_durations_share_a_contextual_unit() {
        let unit = duration_unit(&[950.0, 1_050.0, 100.0, -50.0, 150.0]);
        assert_eq!(format_duration_ns_with_unit(950.0, unit), "0.95 µs");
        assert_eq!(format_duration_ns_with_unit(1_050.0, unit), "1.05 µs");
        assert_eq!(format_duration_ns_with_unit(-50.0, unit), "-0.05 µs");
    }

    #[test]
    fn system_percentage_metrics_keep_percent_units_in_cli_output() {
        let unit = duration_unit(&[1_000.0]);
        assert_eq!(
            format_metric_value("system.gpu_utilization_pct", 42.125, unit),
            "42.12%"
        );
        assert_eq!(
            format_metric_value("system.process_cpu_user_ns", 1_000.0, unit),
            "1.00 µs"
        );
    }

    #[test]
    fn wgpu_present_duration_is_unavailable_not_zero() {
        let wgpu = BenchValue::String("wgpu".into());
        let other = BenchValue::String("other".into());
        assert!(metric_unavailable_reason("frame.present_ns", Some(&wgpu))
            .is_some_and(|reason| reason.contains("does not measure")));
        assert_eq!(
            metric_unavailable_reason("frame.present_ns", Some(&other)),
            None
        );
        assert_eq!(
            metric_unavailable_reason("frame.total_ns", Some(&wgpu)),
            None
        );
    }

    #[test]
    fn noise_floor_classification_requires_both_threshold_and_directional_ci() {
        assert_eq!(
            metric_assessment(
                10.0,
                Some(10.0),
                (1.0, 20.0),
                median_policy(5.0, config::MetricDirection::Lower),
            ),
            "regression candidate (within-run separation only)"
        );
        assert_eq!(
            metric_assessment(
                10.0,
                Some(2.0),
                (1.0, 20.0),
                median_policy(5.0, config::MetricDirection::Lower),
            ),
            "below noise floor"
        );
        assert_eq!(
            metric_assessment(
                10.0,
                Some(10.0),
                (-1.0, 20.0),
                median_policy(5.0, config::MetricDirection::Lower),
            ),
            "inconclusive"
        );
        assert!(validate_noise_floor(f64::NAN).is_err());
        assert!(validate_noise_floor(-1.0).is_err());
    }

    #[test]
    fn critical_regression_boundary_and_zero_baseline_are_explicit() {
        use config::MetricDirection::Lower;
        assert!(!is_critical_regression(100.0, 105.0, 5.0, Lower));
        assert!(is_critical_regression(100.0, 105.01, 5.0, Lower));
        assert!(!is_critical_regression(0.0, 100.0, 5.0, Lower));
        assert!(!is_critical_regression(100.0, 95.0, 5.0, Lower));
    }

    #[test]
    fn metric_direction_inverts_regression_classification_and_can_be_informational() {
        use config::MetricDirection::{Higher, Informational, Lower};
        assert!(is_critical_regression(100.0, 94.0, 5.0, Higher));
        assert!(!is_critical_regression(100.0, 106.0, 5.0, Higher));
        assert!(!is_critical_regression(100.0, 120.0, 5.0, Informational));
        assert!(is_critical_regression(100.0, 106.0, 5.0, Lower));
        assert_eq!(
            metric_assessment(
                -10.0,
                Some(-10.0),
                (-20.0, -1.0),
                median_policy(5.0, Higher)
            ),
            "regression candidate (within-run separation only)"
        );
        assert_eq!(
            metric_assessment(10.0, Some(10.0), (1.0, 20.0), median_policy(5.0, Higher)),
            "improvement candidate (within-run separation only)"
        );
    }

    #[test]
    fn comparison_direction_is_loaded_from_the_metric_registry() {
        let mut manifest = load_manifest_file(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../bench/benchmark.ron"
        )))
        .unwrap();
        manifest.metrics[0].direction = "higher".into();
        let directions = metric_directions(&manifest.metrics).unwrap();
        assert_eq!(
            direction_for_metric(&directions, manifest.metrics[0].id.id()),
            config::MetricDirection::Higher
        );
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
