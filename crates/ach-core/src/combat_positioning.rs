//! Stable platoon-wide firing and waiting stations from legal observations.
use crate::factory_release_witness::{
    BatchEntry, EligibilityFacts, IngressDecision, IngressWitness, IngressWitnessBatch, RouteFacts,
};
use crate::formation_slots::{
    SlotRequest, allocate_slots, allocate_slots_approach, allocate_slots_with_recovery,
};
use crate::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

mod flanks;
mod geometry;
mod maneuver;
mod observer;

use geometry::{direction, firing_geometry, supported_annulus_recovery};

type ManeuverContext = (
    MissionKey,
    UnitId,
    (u32, u32),
    BTreeMap<UnitId, (ControllerId, u64, Option<String>)>,
);

#[derive(Clone, Default)]
pub(crate) struct CombatPositioner {
    ingress_cohorts: BTreeMap<UnitId, crate::factory_release_ingress::IngressCohort>,
    /// Passive ACH-1223 capture: off by default, never read by control.
    witness_capture: bool,
    witness_roster: BTreeSet<UnitId>,
    witness_batch: Option<IngressWitnessBatch>,
    release_lanes: crate::factory_release_lanes::FactoryReleaseLanes,
    physical_travel_prediction: bool,
    approach_stations: bool,
    advance_line: bool,
    line_engaged: bool,
    surround_transit: bool,
    supported_station_recovery: bool,
    maintain_target_sight: bool,
    sight_witness: Option<SightWitness>,
    execution_cadence: u64,
    lanes: BTreeMap<UnitId, (f32, ControllerId, u64)>,
    stations: BTreeMap<UnitId, Station>,
    terrain_mode: TerrainPositioning,
    terrain_state: crate::terrain_positioning::TerrainState,
    mission: Option<MissionKey>,
    focus: Option<UnitId>,
    maneuver_mode: RaidManeuverAnchor,
    objective_group_role: bool,
    objective_role_signature: Option<Vec<u8>>,
    maneuver_flanks: BTreeMap<UnitId, (f32, usize)>,
    maneuver_context: Option<ManeuverContext>,
    flanks: BTreeMap<UnitId, (f32, usize)>,
    navigation_guards: BTreeMap<UnitId, crate::terrain_route_guards::RouteMovementGuard>,
    capture_navigation_guards: bool,
    /// Narrower formation authority; refreshed for the complete execution batch.
    assignment_limits: BTreeMap<UnitId, Region>,
    /// The contact each delegated Squad mover used for its preferred station this tick.
    delegated_formation: BTreeMap<UnitId, UnitId>,
}
#[derive(Clone)]
struct SightWitness {
    unit: UnitId,
    target: UnitId,
    owner: ControllerId,
    epoch: u64,
}
#[derive(Clone)]
struct Station {
    point: Point2,
    requested: Point2,
    stopped: bool,
    owner: ControllerId,
    epoch: u64,
}
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PositioningReport {
    pub phase: &'static str,
    pub focus: Option<UnitId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maneuver_anchor: Option<ManeuverAnchorReport>,
    pub minimum_spacing: f32,
    pub enemy_to_own_power: Option<f32>,
    pub blocked_units: Vec<UnitId>,
    pub objective_conflict: Option<&'static str>,
    pub stations: Vec<(UnitId, Point2)>,
    pub travel_waypoints: Vec<(UnitId, Point2)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub travel_holds: Vec<UnitId>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terrain_refuges: Vec<(UnitId, Point2)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terrain_choices: Vec<crate::terrain_station_capture::StationSelectionRecord>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub height_range_unknown: Vec<UnitId>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub release_ingress: Vec<ReleaseIngressRecord>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ManeuverAnchorReport {
    pub objective: Option<UnitId>,
    pub combat_focus: Option<UnitId>,
    pub applied: bool,
    pub reason: ManeuverAnchorReason,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ManeuverAnchorReason {
    UnsupportedScope,
    PrimaryNotCurrentExactLos,
    UnsupportedHeightEnvelope,
    UnsupportedTravelSteering,
    UnsupportedRequestEnvelope,
    IncompleteMovingGroup,
    UnsupportedAssignmentOrWitness,
    MissingTerrain,
    AlreadyCombatFocus,
    Prepared,
    PreparedObjectiveTempo,
    IncompatibleFullGroup,
}
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ReleaseIngressRecord {
    pub unit: UnitId,
    pub final_station: Point2,
    pub path: Vec<Point2>,
}

/// A roster member the positioner received no destination CombatIntent for.
/// The command kind is reported only when some proposal names the unit.
fn no_proposal_witness(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    proposals: &[CommandProposal],
    unit: UnitId,
) -> IngressWitness {
    let named = proposals.iter().find(|p| p.command.unit() == unit);
    IngressWitness {
        unit,
        role: snapshot.own(unit).map(|u| u.role),
        movement_class: snapshot.own_movement_classes.get(&unit).cloned(),
        owner: named.map(|p| p.owner),
        epoch: named.map(|p| p.epoch),
        mission: order.key(),
        tick: snapshot.tick,
        proposal: named.map(|p| p.id),
        unit_position: snapshot.own(unit).map(|u| u.position),
        parent_authority: crate::factory_release_witness::parent_authority(order, named),
        final_leash: order.target.and_then(|t| snapshot.own(t)).map(|a| Region {
            center: a.position,
            radius: 256.,
        }),
        source_lane_factory: None,
        eligibility: None,
        selected_final: None,
        decision: IngressDecision::NoProposal {
            command: named.map(|p| crate::factory_release_witness::command_kind(&p.command)),
        },
        route: None,
        unknown: vec!["source_lane_factory", "eligibility"],
    }
}

/// Current execution inputs shared by observer and objective selection.
struct PositioningBatch<'a, 'snapshot> {
    order: &'a MissionOrder,
    snapshot: &'snapshot ActorSnapshot,
    proposals: &'a [CommandProposal],
    movers: &'a [(&'snapshot OwnUnit, Point2, &'a CommandProposal)],
    main: &'a [&'a (&'snapshot OwnUnit, Point2, &'a CommandProposal)],
    engagement_units: &'a BTreeSet<UnitId>,
    held_units: &'a BTreeSet<UnitId>,
    authorized: &'a BTreeSet<UnitId>,
}

impl PositioningBatch<'_, '_> {
    fn exchanging(&self, c: &&Contact) -> bool {
        self.main.iter().any(|(u, _, _)| {
            u.position.distance(c.position)
                <= u.range.max(
                    self.snapshot
                        .profile_for_contact(c)
                        .map_or(0.0, |p| p.range),
                ) + 48.0
        })
    }
}

/// Combat facts already evaluated before observer or objective intervention.
struct CombatAssessment<'a> {
    focus: Option<&'a Contact>,
    allowed: bool,
    superior: bool,
    longest: f32,
    own_power: f32,
}

impl CombatPositioner {
    #[cfg(test)]
    pub(crate) fn maneuver_binding_for_test(&self) -> Option<(MissionKey, UnitId)> {
        self.maneuver_context.as_ref().map(|(m, t, _, _)| (*m, *t))
    }
    pub(crate) fn configure_objective_group_role(&mut self, enabled: bool) {
        if self.objective_group_role != enabled {
            self.maneuver_context = None;
            self.maneuver_flanks.clear();
            self.terrain_state.clear();
        }
        self.objective_group_role = enabled;
        if !enabled {
            self.objective_role_signature = None;
        }
    }
    pub(crate) fn configure_objective_role_signature(&mut self, signature: Option<Vec<u8>>) {
        if self.objective_role_signature != signature {
            self.maneuver_context = None;
            self.maneuver_flanks.clear();
            self.terrain_state.clear();
        }
        self.objective_role_signature = signature;
        if self.objective_group_role && self.objective_role_signature.is_none() {
            self.objective_group_role = false;
        }
    }
    #[cfg(test)]
    pub(crate) fn objective_role_signature_for_test(&self) -> Option<&[u8]> {
        self.objective_role_signature.as_deref()
    }
    pub(crate) fn configure_maneuver_anchor(&mut self, mode: RaidManeuverAnchor) {
        if self.maneuver_mode != mode {
            self.terrain_state.clear();
            self.maneuver_flanks.clear();
            self.maneuver_context = None;
            self.maneuver_mode = mode;
        }
    }

    pub(crate) fn set_factory_release_lanes(
        &mut self,
        lanes: crate::factory_release_lanes::FactoryReleaseLanes,
    ) {
        self.release_lanes = lanes;
    }
    pub(crate) fn set_assignment_limits(&mut self, limits: BTreeMap<UnitId, Region>) {
        self.assignment_limits = limits;
    }

    pub(crate) fn set_delegated_formation(&mut self, focuses: BTreeMap<UnitId, UnitId>) {
        self.delegated_formation = focuses;
    }

    /// Opt-in passive witnesses for the factory station/ingress decision. The
    /// roster only names units for which a missing proposal can be reported.
    pub(crate) fn configure_ingress_witnesses(&mut self, enabled: bool, roster: BTreeSet<UnitId>) {
        self.witness_capture = enabled;
        self.witness_roster = if enabled { roster } else { BTreeSet::new() };
        if !enabled {
            self.witness_batch = None;
        }
    }

    pub(crate) fn take_ingress_witnesses(&mut self) -> Option<IngressWitnessBatch> {
        self.witness_batch.take()
    }

    pub(crate) fn configure_navigation_guards(&mut self, enabled: bool) {
        self.capture_navigation_guards = enabled;
        if !enabled {
            self.navigation_guards.clear();
        }
    }

    pub(crate) fn navigation_guards(
        &self,
    ) -> &BTreeMap<UnitId, crate::terrain_route_guards::RouteMovementGuard> {
        &self.navigation_guards
    }

    pub(crate) fn configure_terrain_positioning(&mut self, mode: TerrainPositioning) {
        if self.terrain_mode != mode {
            self.stations.clear();
            self.terrain_state.clear();
            self.terrain_mode = mode;
        }
    }
    pub(crate) fn configure_terrain_choice(
        &mut self,
        choice: crate::terrain_station_capture::TerrainStationChoice,
    ) {
        if self.terrain_state.configure_choice(choice) {
            self.stations.clear();
        }
    }
    pub(crate) fn configure_target_sight(&mut self, enabled: bool) {
        if self.maintain_target_sight != enabled {
            self.stations.clear();
            self.sight_witness = None;
        }
        self.maintain_target_sight = enabled;
    }

    pub(crate) fn configure(&mut self, physical: bool, approach: bool, line: bool) {
        if self.physical_travel_prediction != physical
            || self.approach_stations != approach
            || self.advance_line != line
        {
            self.stations.clear();
            self.lanes.clear();
            self.line_engaged = false;
        }
        self.advance_line = line;
        self.physical_travel_prediction = physical;
        self.approach_stations = approach;
    }

    pub(crate) fn configure_station_recovery(&mut self, mode: StationRecovery) {
        let enabled = mode == StationRecovery::Supported;
        if enabled != self.supported_station_recovery {
            self.stations.clear();
        }
        self.supported_station_recovery = enabled;
    }

    /// Opt into separated surround transit. It never changes station state, so
    /// toggling it needs no reset.
    pub(crate) fn configure_surround_transit(
        &mut self,
        mode: SurroundTransit,
        execution_cadence: u64,
    ) {
        self.surround_transit = mode == SurroundTransit::Separated;
        self.execution_cadence = execution_cadence;
    }

    pub(crate) fn process(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        mut proposals: Vec<CommandProposal>,
        terminal: bool,
        engagement_units: &BTreeSet<UnitId>,
        held_units: &BTreeSet<UnitId>,
    ) -> (Vec<CommandProposal>, Option<PositioningReport>) {
        let delegated_formation = std::mem::take(&mut self.delegated_formation);
        self.set_factory_release_lanes(self.release_lanes.current(snapshot));
        self.navigation_guards.clear();
        self.witness_batch = None;
        if !order.deviations.contains(&PermittedDeviation::Reposition) {
            if self.witness_capture {
                self.witness_batch = Some(IngressWitnessBatch::new(
                    snapshot,
                    order,
                    BatchEntry::RepositionNotPermitted,
                    !self.release_lanes.lanes.is_empty(),
                    0,
                    &self.witness_roster,
                ));
            }
            self.ingress_cohorts.clear();
            self.stations.clear();
            self.terrain_state.clear();
            self.maneuver_context = None;
            self.maneuver_flanks.clear();
            self.sight_witness = None;
            return (proposals, None);
        }
        if self.mission != Some(order.key()) {
            self.maneuver_context = None;
            self.maneuver_flanks.clear();
            self.ingress_cohorts.clear();
            self.stations.clear();
            self.terrain_state.clear();
            self.lanes.clear();
            self.line_engaged = false;
            self.flanks.clear();
            self.focus = None;
            self.sight_witness = None;
            self.mission = Some(order.key());
        }
        let movers: Vec<_> = proposals
            .iter()
            .filter_map(|p| match p.command {
                CoreCommand::CombatIntent {
                    unit,
                    destination: Some(goal),
                    ..
                } if goal.finite() => snapshot
                    .own(unit)
                    .filter(|u| u.active && u.health > 0.0)
                    .map(|u| (u, goal, p)),
                _ => None,
            })
            .collect();
        if movers.is_empty() {
            if self.maneuver_mode.observes_objective() {
                self.maneuver_context = None;
                self.maneuver_flanks.clear();
                self.terrain_state.clear();
            }
            if self.witness_capture {
                let mut batch = IngressWitnessBatch::new(
                    snapshot,
                    order,
                    BatchEntry::NoMoverProposals,
                    !self.release_lanes.lanes.is_empty(),
                    0,
                    &self.witness_roster,
                );
                for unit in self.witness_roster.clone() {
                    batch.push(no_proposal_witness(snapshot, order, &proposals, unit));
                }
                self.witness_batch = Some(batch);
            }
            self.ingress_cohorts.clear();
            self.sight_witness = None;
            return (proposals, None);
        }
        self.stations
            .retain(|id, _| movers.iter().any(|(u, _, _)| u.id == *id));
        self.flanks
            .retain(|id, _| movers.iter().any(|(u, _, _)| u.id == *id));
        self.lanes
            .retain(|id, _| movers.iter().any(|(u, _, _)| u.id == *id));
        let mut xs: Vec<_> = movers.iter().map(|(u, _, _)| u.position.x).collect();
        let mut zs: Vec<_> = movers.iter().map(|(u, _, _)| u.position.z).collect();
        xs.sort_by(f32::total_cmp);
        zs.sort_by(f32::total_cmp);
        let center = Point2::new(xs[xs.len() / 2], zs[zs.len() / 2]);
        let longest = movers.iter().map(|(u, _, _)| u.range).fold(0.0, f32::max);
        let main: Vec<_> = movers
            .iter()
            .filter(|(u, _, _)| {
                engagement_units.contains(&u.id)
                    && u.position.distance(center) <= longest.max(320.0)
            })
            .collect();
        let allowed = !terminal
            && matches!(
                order.kind,
                MissionKind::Raid | MissionKind::Defend | MissionKind::Hold | MissionKind::Delay
            )
            && order
                .deviations
                .contains(&PermittedDeviation::ChangeFormation)
            && snapshot.tick < order.deadline.min(order.expires)
            && order.deviations.contains(&PermittedDeviation::Reposition);
        let eligible = |c: &&Contact| {
            c.position_error <= 64.0
                && order.region.contains(c.position)
                && snapshot
                    .profile_for_contact(c)
                    .is_some_and(|p| p.role == UnitRole::Combat && p.range > 0.0 && p.damage > 0.0)
        };
        let exchanging = |c: &&Contact| {
            main.iter().any(|(u, _, _)| {
                u.position.distance(c.position)
                    <= u.range
                        .max(snapshot.profile_for_contact(c).map_or(0.0, |p| p.range))
                        + 48.0
            })
        };
        let focus = if allowed {
            self.focus
                .and_then(|id| snapshot.current_contacts().find(|c| c.id == id))
                .filter(|c| eligible(c) && exchanging(c))
                .or_else(|| {
                    snapshot
                        .current_contacts()
                        .filter(eligible)
                        .filter(exchanging)
                        .min_by(|a, b| {
                            a.position
                                .distance(center)
                                .total_cmp(&b.position.distance(center))
                                .then_with(|| a.id.cmp(&b.id))
                        })
                })
                .or_else(|| {
                    order.target.and_then(|id| {
                        snapshot.current_contacts().find(|c| {
                            c.id == id
                                && c.position_error <= 64.0
                                && order.region.contains(c.position)
                                && exchanging(c)
                        })
                    })
                })
        } else {
            None
        };
        if self.focus != focus.map(|c| c.id) {
            self.focus = focus.map(|c| c.id);
            self.flanks.clear();
        }
        let own_power: f32 = movers
            .iter()
            .filter(|(u, _, _)| engagement_units.contains(&u.id))
            .map(|(u, _, _)| {
                snapshot
                    .profiles
                    .get(&u.definition)
                    .map_or(0.0, |p| (u.health * p.combat.nominal_dps).sqrt())
            })
            .sum();
        let enemy_power: f32 = focus.map_or(0.0, |focus| {
            snapshot
                .current_contacts()
                .filter(|c| c.position.distance(focus.position) <= longest.max(600.0))
                .filter_map(|c| {
                    snapshot
                        .profile_for_contact(c)
                        .filter(|p| p.role == UnitRole::Combat)
                        .map(|p| {
                            (p.health * c.health_fraction.unwrap_or(1.0) * p.combat.nominal_dps)
                                .sqrt()
                        })
                })
                .sum()
        });
        let ratio = (own_power > 0.0).then_some(enemy_power / own_power.max(0.001));
        let superior = ratio.is_some_and(|r| r > 2.0);
        let mut spacing = snapshot
            .current_contacts()
            .filter_map(|c| snapshot.profile_for_contact(c))
            .map(|p| p.combat.splash_radius * 2.0 + 36.0)
            .fold(96.0, f32::max)
            .min(192.0);
        // Never shrink already reserved stations on a small change in observations.
        if !spacing.is_finite() {
            spacing = 96.0;
        }
        let axis = focus.map_or((1.0, 0.0), |f| direction(f.position, order.rally));
        if let Some(f) = focus {
            // Seed the whole eligible cohort together. Unit-by-unit balancing
            // can swap an already balanced pair of natural flanks solely due
            // to proposal/UnitId order.
            let cohort = movers
                .iter()
                .filter_map(|(u, _, _)| {
                    let front_limited = snapshot
                        .profiles
                        .get(&u.definition)
                        .is_some_and(|p| p.combat.front_limited);
                    let distance = u.position.distance(f.position);
                    let useful_support =
                        front_limited && distance >= u.range * 0.55 && distance <= u.range * 0.94;
                    (engagement_units.contains(&u.id)
                        && !held_units.contains(&u.id)
                        && (superior || (!useful_support && u.range > 0.0)))
                        .then_some((u.id, u.position))
                })
                .collect();
            self.prepare_flanks(cohort, f.position, axis);
        }
        // Screen jobs deliberately have no assault membership, so focus=None
        // alone does not prove that staging is outside combat. Hand over on
        // any legal nearby armed/unknown contact or the mission target.
        let nearby_combat = self.advance_line
            && allowed
            && order.kind == MissionKind::Raid
            && snapshot.current_contacts().any(|contact| {
                contact.position_error <= 64.0
                    && order.region.contains(contact.position)
                    && (order.target == Some(contact.id)
                        || snapshot
                            .profile_for_contact(contact)
                            .is_none_or(|p| p.role == UnitRole::Combat))
                    && movers.iter().any(|(u, _, _)| {
                        u.position.distance(center) <= longest.max(1000.0)
                            && u.position.distance(contact.position)
                                <= u.range.max(
                                    snapshot
                                        .profile_for_contact(contact)
                                        .map_or(0.0, |p| p.range),
                                ) + 48.0
                                    + contact.position_error
                    })
            });
        if self.advance_line
            && allowed
            && order.kind == MissionKind::Raid
            && (focus.is_some() || nearby_combat)
        {
            self.line_engaged = true;
        }
        let line_staging =
            self.advance_line && allowed && order.kind == MissionKind::Raid && !self.line_engaged;
        if line_staging {
            // Outward bias keeps diagonal f32 projections on the legal side
            // of the allocator's strict f64 spacing predicate.
            let line_spacing = spacing + 0.02;
            let axis = direction(order.rally, order.region.center);
            let project = |p: Point2| {
                -(p.x - order.region.center.x) * axis.1 + (p.z - order.region.center.z) * axis.0
            };
            let mut cohort: Vec<_> = movers
                .iter()
                .filter(|(u, _, _)| {
                    u.role == UnitRole::Combat
                        && u.speed > 0.0
                        && !held_units.contains(&u.id)
                        && u.position.distance(center) <= longest.max(1000.0)
                })
                .map(|(u, _, p)| (u.id, project(u.position), p.owner, p.epoch))
                .collect();
            cohort.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
            self.lanes.retain(|id, (_, owner, epoch)| {
                cohort
                    .iter()
                    .any(|(u, _, o, e)| u == id && o == owner && e == epoch)
            });
            if self.lanes.is_empty() && !cohort.is_empty() {
                // A useful line is one reserved AoE spacing per member, not
                // the full width of a scattered deployment. Preserve order.
                let midpoint =
                    cohort.iter().map(|(_, v, _, _)| *v).sum::<f32>() / cohort.len() as f32;
                for (i, (id, _, owner, epoch)) in cohort.iter().enumerate() {
                    let lane =
                        midpoint + (i as f32 - (cohort.len() - 1) as f32 * 0.5) * line_spacing;
                    self.lanes.insert(*id, (lane, *owner, *epoch));
                }
            } else {
                for (id, observed, owner, epoch) in cohort {
                    if self.lanes.contains_key(&id) {
                        continue;
                    }
                    let mut candidates = vec![observed];
                    for i in 1..=self.lanes.len() + 1 {
                        candidates.push(observed + i as f32 * line_spacing);
                        candidates.push(observed - i as f32 * line_spacing);
                    }
                    if let Some(lane) = candidates.into_iter().find(|v| {
                        self.lanes
                            .values()
                            .all(|(old, _, _)| (*v - *old).abs() + 0.001 >= line_spacing)
                    }) {
                        self.lanes.insert(id, (lane, owner, epoch));
                    }
                }
            }
        }
        let mut requests = Vec::new();
        let mut requested = BTreeMap::new();
        // UnitExecutor already checked roster ownership. Keep the extra
        // recovery permission within current mission-bearing mover proposals.
        let authorized: BTreeSet<_> = movers
            .iter()
            .filter_map(|(unit, _, proposal)| {
                (proposal.mission == Some(order.key()) && snapshot.tick <= proposal.valid_until)
                    .then_some(unit.id)
            })
            .collect();
        let batch = PositioningBatch {
            order,
            snapshot,
            proposals: &proposals,
            movers: &movers,
            main: &main,
            engagement_units,
            held_units,
            authorized: &authorized,
        };
        let combat = CombatAssessment {
            focus,
            allowed,
            superior,
            longest,
            own_power,
        };
        let observer::SightSelection {
            sight_focus,
            witness_limit,
            mut sight_conflict,
        } = self.select_sight_witness(&batch, &combat);
        let range_context = crate::combat_range::CombatRangeContext::new(snapshot);
        for (u, raw, p) in &movers {
            // A zero current reach still needs an approach objective. Candidate
            // legality below uses its actual height even in that case.
            let planning_range = focus
                .and_then(|target| range_context.primary_reach_at(u, u.position, target))
                .filter(|reach| *reach > 0.)
                .unwrap_or(u.range);
            let facts = snapshot.profiles.get(&u.definition).map(|p| &p.combat);
            let radius = facts.map_or(16.0, |p| p.radius.max(8.0));
            let mut preferred = *raw;
            let mut minimum_firing_distance = 0.0;
            let mut exclusion_zones = Vec::new();
            if focus.is_none() || !engagement_units.contains(&u.id) || held_units.contains(&u.id) {
                exclusion_zones = snapshot
                    .current_contacts()
                    .filter_map(|c| {
                        snapshot
                            .profile_for_contact(c)
                            .filter(|p| p.role == UnitRole::Combat && p.range > 0.0)
                            .map(|p| {
                                (
                                    c.position,
                                    (f64::from(p.range + 48.0).min(
                                        crate::formation_slots::segment_distance(
                                            u.position, *raw, c.position,
                                        ),
                                    ) as f32
                                        - 1.0)
                                        .max(0.0),
                                )
                            })
                    })
                    .collect();
            }
            let movement_limit = if let Some(region) = self.assignment_limits.get(&u.id) {
                Some((region.center, region.radius))
            } else if order.kind == MissionKind::Withdraw && !terminal {
                match order.success {
                    SuccessCondition::Reach { region }
                        if raw.distance(region.center) <= region.radius + 12.0 =>
                    {
                        Some((region.center, region.radius))
                    }
                    _ => None,
                }
            } else if order.kind == MissionKind::Defend {
                order
                    .target
                    .and_then(|id| snapshot.own(id))
                    .map(|asset| (asset.position, 256.0))
            } else {
                None
            };
            let mut firing_limit = None;
            if let Some(f) =
                focus.filter(|_| engagement_units.contains(&u.id) && !held_units.contains(&u.id))
            {
                let distance = u.position.distance(f.position);
                let front_limited = facts.is_some_and(|p| p.front_limited);
                if superior {
                    // Every visible member of the stronger line is a hard exclusion,
                    // including when the preferred screen lies outside map/authority bounds.
                    exclusion_zones = snapshot
                        .current_contacts()
                        .filter(|c| c.position.distance(f.position) <= longest.max(600.0))
                        .filter_map(|c| {
                            snapshot
                                .profile_for_contact(c)
                                .filter(|p| p.role == UnitRole::Combat && p.range > 0.0)
                                .map(|p| (c.position, p.range * 1.08 + radius))
                        })
                        .collect();
                    // Form a separated screen on our side of a clearly stronger line.
                    let enemy_range = snapshot.profile_for_contact(f).map_or(longest, |p| p.range);
                    let stand = enemy_range.max(planning_range) * 1.08 + radius;
                    let (side, ordinal) = self.flank(u.id);
                    let offset = (ordinal as f32 + 0.5) * spacing * side;
                    preferred = Point2::new(
                        f.position.x + axis.0 * stand - axis.1 * offset,
                        f.position.z + axis.1 * stand + axis.0 * offset,
                    );
                } else {
                    let keep = front_limited
                        && distance >= planning_range * 0.55
                        && distance <= planning_range * 0.94;
                    let flank = if !keep && planning_range > 0. {
                        self.flank(u.id)
                    } else {
                        (1., 0)
                    };
                    if let Some((point, minimum, maximum)) = firing_geometry(
                        u,
                        f,
                        axis,
                        planning_range,
                        radius,
                        front_limited,
                        self.stations.get(&u.id).map(|s| s.point),
                        flank,
                    ) {
                        preferred = point;
                        if !keep
                            && delegated_formation.get(&u.id) == Some(&f.id)
                            && authorized.contains(&u.id)
                        {
                            let raw_reach = raw.distance(maximum.0);
                            if raw_reach.is_finite() && raw_reach > 0.01 {
                                // Keep the delegated bearing and depth where the
                                // existing firing envelope permits them. Leave
                                // room for coordinate rounding at the ring edges.
                                let (x, z) = direction(maximum.0, *raw);
                                let margin = 0.02_f32.min((maximum.1 - minimum) * 0.25);
                                let reach = raw_reach.clamp(minimum + margin, maximum.1 - margin);
                                preferred =
                                    Point2::new(maximum.0.x + x * reach, maximum.0.z + z * reach);
                            }
                        }
                        minimum_firing_distance = minimum;
                        firing_limit = Some(maximum);
                    }
                }
            }
            // Squad anchors are small rally shapes. On an advancing line,
            // retain each own member's observed lateral lane across plan
            // changes instead of crossing the force to form that shape.
            // Raw forward progress, combat geometry and all allocator guards
            // remain authoritative; detached/held units keep their jobs.
            if line_staging
                && allowed
                && order.kind == MissionKind::Raid
                && focus.is_none()
                && !held_units.contains(&u.id)
                && u.role == UnitRole::Combat
                && u.speed > 0.0
                && u.position.distance(center) <= longest.max(1000.0)
            {
                let forward = direction(order.rally, order.region.center);
                let lateral = (-forward.1, forward.0);
                let project = |p: Point2| {
                    (p.x - order.region.center.x) * lateral.0
                        + (p.z - order.region.center.z) * lateral.1
                };
                let lane =
                    self.lanes
                        .entry(u.id)
                        .or_insert((project(u.position), p.owner, p.epoch));
                if lane.1 != p.owner || lane.2 != p.epoch {
                    *lane = (project(u.position), p.owner, p.epoch);
                }
                let shift = lane.0 - project(preferred);
                // A line is a bounded adjustment to a staging anchor. Do not
                // erase a distinct off-axis job: reaching its forward plane
                // while retaining this lane would park short of the goal.
                let maximum_shift = spacing * self.lanes.len().max(1) as f32;
                let candidate = Point2::new(
                    preferred.x + lateral.0 * shift,
                    preferred.z + lateral.1 * shift,
                );
                if shift.abs() <= maximum_shift && candidate.finite() {
                    preferred = candidate;
                }
            }
            if let Some((_, target, maximum)) = witness_limit.filter(|(id, _, _)| *id == u.id) {
                minimum_firing_distance = minimum_firing_distance
                    .max(planning_range * 0.75)
                    .max(radius + 24.0);
                let search_only = sight_focus.is_some_and(|f| {
                    !f.current() || focus.is_none_or(|current| current.id != f.id)
                });
                if focus
                    .is_some_and(|current| sight_focus.is_some_and(|asset| current.id != asset.id))
                {
                    // Retaining an observer does not permit a closer approach
                    // to the current combat focus than its ordinary standoff.
                    if let Some(current) = focus {
                        exclusion_zones.push((
                            current.position,
                            minimum_firing_distance.min(u.position.distance(current.position)),
                        ));
                    }
                }
                let (bearing, reach) = if search_only {
                    // Reuse a legal physical station when LOS drops; otherwise
                    // approach radially from this unit, without allocating a
                    // platoon flank or changing any peer's parent destination.
                    let previous = self.stations.get(&u.id).map(|s| s.point).filter(|p| {
                        p.distance(target) >= minimum_firing_distance
                            && p.distance(target) <= maximum
                    });
                    let point = previous.unwrap_or(u.position);
                    exclusion_zones.push((target, minimum_firing_distance));
                    (
                        direction(target, point),
                        previous.map_or(maximum - 0.02, |p| p.distance(target)),
                    )
                } else {
                    (
                        direction(target, preferred),
                        preferred
                            .distance(target)
                            .clamp(minimum_firing_distance, maximum - 0.02),
                    )
                };
                preferred = Point2::new(target.x + bearing.0 * reach, target.z + bearing.1 * reach);
                firing_limit = Some((target, maximum));
            }
            requested.insert(u.id, preferred);
            if let Some(old) = self.stations.get(&u.id).filter(|old| {
                old.owner == p.owner
                    && old.epoch == p.epoch
                    && old.requested.distance(preferred) < 12.0
                    // Only quiet eligible owners revalidate a cached station.
                    // Lane birth/removal must not erase unrelated combat leases.
                    && (self.release_lanes.lanes.is_empty()
                        || !(allowed && focus.is_none() && matches!(order.kind,MissionKind::Hold|MissionKind::Defend)
                            && !held_units.contains(&u.id) && u.role==UnitRole::Combat
                            && matches!(p.command,CoreCommand::CombatIntent {target:None,pursuit:false,..}))
                        || self.release_lanes.allows_escape(u.position,old.point,radius))
                    && firing_limit.is_none_or(|(f, r)| {
                        old.point.distance(f) <= r
                            && old.point.distance(f) >= minimum_firing_distance
                    })
                    && exclusion_zones
                        .iter()
                        .all(|(c, d)| old.point.distance(*c) >= *d)
            }) {
                preferred = old.point;
            }
            requests.push(SlotRequest {
                unit: u.id,
                preferred,
                radius,
                boundary_margin: radius.max(32.0),
                firing_limit,
                minimum_firing_distance,
                exclusion_zones,
                movement_limit,
                path_start: Some(u.position),
                fixed: false,
                forward_limit: held_units
                    .contains(&u.id)
                    .then_some((u.position, order.region.center)),
                allow_annulus_recovery: self.supported_station_recovery
                    && supported_annulus_recovery(
                        u.id,
                        focus.map(|contact| contact.id),
                        snapshot,
                        engagement_units,
                        held_units,
                        &authorized,
                    ),
            });
        }
        // Cancels from navigation/arrival are stationary reservations. Never
        // allocate another unit into a latched survivor or a paced wait.
        for u in snapshot
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.0 && !requests.iter().any(|r| r.unit == u.id))
            .collect::<Vec<_>>()
        {
            let radius = snapshot
                .profiles
                .get(&u.definition)
                .map_or(16.0, |p| p.combat.radius.max(8.0));
            requests.push(SlotRequest {
                unit: u.id,
                preferred: u.position,
                radius,
                boundary_margin: radius.max(32.0),
                firing_limit: None,
                minimum_firing_distance: 0.0,
                exclusion_zones: vec![],
                movement_limit: None,
                path_start: None,
                fixed: true,
                forward_limit: None,
                allow_annulus_recovery: false,
            });
        }
        let maneuver::ManeuverPreparation {
            mut maneuver_anchor,
            primary,
            maneuver_legacy,
            maneuver_requested,
        } = self.prepare_maneuver(
            &batch,
            &combat,
            &range_context,
            witness_limit,
            &mut requests,
            &mut requested,
        );
        let force_ordinary = maneuver_anchor.as_ref().is_some_and(|r| {
            primary.is_none() && r.reason != ManeuverAnchorReason::AlreadyCombatFocus
        });
        let preference_enabled = !self.terrain_mode.is_off() && !force_ordinary;
        let terrain_focus=primary.or(focus).or_else(|| {
            if order.kind!=MissionKind::Raid {return None;}
            let target=order.target?;
            if !matches!(order.success,SuccessCondition::Destroy {target:requested} if requested==target) {return None;}
            snapshot.current_contacts().find(|c|c.id==target&&c.position_error<=64.0&&order.region.contains(c.position))
        });
        let mut terrain_pass =
            if (preference_enabled || primary.is_some()) && allowed && terrain_focus.is_some() {
                snapshot.known_terrain.as_deref().and_then(|terrain| {
                    crate::terrain_positioning::TerrainPass::for_mode(terrain, self.terrain_mode)
                })
            } else {
                None
            };
        let maneuver_compatibility = maneuver_legacy.as_ref().map(|legacy| {
            legacy
                .iter()
                .filter(|r| !r.fixed)
                .map(|r| {
                    (
                        r.unit,
                        if self.objective_group_role {
                            crate::terrain_positioning::SecondaryCompatibility::objective_safety(
                                r,
                                focus.expect("ordinary F").position,
                                order.kind == MissionKind::Raid,
                            )
                            .expect("complete checked objective role safety")
                        } else {
                            crate::terrain_positioning::SecondaryCompatibility::new(
                                r,
                                self.maneuver_mode,
                            )
                        },
                    )
                })
                .collect::<BTreeMap<_, _>>()
        });
        if let (Some(pass), Some(secondary)) =
            (terrain_pass.as_mut(), maneuver_compatibility.as_ref())
        {
            pass.conjoin_requests(secondary);
        }
        if terrain_pass.is_none() && self.terrain_state.choice_enabled() {
            self.terrain_state.clear();
        }
        // Height-dependent reach is not a circle. Use a conservative circle
        // only to bound search, then recheck every actual displaced candidate.
        let mut height_rules = BTreeMap::new();
        let mut height_range_unknown = vec![];
        for request in &mut requests {
            let Some(own) = snapshot.own(request.unit).filter(|own| {
                snapshot
                    .profiles
                    .get(&own.definition)
                    .is_some_and(|profile| profile.combat.range_envelope.is_some())
            }) else {
                continue;
            };
            let Some((center, _)) = request.firing_limit else {
                continue;
            };
            let target = if witness_limit.is_some_and(|(id, _, _)| id == own.id) {
                sight_focus.filter(|contact| contact.position == center)
            } else {
                focus.filter(|contact| contact.position == center)
            };
            let Some(target) = target else {
                height_range_unknown.push(own.id);
                continue;
            };
            let Some(bound) = range_context.maximum_primary_reach(own, target) else {
                // Preserve the nominal heuristic when enabled facts are unknown;
                // disclose it, and leave the native firing gate authoritative.
                height_range_unknown.push(own.id);
                continue;
            };
            let inner_band = request.minimum_firing_distance > 0.;
            let mut outer = (bound * 0.98 - target.position_error).max(0.);
            if let Some((_, _, sight_cap)) = witness_limit.filter(|(id, _, _)| *id == own.id) {
                outer = outer.min(sight_cap);
            }
            request.firing_limit = Some((center, outer));
            request.minimum_firing_distance = if inner_band { request.radius + 24. } else { 0. };
            // The height predicate can carve a narrow, asymmetric part out of
            // this bounding annulus. Use the existing bounded interior probes
            // after ordinary allocation, without displacing placed peers.
            request.allow_annulus_recovery = true;
            height_rules.insert(own.id, (target, inner_band));
        }
        let approach = self.approach_stations;
        let lane_guard = (!self.release_lanes.lanes.is_empty()).then(|| {
            crate::factory_release_lanes::QuietStationGuard::new(snapshot, &self.release_lanes)
        });
        // Only existing quiet owner proposals may change their station. This
        // never turns an engaged, scout, held or fixed peer into a utility mover.
        let lane_units: BTreeSet<_> = movers
            .iter()
            .filter(|(u, _, p)| {
                allowed
                    && focus.is_none()
                    && matches!(order.kind, MissionKind::Hold | MissionKind::Defend)
                    && !held_units.contains(&u.id)
                    && u.role == UnitRole::Combat
                    && matches!(
                        p.command,
                        CoreCommand::CombatIntent {
                            target: None,
                            pursuit: false,
                            ..
                        }
                    )
            })
            .map(|(u, _, _)| u.id)
            .collect();
        // Retain phase/ownership only, never a cached path or transit proof.
        // A unit must complete ingress after its first vertex clears the lane.
        self.ingress_cohorts.retain(|unit, cohort| {
            lane_units.contains(unit)
                && !self.assignment_limits.contains_key(unit)
                && movers
                    .iter()
                    .any(|(u, _, p)| u.id == *unit && cohort.matches(snapshot, order, p))
        });
        let continuing: BTreeSet<UnitId> = if self.witness_capture {
            self.ingress_cohorts.keys().copied().collect()
        } else {
            BTreeSet::new()
        };
        let cohort_full = self.ingress_cohorts.len() >= 128;
        let ingress_units: BTreeSet<_> = movers
            .iter()
            .filter(|(u, _, p)| {
                lane_units.contains(&u.id)
                    && !self.assignment_limits.contains_key(&u.id)
                    && (self.ingress_cohorts.contains_key(&u.id)
                        || (self.ingress_cohorts.len() < 128
                            && crate::factory_release_ingress::eligible(
                                snapshot,
                                &self.release_lanes,
                                order,
                                p,
                            )
                            .is_some()))
            })
            .map(|(u, _, _)| u.id)
            .take(128)
            .collect();
        let allocate = |requests: &[SlotRequest], region, map_size, spacing| {
            if height_rules.is_empty()
                && self.release_lanes.lanes.is_empty()
                && maneuver_legacy.is_none()
            {
                return if approach {
                    allocate_slots_approach(requests, region, map_size, spacing)
                } else {
                    allocate_slots(requests, region, map_size, spacing)
                };
            }
            allocate_slots_with_recovery(
                requests,
                region,
                map_size,
                spacing,
                approach,
                |request, point| {
                    if !request.fixed
                        && maneuver_compatibility
                            .as_ref()
                            .and_then(|rs| rs.get(&request.unit))
                            .is_some_and(|secondary| {
                                !secondary.allows_endpoint(point, order.region, snapshot.map_size)
                            })
                    {
                        return false;
                    }
                    if !request.fixed && lane_units.contains(&request.unit) {
                        let Some(own) = snapshot.own(request.unit) else {
                            return false;
                        };
                        // Unknown source radius is not proof of a clear lane.
                        let Some(radius) = snapshot
                            .profiles
                            .get(&own.definition)
                            .map(|p| p.combat.radius)
                            .filter(|r| r.is_finite() && *r > 0.)
                        else {
                            return false;
                        };
                        if ingress_units.contains(&request.unit) {
                            // This is only a FINAL station candidate. A complete
                            // body/terrain/threat-cleared route is mandatory
                            // after selection, before emitting any transit leg.
                            if !self.release_lanes.allows_station(point, radius) {
                                return false;
                            }
                        } else if !self
                            .release_lanes
                            .allows_escape(own.position, point, radius)
                        {
                            return false;
                        }
                        if !ingress_units.contains(&request.unit)
                            && requested.get(&request.unit).is_some_and(|raw| {
                                !self.release_lanes.allows_escape(own.position, *raw, radius)
                            })
                            && !lane_guard
                                .as_ref()
                                .is_some_and(|guard| guard.allows(request.unit, point))
                        {
                            return false;
                        }
                    }
                    let Some(&(target, inner_band)) = height_rules.get(&request.unit) else {
                        return true;
                    };
                    let Some(own) = snapshot.own(request.unit) else {
                        return false;
                    };
                    let Some(reach) = range_context.primary_reach_at(own, point, target) else {
                        return false;
                    };
                    let distance = point.distance(target.position);
                    distance + target.position_error <= reach * 0.98
                        && (!inner_band
                            || distance >= (reach * 0.75).max(request.minimum_firing_distance))
                },
                &ingress_units,
            )
        };
        let previous_terrain: BTreeSet<_> = requests
            .iter()
            .filter(|r| self.terrain_state.contains(r.unit))
            .map(|r| r.unit)
            .collect();
        let original_requests = terrain_pass
            .as_ref()
            .filter(|_| preference_enabled)
            .map(|_| {
                let mut originals = requests.clone();
                for r in &mut originals {
                    if self.terrain_state.contains(r.unit)
                        && let Some(point) = requested.get(&r.unit)
                    {
                        r.preferred = *point;
                    }
                }
                originals
            });
        // Establish an untouched ordinary fallback before trying terrain. This
        // prevents one hill-seeking unit from cancelling a peer's native job.
        let baseline_allocation = original_requests
            .as_ref()
            .map(|rs| allocate(rs, order.region, snapshot.map_size, spacing));
        if self.terrain_mode == TerrainPositioning::TacticalHighGround
            && let Some(originals) = &original_requests
        {
            requests = originals.clone();
        }
        let mut terrain_refuges = if let (true, Some(pass), Some(focus)) =
            (preference_enabled, terrain_pass.as_mut(), terrain_focus)
        {
            let tokens = movers
                .iter()
                .map(|(u, _, p)| (u.id, (p.owner, p.epoch)))
                .collect();
            self.terrain_state.prefer_with_baselines(
                pass,
                snapshot,
                order,
                focus,
                &mut requests,
                &tokens,
                engagement_units,
                held_units,
                original_requests.as_deref(),
            )
        } else {
            BTreeMap::new()
        };
        for r in &mut requests {
            if previous_terrain.contains(&r.unit)
                && !terrain_refuges.contains_key(&r.unit)
                && let Some(original) = original_requests
                    .as_ref()
                    .and_then(|rs| rs.iter().find(|original| original.unit == r.unit))
            {
                *r = original.clone();
            }
        }
        let mut allocation = allocate(&requests, order.region, snapshot.map_size, spacing);
        if !terrain_refuges.is_empty() {
            let baseline = baseline_allocation.as_ref().expect("terrain baseline");
            let rejected = terrain_refuges.iter().any(|(id, point)| {
                allocation
                    .positions
                    .get(id)
                    .is_none_or(|actual| actual.distance(*point) > 0.01)
            });
            let invalid = if let Some(pass) = terrain_pass.as_mut() {
                requests.iter().filter(|r| !r.fixed).any(|r| {
                    let changed =
                        allocation.positions.get(&r.unit) != baseline.positions.get(&r.unit);
                    if !changed && !terrain_refuges.contains_key(&r.unit) {
                        return false;
                    }
                    let (Some(unit), Some(class), Some(&point)) = (
                        snapshot.own(r.unit),
                        snapshot.own_movement_classes.get(&r.unit),
                        allocation.positions.get(&r.unit),
                    ) else {
                        return true;
                    };
                    !pass.reachable(r, class, unit.position, point)
                })
            } else {
                true
            };
            if rejected || invalid {
                for id in terrain_refuges.keys().copied() {
                    self.terrain_state.forget(id);
                }
                terrain_refuges.clear();
                requests = original_requests.expect("terrain originals");
                allocation = baseline_allocation.expect("terrain fallback");
            }
        }
        if let Some(legacy) = &maneuver_legacy {
            let mut complete = true;
            for r in requests.iter().filter(|r| !r.fixed) {
                // Requests preserve IDs from movers, which were resolved through
                // this immutable snapshot before any formation rewrite.
                let own = snapshot.own(r.unit).expect("mover");
                let maximum = (own.speed * 8.).min(384.).min(
                    own.speed
                        * order
                            .deadline
                            .min(order.expires)
                            .0
                            .saturating_sub(snapshot.tick.0) as f32
                        / 30.,
                );
                let certified = (|| {
                    let point = *allocation.positions.get(&r.unit)?;
                    if !crate::terrain_positioning::geometry_legal(
                        r,
                        point,
                        order.region,
                        snapshot.map_size,
                    ) {
                        return None;
                    }
                    let class = snapshot.own_movement_classes.get(&r.unit)?;
                    let path = terrain_pass.as_mut()?.certified_path(
                        r,
                        class,
                        own.position,
                        point,
                        f64::from(maximum),
                    )?;
                    if !crate::terrain_route_guards::RouteMovementGuard::from_slot_request(
                        r, snapshot,
                    )
                    .allows_path(own.position, &path)
                    {
                        return None;
                    }
                    if !order.constraints.iter().all(|c| match c {
                        HardConstraint::StayWithin { region } => {
                            path.iter().all(|p| region.contains(*p))
                        }
                        HardConstraint::NoPursuit => true,
                        _ => false,
                    }) {
                        return None;
                    }
                    if crate::terrain_choice_facts::measure_path_shapes(
                        snapshot, r.unit, r.radius, &path,
                    )
                    .admission_clear()
                        != Some(true)
                    {
                        return None;
                    }
                    let moving: BTreeSet<_> = movers.iter().map(|(u, _, _)| u.id).collect();
                    let mut foreign = vec![];
                    for body in snapshot
                        .units
                        .iter()
                        .filter(|u| u.health > 0. && !moving.contains(&u.id))
                    {
                        let radius = snapshot.profiles.get(&body.definition)?.combat.radius;
                        if !radius.is_finite() || radius <= 0. {
                            return None;
                        }
                        foreign.push(crate::static_footprint::CircleBody {
                            center: body.position,
                            radius,
                        });
                    }
                    if crate::static_footprint::evaluate_path(
                        &path,
                        r.radius,
                        &[],
                        &foreign,
                        None,
                        0,
                        0,
                    )
                    .admission_clear()
                        != Some(true)
                    {
                        return None;
                    }
                    Some(())
                })()
                .is_some();
                if !certified {
                    complete = false;
                    break;
                }
            }
            if complete {
                if let Some(report) = maneuver_anchor.as_mut() {
                    report.applied = true;
                }
            } else {
                requests = legacy.clone();
                requested = maneuver_requested.clone().expect("legacy requests");
                allocation = if approach {
                    allocate_slots_approach(&requests, order.region, snapshot.map_size, spacing)
                } else {
                    allocate_slots(&requests, order.region, snapshot.map_size, spacing)
                };
                terrain_refuges.clear();
                self.terrain_state.clear();
                self.maneuver_context = None;
                self.maneuver_flanks.clear();
                if let Some(report) = maneuver_anchor.as_mut() {
                    report.applied = false;
                    report.reason = ManeuverAnchorReason::IncompatibleFullGroup;
                }
            }
        }
        if self.capture_navigation_guards {
            for request in &requests {
                self.navigation_guards.insert(
                    request.unit,
                    crate::terrain_route_guards::RouteMovementGuard::from_slot_request(
                        request, snapshot,
                    ),
                );
            }
        }
        let terrain_touched: BTreeSet<_> = terrain_refuges.keys().copied().collect();
        if witness_limit.is_some_and(|(id, _, _)| !allocation.positions.contains_key(&id)) {
            sight_conflict = Some("target_sight_station_blocked_by_existing_constraints");
        }
        // Opt-in separated surround transit. Protected moving units reserve
        // their outgoing station Move; fixed means an actual cancel/settled
        // command. Armed focuses permit outside-envelope detours; an unarmed
        // factory permits only a forecast crossing with a useful firing ally.
        // Each local adjustment preserves station progress and uses available
        // physical hull motion. Shooting yields also cover the next execution
        // interval, without a wall-clock release timer. Stations never move.
        let transit_mode = self.surround_transit
            && focus.is_some()
            && !terminal
            && !superior
            && order.kind == MissionKind::Raid;
        let mut transit_rings: BTreeMap<UnitId, [(Point2, f32); 1]> = BTreeMap::new();
        let factory_peer_mode = transit_mode
            && focus.is_some_and(|f| {
                snapshot
                    .profile_for_contact(f)
                    .is_some_and(|p| p.role == UnitRole::Factory && p.range == 0. && p.damage == 0.)
            });
        if let (true, Some(f)) = (transit_mode, focus) {
            let armed_focus = snapshot
                .profile_for_contact(f)
                .is_some_and(|p| p.role == UnitRole::Combat && p.range > 0. && p.damage > 0.);
            for r in requests.iter().filter(|r| !r.fixed) {
                let (Some(u), Some(goal)) =
                    (snapshot.own(r.unit), allocation.positions.get(&r.unit))
                else {
                    continue;
                };
                if (armed_focus || factory_peer_mode)
                    && witness_limit.is_none_or(|(id, _, _)| id != u.id)
                    && engagement_units.contains(&u.id)
                    && !held_units.contains(&u.id)
                    && u.speed > 0.0
                    && u.range > 0.0
                    && u.position.distance(f.position) > u.range * 0.98
                    && u.position.distance(*goal) > spacing
                {
                    // The unit's body, not only its centre, stays out of the
                    // standoff zone. A bare 0.75 x range ring lets a detour
                    // graze the ring and flip sides every replan.
                    transit_rings.insert(u.id, [(f.position, u.range * 0.75 + r.radius)]);
                }
            }
        }
        let mut travel_requests: Vec<_> = requests
            .iter()
            .filter_map(|r| {
                snapshot.own(r.unit).map(|unit| {
                    let goal = allocation.positions.get(&r.unit).copied();
                    let stopped = goal.is_none_or(|point| {
                        let in_witness_range = witness_limit.is_none_or(|(id, target, reach)| {
                            id != unit.id || unit.position.distance(target) <= reach
                        });
                        in_witness_range
                            && (unit.position.distance(point) <= 8.0
                                || (transit_mode
                                    && self.stations.get(&r.unit).is_some_and(|old| {
                                        movers.iter().any(|(own, _, p)| {
                                            own.id == r.unit
                                                && old.owner == p.owner
                                                && old.epoch == p.epoch
                                        }) && old.point.distance(point) < 12.0
                                            && old.stopped
                                            && unit.position.distance(point) <= 20.0
                                    })))
                    });
                    crate::travel_separation::TravelRequest {
                        unit,
                        goal,
                        radius: r.radius,
                        fixed: r.fixed
                            || (!transit_mode && held_units.contains(&r.unit))
                            || stopped,
                        may_steer: !transit_mode || transit_rings.contains_key(&r.unit),
                        station_progress: transit_mode,
                        exclusion_zones: transit_rings
                            .get(&r.unit)
                            .map_or(&r.exclusion_zones[..], |ring| &ring[..]),
                        motion: snapshot.own_kinematics.get(&unit.id).and_then(|state| {
                            if !self.physical_travel_prediction && !transit_mode {
                                return None;
                            }
                            let facts = &snapshot.profiles.get(&unit.definition)?.combat;
                            if !facts.ground_movement {
                                return None;
                            }
                            let motion = crate::ground_forecast::GroundMotion {
                                heading: state.heading,
                                velocity: state.realized_velocity?,
                                acceleration: facts.acceleration,
                                braking: facts.braking,
                                turn_rate_degrees: facts.turn_rate_degrees,
                                reverse_speed: facts.reverse_speed,
                                turn_in_place: facts.turn_in_place,
                                turn_in_place_angle_limit: facts.turn_in_place_angle_limit,
                            };
                            motion.valid(unit.speed).then_some(motion)
                        }),
                        // The nominal v10 search leaves these caller guards
                        // after candidate selection. Move them into prediction
                        // only for the explicitly selected physical experiment.
                        movement_limit: (self.physical_travel_prediction || transit_mode)
                            .then_some(r.movement_limit)
                            .flatten(),
                        forward_limit: (self.physical_travel_prediction || transit_mode)
                            .then_some(r.forward_limit)
                            .flatten(),
                    }
                })
            })
            .collect();
        let mut travel_holds = BTreeSet::new();
        if let (true, Some(f)) = (transit_mode, focus) {
            let motions: BTreeMap<_, _> = snapshot
                .units
                .iter()
                .filter_map(|u| {
                    let state = snapshot.own_kinematics.get(&u.id)?;
                    let facts = &snapshot.profiles.get(&u.definition)?.combat;
                    if !facts.ground_movement {
                        return None;
                    }
                    let motion = crate::ground_forecast::GroundMotion {
                        heading: state.heading,
                        velocity: state.realized_velocity?,
                        acceleration: facts.acceleration,
                        braking: facts.braking,
                        turn_rate_degrees: facts.turn_rate_degrees,
                        reverse_speed: facts.reverse_speed,
                        turn_in_place: facts.turn_in_place,
                        turn_in_place_angle_limit: facts.turn_in_place_angle_limit,
                    };
                    motion.valid(u.speed).then_some((u.id, motion))
                })
                .collect();
            let firing_limits: BTreeMap<_, _> = travel_requests
                .iter()
                .filter_map(|r| {
                    let u = r.unit;
                    (u.role == UnitRole::Combat
                        && engagement_units.contains(&u.id)
                        && !held_units.contains(&u.id)
                        && u.range > 0.
                        && u.position.distance(f.position) <= u.range * 0.98 - f.position_error
                        && snapshot.profiles.get(&u.definition).is_some_and(|p| {
                            p.role == UnitRole::Combat && p.damage > 0. && !p.combat.front_limited
                        })
                        && movers.iter().any(|(own, _, p)| {
                            own.id == u.id
                                && p.mission == Some(order.key())
                                && snapshot.tick <= p.valid_until
                        }))
                    .then_some((u.id, (f.position, u.range * 0.98 - f.position_error)))
                })
                .collect();
            // No clock expiry can resume a known crossing. Each CancelOrders
            // is justified anew by current firing utility, authority and safe
            // physical stop versus a progressing outgoing station command.
            let reaction_seconds = self.execution_cadence as f32 * crate::ground_forecast::STEP;
            let (holds, _) = crate::travel_separation::firing_yields_reaction(
                &travel_requests,
                &firing_limits,
                &motions,
                order.region,
                snapshot.map_size,
                spacing,
                reaction_seconds,
            );
            travel_holds = holds;
            for r in &mut travel_requests {
                if travel_holds.contains(&r.unit.id) {
                    r.fixed = true;
                    r.goal = None;
                    r.may_steer = false;
                    r.motion = motions.get(&r.unit.id).copied();
                }
            }
            if factory_peer_mode {
                let permitted: BTreeSet<_> = travel_requests
                    .iter()
                    .filter(|r| {
                        r.may_steer
                            && crate::travel_separation::useful_peer_crossing(
                                r,
                                &travel_requests,
                                &firing_limits,
                                &motions,
                                spacing,
                                reaction_seconds,
                            )
                    })
                    .map(|r| r.unit.id)
                    .collect();
                for r in &mut travel_requests {
                    r.may_steer &= permitted.contains(&r.unit.id);
                }
            }
        }
        let mut travel_waypoints = if (focus.is_none() || transit_mode) && !terminal {
            crate::travel_separation::steer_travel(
                &travel_requests,
                order.region,
                snapshot.map_size,
                spacing,
            )
        } else {
            BTreeMap::new()
        };
        // Extend the same avoidance bearing beyond its prediction horizon so
        // native braking does not treat every local adjustment as a final stop.
        travel_waypoints.retain(|id, point| {
            // A scalar transit annulus cannot prove a height-dependent station
            // band. Preserve the checked allocator point for this opt-in case.
            if height_rules.contains_key(id) {
                return false;
            }
            // steer_travel returns only input IDs; travel_requests were built
            // from these requests and resolved own units in this same snapshot.
            let r = requests
                .iter()
                .find(|r| r.unit == *id)
                .expect("travel request");
            let u = snapshot.own(*id).expect("own travel unit");
            if maneuver_anchor.as_ref().is_some_and(|r| r.applied)
                && !crate::terrain_route_guards::RouteMovementGuard::from_slot_request(r, snapshot)
                    .allows_path(u.position, &[u.position, *point])
            {
                return false;
            }
            let margin = if self.supported_station_recovery {
                r.boundary_margin
            } else {
                r.radius
            };
            let valid = |p: Point2| {
                order.region.contains(p)
                    && (!lane_units.contains(id)
                        || (self.release_lanes.allows_escape(u.position, p, r.radius)
                            && (requested.get(id).is_none_or(|raw| {
                                self.release_lanes.allows_escape(u.position, *raw, r.radius)
                            }) || lane_guard
                                .as_ref()
                                .is_some_and(|guard| guard.allows(*id, p)))))
                    && witness_limit.is_none_or(|(unit, target, reach)| {
                        unit != *id
                            || (p.distance(target) <= reach.max(u.position.distance(target))
                                && crate::formation_slots::segment_distance(u.position, p, target)
                                    + 0.001
                                    >= f64::from(
                                        r.minimum_firing_distance.min(u.position.distance(target)),
                                    ))
                    })
                    && p.x >= margin
                    && p.z >= margin
                    && p.x <= snapshot.map_size.x - margin
                    && p.z <= snapshot.map_size.z - margin
                    && r.movement_limit.is_none_or(|(c, d)| p.distance(c) <= d)
                    && r.forward_limit.is_none_or(|(a, b)| {
                        (p.x - a.x) * (b.x - a.x) + (p.z - a.z) * (b.z - a.z) <= 0.001
                    })
                    && r.exclusion_zones.iter().all(|(c, d)| {
                        crate::formation_slots::segment_distance(u.position, p, *c) + 0.001
                            >= f64::from(*d).min(f64::from(u.position.distance(*c)))
                    })
                    && transit_rings.get(id).is_none_or(|ring| {
                        ring.iter().all(|(c, d)| {
                            crate::formation_slots::segment_distance(u.position, p, *c) + 0.001
                                >= f64::from(*d).min(f64::from(u.position.distance(*c)))
                        })
                    })
            };
            let distance = u.position.distance(*point);
            if let Some(goal) = allocation.positions.get(id) {
                let length = (u.speed * 3.0 + spacing).min(u.position.distance(*goal));
                if length > distance && distance > 0.0 {
                    let mut extended = Point2::new(
                        u.position.x + (point.x - u.position.x) * length / distance,
                        u.position.z + (point.z - u.position.z) * length / distance,
                    );
                    if transit_mode {
                        extended = crate::travel_separation::station_progress_point(
                            u.position, *goal, extended,
                        );
                    }
                    if valid(extended) {
                        *point = extended;
                    }
                }
            }
            valid(*point)
        });
        if let Some(pass) = terrain_pass.as_mut() {
            let invalid: Vec<_> = travel_waypoints
                .iter()
                .filter_map(|(&id, &point)| {
                    if !terrain_touched.contains(&id) {
                        return None;
                    }
                    let valid = requests.iter().find(|r| r.unit == id).is_some_and(|r| {
                        snapshot
                            .own(id)
                            .zip(snapshot.own_movement_classes.get(&id))
                            .is_some_and(|(unit, class)| {
                                pass.reachable(r, class, unit.position, point)
                            })
                    });
                    (!valid).then_some(id)
                })
                .collect();
            for id in invalid {
                travel_waypoints.remove(&id);
                travel_holds.insert(id);
            }
        }
        let mut release_ingress = vec![];
        let mut witnessed: BTreeMap<UnitId, (Option<Point2>, IngressDecision, Option<RouteFacts>)> =
            BTreeMap::new();
        // Copy before later route admission can remove a selected station.
        // Instrumentation observes the real search; it never repeats it.
        let slot_allocation_capture = if self.witness_capture
            && ingress_units
                .iter()
                .any(|unit| !allocation.positions.contains_key(unit))
        {
            Some(
                crate::factory_release_witness::SlotAllocationInputs::capture(
                    &requests,
                    spacing,
                    &allocation.positions,
                    &ingress_units,
                    &self.release_lanes.lanes,
                    &height_rules.keys().copied().collect(),
                ),
            )
        } else {
            None
        };
        for (own, _, proposal) in &movers {
            if !ingress_units.contains(&own.id) {
                continue;
            }
            let Some(&final_station) = allocation.positions.get(&own.id) else {
                if let Some(cohort) = self.ingress_cohorts.get_mut(&own.id) {
                    cohort.final_goal = None;
                }
                if self.witness_capture {
                    witnessed.insert(
                        own.id,
                        (
                            None,
                            IngressDecision::NoCandidate {
                                unplaced: allocation.unplaced.contains(&own.id),
                            },
                            None,
                        ),
                    );
                }
                continue;
            };
            let continuation = self.ingress_cohorts.get(&own.id);
            let mut facts = RouteFacts::default();
            let hold = travel_holds.contains(&own.id);
            let planned = if hold {
                Err(None)
            } else {
                crate::factory_release_ingress::plan(
                    snapshot,
                    &self.release_lanes,
                    order,
                    proposal,
                    final_station,
                    continuation,
                    &mut facts,
                )
                .map_err(Some)
            };
            if self.witness_capture {
                let decision = match &planned {
                    Ok(ingress) => IngressDecision::Planned {
                        path_waypoints: ingress.path.len(),
                    },
                    Err(None) => IngressDecision::TravelHold,
                    Err(Some(refusal)) => IngressDecision::IngressRefused { refusal: *refusal },
                };
                witnessed.insert(
                    own.id,
                    (Some(final_station), decision, (!hold).then_some(facts)),
                );
            }
            if let Ok(ingress) = planned {
                travel_waypoints.insert(own.id, ingress.first_waypoint);
                self.navigation_guards
                    .entry(own.id)
                    .or_default()
                    .prequalified_transit = Some(ingress.proof);
                self.ingress_cohorts.insert(own.id, ingress.cohort);
                release_ingress.push(ReleaseIngressRecord {
                    unit: own.id,
                    final_station: ingress.final_station,
                    path: ingress.path,
                });
            } else {
                // A previously validated goal is not silently continued when a
                // new allocation or current geometry cannot prove its route.
                if let Some(cohort) = self.ingress_cohorts.get_mut(&own.id) {
                    cohort.final_goal = None;
                }
                allocation.positions.remove(&own.id);
                if !allocation.unplaced.contains(&own.id) {
                    allocation.unplaced.push(own.id);
                }
                travel_waypoints.remove(&own.id);
                self.navigation_guards.remove(&own.id);
            }
        }
        if self.witness_capture {
            let mut batch = IngressWitnessBatch::new(
                snapshot,
                order,
                BatchEntry::Evaluated,
                !self.release_lanes.lanes.is_empty(),
                movers.len(),
                &self.witness_roster,
            );
            batch.slot_allocation = slot_allocation_capture;
            let units: BTreeSet<UnitId> = self
                .witness_roster
                .iter()
                .copied()
                .chain(movers.iter().map(|(u, _, _)| u.id))
                .collect();
            for unit in units {
                let Some((own, _, proposal)) = movers.iter().find(|(u, _, _)| u.id == unit) else {
                    batch.push(no_proposal_witness(snapshot, order, &proposals, unit));
                    continue;
                };
                let quiet = matches!(
                    proposal.command,
                    CoreCommand::CombatIntent {
                        target: None,
                        pursuit: false,
                        ..
                    }
                );
                let facts = EligibilityFacts {
                    positioning_allowed: allowed,
                    kind_hold_or_defend: matches!(
                        order.kind,
                        MissionKind::Hold | MissionKind::Defend
                    ),
                    engagement_focus: focus.is_some(),
                    engagement_unit: engagement_units.contains(&unit),
                    held: held_units.contains(&unit),
                    role_combat: Some(own.role == UnitRole::Combat),
                    quiet_intent: Some(quiet),
                    explicit_assignment: self.assignment_limits.contains_key(&unit),
                    lane_unit: lane_units.contains(&unit),
                    continuing_cohort: continuing.contains(&unit),
                    cohort_cap_reached: cohort_full,
                };
                let (selected, decision, route) = match witnessed.remove(&unit) {
                    Some(recorded) => recorded,
                    None if !facts.lane_unit || facts.explicit_assignment => {
                        (None, IngressDecision::NotIngressUnit, None)
                    }
                    None => match crate::factory_release_ingress::eligible_checked(
                        snapshot,
                        &self.release_lanes,
                        order,
                        proposal,
                    ) {
                        Err(refusal) => (None, IngressDecision::NotEligible { refusal }, None),
                        Ok(_) => (None, IngressDecision::CohortCapReached, None),
                    },
                };
                let radius = snapshot
                    .profiles
                    .get(&own.definition)
                    .map(|p| p.combat.radius)
                    .filter(|r| r.is_finite() && *r > 0.);
                let leash = order.target.and_then(|t| snapshot.own(t)).map(|a| Region {
                    center: a.position,
                    radius: 256.,
                });
                let lane = radius.and_then(|r| {
                    crate::factory_release_ingress::source_lane(
                        &self.release_lanes,
                        own.position,
                        r,
                    )
                });
                let mut unknown = vec![];
                if leash.is_none() {
                    unknown.push("final_leash");
                }
                if radius.is_none() {
                    unknown.push("source_lane_factory");
                }
                batch.push(IngressWitness {
                    unit,
                    role: Some(own.role),
                    movement_class: snapshot.own_movement_classes.get(&unit).cloned(),
                    owner: Some(proposal.owner),
                    epoch: Some(proposal.epoch),
                    mission: order.key(),
                    tick: snapshot.tick,
                    proposal: Some(proposal.id),
                    unit_position: Some(own.position),
                    parent_authority: crate::factory_release_witness::parent_authority(
                        order,
                        Some(proposal),
                    ),
                    final_leash: leash,
                    source_lane_factory: lane,
                    eligibility: Some(facts),
                    selected_final: selected,
                    decision,
                    route,
                    unknown,
                });
            }
            self.witness_batch = Some(batch);
        }
        let mut terrain_choices = self.terrain_state.take_choice_captures();
        for row in &mut terrain_choices {
            row.allocated_station = terrain_refuges
                .get(&row.unit)
                .copied()
                .filter(|point| allocation.positions.get(&row.unit) == Some(point));
            row.allocation_accepted =
                row.proposed_station.is_some() && row.proposed_station == row.allocated_station;
            if row.proposed_station.is_some() && !row.allocation_accepted {
                row.reason = Some("station_rejected_by_final_positioner_allocation");
            }
        }
        let report = PositioningReport {
            phase: if superior {
                "screen_superior"
            } else if witness_limit.is_some() && sight_focus.is_some_and(|f| !f.current()) {
                "reacquire_target_sight"
            } else if focus.is_some() {
                "surround"
            } else {
                "formation"
            },
            focus: focus.map(|c| c.id),
            maneuver_anchor,
            travel_waypoints: travel_waypoints.iter().map(|(&id, &p)| (id, p)).collect(),
            travel_holds: travel_holds.iter().copied().collect(),
            terrain_refuges: terrain_refuges.into_iter().collect(),
            terrain_choices,
            height_range_unknown,
            release_ingress,
            minimum_spacing: spacing,
            enemy_to_own_power: ratio,
            blocked_units: allocation.unplaced.clone(),
            objective_conflict: sight_conflict.or(match order.success {
                SuccessCondition::Reach { region }
                    if !terminal && movers.len() > 1 && region.radius * 2.0 < spacing =>
                {
                    Some("arrival_area_smaller_than_required_pair_spacing")
                }
                _ => None,
            }),
            stations: allocation
                .positions
                .iter()
                .map(|(&id, &point)| (id, point))
                .collect(),
        };
        for p in &mut proposals {
            let CoreCommand::CombatIntent {
                unit,
                destination: Some(_),
                ..
            } = p.command
            else {
                continue;
            };
            let Some(u) = snapshot.own(unit).filter(|u| u.active) else {
                continue;
            };
            let Some(&point) = allocation.positions.get(&unit) else {
                p.command = CoreCommand::CancelOrders { unit };
                self.stations.remove(&unit);
                continue;
            };
            let previous = self.stations.get(&unit).filter(|old| {
                old.owner == p.owner && old.epoch == p.epoch && old.point.distance(point) < 12.0
            });
            let requested = previous.map_or(requested[&unit], |old| old.requested);
            let in_witness_range = witness_limit.is_none_or(|(id, target, reach)| {
                id != unit || u.position.distance(target) <= reach
            });
            let stopped = in_witness_range
                && (u.position.distance(point) <= 8.0
                    || previous
                        .is_some_and(|old| old.stopped && u.position.distance(point) <= 20.0));
            self.stations.insert(
                unit,
                Station {
                    point,
                    requested,
                    stopped,
                    owner: p.owner,
                    epoch: p.epoch,
                },
            );
            if stopped || travel_holds.contains(&unit) {
                p.command = CoreCommand::CancelOrders { unit };
            } else if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
                *destination = Some(travel_waypoints.get(&unit).copied().unwrap_or(point));
            }
            if sight_focus.is_some_and(|f| !f.current())
                && witness_limit.is_some_and(|(id, _, _)| id == unit)
                && let CoreCommand::CombatIntent {
                    target, pursuit, ..
                } = &mut p.command
            {
                *target = None;
                *pursuit = false;
            }
        }
        (proposals, Some(report))
    }
}

#[cfg(test)]
#[path = "factory_release_witness_tests.rs"]
mod witness_tests;

#[cfg(test)]
pub(crate) mod tests;
