use ach_core::{DecisionRecord, OwnershipRecord};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub struct OpeningTraceState {
    ownership: Vec<OwnershipRecord>,
    reports: BTreeMap<(ach_core::MissionId, u32), BTreeSet<String>>,
}
impl OpeningTraceState {
    pub fn retain(&mut self, record: &DecisionRecord) -> bool {
        let mut retain = retain_opening_decision(record, &self.ownership);
        let mut current: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
        for report in &record.reports {
            let signature = format!(
                "{:?}/{:?}/{:?}/{:?}/{:?}/{:?}/{:?}",
                report.status,
                report.terminal_reason,
                report.kind,
                report.blocker,
                report.recommended,
                report.feasibility,
                report.basis
            );
            current
                .entry((report.mission.id, report.mission.revision))
                .or_default()
                .insert(signature);
        }
        for (key, value) in current {
            if self.reports.get(&key) != Some(&value) {
                retain = true;
            }
            self.reports.insert(key, value);
        }
        if retain {
            self.ownership = record.ownership.clone();
        }
        retain
    }
}
/// Keep exact command/lifecycle/authority records and a 1 Hz quiet heartbeat.
/// This only controls export size; it never changes a controller or its feedback.
pub fn retain_opening_decision(
    record: &DecisionRecord,
    previous_ownership: &[OwnershipRecord],
) -> bool {
    record.tick.0.is_multiple_of(30)
        || record.ownership != previous_ownership
        || !record.issued.is_empty()
        || !record.deferred.is_empty()
        || !record.feedback.commands.is_empty()
        || !record.feedback.production.is_empty()
        || !record.feedback.destructions.is_empty()
        || !record.feedback.own_lifecycle.is_empty()
        || !record.order_acks.is_empty()
        || !record.closures.is_empty()
        || record
            .team
            .as_ref()
            .is_some_and(|t| !t.transfers.is_empty())
        || record.events.iter().any(|e| {
            ![
                "mission_report",
                "formation_execution",
                "command_proposals",
                "ingress_witness",
            ]
            .contains(&e.event.as_str())
        })
}
