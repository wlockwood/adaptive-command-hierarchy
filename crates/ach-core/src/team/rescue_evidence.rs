//! STAGED P1: complete legal evidence, not a policy or authority grant.
use crate::armed_refuge::{ArmedDefinitionTable, ArmedRefugeAssessment, ReadinessFact, RefugeRequest, RefugeRoute};
use crate::armed_refuge_adapter::RefugeRouteEvidence;
use crate::brains::orderly_withdrawal::{OrderlyWithdrawalReport, CurrentWithdrawalObservation};
use crate::static_footprint::PhysicalShapeFacts;
use crate::team::rescue::{Escape, LossRisk, LossValue};
use crate::team::rescue_authority::RescueUnitBinding;
use crate::team::rescue_ledger::{EffectPhase, EffectTicket, MAX_RESCUE_COHORT};
use crate::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceRefusal { Invalid, Bound, MissingReport, Cohort, Stale, Changed, Revision }

/// Copies actual supplied route facts without promoting a route into escape feasibility.
#[derive(Clone, Debug, PartialEq)]
struct RouteContent {
    route: RefugeRoute, scope: &'static str, public_blockers: bool,
    exposure_unknown: bool, unknown_threats: usize, deferred: bool,
    units: Vec<(UnitId, Vec<Point2>, PhysicalShapeFacts, Option<f64>)>,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct SupplementContent {
    route: Option<RouteContent>, refuge: Option<ArmedRefugeAssessment>,
    request: Option<RefugeRequest>, readiness: Vec<ReadinessFact>, armed_table:Option<ArmedDefinitionTable>,
}
/// Absent fields explicitly mean unknown. Only actual legal adapter results belong here.
#[derive(Default)]
pub struct SuppliedRescueFacts<'a> {
    pub route: Option<&'a RefugeRouteEvidence>,
    pub refuge: Option<&'a ArmedRefugeAssessment>,
    pub request: Option<&'a RefugeRequest>,
    pub readiness: &'a [ReadinessFact],
    pub armed_table:Option<&'a ArmedDefinitionTable>,
}
#[derive(Clone, Debug, PartialEq)]
struct Substance {
    original: MissionOrder, active: MissionOrder,
    cohort: Vec<RescueUnitBinding>, snapshot: ActorSnapshot,
    withdrawal: OrderlyWithdrawalReport, tactical_plan_observed: bool, supplied: SupplementContent,
}
/// Full comparable content is private and constructed only from validated inputs.
/// Observation/expiry times are separate; a fresh timestamp cannot extend old consent.
#[derive(Clone, Debug)]
pub struct CapturedRescueEvidence {
    observed_at: Tick, expires: Tick, substance: Substance,
}
/// Prepared expected observation delta, NOT permission to apply a mission.
#[derive(Debug)]
pub struct ExpectedRescueRevision { ticket: EffectTicket, after: MissionOrder,
    before: Substance, observed_at: Tick, expires: Tick }
pub struct LegalRescueAssessment {
    pub mission: MissionKey, pub roster_revision: u64,
    pub observed_at: Tick, pub expires: Tick,
    pub tactical_plan_observed: bool,
    pub source_prices: Option<Vec<(UnitId, ResourceAmount)>>,
    pub continue_escape: Escape, pub release_escape: Escape,
    pub loss_risk: LossRisk, pub loss_value: LossValue,
}

impl CapturedRescueEvidence {
    /// Prefix observations carry no command-derived plan. Unknown stays distinct from known empty.
    #[allow(clippy::too_many_arguments)]
    pub fn capture_observation(original: &MissionOrder, active: &MissionOrder, snapshot: &ActorSnapshot,
        observation: &CurrentWithdrawalObservation, cohort: &[RescueUnitBinding],
        supplied: SuppliedRescueFacts<'_>, requested_expires: Tick,
    ) -> Result<Self, EvidenceRefusal> {
        let mut captured=Self::capture(original, active, snapshot, observation.report(), cohort,
            supplied, requested_expires)?;
        captured.substance.tactical_plan_observed=false;
        Ok(captured)
    }
    /// Narrow currency for a parent's finite round; never refresh or extend evidence.
    pub fn bounded_until(mut self, expires:Tick) -> Result<Self,EvidenceRefusal> {
        self.expires=self.expires.min(expires);
        if self.expires<=self.observed_at { return Err(EvidenceRefusal::Stale); }
        Ok(self)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn capture(original: &MissionOrder, active: &MissionOrder, snapshot: &ActorSnapshot,
        report: &OrderlyWithdrawalReport, cohort: &[RescueUnitBinding],
        supplied: SuppliedRescueFacts<'_>, requested_expires: Tick,
    ) -> Result<Self, EvidenceRefusal> {
        let now = snapshot.tick;
        // Bound before cloning. Terrain/blocker contents retain their existing validated bounds.
        if cohort.len() > MAX_RESCUE_COHORT || snapshot.units.len() > 256
            || snapshot.contacts.len() > 256 || snapshot.profiles.len() > 512
            || report.roles.len() > MAX_RESCUE_COHORT || supplied.readiness.len() > 128
            || supplied.readiness.iter().any(|r|r.definition.len()>128 || r.weapon>=128)
            || report.stations.len()>128 || report.fixed_reservations.len()>256 || report.held.len()>128
            || report.resumed_for_settlement.len()>128 || report.escalations.len()>32
            || original.constraints.len()>64 || active.constraints.len()>64
            || original.deviations.len()>16 || active.deviations.len()>16
            || snapshot.units.iter().any(|u|u.definition.len()>128)
            || snapshot.own_kinematics.len()>256 || snapshot.own_sight_ranges.len()>256
            || snapshot.own_movement_classes.len()>256 || snapshot.known_movement_classes.len()>512
            || snapshot.own_movement_classes.values().chain(snapshot.known_movement_classes.values())
                .any(|s|s.len()>128)
            || snapshot.known_movement_classes.keys().any(|s|s.len()>128)
            || snapshot.profiles.iter().any(|(name,p)| name.len()>128 || p.name.len()>128
                || p.build_options.len()>128 || p.build_options.iter().any(|s|s.len()>128))
            || snapshot.contacts.iter().any(|c| c.identity.as_ref().is_some_and(|s|s.len()>128))
        { return Err(EvidenceRefusal::Bound); }
        snapshot.validate().map_err(|_| EvidenceRefusal::Invalid)?;
        if let Some(t)=&snapshot.known_terrain { t.validate().map_err(|_|EvidenceRefusal::Invalid)?; }
        active.validate(now).map_err(|_| EvidenceRefusal::Invalid)?;
        original.validate(now).map_err(|_| EvidenceRefusal::Invalid)?;
        if active.kind != MissionKind::Withdraw || original.kind!=active.kind
            || active.id.0==0 || active.parent.0==0 || active.recipient.0==0
            || original.revision>active.revision || original.target!=active.target || original.id != active.id
            || original.parent != active.parent || original.recipient != active.recipient
            || original.success != active.success || original.roster_revision != active.roster_revision
            || original.deadline != active.deadline || original.expires != active.expires
        { return Err(EvidenceRefusal::Invalid); }
        if !report.active || report.mission != Some(active.key()) || report.tick != now {
            return Err(EvidenceRefusal::MissingReport);
        }
        let ids: Vec<_> = cohort.iter().map(|b| b.unit).collect();
        if ids.is_empty() || !ids.windows(2).all(|w|w[0]<w[1])
            || ids != report.roles.keys().copied().collect::<Vec<_>>()
            || cohort.iter().any(|b| b.unit.0==0 || b.token.owner.0==0 || b.token.epoch==0
                || b.mission_recipient!=active.recipient
                || snapshot.own(b.unit).is_none_or(|u|u.health<=0. || u.role!=UnitRole::Combat))
        { return Err(EvidenceRefusal::Cohort); }
        let mut expires = requested_expires.min(active.expires).min(active.deadline);
        let mut extra = SupplementContent::default();
        if let Some(table)=supplied.armed_table {
            crate::team::refuge_intake::RefugeIntake::validate_template(table,&[],0.,0)
                .map_err(|_|EvidenceRefusal::Bound)?;
            extra.armed_table=Some(table.clone());
        }
        if let Some(r) = supplied.route {
            if r.observed_at != now { return Err(EvidenceRefusal::Stale); }
            if r.units.len()>128 || r.scope.len()>256 || r.units.iter().any(|u|
                u.complete_polyline.len()>256 || u.complete_polyline.iter().any(|p|!p.finite())
                || u.physical_static_shapes.provenance.len()>128
                || u.physical_static_shapes.unavailable.len()>128
                || u.physical_static_shapes.provenance.iter().chain(&u.physical_static_shapes.unavailable)
                    .any(|s|s.len()>256)) { return Err(EvidenceRefusal::Bound); }
            extra.route = Some(RouteContent { route:r.route, scope:r.scope,
                public_blockers:r.public_static_blockers_known, exposure_unknown:r.exposure_unknown,
                unknown_threats:r.unknown_current_threats, deferred:r.route_budget_deferred,
                units:r.units.iter().map(|u|(u.unit,u.complete_polyline.clone(),
                    u.physical_static_shapes.clone(),u.nominal_disclosed_threat_cost)).collect() });
        }
        if let Some(r) = supplied.refuge {
            if r.mission!=active.key() || r.roster_revision!=active.roster_revision
                || r.observed_at!=now { return Err(EvidenceRefusal::Stale); }
            if r.candidates.len()>64 { return Err(EvidenceRefusal::Bound); }
            expires=expires.min(r.evidence_expires);
            let mut r=r.clone(); r.observed_at=Tick(0); r.evidence_expires=Tick(0);
            extra.refuge=Some(r);
        }
        if let Some(r) = supplied.request {
            if r.withdrawing.len()>128 { return Err(EvidenceRefusal::Bound); }
            if r.mission!=active.key() || r.roster_revision!=active.roster_revision
                || r.observed_at!=now { return Err(EvidenceRefusal::Stale); }
            let mut withdrawing=r.withdrawing.clone(); withdrawing.sort();
            if withdrawing!=ids { return Err(EvidenceRefusal::Cohort); }
            if r.sites.len()>64 || r.sites.iter().any(|s|s.stations.len()>128) {
                return Err(EvidenceRefusal::Bound);
            }
            expires=expires.min(r.evidence_expires);
            let mut r=r.clone(); r.observed_at=Tick(0); r.evidence_expires=Tick(0);
            r.withdrawing=withdrawing; extra.request=Some(r);
        }
        extra.readiness=supplied.readiness.to_vec();
        extra.readiness.sort_by_key(|r|(r.unit,r.weapon));
        if !extra.readiness.windows(2).all(|w|(w[0].unit,w[0].weapon)<(w[1].unit,w[1].weapon)) {
            return Err(EvidenceRefusal::Invalid);
        }
        for r in &mut extra.readiness {
            if r.definition.len()>128 || r.weapon>=128 { return Err(EvidenceRefusal::Bound); }
            if r.observed_at!=now || snapshot.own(r.unit).is_none_or(|u|
                u.definition!=r.definition || u.health<=0.) { return Err(EvidenceRefusal::Stale); }
            expires=expires.min(r.expires); r.observed_at=Tick(0); r.expires=Tick(0);
        }
        if expires<=now { return Err(EvidenceRefusal::Stale); }
        let mut snapshot=snapshot.clone(); snapshot.tick=Tick(0);
        snapshot.units.sort_by_key(|u|u.id); snapshot.contacts.sort_by_key(|c|c.id);
        let mut report=report.clone(); report.tick=Tick(0); report.ticks_to_deadline=0;
        report.held.sort(); report.resumed_for_settlement.sort();
        report.escalations.sort_by_key(|e|format!("{e:?}"));
        Ok(Self { observed_at:now, expires, substance:Substance { original:original.clone(),
            active:active.clone(), cohort:cohort.to_vec(), snapshot, withdrawal:report, tactical_plan_observed:true, supplied:extra } })
    }
    pub fn observed_at(&self) -> Tick { self.observed_at }
    pub fn expires(&self) -> Tick { self.expires }
    pub fn original(&self) -> &MissionOrder { &self.substance.original }
    pub fn active(&self) -> &MissionOrder { &self.substance.active }
    pub fn cohort(&self) -> &[RescueUnitBinding] { &self.substance.cohort }
    /// Read-only actor-legal content. The normalized snapshot tick is not a new
    /// observation; callers must use `observed_at()` for freshness.
    pub fn legal_snapshot(&self) -> &ActorSnapshot { &self.substance.snapshot }
    pub fn withdrawal_report(&self) -> &OrderlyWithdrawalReport { &self.substance.withdrawal }
    /// Diagnostic binding only; mutation boundaries still compare full content.
    pub fn content_digest(&self) -> u64 {
        let bytes=serde_json::to_vec(&(&self.substance.original,&self.substance.active,
            &self.substance.snapshot,&self.substance.withdrawal)).unwrap_or_default();
        bytes.into_iter().fold(0xcbf29ce484222325,|h,b|(h ^ u64::from(b)).wrapping_mul(0x100000001b3))
    }
    pub fn same_substance(&self, other:&Self) -> bool { self.substance==other.substance }
    pub fn revalidate(&self, current:&Self, now:Tick) -> Result<(),EvidenceRefusal> {
        if current.observed_at!=now || now<self.observed_at || now>=self.expires || now>=current.expires {
            return Err(EvidenceRefusal::Stale);
        }
        if !self.same_substance(current) { return Err(EvidenceRefusal::Changed); }
        Ok(())
    }
    pub fn assessment(&self) -> LegalRescueAssessment {
        let prices=self.substance.cohort.iter().map(|b| {
            let own=self.substance.snapshot.own(b.unit)?;
            let price=self.substance.snapshot.profiles.get(&own.definition)?.cost;
            price.valid().then_some((b.unit,price))
        }).collect();
        LegalRescueAssessment { mission:self.substance.active.key(),
            roster_revision:self.substance.active.roster_revision,
            observed_at:self.observed_at, expires:self.expires, source_prices:prices,
            tactical_plan_observed:self.substance.tactical_plan_observed,
            continue_escape:Escape::Unknown, release_escape:Escape::Unknown,
            loss_risk:LossRisk::Unknown, loss_value:LossValue::Unknown }
    }
    /// Called only with the exact ledger-prepared ApplyRevision before mutation.
    pub fn expect_revision(&self, ticket:&EffectTicket, after:&MissionOrder)
        -> Result<ExpectedRescueRevision,EvidenceRefusal> {
        let before=&self.substance.active;
        let revision=before.revision.checked_add(1).ok_or(EvidenceRefusal::Revision)?;
        if ticket.authorization_id.0==0 || ticket.phase==EffectPhase::Release || ticket.release.is_some()
            || ticket.mission_before!=before.key() || ticket.mission_revision_after!=revision
            || ticket.roster_revision_before!=before.roster_revision
            || ticket.roster_revision_after!=before.roster_revision
            || !after.region.valid() || !after.region.contains(after.rally)
            || after.region.center.distance(before.region.center)+after.region.radius>before.region.radius+0.01
            || (ticket.phase==EffectPhase::Continue && (after.region!=before.region || after.rally!=before.rally))
        { return Err(EvidenceRefusal::Revision); }
        let mut allowed=before.clone(); allowed.revision=revision;
        allowed.region=after.region; allowed.rally=after.rally;
        for c in &mut allowed.constraints {
            if let HardConstraint::StayWithin {region}=c {
                if *region==before.region { *region=after.region; }
            }
        }
        if &allowed!=after || after.validate(self.observed_at).is_err() {
            return Err(EvidenceRefusal::Revision);
        }
        Ok(ExpectedRescueRevision {ticket:ticket.clone(),after:after.clone(),
            before:self.substance.clone(),observed_at:self.observed_at,expires:self.expires})
    }
    /// A receipt describes a committed effect; this helper grants no mission authority.
    /// Root must call only AFTER ledger commit_effect_checked returns Committed.
    pub fn advance_acknowledged(&mut self, expected:ExpectedRescueRevision, ack:&OrderAck)
        -> Result<(),EvidenceRefusal> {
        if expected.before!=self.substance || expected.observed_at!=self.observed_at || expected.expires!=self.expires
            || expected.ticket.mission_before!=self.substance.active.key()
            || ack.result!=AckResult::Accepted || ack.proposed!=expected.after.key()
            || ack.active_revision!=Some(expected.after.revision)
        { return Err(EvidenceRefusal::Revision); }
        let key=expected.after.key(); self.substance.active=expected.after;
        self.substance.withdrawal.mission=Some(key);
        if let Some(r)=&mut self.substance.supplied.refuge { r.mission=key; }
        if let Some(r)=&mut self.substance.supplied.request { r.mission=key; }
        Ok(())
    }
}

#[path = "rescue_obligation.rs"]
mod obligation;
pub use obligation::{OriginalRescueObligation, ObligationRefusal, SealedReplacementUnit};
