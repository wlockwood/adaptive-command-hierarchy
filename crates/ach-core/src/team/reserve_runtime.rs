//! `ReserveByDeliveryV1` runtime transaction (D4). Pure orchestration over the already-delivered D1 policy, D2
//! ledger and D3 geometry. Everything fallible is prepared and validated before anything is changed:
//! the staged roster/assignment/context batch, the ledger delta, the proposal identities. Only then are the
//! ledger delta and the infallible batch commit applied together.
//!
//! This module never emits a command for a unit it did not just verify as alive and active under the exact
//! receiver token, never fabricates an acknowledgment, and routes acknowledgments only by proposal identity.
use super::*;
use crate::team::reserve_delivery::*;
use crate::team::reserve_delivery_geometry::*;
use crate::team::reserve_delivery_types::*;
use std::collections::{BTreeMap, BTreeSet};

type EpisodeTag = (u64, u64, u64, MissionKey);
type AssemblyArrival = (Region, Option<Tick>);
type PlatoonGroups = BTreeMap<PlatoonId, (BTreeMap<SquadId, Vec<UnitId>>, BTreeMap<SquadId, ControllerId>)>;

/// Runtime-owned delivery state. `ledger` is the single source of truth for episodes.
pub(super) struct DeliveryRuntime {
    pub ledger: Ledger,
    /// Internal membership generation; separate from `MissionOrder.roster_revision`.
    pub generation: u64,
    pub next_batch: u64,
    /// Issued controls awaiting an acknowledgment, by exact proposal identity.
    pub inflight: BTreeMap<ProposalId, IssuedControl>,
    /// Controls issued on the previous tick, presented to the ledger in the next frame.
    pub issued_next: Vec<IssuedControl>,
    pub gated: BTreeSet<UnitId>,
    pub report: Option<ReserveDeliveryReport>,
    /// Last reported (outcome, cleanup) per episode so lifecycle changes become one decision event each.
    reported: BTreeMap<EpisodeTag, (DeliveryOutcome, CleanupState)>,
    ignored_feedback: u64,
    /// At most one failed or successful destination-search attempt per 60
    /// ticks per retained episode. Written only with the selected ledger delta.
    route_attempts: BTreeMap<EpisodeTag, Tick>,
    /// Captured authored assembly and its first own-observed arrival. This is
    /// separate from the ledger outcome partition and original live-join anchor.
    assemblies: BTreeMap<EpisodeTag, AssemblyArrival>,
    /// Validated explicit own-loss facts (ACH-1222). The only source that can turn an absent unit into `Destroyed`.
    pub own_losses: crate::own_lifecycle::OwnLossLedger,
    /// Wake admission when a free source first gains a known drive scalar.
    /// This is an observation event, independent of periodic Operations ticks.
    motion_ready: BTreeSet<UnitId>,
    /// Retry once after a planned replacement waits for an old batch's closure
    /// to commit. A preview cannot authorize admission against the old ledger.
    admission_after_closure: bool,
}
impl DeliveryRuntime {
    pub fn new() -> Self {
        Self {
            ledger: Ledger::default(),
            generation: 1,
            next_batch: 1,
            inflight: BTreeMap::new(),
            issued_next: vec![],
            gated: BTreeSet::new(),
            report: None,
            reported: BTreeMap::new(),
            ignored_feedback: 0,
            route_attempts: BTreeMap::new(),
            assemblies: BTreeMap::new(),
            own_losses: Default::default(),
            motion_ready: BTreeSet::new(),
            admission_after_closure: false,
        }
    }
}

fn fail(_: DeliveryError) -> CoreError {
    // A ledger/policy refusal inside the runtime step fails closed before any state is changed.
    CoreError::AuthorityViolation
}

fn episode_tag(key: EpisodeKey) -> (u64, u64, u64, MissionKey) {
    (
        key.unit.0,
        key.receiver_token.owner.0,
        key.receiver_token.epoch,
        key.mission,
    )
}

/// Mission facts for one live supplied-force platoon, built from the runtime's actual contexts.
struct MissionCtx {
    platoon: PlatoonId,
    binding: MissionBinding,
    order: MissionOrder,
    region: Region,
    objective: Region,
    target: Option<UnitId>,
}
/// Post-transfer view used only while staging an admission: added members, generation and new tokens.
#[derive(Default)]
struct Overlay {
    added: BTreeMap<PlatoonId, Vec<UnitId>>,
    generation: u64,
    tokens: BTreeMap<UnitId, OwnershipToken>,
}
struct StagedAdmission {
    batch: assignments::PreparedBatch,
    groups: PlatoonGroups,
    identities: ControllerIds,
    admissions: Vec<AdmittedEpisode>,
    overlay: Overlay,
    next_batch: u64,
}

fn snake(reason: impl std::fmt::Debug) -> String {
    let text = format!("{reason:?}");
    let mut out = String::new();
    for (index, ch) in text.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

impl TeamRuntime {
    /// Most recent compact actor delivery evidence; default legacy modes have
    /// no report. Adapters may copy it once into the final outcome.
    pub fn reserve_delivery_report(&self) -> Option<&ReserveDeliveryReport> {
        self.delivery.as_ref()?.report.as_ref()
    }
    pub(super) fn delivery_active(&self) -> bool {
        self.delivery.is_some()
    }

    /// True when the ledger already holds an episode for this unit, whatever its outcome.
    pub(super) fn delivery_retains(&self, unit: UnitId) -> bool {
        self.delivery.as_ref().is_some_and(|d| {
            d.ledger
                .records()
                .iter()
                .any(|r| r.admission.key.unit == unit)
        })
    }

    /// Pre-generation gate set: every unit with a delivery record that may not yet take part in ordinary
    /// receiver tactics (open, quarantined, cleanup pending, or joined but not yet on the next tick).
    pub(super) fn delivery_gated(&self, now: Tick) -> BTreeSet<UnitId> {
        let Some(delivery) = &self.delivery else {
            return BTreeSet::new();
        };
        delivery
            .ledger
            .records()
            .iter()
            .filter(|record| {
                !(record.outcome == DeliveryOutcome::Joined && record.tactical_eligible_at(now))
            })
            .map(|record| record.admission.key.unit)
            .collect()
    }

    /// Roster tokens as they stand BEFORE `synchronize_units` can remove a dead unit's entry.
    pub(super) fn delivery_pre_tokens(&self) -> BTreeMap<UnitId, OwnershipToken> {
        if self.delivery.is_none() {
            return BTreeMap::new();
        }
        self.roster
            .records()
            .into_iter()
            .map(|r| {
                (
                    r.unit,
                    OwnershipToken {
                        owner: r.owner,
                        epoch: r.epoch,
                    },
                )
            })
            .collect()
    }

    /// Route one command result by exact proposal identity. `None` means it is not a delivery control (or is
    /// a duplicate/late acknowledgment already consumed), so it can never ready another request.
    pub(super) fn delivery_route_result(
        &mut self,
        result: &CommandResult,
    ) -> Option<ControlFeedback> {
        let delivery = self.delivery.as_mut()?;
        delivery.inflight.remove(&result.proposal).map(|issued| ControlFeedback {
                issued,
                accepted: result.accepted,
            })
    }

    fn source_value(&self, s: &ActorSnapshot, unit: UnitId) -> Fact<f64> {
        let Some(own) = s.own(unit) else {
            // Original and already-joined members remain in assignment accounting.
            // Only a validated explicit loss of this full generational id can
            // establish zero current value; generic absence/reclaim stays unknown.
            if self
                .delivery
                .as_ref()
                .is_some_and(|delivery| delivery.own_losses.is_destroyed(unit))
            {
                return Fact::Known(0.0);
            }
            return Fact::unknown(vec![DeliveryReason::SourceValueUnknown]);
        };
        if own.health <= 0.0 {
            return Fact::Known(0.0);
        }
        let Some(profile) = s.profiles.get(&own.definition) else {
            return Fact::unknown(vec![DeliveryReason::SourceValueUnknown]);
        };
        if !profile.cost.valid()
            || !own.health.is_finite()
            || !own.max_health.is_finite()
            || own.max_health <= 0.0
            || own.health > own.max_health + 0.01
        {
            return Fact::unknown(vec![DeliveryReason::SourceValueInvalid]);
        }
        let value = (profile.cost.metal + profile.cost.energy / 60.0)
            * f64::from(own.health / own.max_health);
        if value.is_finite() {
            Fact::Known(value)
        } else {
            Fact::unknown(vec![DeliveryReason::SourceValueInvalid])
        }
    }

    fn mission_contexts(&self, s: &ActorSnapshot, overlay: &Overlay) -> Vec<MissionCtx> {
        let mut result = vec![];
        for (&id, context) in &self.contexts {
            let Some(order) = context.worker.mission() else {
                continue;
            };
            let kind = match context.spec.settings.mission {
                MissionKind::Defend => RecipientKind::Defend,
                MissionKind::Raid => RecipientKind::Raid,
                _ => continue,
            };
            let mut assigned: BTreeSet<UnitId> = self.assignments.members(Some(id));
            if let Some(added) = overlay.added.get(&id) {
                assigned.extend(added.iter().copied());
            }
            result.push(MissionCtx {
                platoon: id,
                binding: MissionBinding {
                    side: s.side,
                    recipient: id,
                    mission: order.key(),
                    roster_revision: order.roster_revision,
                    observed_at: s.tick,
                    assignment_generation: overlay.generation,
                    active: !context.worker.status().terminal(),
                    deadline: order.deadline,
                    expires: order.expires,
                    desired_value: context.spec.desired_combat_value,
                    assigned: assigned.into_iter().collect(),
                    kind,
                    priority: order.priority,
                },
                order: order.clone(),
                region: context.spec.settings.region,
                objective: context.spec.objective_region,
                target: context.spec.settings.target,
            });
        }
        result
    }

    /// Tactically eligible, alive, active members: the only units that define an observable anchor.
    fn eligible_members(
        &self,
        s: &ActorSnapshot,
        ctx: &MissionCtx,
        gated: &BTreeSet<UnitId>,
    ) -> Vec<UnitId> {
        ctx.binding
            .assigned
            .iter()
            .copied()
            .filter(|id| !gated.contains(id))
            .filter(|id| {
                s.own(*id)
                    .is_some_and(|u| u.active && u.health > 0.0 && u.role == UnitRole::Combat)
            })
            .collect()
    }

    /// Same V1 centroid / exact Defend target rule D3 uses.
    fn legacy_delivery_anchor(
        &self,
        s: &ActorSnapshot,
        ctx: &MissionCtx,
        eligible: &[UnitId],
    ) -> Option<Point2> {
        let mut sum = (0.0_f64, 0.0_f64, 0_u64);
        for id in eligible {
            if let Some(member) = s.own(*id).filter(|u| u.active && u.health > 0.0) {
                sum.0 += f64::from(member.position.x);
                sum.1 += f64::from(member.position.z);
                sum.2 += 1;
            }
        }
        if sum.2 > 0 {
            return Some(Point2 {
                x: (sum.0 / sum.2 as f64) as f32,
                z: (sum.1 / sum.2 as f64) as f32,
            });
        }
        if ctx.binding.kind == RecipientKind::Defend {
            return ctx
                .target
                .and_then(|id| s.own(id))
                .filter(|u| u.health > 0.0 && u.active)
                .map(|u| u.position);
        }
        None
    }

    fn spatial_anchor_observation(
        &self,
        snapshot: &ActorSnapshot,
        recipient: PlatoonId,
        member: UnitId,
        member_position: Point2,
        source_position: Point2,
    ) -> Option<SpatialAnchorObservation> {
        let token = self.roster.token(member)?;
        if self.assignments.assignment(member) != Some(Some(recipient))
            || self.assignments.controller_platoon(token.owner) != Some(Some(recipient))
        {
            return None;
        }
        Some(SpatialAnchorObservation {
            tick: snapshot.tick,
            member: OwnershipRecord {
                unit: member,
                owner: token.owner,
                epoch: token.epoch,
            },
            member_position,
            source_position,
        })
    }

    fn constraint_evidence(ctx: &MissionCtx) -> ConstraintEvidence {
        let mut reasons = vec![];
        if !ctx
            .order
            .deviations
            .contains(&PermittedDeviation::Reposition)
        {
            reasons.push(DeliveryReason::ConstraintUnknown);
        }
        for constraint in &ctx.order.constraints {
            match constraint {
                HardConstraint::StayWithin { region } => {
                    let covers = region.valid()
                        && region.center.distance(ctx.order.region.center)
                            + ctx.order.region.radius
                            <= region.radius + 0.01;
                    if !covers {
                        reasons.push(DeliveryReason::ConstraintUnknown);
                    }
                }
                HardConstraint::NoPursuit => (),
                // No parent authorization or preservation proof is available
                // here. Spending no resources is not such a proof.
                HardConstraint::Preserve { .. } | HardConstraint::WithinAuthorization { .. } => {
                    reasons.push(DeliveryReason::ConstraintUnknown);
                }
            }
        }
        ConstraintEvidence {
            validated: if reasons.is_empty() { Fact::Known(true) } else { Fact::unknown(reasons) },
            provenance: vec![
                "Reposition permitted; each StayWithin covers the whole mission region; every issued Move has target=None and pursuit=false; unsupported constraints refuse".into(),
            ],
        }
    }

    fn non_engagement_authority(
        s: &ActorSnapshot,
        ctx: &MissionCtx,
        unit: UnitId,
        token: OwnershipToken,
        guard_origin: Point2,
    ) -> Result<DeliveryAuthority, DeliveryError> {
        let own = s
            .own(unit)
            .ok_or(DeliveryError(DeliveryReason::OwnObservationUnavailable))?;
        s.profiles
            .get(&own.definition)
            .ok_or(DeliveryError(DeliveryReason::GuardUnknown))?;
        // Pending delivery has no combat engagement, held/scout job or station
        // lease. Derive its conservative non-engagement limits directly from
        // the current legal facts, without running the gated positioner.
        // combat_positioning.rs retains the exact Defend target's 256-unit cap
        // and threat exclusions for non-engaged members. An own weapon envelope
        // is not itself a firing station: this path imports no engagement,
        // target-sight, held/scout or fixed-station assignment. It serves only
        // free reserves and pre-generation-gated delivery episodes, with an
        // acknowledged native reset before target-free, nonpursuing movement.
        // Thus no own height-dependent firing band exists here. Actual such
        // guards still fail D3; enemy reach uncertainty is checked below.
        let mut minimum_ranges = vec![];
        for contact in &s.contacts {
            let enemy = s
                .profile_for_contact(contact)
                .ok_or(DeliveryError(DeliveryReason::GuardUnknown))?;
            if !contact.position.finite()
                || !contact.position_error.is_finite()
                || contact.position_error < 0.0
                || !enemy.range.is_finite()
                || enemy.range < 0.0
                || !enemy.damage.is_finite()
                || !enemy.combat.nominal_dps.is_finite()
            {
                return Err(DeliveryError(DeliveryReason::GuardUnknown));
            }
            if !contact.current() && !known_unarmed_static_ghost(contact, enemy) {
                return Err(DeliveryError(DeliveryReason::GuardUnknown));
            }
            if enemy.damage > 0.0 || enemy.combat.nominal_dps > 0.0 {
                if enemy.combat.range_envelope.is_some() || enemy.combat.primary_ballistic {
                    return Err(DeliveryError(DeliveryReason::GuardUnknown));
                }
                // More conservative than the positioner's chord-clipped
                // range+48 exclusion; the fixed admitted origin retains only
                // its existing recovery allowance, never fresh waypoint slack.
                let radius = enemy.range + 48.0 + contact.position_error;
                if !radius.is_finite() {
                    return Err(DeliveryError(DeliveryReason::GuardUnknown));
                }
                minimum_ranges.push((contact.position, radius));
            }
        }
        let asset_cap = if ctx.binding.kind == RecipientKind::Defend {
            let asset = ctx
                .target
                .and_then(|id| s.own(id))
                .filter(|asset| asset.active && asset.health > 0.0)
                .ok_or(DeliveryError(DeliveryReason::GuardUnknown))?;
            Some((asset.position, 256.0))
        } else {
            None
        };
        Ok(DeliveryAuthority {
            binding: ctx.binding.clone(),
            unit,
            token,
            guard_origin,
            guard: crate::terrain_route_guards::RouteMovementGuard {
                prequalified_transit: None,
                fixed: false,
                movement_limit: Some((ctx.order.region.center, ctx.order.region.radius)),
                forward_limit: None,
                maximum_distance: asset_cap,
                minimum_ranges,
                height_dependent_station: false,
            },
            mission_region: ctx.order.region,
            config_region: ctx.region,
            observed_at: s.tick,
            constraints_validated: Self::constraint_evidence(ctx),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn delivery_frame(
        &self,
        s: &ActorSnapshot,
        overlay: &Overlay,
        pre: &BTreeMap<UnitId, OwnershipToken>,
        feedback: &[ControlFeedback],
        issued: &[IssuedControl],
        admissions: &[AdmittedEpisode],
        final_observation: bool,
        gated: &BTreeSet<UnitId>,
    ) -> Result<(LedgerFrame, Vec<EpisodeKey>), CoreError> {
        let delivery = self.delivery.as_ref().ok_or(CoreError::Missing)?;
        let contexts = self.mission_contexts(s, overlay);
        let mut frame_gate = gated.clone();
        frame_gate.extend(admissions.iter().map(|episode| episode.key.unit));
        let mut route_attempts = vec![];
        let missions = contexts
            .iter()
            .map(|ctx| MissionValueObservation {
                binding: ctx.binding.clone(),
                member_values: ctx
                    .binding
                    .assigned
                    .iter()
                    .map(|id| (*id, self.source_value(s, *id)))
                    .collect(),
            })
            .collect();
        // Existing records, plus the episodes admitted by this very frame.
        let mut subjects: Vec<(EpisodeKey, Point2, PlatoonId, Option<Point2>)> = vec![];
        for record in delivery.ledger.records() {
            let wants = record.outcome == DeliveryOutcome::Open
                || matches!(
                    record.cleanup,
                    CleanupState::Required | CleanupState::Pending
                );
            if wants {
                subjects.push((
                    record.admission.key,
                    record.admission.guard_origin,
                    record.admission.binding.recipient,
                    None,
                ));
            }
        }
        for admission in admissions {
            subjects.push((
                admission.key,
                admission.guard_origin,
                admission.binding.recipient,
                Some(admission.initial_position),
            ));
        }
        let mut observations = vec![];
        for (key, guard_origin, recipient, _) in subjects {
            let ctx = contexts.iter().find(|c| c.platoon == recipient);
            let token = overlay
                .tokens
                .get(&key.unit)
                .copied()
                .or_else(|| pre.get(&key.unit).copied());
            let own = match s.own(key.unit) {
                Some(u) if u.health <= 0.0 => OwnDeliveryFact::Destroyed,
                Some(u) => OwnDeliveryFact::Alive {
                    position: u.position,
                    active: u.active,
                    observed_value: self.source_value(s, key.unit).known().copied(),
                },
                // Absence alone is unknown. Only an explicit, validated native destruction of exactly this
                // generational id is a loss; a reclaim, transfer or silent disappearance stays unavailable.
                None if delivery.own_losses.is_destroyed(key.unit) => OwnDeliveryFact::Destroyed,
                None => OwnDeliveryFact::Unavailable,
            };
            let mut observation = EpisodeObservation {
                key,
                current_token: token,
                binding: ctx.map(|c| c.binding.clone()),
                own,
                heading: s.own_kinematics.get(&key.unit).map(|m| m.heading),
                anchor: None,
                spatial_anchor: None,
                authority: Fact::unknown(vec![DeliveryReason::AuthorityUnknown]),
                step: None,
                requalification: None,
                step_blocker: None,
            };
            if let Some(ctx) = ctx {
                let eligible = self.eligible_members(s, ctx, &frame_gate);
                if self.config.allocation == AllocationPolicy::ReserveByDeliverySpatialV2 {
                    observation.spatial_anchor = s.own(key.unit).and_then(|unit| {
                        let (id, position) =
                            nearest_current_member(s, &eligible, key.unit, unit.position).ok()?;
                        self.spatial_anchor_observation(s, recipient, id, position, unit.position)
                    });
                    observation.anchor = observation
                        .spatial_anchor
                        .as_ref()
                        .map(|proof| proof.member_position);
                } else {
                    observation.anchor = self.legacy_delivery_anchor(s, ctx, &eligible);
                }
                let authority = match Self::non_engagement_authority(
                    s,
                    ctx,
                    key.unit,
                    key.receiver_token,
                    guard_origin,
                ) {
                    Ok(authority) => authority,
                    Err(DeliveryError(reason)) => {
                        observation.authority = Fact::unknown(vec![reason]);
                        observation.step_blocker = Some(reason);
                        observations.push(observation);
                        continue;
                    }
                };
                if let (
                    OwnDeliveryFact::Alive {
                        position,
                        active: true,
                        ..
                    },
                    Some(anchor),
                ) = (observation.own, observation.anchor)
                    && position.distance(anchor) > 128.0 {
                        let attempt_due = delivery
                            .route_attempts
                            .get(&episode_tag(key))
                            .is_none_or(|last| {
                                s.tick.0.checked_sub(last.0).is_some_and(|age| age >= 60)
                            });
                        if !final_observation
                            && attempt_due
                            && delivery.ledger.requalification_due(key, s.tick, anchor)
                        {
                            route_attempts.push(key);
                            let protected = (ctx.binding.kind == RecipientKind::Defend)
                                .then_some(ctx.target)
                                .flatten();
                            match self.qualify_delivery(&GeometryInput {
                                snapshot: s,
                                authority: &authority,
                                source_token: key.receiver_token,
                                eligible_members: &eligible,
                                protected_asset: protected,
                            }) {
                                Ok(qualified) => {
                                    observation.requalification = Some(qualified.candidate)
                                }
                                Err(DeliveryError(reason)) => {
                                    observation.step_blocker = Some(reason)
                                }
                            }
                        }
                        // The ledger will consume the replacement route in this
                        // very frame, so validate that route's exact next chord.
                        let destination = if let Some(candidate) = &observation.requalification {
                            let mut cursor = 0;
                            while cursor + 1 < candidate.waypoints.len()
                                && position.distance(candidate.waypoints[cursor]) <= 8.0
                            {
                                cursor += 1;
                            }
                            candidate.waypoints.get(cursor).copied()
                        } else {
                            delivery.ledger.next_destination(key, position)
                        };
                        if let Some(destination) = destination {
                            match validate_step(&CurrentStepInput {
                                snapshot: s,
                                authority: &authority,
                                expected_token: key.receiver_token,
                                destination,
                            }) {
                                Ok(step) => observation.step = Some(step),
                                Err(DeliveryError(reason)) => {
                                    observation.step_blocker = Some(reason)
                                }
                            }
                        }
                    }
                observation.authority = Fact::Known(authority);
            }
            observations.push(observation);
        }
        Ok((
            LedgerFrame {
                tick: s.tick,
                missions,
                observations,
                admissions: admissions.to_vec(),
                issued: issued.to_vec(),
                feedback: feedback.to_vec(),
                final_observation,
            },
            route_attempts,
        ))
    }

    /// Qualify every usable pair, retaining typed blockers when an entire
    /// recipient has no candidate so compact negatives remain diagnosable.
    fn delivery_candidates(
        &self,
        s: &ActorSnapshot,
        contexts: &[MissionCtx],
        demands: &[DemandView],
        gated: &BTreeSet<UnitId>,
    ) -> (Vec<QualifiedCandidate>, Vec<UnitId>, Vec<DeferredDemand>) {
        let reserve_owner = self.reserve_owner;
        let mut reserve = vec![];
        for id in self.assignments.members(None) {
            let Some(own) = s.own(id) else { continue };
            if own.active
                && own.health > 0.0
                && own.role == UnitRole::Combat
                && self
                    .roster
                    .token(id)
                    .is_some_and(|t| Some(t.owner) == reserve_owner)
                && !self.delivery.as_ref().is_some_and(|d| {
                    d.ledger
                        .records()
                        .iter()
                        .any(|r| r.admission.key.unit == id)
                })
            {
                reserve.push(id);
            }
        }
        let mut candidates = vec![];
        let mut blockers = vec![];
        for ctx in contexts.iter().filter(|c| c.binding.live()) {
            let Some(demand) = demands.iter().find(|d| d.binding == ctx.binding) else {
                continue;
            };
            if demand.batch_open || demand.paused {
                continue;
            }
            let eligible = self.eligible_members(s, ctx, gated);
            let mut reasons = vec![];
            for &unit in &reserve {
                let Some(token) = self.roster.token(unit) else {
                    continue;
                };
                let Some(own) = s.own(unit) else { continue };
                let authority =
                    match Self::non_engagement_authority(s, ctx, unit, token, own.position) {
                        Ok(authority) => authority,
                        Err(DeliveryError(reason)) => {
                            reasons.push(reason);
                            continue;
                        }
                    };
                let protected = (ctx.binding.kind == RecipientKind::Defend)
                    .then_some(ctx.target)
                    .flatten();
                match self.qualify_delivery(&GeometryInput {
                    snapshot: s,
                    authority: &authority,
                    source_token: token,
                    eligible_members: &eligible,
                    protected_asset: protected,
                }) {
                    Ok(q) => candidates.push(q.candidate),
                    Err(DeliveryError(reason)) => reasons.push(reason),
                }
            }
            if !reasons.is_empty() && !candidates.iter().any(|q| q.recipient == ctx.binding) {
                reasons.sort_unstable();
                reasons.dedup();
                blockers.push(DeferredDemand {
                    binding: ctx.binding.clone(),
                    reasons,
                });
            }
        }
        (candidates, reserve, blockers)
    }

    fn qualify_delivery(&self, input: &GeometryInput<'_>) -> Result<GeometryQualification,DeliveryError> {
        if self.config.allocation == AllocationPolicy::ReserveByDeliverySpatialV2 {
            qualify_spatial(input)
        } else {
            qualify(input)
        }
    }

    /// Stage a planned batch against the real runtime without changing anything. Every identity, revision,
    /// token, epoch, squad owner and binding is validated here.
    fn stage_admission(
        &self,
        s: &ActorSnapshot,
        plan: &AllocationPlan,
    ) -> Result<StagedAdmission, CoreError> {
        let delivery = self.delivery.as_ref().ok_or(CoreError::Missing)?;
        if plan.observed_at != s.tick || plan.side != s.side {
            return Err(CoreError::ConflictingRevision);
        }
        let generation = delivery
            .generation
            .checked_add(1)
            .ok_or(CoreError::InvalidInput)?;
        let mut identities = self.identities.clone();
        let mut groups: PlatoonGroups = BTreeMap::new();
        let mut requests = vec![];
        let mut new_bindings = vec![];
        let mut next_batch = delivery.next_batch;
        let mut planned: Vec<(BatchId, &PlannedBatch)> = vec![];
        for batch in &plan.batches {
            planned.push((BatchId(next_batch), batch));
            next_batch = next_batch.checked_add(1).ok_or(CoreError::InvalidInput)?;
        }
        let mut added: BTreeMap<PlatoonId, Vec<UnitId>> = BTreeMap::new();
        for (_, batch) in &planned {
            let platoon = batch.binding.recipient;
            let context = self.contexts.get(&platoon).ok_or(CoreError::Missing)?;
            let order = context.worker.mission().ok_or(CoreError::Missing)?;
            if batch.binding.assignment_generation != delivery.generation
                || batch.binding.mission != order.key()
                || batch.binding.roster_revision != order.roster_revision
                || batch.binding.observed_at != s.tick
                || context.worker.status().terminal()
                || s.tick >= order.deadline.min(order.expires)
                || batch.candidates.is_empty()
                || batch.candidates.len() > MAX_BATCH_UNITS
            {
                return Err(CoreError::ConflictingRevision);
            }
            for candidate in &batch.candidates {
                let own = s.own(candidate.unit).ok_or(CoreError::Missing)?;
                if !own.active || own.health <= 0.0 || own.role != UnitRole::Combat {
                    return Err(CoreError::AuthorityViolation);
                }
                let token = self
                    .roster
                    .token(candidate.unit)
                    .ok_or(CoreError::Missing)?;
                if token != candidate.source_token
                    || Some(token.owner) != self.reserve_owner
                    || candidate.recipient != batch.binding
                    || self.assignments.assignment(candidate.unit) != Some(None)
                    || delivery
                        .ledger
                        .records()
                        .iter()
                        .any(|r| r.admission.key.unit == candidate.unit)
                {
                    return Err(CoreError::NotOwner);
                }
                // Mirror PlatoonRuntime::receive on staged copies; the real context is not touched.
                let entry = groups
                    .entry(platoon)
                    .or_insert_with(|| (context.groups.clone(), context.owners.clone()));
                let size = context.spec.settings.initial_squad_size;
                let squad = match entry
                    .0
                    .iter()
                    .find(|(_, m)| m.len() < size)
                    .map(|(&id, _)| id)
                {
                    Some(id) => id,
                    None => {
                        let next = entry.0.keys().next_back().map_or(Ok(1), |id| {
                            id.0.checked_add(1).ok_or(CoreError::InvalidInput)
                        })?;
                        let squad = SquadId(next);
                        let owner = identities.allocate()?;
                        new_bindings.push((owner, platoon));
                        entry.0.insert(squad, vec![]);
                        entry.1.insert(squad, owner);
                        squad
                    }
                };
                entry
                    .0
                    .get_mut(&squad)
                    .ok_or(CoreError::Missing)?
                    .push(candidate.unit);
                let destination_owner = *entry.1.get(&squad).ok_or(CoreError::Missing)?;
                requests.push(assignments::BatchTransferRequest {
                    unit: candidate.unit,
                    expected: token,
                    destination: platoon,
                    destination_owner,
                });
                added.entry(platoon).or_default().push(candidate.unit);
            }
        }
        let prepared =
            self.assignments
                .prepare_batch(&self.roster, &requests, &new_bindings, s.tick)?;
        let overlay = Overlay {
            added,
            generation,
            tokens: requests
                .iter()
                .filter_map(|r| prepared.token(r.unit).map(|t| (r.unit, t)))
                .collect(),
        };
        let contexts = self.mission_contexts(s, &overlay);
        let mut admissions = vec![];
        for (batch_id, batch) in &planned {
            let post = contexts
                .iter()
                .find(|c| c.platoon == batch.binding.recipient)
                .ok_or(CoreError::Missing)?;
            for candidate in &batch.candidates {
                let token = overlay
                    .tokens
                    .get(&candidate.unit)
                    .copied()
                    .ok_or(CoreError::Missing)?;
                let own = s.own(candidate.unit).ok_or(CoreError::Missing)?;
                let spatial_anchor = if let Some(member) = candidate.anchor_member {
                    Some(
                        self.spatial_anchor_observation(
                            s,
                            post.binding.recipient,
                            member,
                            candidate.anchor,
                            own.position,
                        )
                        .ok_or(CoreError::AuthorityViolation)?,
                    )
                } else {
                    None
                };
                admissions.push(AdmittedEpisode {
                    key: EpisodeKey {
                        unit: candidate.unit,
                        receiver_token: token,
                        mission: batch.binding.mission,
                    },
                    batch: *batch_id,
                    binding: post.binding.clone(),
                    transferred_at: s.tick,
                    admitted_value: candidate.value,
                    rendezvous: candidate.rendezvous,
                    captured_anchor: candidate.anchor,
                    spatial_anchor,
                    waypoints: candidate.waypoints.clone(),
                    guard_origin: candidate.authority.guard_origin,
                    initial_position: own.position,
                });
            }
        }
        Ok(StagedAdmission {
            batch: prepared,
            groups,
            identities,
            admissions,
            overlay,
            next_batch,
        })
    }

    fn effect_command(
        &self,
        s: &ActorSnapshot,
        effect: &DeliveryEffect,
        id: ProposalId,
    ) -> Option<(CommandProposal, IssuedControl)> {
        let (key, token, valid_until, command, mission) = match effect {
            DeliveryEffect::Move {
                key,
                token,
                destination,
                valid_until,
            } => (
                *key,
                *token,
                *valid_until,
                CoreCommand::CombatIntent {
                    unit: key.episode.unit,
                    destination: Some(*destination),
                    target: None,
                    pursuit: false,
                },
                Some(key.episode.mission),
            ),
            DeliveryEffect::Cancel {
                key,
                token,
                valid_until,
            } => (
                *key,
                *token,
                *valid_until,
                CoreCommand::CancelOrders {
                    unit: key.episode.unit,
                },
                None,
            ),
            DeliveryEffect::ClearFire {
                key,
                token,
                valid_until,
            } => (
                *key,
                *token,
                *valid_until,
                CoreCommand::SetFireTarget {
                    unit: key.episode.unit,
                    target: None,
                },
                None,
            ),
        };
        // Actual emission needs a current alive, active, owned unit still under the exact episode token.
        s.own(key.episode.unit)
            .filter(|u| u.active && u.health > 0.0)?;
        let proposal = CommandProposal {
            id,
            owner: token.owner,
            epoch: token.epoch,
            mission,
            valid_until,
            command,
        };
        self.roster.authorize(&proposal).ok()?;
        Some((
            proposal,
            IssuedControl {
                key,
                proposal: id,
                token,
            },
        ))
    }

    /// One delivery interval step. Returns the commands to emit this tick. Fails closed before any change.
    pub(super) fn delivery_step(
        &mut self,
        s: &ActorSnapshot,
        pre: &BTreeMap<UnitId, OwnershipToken>,
        feedback: Vec<ControlFeedback>,
        final_observation: bool,
        operations: &mut Vec<DecisionEvent>,
    ) -> Result<Vec<CommandProposal>, CoreError> {
        let Some(delivery) = self.delivery.as_ref() else {
            return Ok(vec![]);
        };
        let issued = delivery.issued_next.clone();
        let gated_before = self.delivery_gated(s.tick);
        let base_overlay = Overlay {
            generation: delivery.generation,
            ..Default::default()
        };
        let (frame, mut route_attempts) = self.delivery_frame(
            s,
            &base_overlay,
            pre,
            &feedback,
            &issued,
            &[],
            final_observation,
            &gated_before,
        )?;
        let delta_a = delivery.ledger.prepare(&frame).map_err(fail)?;
        let mut chosen = delta_a;
        let contexts = self.mission_contexts(s, &base_overlay);
        let defenses: Vec<_> = contexts
            .iter()
            .filter(|c| c.binding.kind == RecipientKind::Defend && c.binding.live())
            .map(|c| ProtectedDefense {
                binding: c.binding.clone(),
                objective: c.objective,
            })
            .collect();
        // Protected H is independent of the free-reserve list. Re-observe it
        // every tick, so compact evidence never presents an older interval as
        // current knowledge. D1 still receives the full free-value view below.
        let reporting_holdback = match holdback_view(s, &defenses, &[]) {
            Ok(view) => view.protected_value,
            Err(DeliveryError(reason)) => Fact::unknown(vec![reason]),
        };
        let mut chosen_staged: Option<StagedAdmission> = None;
        let mut interval_note: Option<String> = None;
        let motion_ready: BTreeSet<_> = self
            .assignments
            .members(None)
            .into_iter()
            .filter(|id| startup_motion_known(s, *id))
            .collect();
        let motion_wake = motion_ready
            .difference(&delivery.motion_ready)
            .next()
            .is_some();
        let planning = !final_observation
            && (s.tick.0.is_multiple_of(self.config.operations_interval)
                || motion_wake
                || delivery.admission_after_closure);
        let mut deferred: Option<Vec<DeferredDemand>> = None;
        let mut admission_after_closure = false;
        if planning {
            // A's preview may close (including Join) an existing batch. B will
            // still prepare from the authoritative pre-A ledger, whose batch
            // exclusion must hold until A commits. Defer that recipient for
            // this transaction and wake admission on the following tick.
            let mut admission_demands = chosen.demands.clone();
            for demand in &mut admission_demands {
                if !demand.batch_open
                    && delivery.ledger.records().iter().any(|record| {
                        record.outcome == DeliveryOutcome::Open
                            && record.admission.binding.recipient == demand.binding.recipient
                            && record.admission.key.mission == demand.binding.mission
                    })
                {
                    demand.batch_open = true;
                    admission_after_closure = true;
                }
            }
            let contexts = self.mission_contexts(s, &base_overlay);
            let (candidates, reserve, blockers) =
                self.delivery_candidates(s, &contexts, &admission_demands, &gated_before);
            let defenses: Vec<_> = contexts
                .iter()
                .filter(|c| c.binding.kind == RecipientKind::Defend && c.binding.live())
                .map(|c| ProtectedDefense {
                    binding: c.binding.clone(),
                    objective: c.objective,
                })
                .collect();
            match holdback_view(s, &defenses, &reserve) {
                Err(DeliveryError(reason)) => interval_note = Some(snake(reason)),
                Ok(holdback) => match crate::team::reserve_policy::plan_batches(
                    &admission_demands,
                    &candidates,
                    &holdback,
                ) {
                    Err(DeliveryError(reason)) => interval_note = Some(snake(reason)),
                    Ok(mut plan) => {
                        for defer in &mut plan.deferred {
                            if defer.reasons.contains(&DeliveryReason::NoQualifiedRoute)
                                && let Some(blocker) =
                                    blockers.iter().find(|b| b.binding == defer.binding)
                                {
                                    defer.reasons.extend(blocker.reasons.iter().copied());
                                    defer.reasons.sort_unstable();
                                    defer.reasons.dedup();
                                }
                        }
                        deferred = Some(plan.deferred.clone());
                        if !plan.batches.is_empty() {
                            let staged = self.stage_admission(s, &plan)?;
                            let (frame_b, attempts_b) = self.delivery_frame(
                                s,
                                &staged.overlay,
                                pre,
                                &feedback,
                                &issued,
                                &staged.admissions,
                                false,
                                &gated_before,
                            )?;
                            let delta_b = self
                                .delivery
                                .as_ref()
                                .ok_or(CoreError::Missing)?
                                .ledger
                                .prepare(&frame_b)
                                .map_err(fail)?;
                            chosen = delta_b;
                            chosen_staged = Some(staged);
                            route_attempts = attempts_b;
                        }
                    }
                },
            }
        }
        if let Some(deferred) = &mut deferred {
            // D1 planned against the pre-admission view; the post-admission delta carries the new
            // membership generation. Re-key each deferral onto the same recipient/mission's current binding.
            for item in deferred.iter_mut() {
                let current = chosen
                    .demands
                    .iter()
                    .find(|d| {
                        d.binding.recipient == item.binding.recipient
                            && d.binding.mission == item.binding.mission
                    })
                    .ok_or(CoreError::ConflictingRevision)?;
                item.binding = current.binding.clone();
            }
            chosen.record_deferrals(deferred).map_err(fail)?;
        }
        let delivery = self.delivery.as_ref().ok_or(CoreError::Missing)?;
        delivery.ledger.validate_delta(&chosen).map_err(fail)?;
        // Stage proposal identities for every effect before anything is changed.
        let mut staged_proposals = self.proposals.clone();
        let mut ids = vec![];
        for _ in &chosen.effects {
            ids.push(staged_proposals.allocate()?);
        }
        // ---- commit point: ledger first (validated, cannot be stale), then the infallible batch swaps ----
        let effects = std::mem::take(&mut chosen.effects);
        let ignored = chosen.ignored_feedback;
        let summary = chosen.summary.clone();
        let ignored_feedback = delivery
            .ignored_feedback
            .checked_add(ignored)
            .ok_or(CoreError::InvalidInput)?;
        let demands = chosen.demands.clone();
        let admitted_count = chosen_staged.as_ref().map_or(0, |st| st.admissions.len()) as u64;
        let mut new_assemblies = vec![];
        if let Some(staged) = &chosen_staged {
            for admission in &staged.admissions {
                let context = self
                    .contexts
                    .get(&admission.binding.recipient)
                    .ok_or(CoreError::Missing)?;
                new_assemblies.push((episode_tag(admission.key), context.spec.assembly_region));
            }
        }
        let delivery = self.delivery.as_mut().ok_or(CoreError::Missing)?;
        delivery.ledger.commit(chosen).map_err(fail)?;
        delivery.motion_ready = motion_ready;
        delivery.admission_after_closure = admission_after_closure;
        delivery.ignored_feedback = ignored_feedback;
        for key in route_attempts {
            delivery.route_attempts.insert(episode_tag(key), s.tick);
        }
        for (tag, region) in new_assemblies {
            delivery.assemblies.insert(tag, (region, None));
        }
        if let Some(staged) = chosen_staged {
            delivery.generation = staged.overlay.generation;
            delivery.next_batch = staged.next_batch;
            self.assignments
                .commit_batch(staged.batch, &mut self.roster);
            self.identities = staged.identities;
            for (platoon, (groups, owners)) in staged.groups {
                if let Some(context) = self.contexts.get_mut(&platoon) {
                    context.groups = groups;
                    context.owners = owners;
                }
            }
        }
        self.proposals = staged_proposals;
        let mut commands = vec![];
        let mut issued_now = vec![];
        for (effect, id) in effects.iter().zip(ids) {
            if let Some((proposal, control)) = self.effect_command(s, effect, id) {
                commands.push(proposal);
                if control.key.purpose != ControlPurpose::Move {
                    issued_now.push(control);
                }
            }
        }
        let delivery = self.delivery.as_mut().ok_or(CoreError::Missing)?;
        delivery.issued_next = issued_now.clone();
        for control in issued_now {
            delivery.inflight.insert(control.proposal, control);
        }
        // At most the two parts of one pending barrier per episode remain.
        // Superseded, terminal and expired controls can never ready a later phase.
        delivery
            .inflight
            .retain(|_, control| delivery.ledger.control_pending(*control, s.tick));
        self.delivery_finish(
            s,
            &demands,
            &summary,
            &reporting_holdback,
            admitted_count,
            interval_note,
            operations,
        );
        Ok(commands)
    }

    #[expect(clippy::too_many_arguments, reason = "Publishes the complete delivery transaction outcome and its separately captured accounting facts.")]
    fn delivery_finish(
        &mut self,
        s: &ActorSnapshot,
        demands: &[DemandView],
        summary: &DeliverySummary,
        holdback: &Fact<f64>,
        admitted: u64,
        interval_note: Option<String>,
        operations: &mut Vec<DecisionEvent>,
    ) {
        let gated = self.delivery_gated(s.tick);
        let Some(delivery) = self.delivery.as_mut() else {
            return;
        };
        delivery.gated = gated.clone();
        for (tag, (region, arrived_at)) in &mut delivery.assemblies {
            if arrived_at.is_none()
                && s.own(UnitId(tag.0)).is_some_and(|unit| {
                    unit.active && unit.health > 0.0 && region.contains(unit.position)
                })
            {
                *arrived_at = Some(s.tick);
            }
        }
        let mut report = ReserveDeliveryReport {
            tick: s.tick,
            transfers: summary.transfers,
            counts: summary.counts,
            admitted_values: summary.admitted_values,
            pending_value: summary.pending_value,
            holdback_value: holdback.known().copied(),
            holdback_reasons: match holdback {
                Fact::Known(_) => vec![],
                Fact::Unknown(reasons) => reasons.iter().copied().map(snake).collect(),
            },
            // There is at most one assembly record per bounded ledger episode.
            assembly_arrived: delivery
                .assemblies
                .values()
                .filter(|(_, at)| at.is_some())
                .count() as u64,
            cleanup: [
                summary.cleanup_required,
                summary.cleanup_pending,
                summary.cleanup_complete_awaiting_parent,
                summary.cleanup_blocked,
                summary.cleanup_authority_lost,
            ],
            missions: demands
                .iter()
                .map(|d| ReserveDeliveryMission {
                    platoon: d.binding.recipient,
                    mission: d.binding.mission,
                    joined_value: d.joined_value.known().copied(),
                    pending_value: d.pending_value,
                    observed_gap: d.observed_gap.known().copied(),
                    effective_demand: d.effective_demand.known().copied(),
                    batch_open: d.batch_open,
                    paused: d.paused,
                })
                .collect(),
            episodes: vec![],
            defers: delivery
                .ledger
                .defer_records()
                .iter()
                .map(|d| ReserveDeliveryDefer {
                    platoon: d.recipient,
                    mission: d.mission,
                    reason: snake(d.reason),
                    first_tick: d.first_tick,
                    last_tick: d.last_tick,
                    observations: d.observations,
                    closed_at: d.closed_at,
                })
                .collect(),
            gated_units: gated.into_iter().collect(),
            admitted_this_tick: admitted,
            ignored_feedback: delivery.ignored_feedback,
            interval_note,
        };
        for record in delivery.ledger.records() {
            let key = record.admission.key;
            report.episodes.push(ReserveDeliveryEpisode {
                unit: key.unit,
                owner: key.receiver_token.owner,
                epoch: key.receiver_token.epoch,
                mission: key.mission,
                batch: record.admission.batch.0,
                outcome: snake(record.outcome),
                reason: record.reason.map(snake),
                terminal_context: record.terminal_context.iter().copied().map(snake).collect(),
                cleanup: snake(record.cleanup),
                admitted_value: record.admission.admitted_value,
                observed_value: record.observed_value,
                transferred_at: record.admission.transferred_at,
                reset_ready_at: record.reset_ready_at,
                destination_review_at: record.destination_review_at(),
                destination_revision: record.destination_revision(),
                replans: record.replans(),
                assembly_arrived_at: delivery
                    .assemblies
                    .get(&episode_tag(key))
                    .and_then(|(_, at)| *at),
                joined_at: record.joined_at,
                ended_at: record.ended_at,
                reset_ready: record.reset_ready,
                stopped: record.stopped,
                paused: record.paused,
                spatial_anchor: record.admission.spatial_anchor.as_ref().map(|qualification| {
                    SpatialAnchorAudit {
                        recipient: record.admission.binding.recipient,
                        rendezvous: record.admission.rendezvous,
                        qualification: qualification.clone(),
                        confirmation: record.joined_anchor_confirmation.clone(),
                    }
                }),
            });
            let tag = (
                key.unit.0,
                key.receiver_token.owner.0,
                key.receiver_token.epoch,
                key.mission,
            );
            let now = (record.outcome, record.cleanup);
            if delivery.reported.get(&tag) != Some(&now) {
                let first = !delivery.reported.contains_key(&tag);
                delivery.reported.insert(tag, now);
                operations.push(DecisionEvent {
                    tier: Tier::Operations,
                    event: if first {
                        "reserve_delivery_admitted".into()
                    } else {
                        format!("reserve_delivery_{}", snake(record.outcome))
                    },
                    mission: Some(key.mission),
                    unit: Some(key.unit),
                    detail: format!(
                        "epoch {} outcome {} cleanup {}{}",
                        key.receiver_token.epoch,
                        snake(record.outcome),
                        snake(record.cleanup),
                        record
                            .reason
                            .map_or(String::new(), |r| format!(" reason {}", snake(r)))
                    ),
                });
            }
        }
        delivery.report = Some(report);
    }
}
