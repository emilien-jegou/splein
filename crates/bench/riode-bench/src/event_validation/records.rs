// Responsibility: Applies individual persisted benchmark events to validation state.

use riode_bench::{BenchValue, EventRecord};

use super::numeric_event_value;
use super::Validator;

impl Validator {
    pub(super) fn record(&mut self, event: EventRecord) -> Result<(), String> {
        let result = match event.kind.as_str() {
            "scenario_start" => self.scenario_start(&event.name),
            "scenario_end" => self.scenario_end(&event.name),
            "action_start" => self.action_start(&event),
            "action_end" => self.action_end(&event),
            "frame_present" => Ok(()),
            "milestone" => self.milestone(&event),
            "metadata" => self.metadata(&event),
            "counter" => self.counter(&event),
            "treatment_start" => self.treatment_start(&event),
            "treatment_end" => self.treatment_end(&event),
            kind => Err(format!(
                "event record {} has unknown kind {kind:?}",
                self.event_count + 1
            )),
        };
        result?;
        self.event_count += 1;
        Ok(())
    }
    fn scenario_start(&mut self, name: &str) -> Result<(), String> {
        if !self.policy.expected_scenarios.contains(name) {
            return Err(format!("unexpected scenario marker {name:?}"));
        }
        if !self.started.insert(name.to_owned()) {
            return Err(format!("scenario {name:?} has duplicate start markers"));
        }
        Ok(())
    }

    fn scenario_end(&mut self, name: &str) -> Result<(), String> {
        if !self.started.contains(name) {
            return Err(format!("scenario {name:?} ended before it started"));
        }
        if !self.ended.insert(name.to_owned()) {
            return Err(format!("scenario {name:?} has duplicate end markers"));
        }
        Ok(())
    }

    fn action_start(&mut self, event: &EventRecord) -> Result<(), String> {
        let sequence = self.action_sequence(event, "start")?;
        if self
            .active_actions
            .insert(sequence, event.name.clone())
            .is_some()
        {
            return Err(format!("action sequence {sequence} has duplicate starts"));
        }
        Ok(())
    }

    fn action_end(&mut self, event: &EventRecord) -> Result<(), String> {
        let sequence = self.action_sequence(event, "end")?;
        let Some(start_name) = self.active_actions.remove(&sequence) else {
            return Err(format!(
                "action {:?} sequence {sequence} ended without a start",
                event.name
            ));
        };
        if start_name != event.name {
            return Err(format!(
                "action sequence {sequence} changed name from {start_name:?} to {:?}",
                event.name
            ));
        }
        self.completed_actions.insert(event.name.clone());
        Ok(())
    }

    fn action_sequence(&self, event: &EventRecord, phase: &str) -> Result<u64, String> {
        match event.value.as_ref() {
            Some(BenchValue::U64(sequence)) => Ok(*sequence),
            _ => Err(format!(
                "action {phase} event {} has no sequence ID",
                self.event_count + 1
            )),
        }
    }

    fn milestone(&mut self, event: &EventRecord) -> Result<(), String> {
        let rank = match event.name.as_str() {
            "window_appeared" => 0,
            "first_render" => 1,
            "visual_settled" => 2,
            _ => return Err(format!("unknown milestone {:?}", event.name)),
        };
        if !self.observed_milestones.insert(event.name.clone()) {
            return Err(format!(
                "milestone {:?} was emitted more than once",
                event.name
            ));
        }
        if self.last_milestone_rank.is_some_and(|last| rank <= last) {
            return Err(format!("milestone {:?} is out of order", event.name));
        }
        let Some(BenchValue::String(origin)) = event.value.as_ref() else {
            return Err(format!("milestone {:?} has no origin", event.name));
        };
        if !matches!(origin.as_str(), "client" | "engine" | "backend") {
            return Err(format!(
                "milestone {:?} has invalid origin {origin:?}",
                event.name
            ));
        }
        self.milestone_samples
            .insert(event.name.clone(), (event.elapsed_ns, origin.clone()));
        self.last_milestone_rank = Some(rank);
        Ok(())
    }

    fn metadata(&mut self, event: &EventRecord) -> Result<(), String> {
        let Some(value) = event.value.as_ref() else {
            return Err(format!(
                "metadata event {} has no typed value",
                self.event_count + 1
            ));
        };
        self.observed_metadata.insert(event.name.clone());
        self.observed_values
            .insert(event.name.clone(), value.clone());
        if let Some(marker) = event.name.strip_prefix("marker_status.") {
            let Some(BenchValue::String(status)) = event.value.as_ref() else {
                return Err(format!(
                    "marker status metadata {:?} has no string value",
                    event.name
                ));
            };
            if !matches!(status.as_str(), "available" | "unavailable") {
                return Err(format!(
                    "marker status metadata {:?} has invalid value {status:?}",
                    event.name
                ));
            }
            if self
                .marker_status
                .insert(marker.to_owned(), status.clone())
                .is_some()
            {
                return Err(format!("duplicate marker status for {marker:?}"));
            }
        }
        Ok(())
    }

    fn counter(&mut self, event: &EventRecord) -> Result<(), String> {
        if !matches!(
            event.value.as_ref(),
            Some(BenchValue::I64(_) | BenchValue::U64(_) | BenchValue::F64(_))
        ) {
            return Err(format!(
                "counter event {} has no numeric value",
                self.event_count + 1
            ));
        }
        if event.name.starts_with("marker.") && !event.name.ends_with(".calls") {
            if let Some(value) = numeric_event_value(event.value.as_ref()) {
                if !self
                    .semantic_metric_frame_ids
                    .entry(event.name.clone())
                    .or_default()
                    .insert(event.frame_id)
                {
                    return Err(format!(
                        "semantic metric {:?} has duplicate samples for frame {}",
                        event.name, event.frame_id
                    ));
                }
                self.semantic_metric_samples
                    .entry(event.name.clone())
                    .or_default()
                    .push(value);
            }
        }
        Ok(())
    }

    fn treatment_start(&mut self, event: &EventRecord) -> Result<(), String> {
        if event.value.is_none() {
            return Err(format!(
                "treatment event {} has no typed value",
                self.event_count + 1
            ));
        }
        if !self.active_actions.is_empty() {
            return Err(format!(
                "treatment {:?} started while actions are active",
                event.name
            ));
        }
        if let Some(active) = self.active_treatment.as_ref() {
            return Err(format!(
                "treatment {:?} started while treatment {active:?} is active",
                event.name
            ));
        }
        self.active_treatment = Some(event.name.clone());
        Ok(())
    }

    fn treatment_end(&mut self, event: &EventRecord) -> Result<(), String> {
        if self.active_treatment.as_deref() != Some(&event.name) {
            return Err(format!(
                "treatment {:?} ended without a matching active start",
                event.name
            ));
        }
        if !self.active_actions.is_empty() {
            return Err(format!(
                "treatment {:?} ended while actions are active",
                event.name
            ));
        }
        self.active_treatment = None;
        Ok(())
    }
}
