// Responsibility: Validates persisted benchmark summaries against collected frame and event data.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use riode_bench::BenchStore;
use serde_json::Value;

use super::{action_values, event_validation::EventReport, validate_frame_summary_samples};

pub(super) struct SummaryInputs<'a> {
    pub store: &'a BenchStore,
    pub run_id: &'a str,
    pub frame_count: usize,
    pub frame_samples: &'a BTreeMap<&'static str, Vec<f64>>,
    pub sampled_frame_ids: &'a BTreeSet<u64>,
    pub metadata: &'a Value,
    pub demanded_metrics: &'a HashSet<&'a str>,
    pub demanded_markers: &'a HashSet<&'a str>,
    pub events: &'a EventReport,
}

struct SummaryCheck<'a> {
    summary: Value,
    inputs: SummaryInputs<'a>,
}

impl SummaryCheck<'_> {
    fn validate_schema_two(&self) -> Result<(), String> {
        self.validate_semantic_metrics()?;
        self.validate_marker_availability()?;
        self.validate_milestones()?;
        self.validate_timeseries()
    }

    fn validate_semantic_metrics(&self) -> Result<(), String> {
        let stored = self.summary["semantic_metrics"]
            .as_object()
            .ok_or("schema-2 run summary has no semantic_metrics object")?;
        if stored.len() != self.inputs.events.semantic_metric_samples.len() {
            return Err(
                "semantic metric summary entries do not match stored counter samples".into(),
            );
        }
        let distributions = stored
            .iter()
            .map(|(id, metric)| (id.clone(), metric["distribution"].clone()))
            .collect::<serde_json::Map<_, _>>();
        super::validate_named_summary_samples(
            &Value::Object(distributions),
            &self.inputs.events.semantic_metric_samples,
            "semantic metrics",
        )?;
        for metric in self
            .inputs
            .demanded_metrics
            .iter()
            .filter(|metric| metric.starts_with("marker."))
        {
            self.validate_demanded_semantic_metric(metric, stored)?;
        }
        Ok(())
    }

    fn validate_demanded_semantic_metric(
        &self,
        metric: &str,
        stored: &serde_json::Map<String, Value>,
    ) -> Result<(), String> {
        let Some(values) = self.inputs.events.semantic_metric_samples.get(metric) else {
            return Err(format!(
                "run is missing demanded semantic metric {metric:?}"
            ));
        };
        if values.len() != self.inputs.frame_count {
            return Err(format!(
                "semantic metric {metric:?} has {} samples; expected one per frame ({})",
                values.len(),
                self.inputs.frame_count
            ));
        }
        if self.inputs.events.semantic_metric_frame_ids.get(metric)
            != Some(self.inputs.sampled_frame_ids)
        {
            return Err(format!(
                "semantic metric {metric:?} is not sampled exactly once for every frame"
            ));
        }
        let summary_metric = &stored[metric];
        if summary_metric["unit"] != "ns"
            || summary_metric["direction"] != "lower"
            || summary_metric["capability"] != "host_cpu"
        {
            return Err(format!(
                "semantic metric {metric:?} has invalid unit/direction/capability metadata"
            ));
        }
        Ok(())
    }

    fn validate_marker_availability(&self) -> Result<(), String> {
        for marker in self.inputs.demanded_markers {
            if self.summary["marker_availability"][marker]["status"] != "available" {
                return Err(format!(
                    "run summary availability for demanded marker {marker:?} is missing or unavailable"
                ));
            }
        }
        let stored = self.summary["marker_availability"]
            .as_object()
            .ok_or("schema-2 run summary has no marker_availability object")?;
        if stored.len() != self.inputs.events.marker_status.len() {
            return Err("marker availability summary does not match status events".into());
        }
        for (marker, status) in &self.inputs.events.marker_status {
            if stored[marker]["status"].as_str() != Some(status) {
                return Err(format!(
                    "marker availability summary for {marker:?} does not match its status event"
                ));
            }
            if status == "unavailable" && stored[marker]["reason"].as_str().is_none() {
                return Err(format!(
                    "unavailable marker {marker:?} has no capability reason"
                ));
            }
        }
        Ok(())
    }

    fn validate_milestones(&self) -> Result<(), String> {
        let stored = self.summary["milestones"]
            .as_object()
            .ok_or("schema-2 run summary has no milestones object")?;
        if stored.len() != self.inputs.events.milestone_samples.len() {
            return Err("milestone summary entries do not match milestone events".into());
        }
        for (name, (elapsed_ns, origin)) in &self.inputs.events.milestone_samples {
            if stored[name]["elapsed_ns"].as_u64() != Some(*elapsed_ns)
                || stored[name]["origin"].as_str() != Some(origin)
            {
                return Err(format!(
                    "milestone summary {name:?} does not match its event"
                ));
            }
        }
        Ok(())
    }

    fn validate_timeseries(&self) -> Result<(), String> {
        if self.inputs.metadata.get("timeseries").is_some() {
            super::validate_declared_timeseries(
                &self.inputs.metadata["timeseries"],
                &self.summary["timeseries"],
                self.inputs.sampled_frame_ids,
            )?;
        }
        Ok(())
    }
}

pub(super) fn validate(input: SummaryInputs<'_>) -> Result<(), String> {
    let summary: Value = serde_json::from_slice(&input.store.summary(input.run_id)?)
        .map_err(|error| error.to_string())?;
    if summary["schema_version"].as_u64() != Some(2) {
        return Err("run summary has an unsupported or missing schema_version; expected 2".into());
    }
    if summary["frame_count"].as_u64() != Some(input.frame_count as u64) {
        return Err(format!(
            "run summary frame_count {:?} does not match stored frame count {}",
            summary["frame_count"], input.frame_count
        ));
    }
    if summary["event_count"].as_u64() != Some(input.events.event_count as u64) {
        return Err(format!(
            "run summary event_count {:?} does not match stored event count {}",
            summary["event_count"], input.events.event_count
        ));
    }
    validate_frame_summary_samples(&summary["metrics"], input.frame_samples)?;
    let check = SummaryCheck {
        summary,
        inputs: input,
    };
    check.validate_schema_two()?;
    validate_actions(&check)?;
    validate_dropped_records(&check.summary)
}

fn validate_actions(check: &SummaryCheck<'_>) -> Result<(), String> {
    let (durations, present_latencies) = action_values(check.inputs.store, check.inputs.run_id)?;
    super::validate_named_summary_samples(&check.summary["actions"], &durations, "actions")?;
    super::validate_named_summary_samples(
        &check.summary["action_to_present"],
        &present_latencies,
        "action_to_present",
    )
}

fn validate_dropped_records(summary: &Value) -> Result<(), String> {
    let dropped = summary["dropped_records"]
        .as_u64()
        .ok_or("summary has no dropped_records counter")?;
    if dropped != 0 {
        return Err(format!("run is incomplete: {dropped} records were dropped"));
    }
    Ok(())
}
