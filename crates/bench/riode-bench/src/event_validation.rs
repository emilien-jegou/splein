// Responsibility: Validates persisted benchmark event streams and their required markers.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use riode_bench::{BenchStore, BenchValue, EventRecord};
use serde_json::{Map, Value};

use super::bench_value_json;

mod records;

/// A benchmark value as the number a metric aggregates, or nothing when the value is not one.
pub(super) fn numeric_event_value(value: Option<&BenchValue>) -> Option<f64> {
    match value {
        Some(BenchValue::U64(value)) => Some(*value as f64),
        Some(BenchValue::I64(value)) => Some(*value as f64),
        Some(BenchValue::F64(value)) => Some(*value),
        _ => None,
    }
}

pub(super) struct EventPolicy {
    pub expected_scenarios: HashSet<String>,
    pub required_metadata: HashSet<String>,
    pub required_actions: HashSet<String>,
    pub demanded_markers: HashSet<String>,
    pub scenario_parameters: Map<String, Value>,
}

pub(super) struct EventReport {
    pub event_count: usize,
    pub marker_status: BTreeMap<String, String>,
    pub semantic_metric_samples: BTreeMap<String, Vec<f64>>,
    pub semantic_metric_frame_ids: BTreeMap<String, BTreeSet<u64>>,
    pub milestone_samples: BTreeMap<String, (u64, String)>,
}

struct Validator {
    policy: EventPolicy,
    event_count: usize,
    started: HashSet<String>,
    ended: HashSet<String>,
    active_actions: BTreeMap<u64, String>,
    completed_actions: HashSet<String>,
    active_treatment: Option<String>,
    observed_metadata: HashSet<String>,
    observed_values: BTreeMap<String, BenchValue>,
    marker_status: BTreeMap<String, String>,
    semantic_metric_samples: BTreeMap<String, Vec<f64>>,
    semantic_metric_frame_ids: BTreeMap<String, BTreeSet<u64>>,
    observed_milestones: HashSet<String>,
    last_milestone_rank: Option<u8>,
    milestone_samples: BTreeMap<String, (u64, String)>,
}

impl Validator {
    fn new(policy: EventPolicy) -> Self {
        Self {
            policy,
            event_count: 0,
            started: HashSet::new(),
            ended: HashSet::new(),
            active_actions: BTreeMap::new(),
            completed_actions: HashSet::new(),
            active_treatment: None,
            observed_metadata: HashSet::new(),
            observed_values: BTreeMap::new(),
            marker_status: BTreeMap::new(),
            semantic_metric_samples: BTreeMap::new(),
            semantic_metric_frame_ids: BTreeMap::new(),
            observed_milestones: HashSet::new(),
            last_milestone_rank: None,
            milestone_samples: BTreeMap::new(),
        }
    }

    fn finish(self) -> Result<EventReport, String> {
        self.validate_scenarios()?;
        self.validate_required_metadata()?;
        self.validate_required_actions()?;
        self.validate_demanded_markers()?;
        self.validate_scenario_parameters()?;
        self.validate_no_open_markers()?;
        Ok(EventReport {
            event_count: self.event_count,
            marker_status: self.marker_status,
            semantic_metric_samples: self.semantic_metric_samples,
            semantic_metric_frame_ids: self.semantic_metric_frame_ids,
            milestone_samples: self.milestone_samples,
        })
    }

    fn validate_scenarios(&self) -> Result<(), String> {
        for id in &self.policy.expected_scenarios {
            if !self.started.contains(id) || !self.ended.contains(id) {
                return Err(format!("scenario {id:?} is missing start or end marker"));
            }
        }
        Ok(())
    }

    fn validate_required_metadata(&self) -> Result<(), String> {
        if let Some(missing) = self
            .policy
            .required_metadata
            .iter()
            .find(|name| !self.observed_metadata.contains(*name))
        {
            return Err(format!(
                "run is missing required client metadata field {missing:?}"
            ));
        }
        Ok(())
    }

    fn validate_required_actions(&self) -> Result<(), String> {
        if let Some(missing) = self
            .policy
            .required_actions
            .iter()
            .find(|name| !self.completed_actions.contains(*name))
        {
            return Err(format!(
                "run is missing required action marker pair {missing:?}"
            ));
        }
        Ok(())
    }

    fn validate_demanded_markers(&self) -> Result<(), String> {
        for marker in &self.policy.demanded_markers {
            match self.marker_status.get(marker) {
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
        Ok(())
    }

    fn validate_scenario_parameters(&self) -> Result<(), String> {
        for (name, expected) in &self.policy.scenario_parameters {
            let actual = self
                .observed_values
                .get(name)
                .ok_or_else(|| format!("run is missing workload parameter metadata {name:?}"))?;
            let actual = bench_value_json(actual);
            if &actual != expected {
                return Err(format!(
                    "workload parameter metadata {name:?} is {actual}; expected {expected}"
                ));
            }
        }
        Ok(())
    }

    fn validate_no_open_markers(&self) -> Result<(), String> {
        if !self.active_actions.is_empty() {
            return Err(format!(
                "run has unfinished action markers: {}",
                self.active_actions
                    .values()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if let Some(active) = self.active_treatment.as_ref() {
            return Err(format!("run has unfinished treatment {active:?}"));
        }
        Ok(())
    }
}

pub(super) fn validate(
    store: &BenchStore,
    run_id: &str,
    policy: EventPolicy,
) -> Result<EventReport, String> {
    let mut validator = Validator::new(policy);
    store.for_each_event_chunk::<EventRecord>(run_id, |chunk| {
        for event in chunk {
            validator.record(event)?;
        }
        Ok(())
    })?;
    validator.finish()
}
