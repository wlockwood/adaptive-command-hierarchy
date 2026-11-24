//! Passive bounded copies of original construction-safety producers. No authority.
use super::{ConstructionSiteStatus, ThreatDisc};
use ach_core::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub(super) const MAX_RECORDS: usize = 16;
pub(super) const MAX_CONTACTS: usize = 16;
pub(super) const MAX_DISCS: usize = 16;
pub(super) const MAX_RECORD_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyRefusalBranch {
    #[default]
    NotReached,
    BodyScanUnbounded,
    SiteScanUnbounded,
    SiteFootprint,
    SiteCenter,
    BuilderCenter,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyDiscProvenance { ActorScan, RiskRuntimeCopy }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyBoundProvenance { ClosedCatalogDamagingMaximum, ExplicitCallerArgument }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyRangeProvenance { IdentifiedActorProfile, ProvidedUnknownBound, UnboundedUnknown }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafetyDisc { pub center: Point2, pub radius: f32 }
impl From<&ThreatDisc> for SafetyDisc {
    fn from(d: &ThreatDisc) -> Self { Self { center: d.center, radius: d.radius } }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafetyContact {
    pub contact: Contact,
    pub resolved_range: Option<f32>,
    pub range_provenance: SafetyRangeProvenance,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafetyThreatScan {
    /// Exact original argument, including None; never filled from another producer.
    pub provided_unknown_reach: Option<f32>,
    pub bound_provenance: SafetyBoundProvenance,
    pub unbounded_unknown: bool,
    pub contacts: Vec<SafetyContact>,
    pub discs: Vec<SafetyDisc>,
    pub contacts_omitted: u64,
    pub discs_omitted: u64,
    pub strings_omitted: u64,
}
impl SafetyThreatScan {
    pub(super) fn new(bound: Option<f32>, provenance: SafetyBoundProvenance) -> Self {
        Self { provided_unknown_reach: bound, bound_provenance: provenance, unbounded_unknown: false,
            contacts: vec![], discs: vec![], contacts_omitted: 0, discs_omitted: 0, strings_omitted: 0 }
    }
    pub(super) fn original_contact(&mut self, contact: &Contact, range: Option<f32>,
        provenance: SafetyRangeProvenance, disc: Option<&ThreatDisc>) {
        if self.contacts.len() < MAX_CONTACTS {
            let mut contact = contact.clone();
            if contact.identity.as_ref().is_some_and(|s| s.len() > 128) {
                contact.identity = None;
                self.strings_omitted = self.strings_omitted.saturating_add(1);
            }
            self.contacts.push(SafetyContact { contact, resolved_range: range, range_provenance: provenance });
        } else { self.contacts_omitted = self.contacts_omitted.saturating_add(1); }
        if let Some(disc) = disc {
            if self.discs.len() < MAX_DISCS { self.discs.push(disc.into()); }
            else { self.discs_omitted = self.discs_omitted.saturating_add(1); }
        }
        self.unbounded_unknown |= provenance == SafetyRangeProvenance::UnboundedUnknown;
    }
    fn finite(&self) -> bool {
        self.provided_unknown_reach.is_none_or(f32::is_finite)
            && self.contacts.iter().all(|v| {
                v.contact.position.finite() && v.contact.age_seconds.is_finite()
                    && v.contact.position_error.is_finite() && v.contact.health_fraction.is_none_or(f32::is_finite)
                    && v.resolved_range.is_none_or(f32::is_finite)
            }) && self.discs.iter().all(|d| d.center.finite() && d.radius.is_finite())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafetyEscapeGoal {
    pub index: u8,
    pub goal: Point2,
    pub endpoint_clear: bool,
    /// None means the original route producer was not called.
    pub route_found: Option<bool>,
    pub next_waypoint: Option<Point2>,
    pub selection: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConstructionSafetyTrace {
    pub builder_position: Option<Point2>,
    pub builder_definition: Option<String>,
    pub actual_site: Option<Point2>,
    pub requested_site: Option<Point2>,
    pub facing: Option<ach_core::opening::BuildFacing>,
    pub rotated_site_footprint: Option<[u32; 2]>,
    pub body_radius: Option<f32>,
    pub site_radius: Option<f32>,
    pub refusal_branch: SafetyRefusalBranch,
    /// None means this scan was not executed, not an empty contact vector.
    pub body_scan: Option<SafetyThreatScan>,
    pub site_scan: Option<SafetyThreatScan>,
    pub disc_provenance: Option<SafetyDiscProvenance>,
    pub escape_discs: Vec<SafetyDisc>,
    pub monitor_outcome: Option<String>,
    pub goals: Vec<SafetyEscapeGoal>,
    pub goals_not_evaluated: u8,
    pub discs_omitted: u64,
    pub strings_omitted: u64,
    pub goals_omitted: u64,
}
impl ConstructionSafetyTrace {
    pub(super) fn builder(&mut self, own: &OwnUnit, radius: f32) {
        self.builder_position = Some(own.position); self.body_radius = Some(radius);
        if own.definition.len() <= 128 { self.builder_definition = Some(own.definition.clone()); }
        else { self.strings_omitted = self.strings_omitted.saturating_add(1); }
    }
    pub(super) fn copy_escape_discs(&mut self, discs: &[ThreatDisc], provenance: SafetyDiscProvenance) {
        self.disc_provenance = Some(provenance);
        self.escape_discs = discs.iter().take(MAX_DISCS).map(Into::into).collect();
        self.discs_omitted = discs.len().saturating_sub(MAX_DISCS) as u64;
    }
    pub(super) fn goal(&mut self, index: usize, goal: Point2, clear: bool) {
        if self.goals.len() >= 5 { self.goals_omitted = self.goals_omitted.saturating_add(1); return; }
        self.goals.push(SafetyEscapeGoal { index: index as u8, goal, endpoint_clear: clear,
            route_found: None, next_waypoint: None, selection: if clear { "route_not_evaluated" } else { "endpoint_refused" }.into() });
        self.goals_not_evaluated = 5u8.saturating_sub(self.goals.len() as u8);
    }
    pub(super) fn route_result(&mut self, found: bool, next: Option<Point2>) {
        if let Some(goal) = self.goals.last_mut() {
            goal.route_found = Some(found); goal.next_waypoint = next;
            goal.selection = if !found { "route_not_found" } else if next.is_some() { "selected" } else { "route_without_next_waypoint" }.into();
        }
    }
    fn finite(&self) -> bool {
        self.builder_position.is_none_or(|p| p.finite()) && self.actual_site.is_none_or(|p| p.finite())
            && self.requested_site.is_none_or(|p| p.finite())
            && self.body_radius.is_none_or(f32::is_finite) && self.site_radius.is_none_or(f32::is_finite)
            && self.body_scan.as_ref().is_none_or(SafetyThreatScan::finite) && self.site_scan.as_ref().is_none_or(SafetyThreatScan::finite)
            && self.escape_discs.iter().all(|d| d.center.finite() && d.radius.is_finite())
            && self.goals.iter().all(|g| g.goal.finite() && g.next_waypoint.is_none_or(|p| p.finite()))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionSafetyRecord {
    pub tick: Tick,
    pub record_kind: String,
    pub job: Option<JobId>,
    pub builder: UnitId,
    pub definition: Option<String>,
    pub status: Option<ConstructionSiteStatus>,
    #[serde(flatten)]
    pub trace: ConstructionSafetyTrace,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConstructionSafetyCapture {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<ConstructionSafetyRecord>,
    pub truncated: bool,
    pub dropped_records: u64,
    pub oversized_records: u64,
    pub serialization_failures: u64,
    pub invalid_records: u64,
    pub charged_record_bytes: u64,
    pub monitor_unsubmitted_prefix_passes: u64,
    pub monitor_unsubmitted_prefix_attempts: u64,
    pub contacts_omitted: u64,
    pub discs_omitted: u64,
    pub strings_omitted: u64,
    pub goals_omitted: u64,
    #[serde(skip)]
    seen_monitor_builders: BTreeSet<UnitId>,
}
impl ConstructionSafetyCapture {
    pub(super) fn wants_monitor(&self, builder: UnitId) -> bool { !self.seen_monitor_builders.contains(&builder) }
    pub(super) fn record_mandatory_refusal(&mut self, tick: Tick, job: JobId, builder: UnitId,
        definition: &str, status: ConstructionSiteStatus, mut trace: ConstructionSafetyTrace) {
        let definition = if definition.len() <= 128 { Some(definition.to_owned()) }
            else { trace.strings_omitted = trace.strings_omitted.saturating_add(1); None };
        self.push(ConstructionSafetyRecord { tick, record_kind: "mandatory_refusal".into(), job: Some(job), builder, definition, status: Some(status), trace });
    }
    pub(super) fn record_monitor(&mut self, tick: Tick, builder: UnitId, trace: ConstructionSafetyTrace) {
        if !self.wants_monitor(builder) { return; }
        if self.seen_monitor_builders.len() < MAX_RECORDS { self.seen_monitor_builders.insert(builder); }
        self.push(ConstructionSafetyRecord { tick, record_kind: "monitor_escape".into(), job: None,
            builder, definition: None, status: None, trace });
    }
    fn push(&mut self, row: ConstructionSafetyRecord) {
        if self.records.len() >= MAX_RECORDS {
            self.truncated = true; self.dropped_records = self.dropped_records.saturating_add(1); return;
        }
        if !row.trace.finite() {
            self.truncated = true; self.invalid_records = self.invalid_records.saturating_add(1);
            self.dropped_records = self.dropped_records.saturating_add(1); return;
        }
        let bytes = match serde_json::to_vec_pretty(&row) {
            Ok(bytes) => bytes,
            Err(_) => { self.truncated = true; self.serialization_failures = self.serialization_failures.saturating_add(1);
                self.dropped_records = self.dropped_records.saturating_add(1); return; }
        };
        let charge = bytes.len().saturating_add(32 * bytes.split(|b| *b == b'\n').count()).saturating_add(2);
        if charge > MAX_RECORD_BYTES {
            self.truncated = true; self.oversized_records = self.oversized_records.saturating_add(1);
            self.dropped_records = self.dropped_records.saturating_add(1); return;
        }
        let scans = [row.trace.body_scan.as_ref(), row.trace.site_scan.as_ref()];
        for scan in scans.into_iter().flatten() {
            self.contacts_omitted = self.contacts_omitted.saturating_add(scan.contacts_omitted);
            self.discs_omitted = self.discs_omitted.saturating_add(scan.discs_omitted);
            self.strings_omitted = self.strings_omitted.saturating_add(scan.strings_omitted);
        }
        self.discs_omitted = self.discs_omitted.saturating_add(row.trace.discs_omitted);
        self.strings_omitted = self.strings_omitted.saturating_add(row.trace.strings_omitted);
        self.goals_omitted = self.goals_omitted.saturating_add(row.trace.goals_omitted);
        self.truncated |= self.contacts_omitted != 0 || self.discs_omitted != 0 || self.strings_omitted != 0 || self.goals_omitted != 0;
        self.charged_record_bytes = self.charged_record_bytes.saturating_add(charge as u64);
        self.records.push(row);
    }
}
