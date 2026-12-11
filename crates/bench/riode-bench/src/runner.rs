//! Target build/launch orchestration for recorded benchmark runs.

use super::config::{Manifest, ParameterValue, RunMetadata, Scenario, Target};
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, OnceLock,
};

static CANCELLATION: OnceLock<Arc<AtomicBool>> = OnceLock::new();
static SIGNALS_INSTALLED: OnceLock<Result<(), String>> = OnceLock::new();

fn cancellation_flag() -> Result<&'static Arc<AtomicBool>, String> {
    let flag = CANCELLATION.get_or_init(|| Arc::new(AtomicBool::new(false)));
    SIGNALS_INSTALLED
        .get_or_init(|| {
            signal_hook::flag::register(signal_hook::consts::SIGINT, flag.clone())
                .map_err(|error| format!("cannot install interrupt handler: {error}"))?;
            #[cfg(unix)]
            signal_hook::flag::register(signal_hook::consts::SIGTERM, flag.clone())
                .map_err(|error| format!("cannot install termination handler: {error}"))?;
            Ok(())
        })
        .as_ref()
        .map_err(Clone::clone)?;
    Ok(flag)
}

/// Fully resolved inputs for one target execution. Discovery and repetition
/// selection produce this value before any build or child process is started.
#[derive(Clone)]
struct RunPlan<'a> {
    target_id: String,
    package: String,
    binary: Option<String>,
    scenario: &'a Scenario,
    scenario_parameters: BTreeMap<String, ParameterValue>,
    repetition_index: u64,
    timeout: Duration,
    environment: BTreeMap<String, String>,
    revision: Revision,
    working_directory: &'a std::path::Path,
}

#[derive(Clone, Debug)]
struct Revision {
    git_sha: String,
    git_branch: String,
    dirty_tree: bool,
    manifest_git_blob: String,
    cargo_lock_git_blob: String,
}

pub(crate) fn record_target(
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    target_or_scenario_id: &str,
    store_root: PathBuf,
) -> Result<(), String> {
    let target = manifest
        .targets
        .iter()
        .find(|target| target.id == target_or_scenario_id);
    if let Some(target) = target {
        let scenarios: Vec<_> = manifest
            .scenarios
            .iter()
            .filter(|scenario| scenario.target == target.id)
            .cloned()
            .collect();
        return record_target_scenarios(manifest, manifest_file, target, &scenarios, store_root);
    }
    let (target, scenario) = find_scenario(manifest, target_or_scenario_id)?;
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
    if scenarios.is_empty() {
        return Err(format!("app target {:?} declares no scenarios", target.id));
    }
    // Resolve workload selection independently of build/launch orchestration.
    let plan_inputs: Vec<_> = scenarios
        .iter()
        .flat_map(|scenario| {
            expand_repetitions(scenario)
                .into_iter()
                .map(move |(parameters, repetition)| (scenario, parameters, repetition))
        })
        .collect();
    let group_started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?
        .as_nanos();
    let run_group_id = format!("{}-{group_started}", target.id);
    for (scenario, parameters, repetition) in plan_inputs {
        record_scenario(ScenarioRun {
            manifest,
            manifest_file,
            target,
            scenario,
            scenario_parameters: parameters,
            repetition_index: repetition,
            run_group_id: run_group_id.clone(),
            store_root: store_root.clone(),
            working_directory: std::path::Path::new("."),
            cargo_target_dir: None,
        })?;
    }
    Ok(())
}

fn expand_repetitions(scenario: &Scenario) -> Vec<(BTreeMap<String, ParameterValue>, u64)> {
    config::parameter_combinations(&scenario.parameters)
        .into_iter()
        .flat_map(|parameters| {
            (1..=scenario.repetitions).map(move |repetition| (parameters.clone(), repetition))
        })
        .collect()
}

pub(crate) struct ScenarioRun<'a> {
    pub manifest: &'a Manifest,
    pub manifest_file: &'a std::path::Path,
    pub target: &'a Target,
    pub scenario: &'a Scenario,
    pub scenario_parameters: BTreeMap<String, ParameterValue>,
    pub repetition_index: u64,
    pub run_group_id: String,
    pub store_root: PathBuf,
    pub working_directory: &'a std::path::Path,
    pub cargo_target_dir: Option<&'a std::path::Path>,
}

fn build_revision(
    working_directory: &std::path::Path,
    manifest_file: &std::path::Path,
) -> Result<Revision, String> {
    Ok(Revision {
        git_sha: git_output_at(working_directory, &["rev-parse", "HEAD"])?,
        git_branch: git_output_at(working_directory, &["branch", "--show-current"])?,
        dirty_tree: !git_output_at(working_directory, &["status", "--porcelain"])?.is_empty(),
        cargo_lock_git_blob: git_output_at(working_directory, &["hash-object", "Cargo.lock"])?,
        manifest_git_blob: manifest_git_fingerprint(working_directory, manifest_file)?,
    })
}

fn build_environment(cargo_target_dir: Option<&std::path::Path>) -> BTreeMap<String, String> {
    let mut environment = BTreeMap::new();
    environment.insert("profile".into(), "release".into());
    environment.insert("features".into(), "Cargo defaults".into());
    environment.insert("cargo_locked".into(), "true".into());
    for name in [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET",
        "CARGO_PROFILE_RELEASE_LTO",
        "CARGO_PROFILE_RELEASE_CODEGEN_UNITS",
        "CARGO_PROFILE_RELEASE_OPT_LEVEL",
        "CARGO_PROFILE_RELEASE_DEBUG",
        "CARGO_PROFILE_RELEASE_PANIC",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "RUSTC",
        "RUSTUP_TOOLCHAIN",
    ] {
        if let Ok(value) = std::env::var(name) {
            environment.insert(name.to_owned(), value);
        }
    }
    if let Some(target_dir) = cargo_target_dir {
        environment.insert("CARGO_TARGET_DIR".into(), target_dir.display().to_string());
    }
    environment
}

fn build_metadata(
    manifest: &Manifest,
    plan: &RunPlan,
    run_group_id: String,
    now: Duration,
) -> Result<RunMetadata, String> {
    let rustc = ProcessCommand::new("rustc")
        .arg("-vV")
        .output()
        .map_err(|error| format!("cannot query rustc: {error}"))?;
    let rustc = String::from_utf8_lossy(&rustc.stdout).into_owned();
    let cargo_version = ProcessCommand::new("cargo")
        .arg("--version")
        .output()
        .map_err(|error| format!("cannot query cargo version: {error}"))?;
    let cargo_version = String::from_utf8_lossy(&cargo_version.stdout)
        .trim()
        .to_owned();
    let host_triple = rustc
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .unwrap_or("unknown")
        .to_owned();
    let target_triple = std::env::var("CARGO_BUILD_TARGET").unwrap_or(host_triple);
    Ok(RunMetadata {
        schema_version: 3,
        manifest_schema_version: manifest.schema_version,
        manifest_git_blob: plan.revision.manifest_git_blob.clone(),
        target_id: plan.target_id.clone(),
        package: plan.package.clone(),
        binary: plan.binary.clone(),
        scenarios: vec![plan.scenario.id.clone()],
        tags: plan.scenario.tags.clone(),
        required_metadata: plan.scenario.required_metadata.clone(),
        required_actions: plan.scenario.required_actions.clone(),
        demanded_markers: plan
            .scenario
            .demanded_markers
            .iter()
            .map(|marker| marker.id().to_owned())
            .collect(),
        demanded_metrics: plan
            .scenario
            .demanded_metrics
            .iter()
            .map(|metric| metric.id().to_owned())
            .collect(),
        timeseries: plan.scenario.timeseries.clone(),
        scenario_parameters: plan.scenario_parameters.clone(),
        warmup_frames: plan.scenario.warmup_frames,
        sample_frames: plan.scenario.sample_frames,
        pacing_hz: plan.scenario.pacing_hz,
        repetitions: plan.scenario.repetitions,
        repetition_index: plan.repetition_index,
        run_group_id,
        timeout_seconds: plan.timeout.as_secs(),
        target_environment: plan.environment.clone(),
        started_unix_ns: now.as_nanos(),
        git_sha: plan.revision.git_sha.clone(),
        git_branch: plan.revision.git_branch.clone(),
        dirty_tree: plan.revision.dirty_tree,
        os: std::env::consts::OS,
        kernel: host_kernel(),
        arch: std::env::consts::ARCH,
        cpu_model: host_cpu_model(),
        logical_cpu_count: std::thread::available_parallelism().ok().map(usize::from),
        memory_total_bytes: host_memory_total(),
        rustc: rustc.trim().to_owned(),
        cargo_version,
        target_triple,
        cargo_lock_git_blob: plan.revision.cargo_lock_git_blob.clone(),
        profile: "release",
        features: "Cargo defaults",
        launch: format!(
            "cargo run --locked --release -p {}{}",
            plan.package,
            plan.binary
                .as_deref()
                .map(|binary| format!(" --bin {binary}"))
                .unwrap_or_default()
        ),
    })
}

fn launch_cargo(
    plan: &RunPlan,
    store_root: &std::path::Path,
    run_id: &str,
    cargo_target_dir: Option<&std::path::Path>,
) -> Result<std::process::Child, String> {
    let mut cargo = ProcessCommand::new("cargo");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cargo.process_group(0);
    }
    cargo.current_dir(plan.working_directory).args([
        "run",
        "--locked",
        "--release",
        "-p",
        &plan.package,
    ]);
    if let Some(binary) = plan.binary.as_deref() {
        cargo.args(["--bin", binary]);
    }
    cargo
        .env("RIODE_BENCH_STORE", store_root)
        .env("RIODE_BENCH_RUN_ID", run_id)
        .env("RIODE_BENCH_SCENARIO", &plan.scenario.id)
        .env(
            "RIODE_BENCH_METRICS",
            plan.scenario
                .demanded_metrics
                .iter()
                .map(|metric| metric.id())
                .collect::<Vec<_>>()
                .join(","),
        )
        .env(
            "RIODE_BENCH_ACTIONS",
            plan.scenario.required_actions.join(","),
        )
        .env(
            "RIODE_BENCH_ACTION_LIMIT",
            plan.scenario.sample_frames.to_string(),
        )
        .env(
            "RIODE_BENCH_MARKERS",
            plan.scenario
                .demanded_markers
                .iter()
                .map(|marker| marker.id())
                .collect::<Vec<_>>()
                .join(","),
        )
        .env(
            "RIODE_BENCH_WARMUP_FRAMES",
            plan.scenario.warmup_frames.to_string(),
        )
        .env(
            "RIODE_BENCH_SAMPLE_FRAMES",
            plan.scenario.sample_frames.to_string(),
        )
        .env("RIODE_BENCH_PACING_HZ", plan.scenario.pacing_hz.to_string());
    if let Some(resize_ramp) = &plan.scenario.resize_ramp {
        cargo.env(
            "RIODE_BENCH_RESIZE_RAMP",
            serde_json::to_string(resize_ramp).map_err(|error| error.to_string())?,
        );
    }
    cargo.env(
        "RIODE_BENCH_TIMESERIES",
        serde_json::to_string(&plan.scenario.timeseries).map_err(|error| error.to_string())?,
    );
    for (name, value) in &plan.scenario_parameters {
        let env_name = format!("RIODE_BENCH_PARAM_{}", name.to_ascii_uppercase());
        cargo.env(env_name, value.to_string());
    }
    cargo
        .env("RIODE_BENCH_REPETITION", plan.repetition_index.to_string())
        .env(
            "RIODE_BENCH_REPETITIONS",
            plan.scenario.repetitions.to_string(),
        );
    if let Some(target_dir) = cargo_target_dir {
        cargo.env("CARGO_TARGET_DIR", target_dir);
    }
    cargo
        .spawn()
        .map_err(|error| format!("could not launch cargo: {error}"))
}

fn wait_for_child(
    child: &mut std::process::Child,
    timeout: Duration,
    run_id: &str,
    store_root: &std::path::Path,
) -> Result<std::process::ExitStatus, String> {
    let cancellation = cancellation_flag()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if cancellation.load(Ordering::Relaxed) => {
                terminate_child(child);
                let message = "benchmark run cancelled by interrupt".to_owned();
                if let Ok(store) = BenchStore::open(store_root) {
                    drop(store.fail_run(run_id, &message));
                }
                return Err(message);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(None) => {
                terminate_child(child);
                let message = format!(
                    "benchmark target exceeded {} second timeout",
                    timeout.as_secs()
                );
                if let Ok(store) = BenchStore::open(store_root) {
                    drop(store.fail_run(run_id, &message));
                }
                return Err(message);
            }
            Err(error) => {
                terminate_child(child);
                let message = format!("could not wait for benchmark target: {error}");
                if let Ok(store) = BenchStore::open(store_root) {
                    drop(store.fail_run(run_id, &message));
                }
                return Err(message);
            }
        }
    }
}

pub(crate) fn record_scenario(run: ScenarioRun<'_>) -> Result<String, String> {
    let ScenarioRun {
        manifest,
        manifest_file,
        target,
        scenario,
        scenario_parameters,
        repetition_index,
        run_group_id,
        store_root,
        working_directory,
        cargo_target_dir,
    } = run;
    let cancellation = cancellation_flag()?;
    if cancellation.load(Ordering::Relaxed) {
        return Err("benchmark run cancelled before launch".into());
    }
    let binary = Some(resolve_binary(&target.package, working_directory)?);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?;
    let parameter_suffix = scenario_parameters
        .iter()
        .map(|(name, value)| format!("-{name}-{value}"))
        .collect::<String>();
    let run_id = format!(
        "{}-{}-{}{parameter_suffix}-rep{repetition_index}",
        now.as_nanos(),
        target.id,
        scenario.id
    );
    let revision = build_revision(working_directory, manifest_file)?;
    let environment = build_environment(cargo_target_dir);
    let plan = RunPlan {
        target_id: target.id.clone(),
        package: target.package.clone(),
        binary,
        scenario,
        scenario_parameters: scenario_parameters.clone(),
        repetition_index,
        timeout: Duration::from_secs(scenario.timeout_seconds),
        environment,
        revision,
        working_directory,
    };
    let metadata = build_metadata(manifest, &plan, run_group_id, now)?;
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
    let mut child = match launch_cargo(&plan, &store_root, &run_id, cargo_target_dir) {
        Ok(child) => child,
        Err(error) => {
            if let Ok(store) = BenchStore::open(&store_root) {
                drop(store.fail_run(&run_id, &error));
            }
            return Err(error);
        }
    };
    let status = wait_for_child(&mut child, plan.timeout, &run_id, &store_root)?;
    if !status.success() {
        if let Ok(store) = BenchStore::open(&store_root) {
            drop(store.fail_run(&run_id, &format!("target exited with status {status}")));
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
    drop(store);
    let validation = {
        let session = StoreSession::new(store_root.clone());
        validate_run(&session, &run_id)
    };
    if let Err(error) = validation {
        if let Ok(store) = BenchStore::open(&store_root) {
            drop(store.fail_run(&run_id, &format!("run validation failed: {error}")));
        }
        return Err(format!(
            "run {run_id:?} was recorded but is invalid: {error}"
        ));
    }
    println!("Run ID: {run_id}");
    Ok(run_id)
}

fn resolve_binary(
    package_name: &str,
    working_directory: &std::path::Path,
) -> Result<String, String> {
    let output = ProcessCommand::new("cargo")
        .current_dir(working_directory)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|error| format!("failed to inspect Cargo targets: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
    let package = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|package| package["name"].as_str() == Some(package_name))
        .ok_or_else(|| format!("Cargo package {package_name:?} is missing"))?;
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
        .filter_map(|target| target["name"].as_str())
        .collect::<Vec<_>>();
    if let Some(default_run) = package["default_run"].as_str() {
        if runnable.contains(&default_run) {
            return Ok(default_run.to_owned());
        }
    }
    match runnable.as_slice() {
        [binary] => Ok((*binary).to_owned()),
        [] => Err(format!("Cargo package {package_name:?} has no binary/example target")),
        _ => Err(format!(
            "Cargo package {package_name:?} has multiple runnable targets and no matching default-run"
        )),
    }
}

pub(crate) fn manifest_git_fingerprint(
    working_directory: &std::path::Path,
    manifest_file: &std::path::Path,
) -> Result<String, String> {
    config::manifest_source_files(manifest_file)?
        .iter()
        .map(|path| {
            let path = path
                .to_str()
                .ok_or_else(|| format!("manifest path is not valid UTF-8: {}", path.display()))?;
            git_output_at(working_directory, &["hash-object", path])
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|hashes| hashes.join(":"))
}

fn terminate_child(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let process_group = -(child.id() as libc::pid_t);
        // SAFETY: `kill` with a negative pid targets the child's process group;
        // the pid comes from a live `Child`.
        unsafe {
            libc::kill(process_group, libc::SIGTERM);
        }
        let grace = Instant::now() + Duration::from_millis(500);
        while Instant::now() < grace {
            drop(child.try_wait());
            std::thread::sleep(Duration::from_millis(20));
        }
        // SAFETY: same process group as the SIGTERM above.
        unsafe {
            libc::kill(process_group, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill();
    }
    drop(child.wait());
}

pub(crate) fn record_all_targets(
    manifest: &Manifest,
    manifest_file: &std::path::Path,
    store_root: PathBuf,
) -> Result<(), String> {
    let targets: Vec<_> = manifest.targets.iter().collect();
    if targets.is_empty() {
        return Err("no app targets declare benchmark scenarios".into());
    }
    for target in targets {
        record_target(manifest, manifest_file, &target.id, store_root.clone())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn repetition_expansion_is_stable_parameter_then_repetition_order() {
        let manifest = load_manifest_file(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../bench/benchmark.ron"
        )))
        .unwrap();
        let scenario = manifest
            .scenarios
            .iter()
            .find(|scenario| !scenario.parameters.is_empty())
            .unwrap();
        let expanded = expand_repetitions(scenario);
        // A repetition count is small and positive by construction; the test's own
        // fixture says so, and `try_from` is where the arithmetic says it.
        let repetitions = usize::try_from(scenario.repetitions).unwrap_or(1);
        assert_eq!(
            expanded.len(),
            scenario.parameters.values().next().unwrap().len() * repetitions
        );
        let dimension_name = scenario.parameters.keys().next().unwrap();
        let values = scenario.parameters.get(dimension_name).unwrap();
        for (index, (parameters, repetition)) in expanded.iter().enumerate() {
            assert_eq!(parameters[dimension_name], values[index / repetitions]);
            assert_eq!(*repetition, u64::try_from(index % repetitions + 1).unwrap_or(1));
        }
    }

    #[test]
    fn timeout_cleanup_waits_for_the_child_process() {
        use std::os::unix::process::CommandExt;

        let mut command = ProcessCommand::new("sleep");
        command.arg("30").process_group(0);
        let mut child = command.spawn().unwrap();
        terminate_child(&mut child);
        assert!(child.try_wait().unwrap().is_some());
    }
}
