// Responsibility: The provenance a run can honestly state about itself — which build measured it, on
// what, over what window — composed from the variables the process was started with.
//
// A run launched by `riode-bench run` gets its metadata from the runner, which is the party that
// resolved the manifest: the scenario, its demanded metrics, the repetitions, the timeout, the
// parameter map. A workload started by hand has no runner, and `BenchStore::ensure_run` leaves `{}` in
// the metadata slot — so it records a complete summary that nothing can read, because every read path
// validates the metadata first. The data was never the problem; the label was missing.
//
// This module is the second party that knows enough to write the label. Everything it states comes
// from one of two places, and nothing is inferred:
//
//   * the `RIODE_BENCH_*` variables the runner exports, which a hand run sets to the same values, and
//   * the build stamp from `build.rs` — the revision, tree state, target and compiler this *binary*
//     was built from.
//
// The build stamp is the part that cannot be reconstructed later. Asking git when the process exits
// would answer "what is checked out now", and the case hand runs exist for is precisely the one where
// that differs from the image: a stale binary, or a tree that moved on after the build. A sha frozen
// at build time names the build, which is what the numbers came from.
//
// What it does not claim: `target_id` and `package` are named from the executable, because no manifest
// was resolved to name them; the demanded lists come from the environment, so a hand run that sets
// none of them declares no contract rather than an unmet one; and `provenance` says all of that in one
// sentence, for whoever reads the run next.

use serde_json::{Map, Value};

/// The run's metadata, as this process can state it.
///
/// Never fails and never panics: a variable that is absent falls back to the value that means "not
/// declared" (`0` frames of warmup, `1` repetition, an empty demand list), because a hand run that
/// forgets one should still produce a readable record of what it measured.
pub fn recorded_run_metadata() -> Value {
    compose(&std::env::vars().collect::<Vec<_>>())
}

/// The same, over an environment passed in — the shape a test can drive.
///
/// Variables the process was started with are the whole input, so taking them as a value costs nothing
/// and makes the contract checkable: what a hand run records is a function of its environment and its
/// build, and both are arguments here.
pub(crate) fn compose(environment: &[(String, String)]) -> Value {
    let lookup = |name: &str| {
        environment
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value.clone())
            .filter(|value| !value.is_empty())
    };
    let (package, binary) = executable_names();
    let scenario = lookup("RIODE_BENCH_SCENARIO").unwrap_or_else(|| "unknown".to_owned());
    let mut metadata = Map::new();
    metadata.insert("schema_version".to_owned(), Value::from(3));
    metadata.insert(
        "provenance".to_owned(),
        Value::from(
            "recorded by the workload with no runner: no manifest was resolved, so the target is named \
             from the executable and the demanded lists are whatever the environment declared",
        ),
    );
    metadata.insert("target_id".to_owned(), Value::from(package.clone()));
    metadata.insert("package".to_owned(), Value::from(package));
    metadata.insert("binary".to_owned(), Value::from(binary));
    metadata.insert("scenarios".to_owned(), Value::from(vec![scenario]));
    metadata.insert("git_sha".to_owned(), Value::from(env!("RIODE_BUILD_SHA")));
    metadata.insert(
        "dirty_tree".to_owned(),
        Value::from(env!("RIODE_BUILD_DIRTY") == "true"),
    );
    metadata.insert("os".to_owned(), Value::from(std::env::consts::OS));
    metadata.insert("arch".to_owned(), Value::from(std::env::consts::ARCH));
    metadata.insert(
        "target_triple".to_owned(),
        Value::from(env!("RIODE_BUILD_TARGET")),
    );
    metadata.insert("rustc".to_owned(), Value::from(env!("RIODE_BUILD_RUSTC")));
    metadata.insert(
        "warmup_frames".to_owned(),
        Value::from(count(&lookup, "RIODE_BENCH_WARMUP_FRAMES", 0)),
    );
    metadata.insert(
        "sample_frames".to_owned(),
        Value::from(count(&lookup, "RIODE_BENCH_SAMPLE_FRAMES", 1)),
    );
    metadata.insert(
        "pacing_hz".to_owned(),
        Value::from(count(&lookup, "RIODE_BENCH_PACING_HZ", 0)),
    );
    metadata.insert(
        "repetitions".to_owned(),
        Value::from(count(&lookup, "RIODE_BENCH_REPETITIONS", 1)),
    );
    metadata.insert(
        "repetition_index".to_owned(),
        Value::from(count(&lookup, "RIODE_BENCH_REPETITION", 1)),
    );
    for (field, source) in [
        ("required_metadata", "RIODE_BENCH_REQUIRED_METADATA"),
        ("required_actions", "RIODE_BENCH_ACTIONS"),
        ("demanded_markers", "RIODE_BENCH_MARKERS"),
        ("demanded_metrics", "RIODE_BENCH_METRICS"),
    ] {
        metadata.insert(field.to_owned(), Value::from(names(&lookup, source)));
    }
    metadata.insert(
        "scenario_parameters".to_owned(),
        Value::Object(parameters(environment)),
    );
    // Absent rather than invented: a run that declares no duration window and no wall-clock bound is
    // one whose bound does not exist, and a zero would read as "measured with no time at all".
    if let Some(seconds) = lookup("RIODE_BENCH_SAMPLE_SECONDS").and_then(|text| text.parse::<f64>().ok())
    {
        metadata.insert("sample_seconds".to_owned(), Value::from(seconds));
    }
    if let Some(seconds) = lookup("RIODE_BENCH_TIMEOUT_SECONDS").and_then(|text| text.parse::<u64>().ok()) {
        metadata.insert("timeout_seconds".to_owned(), Value::from(seconds));
    }
    if let Some(series) = lookup("RIODE_BENCH_TIMESERIES")
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_array)
    {
        metadata.insert("timeseries".to_owned(), series);
    }
    Value::Object(metadata)
}

/// The workload's parameter map, from the same variables the runner exports per scenario parameter.
///
/// Numbers stay numbers: the summary records them as `BenchValue` numbers, and a run whose metadata
/// said `"8000"` where the summary said `8000` would fail its own cross-check.
fn parameters(environment: &[(String, String)]) -> Map<String, Value> {
    let mut parameters = Map::new();
    for (name, value) in environment {
        let Some(name) = name.strip_prefix("RIODE_BENCH_PARAM_") else {
            continue;
        };
        let name = name.to_ascii_lowercase();
        let value = match value.parse::<i64>() {
            Ok(number) => Value::from(number),
            Err(_) => match value.parse::<f64>() {
                Ok(number) => Value::from(number),
                Err(_) => Value::from(value.as_str()),
            },
        };
        parameters.insert(name, value);
    }
    parameters
}

/// `target_id` and `package` from the executable, since no manifest named them.
///
/// The stem of the binary is what cargo names a target after, and it is the only name this process
/// has: `edit_latency_bench` for a package the runner would call `edit-latency-bench`. Recorded as
/// the stem rather than translated, because a rule that rewrites underscores would be a guess dressed
/// as a fact.
fn executable_names() -> (String, String) {
    let Ok(path) = std::env::current_exe() else {
        return ("unknown".to_owned(), "unknown".to_owned());
    };
    let binary = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    let stem = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| binary.clone());
    (stem, binary)
}

/// A count, with the fallback that means "not declared".
fn count(lookup: &dyn Fn(&str) -> Option<String>, name: &str, fallback: u64) -> u64 {
    lookup(name)
        .and_then(|text| text.parse().ok())
        .unwrap_or(fallback)
}

/// A comma-separated list of names, as the runner exports every demand and requirement list.
fn names(lookup: &dyn Fn(&str) -> Option<String>, source: &str) -> Vec<Value> {
    lookup(source)
        .map(|text| {
            text.split(',')
                .filter(|part| !part.is_empty())
                .map(|part| Value::from(part.to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    /// What a hand run must be able to say about itself, field by field, because the reader validates
    /// every one of them: the revision and tree state from the build stamp, the window and the
    /// scenario from the environment, and a target name from the executable.
    #[test]
    fn a_hand_run_states_its_build_its_window_and_its_target() {
        let metadata = compose(&environment(&[
            ("RIODE_BENCH_SCENARIO", "edit_latency.scenario.control"),
            ("RIODE_BENCH_WARMUP_FRAMES", "2"),
            ("RIODE_BENCH_SAMPLE_FRAMES", "40"),
            ("RIODE_BENCH_TIMEOUT_SECONDS", "10"),
            ("RIODE_BENCH_PARAM_EDIT_ROWS", "2000"),
        ]));
        assert_eq!(metadata["schema_version"], 3);
        assert_eq!(metadata["git_sha"], env!("RIODE_BUILD_SHA"));
        assert_eq!(
            metadata["dirty_tree"].as_bool(),
            Some(env!("RIODE_BUILD_DIRTY") == "true")
        );
        assert_eq!(metadata["target_triple"], env!("RIODE_BUILD_TARGET"));
        assert_eq!(metadata["scenarios"][0], "edit_latency.scenario.control");
        assert_eq!(metadata["warmup_frames"], 2);
        assert_eq!(metadata["sample_frames"], 40);
        assert_eq!(metadata["timeout_seconds"], 10);
        assert_eq!(metadata["repetitions"], 1);
        assert_eq!(metadata["repetition_index"], 1);
        // A number stays a number: the summary records the parameter as a `BenchValue` number, and
        // validation cross-checks the two maps against each other.
        assert_eq!(metadata["scenario_parameters"]["edit_rows"], 2000);
        assert!(metadata["target_id"].as_str().is_some_and(|id| !id.is_empty()));
        assert!(metadata["rustc"].as_str().is_some_and(|id| !id.is_empty()));
    }

    /// Absence is recorded as absence. A bound nobody declared is not "zero seconds", and a run whose
    /// metadata claimed zero would read as measured inside no time at all.
    #[test]
    fn a_bound_nobody_declared_is_absent_rather_than_zero() {
        let metadata = compose(&environment(&[(
            "RIODE_BENCH_SCENARIO",
            "edit_latency.scenario.control",
        )]));
        assert!(
            metadata.get("timeout_seconds").is_none(),
            "a run with no declared wall-clock bound says nothing rather than zero"
        );
        assert!(metadata.get("sample_seconds").is_none());
        assert!(metadata.get("timeseries").is_none());
        // The demand lists are the exception: an empty list is a declaration ("nothing demanded"),
        // while a missing key would be a document the validator refuses.
        assert_eq!(metadata["demanded_metrics"], serde_json::json!([]));
        assert_eq!(metadata["required_actions"], serde_json::json!([]));
    }

    /// A parameter that is not a number keeps its text, because a parameter is whatever the manifest
    /// said it was.
    #[test]
    fn a_parameter_that_is_not_a_number_keeps_its_text() {
        let metadata = compose(&environment(&[(
            "RIODE_BENCH_PARAM_STRESS_ARM",
            "nest",
        )]));
        assert_eq!(metadata["scenario_parameters"]["stress_arm"], "nest");
    }
}
