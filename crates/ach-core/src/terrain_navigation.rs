//! Experimental public-map route execution. A route waypoint never owns a goal.
use crate::terrain::{
    DisclosedThreat, TerrainObstacle, TerrainRoute, TerrainService, path_threat_cost,
};
use crate::terrain_route_guards::RouteMovementGuard;
use crate::terrain_route_policy::{
    RouteCandidateFacts, RouteFeatures, RoutePolicyInput, route_features, select_route,
};
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};

const MAX_SEARCHES: usize = 32;
const SELECTION_REFRESH_TICKS: u64 = 90;
const MAX_PATH_POINTS: usize = 4096;
const THREAT_WEIGHT: f32 = 8.;

/// Fixed intervention only; no RNG, model sampling or training is involved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainRoutePin {
    #[default]
    Off,
    Shortest,
    Safer,
}
impl TerrainRoutePin {
    pub fn is_off(&self) -> bool { *self == Self::Off }
    fn action(self) -> Option<usize> {
        match self { Self::Off => None, Self::Shortest => Some(0), Self::Safer => Some(1) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainNavigation {
    #[default]
    Off,
    Shortest,
    Safer,
    Learned,
}
impl TerrainNavigation {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct RouteUnitDecision {
    pub unit: UnitId,
    pub goal: Point2,
    pub waypoint: Option<Point2>,
    pub choice: Option<usize>,
    pub candidates: [Option<RouteCandidateFacts>; 2],
    pub candidate_failures: [Option<String>; 2],
    /// Retained only for blocked selections, to explain a guard-safe hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movement_guard: Option<RouteMovementGuard>,
    pub features: Option<RouteFeatures>,
    pub status: String,
    pub selected_at: Tick,
    /// Geometry execution continued while a new candidate selection waited.
    pub selection_refresh_deferred: bool,
    /// Current disclosed exposure over the remaining selected polyline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_path_known_threat_exposure: Option<f64>,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct TerrainNavigationReport {
    pub schema_version: u32,
    pub searches: usize,
    pub cache_hits: usize,
    pub known_threats: usize,
    pub unknown_threats: usize,
    /// Units that borrowed an equivalent route query after the search budget ran
    /// out this pass (ACH-1310). Zero, and therefore unserialized, otherwise.
    #[serde(skip_serializing_if = "is_zero")]
    pub shared_queries: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub borrowed_route_units: Vec<UnitId>,
    pub entries: Vec<RouteUnitDecision>,
    pub unavailable: Option<String>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub producer_evidence: Option<crate::terrain_route_diagnostics::RouteProducerEvidence>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub selections: Vec<crate::terrain_choice_capture::SelectionRecord>,
}
#[derive(Clone)]
struct CachedRoute {
    mission: MissionKey,
    owner: ControllerId,
    epoch: u64,
    class: String,
    radius: f32,
    goal: Point2,
    geometry_signature: u64,
    selection_signature: u64,
    selected: Tick,
    route: Vec<Point2>,
    next: usize,
    choice: usize,
    candidates: [Option<RouteCandidateFacts>; 2],
    features: RouteFeatures,
    candidate_failures: [Option<String>; 2],
    speed: f32,
}
#[derive(Clone, Default)]
pub struct TerrainNavigator {
    routes: BTreeMap<UnitId, CachedRoute>,
    // New coherent-only cache: immutable geometry for BOTH choices, never a
    // rejected execution cursor. Legacy navigation never reads/writes it.
    paired_geometry: BTreeMap<UnitId, PairedGeometry>,
    paired_group: Option<u64>,
    paired_kind: Option<usize>,
    prepared_only: bool,
    cursor: usize,
    engagement_focus: Option<UnitId>,
    team_body_reservations: bool,
    combat_egress_recovery: bool,
    pin_mode: TerrainRoutePin,
    capture: bool,
    headroom_capture: bool,
    // One intervention, designated at the first admissible distinct choice.
    // Retain it even after termination: cache eviction never rearms a pin.
    pin: Option<(UnitId, crate::terrain_choice::RoutePin)>,
}

#[derive(Clone)]
struct PairedGeometry {
    geometry_signature: u64,
    selection_signature: u64,
    selected: Tick,
    legs: [Option<CachedRoute>; 2],
}
pub(crate) struct PreparedNavigation {
    pub state: TerrainNavigator,
    pub commands: Vec<CommandProposal>,
    pub report: TerrainNavigationReport,
}
pub(crate) struct PreparedRoutePair {
    pub alternatives: [PreparedNavigation; 2],
    pub searches: usize,
    pub refresh: Vec<(UnitId, Tick)>,
    pub hashes: Vec<(UnitId, [Option<u64>; 2])>,
}
fn is_zero(count: &usize) -> bool {
    *count == 0
}
/// (movement class, body radius bits, start cell, goal cell) of one route query.
type QueryKey = (String, u32, (i64, i64), (i64, i64));
/// Pass-local record of a real search, kept only so units that would otherwise
/// be `search_deferred` can borrow it. It is never stored on the navigator.
struct SharedQuery {
    shortest: Option<TerrainRoute>,
    safer: Option<TerrainRoute>,
    has_shortest: bool,
    has_safer: bool,
}
/// Movement-layer cell of a point; None for an unknown class or a bad layer.
fn query_cell(
    map: &crate::terrain::TerrainKnowledge,
    class: &str,
    point: Point2,
) -> Option<(i64, i64)> {
    let layer = map.passability.iter().find(|l| l.movement_class == class)?;
    (point.finite() && layer.cell_size_x > 0. && layer.cell_size_z > 0.).then(|| {
        (
            (point.x / layer.cell_size_x).floor() as i64,
            (point.z / layer.cell_size_z).floor() as i64,
        )
    })
}
/// Re-anchor a donor's polyline at this unit's pose and exact goal and re-price
/// it. Returns None when the donor cannot be used; legality is checked by the caller.
fn rebase_shared(
    donor: &TerrainRoute,
    start: Point2,
    goal: Point2,
    threats: &[DisclosedThreat],
) -> Option<TerrainRoute> {
    if donor.waypoints.len() < 2 || donor.waypoints.len() > MAX_PATH_POINTS {
        return None;
    }
    let mut waypoints = donor.waypoints.clone();
    waypoints[0] = start;
    *waypoints.last_mut()? = goal;
    let length: f64 = waypoints
        .windows(2)
        .map(|w| f64::from(w[0].distance(w[1])))
        .sum();
    let straight = f64::from(start.distance(goal));
    let threat_cost = path_threat_cost(&waypoints, threats).ok()?;
    Some(TerrainRoute {
        waypoints,
        cells: donor.cells.clone(),
        length,
        straight_line_distance: straight,
        detour_ratio: if straight > 0. { length / straight } else { 1. },
        threat_cost,
        weighted_cost: length + threat_cost,
        expanded: 0,
    })
}
impl TerrainNavigator {
    /// Prepare both route kinds under ONE real navigator search schedule.
    /// Derivation of the second command batch cannot perform another search.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_group_routes(
        &self, order: &MissionOrder, snapshot: &ActorSnapshot, roster: &Roster,
        commands: Vec<CommandProposal>, paused: &BTreeSet<UnitId>,
        guards: &BTreeMap<UnitId, RouteMovementGuard>,
    ) -> PreparedRoutePair {
        let mut hash=std::collections::hash_map::DefaultHasher::new();
        serde_json::to_vec(order).unwrap_or_default().hash(&mut hash);
        for p in &commands {
            (p.command.unit(),p.owner,p.epoch,p.mission.map(|m|(m.id.0,m.revision))).hash(&mut hash);
            serde_json::to_vec(&p.command).unwrap_or_default().hash(&mut hash);
            snapshot.own_movement_classes.get(&p.command.unit()).hash(&mut hash);
        }
        let key=hash.finish();
        let original_cursor=self.cursor;
        let mut shortest=self.clone();
        if shortest.paired_group!=Some(key) {shortest.paired_geometry.clear();}
        shortest.paired_group=Some(key);shortest.paired_kind=Some(0);
        shortest.prepared_only=false;shortest.pin=None;shortest.pin_mode=TerrainRoutePin::Off;shortest.capture=false;
        let (short_commands,short_report)=shortest.process_with_guards(
            TerrainNavigation::Safer,None,order,snapshot,roster,commands.clone(),paused,guards);
        let searches=short_report.searches;
        let refresh=shortest.paired_geometry.iter().map(|(id,p)|(*id,p.selected)).collect();
        let hashes=shortest.paired_geometry.iter().map(|(id,p)|(*id,p.legs.each_ref().map(|r|r.as_ref().map(|r|crate::terrain_choice_capture::route_hash(&r.route))))).collect();
        let mut safer=shortest.clone();safer.paired_kind=Some(1);safer.prepared_only=true;safer.cursor=original_cursor;
        let (safe_commands,safe_report)=safer.process_with_guards(
            TerrainNavigation::Safer,None,order,snapshot,roster,commands,paused,guards);
        debug_assert_eq!(safe_report.searches,0,"prepared-only route execution must not search");
        shortest.paired_kind=None;shortest.prepared_only=false;
        safer.paired_kind=None;safer.prepared_only=false;
        PreparedRoutePair{alternatives:[PreparedNavigation{state:shortest,commands:short_commands,report:short_report},PreparedNavigation{state:safer,commands:safe_commands,report:safe_report}],searches,refresh,hashes}
    }
    /// The final spacing/yield waypoint and the actual remaining cache form the
    /// geometry of a prepared command, not its pre-spacing nominal polyline.
    pub(crate) fn prepared_path(&self,s:&ActorSnapshot,p:&CommandProposal)->Option<Vec<Point2>> {
        let id=p.command.unit();let own=s.own(id)?;
        let CoreCommand::CombatIntent{destination:Some(to),..}=p.command else{return None;};
        let mut path=vec![own.position,to];
        if let Some(cache)=self.routes.get(&id) {
            if cache.owner!=p.owner || cache.epoch!=p.epoch || Some(cache.mission)!=p.mission {return None;}
            for point in &cache.route[cache.next..] {if path.last()!=Some(point){path.push(*point);}}
            if path.last().copied()!=Some(cache.goal){path.push(cache.goal);}
        }
        Some(path)
    }
    #[cfg(test)]
    pub(crate) fn retained_geometry_points(&self)->usize {
        self.routes.values().map(|r|r.route.len()).sum::<usize>()
        +self.paired_geometry.values().flat_map(|p|p.legs.iter().flatten()).map(|r|r.route.len()).sum::<usize>()
    }
    /// Passive, default-off full producer evidence. Never adds a search.
    pub fn configure_headroom_capture(&mut self,enabled:bool) { self.headroom_capture=enabled; }
    pub fn configure_route_capture(&mut self, pin: TerrainRoutePin, capture: bool) {
        if pin != self.pin_mode { self.pin = None; }
        self.pin_mode = pin;
        self.capture = capture || !pin.is_off();
    }
    /// Bound team contexts retain other platoons, reserves and scouts in their
    /// snapshot. Reserve those observed bodies even without a local command.
    pub fn set_team_body_reservations(&mut self, enabled: bool) {
        self.team_body_reservations = enabled;
    }

    /// Allow a second escape-ring pass at physical combat-body clearance.
    pub fn set_combat_egress_recovery(&mut self, enabled: bool) {
        self.combat_egress_recovery = enabled;
    }

    /// The combat positioner retains control when a current platoon focus is
    /// already nominally in range. This is an opportunity, not shot evidence.
    pub fn set_engagement_focus(&mut self, focus: Option<UnitId>) {
        self.engagement_focus = focus;
    }
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        mode: TerrainNavigation,
        model: Option<&policy::DensePolicy>,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        roster: &Roster,
        commands: Vec<CommandProposal>,
        paused: &BTreeSet<UnitId>,
    ) -> (Vec<CommandProposal>, TerrainNavigationReport) {
        self.process_with_guards(
            mode,
            model,
            order,
            snapshot,
            roster,
            commands,
            paused,
            &BTreeMap::new(),
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn process_with_guards(
        &mut self,
        mode: TerrainNavigation,
        model: Option<&policy::DensePolicy>,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        roster: &Roster,
        mut commands: Vec<CommandProposal>,
        paused: &BTreeSet<UnitId>,
        guards: &BTreeMap<UnitId, RouteMovementGuard>,
    ) -> (Vec<CommandProposal>, TerrainNavigationReport) {
        let mut report = TerrainNavigationReport {
            schema_version: 1,
            ..Default::default()
        };
        if self.headroom_capture {
            report.producer_evidence=Some(crate::terrain_route_diagnostics::RouteProducerEvidence::begin(snapshot,roster,&commands));
            report.producer_evidence.as_mut().unwrap().observe_context(order,paused,guards);
            if self.paired_kind.is_some() {report.producer_evidence.as_mut().unwrap().overflow=true;}
        }
        let mut mission_hash = std::collections::hash_map::DefaultHasher::new();
        (order.id.0, order.revision).hash(&mut mission_hash);
        let mission_key_hash = mission_hash.finish();
        if let Some((unit, pin)) = &mut self.pin {
            pin.observe_mission(mission_key_hash);
            let class_hash = snapshot.own_movement_classes.get(unit).map(|class| {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                class.hash(&mut h);
                h.finish()
            });
            // A dead/unavailable unit cannot retain executable authority, even
            // when a stale roster token survives and no movement is proposed.
            let alive = snapshot.own(*unit).is_some_and(|u| u.active && u.health > 0.);
            pin.observe_owner_class(roster.token(*unit).filter(|_| alive)
                .map(|t| (t.owner.0, t.epoch)), class_hash);
        }
        let mut retained_transit=BTreeSet::new();
        for (index,proposal) in commands.iter_mut().enumerate() {
            let id=proposal.command.unit();
            let Some(proof)=guards.get(&id).and_then(|g|g.prequalified_transit.as_ref()) else {continue;};
            let valid=if let CoreCommand::CombatIntent {destination:Some(to),target:None,pursuit:false,..}=proposal.command {
                snapshot.own(id).filter(|u|u.active && u.health>0. && u.role==UnitRole::Combat).is_some_and(|u|
                    !paused.contains(&id) && order.validate(snapshot.tick).is_ok() && snapshot.tick<order.deadline
                    && guards.get(&id).is_some_and(|g|!g.fixed && !g.height_dependent_station)
                    && order.deviations.contains(&PermittedDeviation::Reposition) && proposal.valid_until>snapshot.tick
                    && roster.authorize(proposal).is_ok() && legal_point(order,u.position) && legal_point(order,to)
                    && proof.matches(snapshot,proposal,order.key(),u.position,to))
            } else {false};
            self.routes.remove(&id);
            if valid {
                retained_transit.insert(index);
                report.entries.push(empty_decision(id,proof.to,snapshot.tick,"prequalified_owner_transit_retained"));
            } else {
                proposal.command=CoreCommand::CancelOrders {unit:id};
                report.entries.push(empty_decision(id,proof.to,snapshot.tick,"prequalified_owner_transit_invalidated"));
            }
        }
        if mode.is_off() {
            self.routes.clear();
            return (commands, report);
        }
        if order.validate(snapshot.tick).is_err()
            || snapshot.tick >= order.deadline
            || !order.deviations.contains(&PermittedDeviation::Reposition)
        {
            self.routes.clear();
            return (commands, report);
        }
        let Some(map) = snapshot.known_terrain.as_ref() else {
            self.routes.clear();
            report.unavailable = Some("terrain_unknown".into());
            return (commands, report);
        };
        let Ok(service) = map.service() else {
            self.routes.clear();
            report.unavailable = Some("terrain_invalid".into());
            return (commands, report);
        };
        let mut obstacles = vec![];
        for unit in snapshot
            .units
            .iter()
            .filter(|u| u.health > 0. && matches!(u.role, UnitRole::Structure | UnitRole::Factory))
        {
            let Some(profile) = snapshot
                .profiles
                .get(&unit.definition)
                .filter(|p| p.combat.radius > 0.)
            else {
                report.unavailable = Some("own_static_body_unknown".into());
                return (commands, report);
            };
            obstacles.push(TerrainObstacle {
                center: unit.position,
                radius: profile.combat.radius,
            });
        }
        if obstacles.len() > crate::terrain::MAX_TERRAIN_OBSTACLES {
            report.unavailable = Some("own_static_budget".into());
            return (commands, report);
        }
        let mut threats = vec![];
        for contact in snapshot.current_contacts() {
            if snapshot.profile_for_contact(contact).is_none() {
                report.unknown_threats += 1;
                continue;
            }
            if snapshot
                .profile_for_contact(contact)
                .is_some_and(|p| p.damage <= 0. || p.range <= 0.)
            {
                continue;
            }
            if threats.len() < 256 {
                if let Ok(threat) =
                    DisclosedThreat::from_contact(snapshot, contact.id, THREAT_WEIGHT)
                {
                    threats.push(threat);
                } else {
                    report.unknown_threats += 1;
                }
            } else {
                report.unknown_threats += 1;
            }
        }
        report.known_threats = threats.len();
        // Both forced arms use Safer's candidate searches and contact schedule.
        let mode = if self.paired_kind.is_some() || !self.pin_mode.is_off() { TerrainNavigation::Safer } else { mode };
        let geometry_signature = geometry_signature(&obstacles, snapshot);
        let selection_signature = selection_signature(mode, model, snapshot);
        let live: BTreeSet<_> = commands.iter().map(|p| p.command.unit()).collect();
        self.routes.retain(|id, _| live.contains(id));
        if self.paired_kind.is_some(){self.paired_geometry.retain(|id,_|live.contains(id));}
        let count = commands.len();
        // A passive observer may not alter execution. Explicit paired/pinned
        // interventions and learned choices still need their own search stream.
        let sharing_enabled = count > MAX_SEARCHES
            && self.pin_mode.is_off()
            && self.paired_kind.is_none()
            && matches!(mode, TerrainNavigation::Shortest | TerrainNavigation::Safer);
        let begin = self.cursor % count.max(1);
        let mut replacements = BTreeMap::new();
        // ACH-1310: first unit, in rotation order, left without a search or a
        // refresh this pass; the next pass starts there. Pass-local query memo.
        let mut first_unserved: Option<usize> = None;
        let mut shared_queries: BTreeMap<QueryKey, SharedQuery> = BTreeMap::new();
        for offset in 0..count {
            let index = (begin + offset) % count;
            if retained_transit.contains(&index) {continue;}
            let proposal = &commands[index];
            let unit_id = proposal.command.unit();
            let CoreCommand::CombatIntent {
                destination: Some(goal),
                target,
                ..
            } = &proposal.command
            else {
                self.routes.remove(&unit_id);
                continue;
            };
            let goal = *goal;
            let pin_key = snapshot.own_movement_classes.get(&unit_id).map(|class| {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (order.id.0, order.revision).hash(&mut h);
                let mission_key = h.finish();
                let mut h = std::collections::hash_map::DefaultHasher::new();
                class.hash(&mut h);
                crate::terrain_choice::PinKey {
                    mission_key, owner: proposal.owner.0, epoch: proposal.epoch,
                    class_hash: h.finish(), goal_bits: (goal.x.to_bits(), goal.z.to_bits()),
                }
            });
            if let Some(key) = &pin_key
                && let Some((_, pin)) = self.pin.as_mut().filter(|(id, _)| *id == unit_id) {
                    pin.observe_key(key);
                }
            let Some(unit) = snapshot
                .own(unit_id)
                .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Combat)
            else {
                continue;
            };
            if paused.contains(&unit_id)
                || proposal.mission != Some(order.key())
                || proposal.valid_until <= snapshot.tick
                || roster.authorize(proposal).is_err()
                || !legal_point(order, goal)
                || !legal_point(order, unit.position)
                || (order.kind != MissionKind::Withdraw
                    && (current_firing(unit, target.as_ref(), snapshot)
                        || self.engagement_focus.is_some_and(|id| {
                            current_firing(unit, Some(&Target::Entity { unit: id }), snapshot)
                        })))
            {
                self.routes.remove(&unit_id);
                continue;
            }
            if unit.position.distance(goal) < 4. {
                self.routes.remove(&unit_id);
                continue;
            }
            let Some(class) = snapshot.own_movement_classes.get(&unit_id) else {
                self.routes.remove(&unit_id);
                continue;
            };
            let Some(profile) = snapshot
                .profiles
                .get(&unit.definition)
                .filter(|p| p.combat.ground_movement && p.combat.radius > 0. && p.speed > 0.)
            else {
                continue;
            };
            let radius = profile.combat.radius;
            let guard = guards.get(&unit_id).cloned().unwrap_or_default();
            if guard.height_dependent_station {
                self.routes.remove(&unit_id);
                report.entries.push(empty_decision(
                    unit_id,
                    goal,
                    snapshot.tick,
                    "height_dependent_station_retained",
                ));
                continue;
            }
            if guard.fixed {
                self.routes.remove(&unit_id);
                continue;
            }
            let remaining_ticks = order
                .deadline
                .min(order.expires)
                .0
                .saturating_sub(snapshot.tick.0);
            let cache_valid = |cache:&CachedRoute| {
                cache.mission == order.key()
                    && cache.owner == proposal.owner
                    && cache.epoch == proposal.epoch
                    && cache.class == *class
                    && cache.radius == radius
                    && cache.geometry_signature == geometry_signature
                    && cache.speed == unit.speed
                    && cache.goal == goal
                    && unit.speed > 0.
                    && remaining_length(cache, unit.position, goal) / f64::from(unit.speed)
                        <= remaining_ticks as f64 / 30.
                    && remaining_path_valid(
                        cache,
                        unit.position,
                        goal,
                        order,
                        &guard,
                        &service,
                        class,
                        radius,
                        &obstacles,
                    )
            };
            let mut pair_valid=false;
            if let Some(kind)=self.paired_kind {
                if let Some(pair)=self.paired_geometry.get(&unit_id) {
                    pair_valid=pair.geometry_signature==geometry_signature
                        && pair.legs.iter().flatten().all(|leg| {
                            let leg=execution_leg(leg,self.routes.get(&unit_id),unit.position);
                            cache_valid(&leg)
                        });
                    if pair_valid {
                        if let Some(leg)=pair.legs[kind].as_ref() {
                            self.routes.insert(unit_id,execution_leg(leg,self.routes.get(&unit_id),unit.position));
                        }else {self.routes.remove(&unit_id);}
                    }else {self.routes.remove(&unit_id);}
                }else {self.routes.remove(&unit_id);}
            }
            let prior_selected_tick=self.headroom_capture.then(||self.routes.get(&unit_id).map(|c|c.selected.0)).flatten();
            let prior_geometry_signature=self.headroom_capture.then(||self.routes.get(&unit_id).map(|c|c.geometry_signature)).flatten();
            let prior_selection_signature=self.headroom_capture.then(||self.routes.get(&unit_id).map(|c|c.selection_signature)).flatten();
            let geometry_valid=if self.paired_kind.is_some(){pair_valid}else{self.routes.get(&unit_id).is_some_and(cache_valid)};
            let refresh_due=if self.paired_kind.is_some(){
                self.paired_geometry.get(&unit_id).is_none_or(|pair|
                    pair.selection_signature!=selection_signature || snapshot.tick.0.saturating_sub(pair.selected.0)>=SELECTION_REFRESH_TICKS)
            }else{self.routes.get(&unit_id).is_none_or(|cache|
                cache.selection_signature!=selection_signature || snapshot.tick.0.saturating_sub(cache.selected.0)>=SELECTION_REFRESH_TICKS)};
            // A free direct shortest command must not wait behind A* work.
            let direct = (!geometry_valid || refresh_due)
                && guard.allows_path(unit.position, &[goal])
                && service
                    .segment_with_obstacles_passable(class, unit.position, goal, radius, &obstacles)
                    .ok()
                    == Some(Some(true));
            let required_searches = usize::from(!direct)
                + usize::from(!threats.is_empty() && mode != TerrainNavigation::Shortest);
            let refresh_deferred =
                geometry_valid && refresh_due && report.searches + required_searches > MAX_SEARCHES;
            if sharing_enabled && refresh_deferred {
                first_unserved.get_or_insert(index);
            }
            let reused = geometry_valid && (!refresh_due || refresh_deferred);
            let searches_before=report.searches;
            let evidence_index=report.producer_evidence.as_mut().and_then(|e|e.push(crate::terrain_route_diagnostics::RouteUpdateEvidence {
                unit:unit_id.0,proposal_id:proposal.id.0,owner:proposal.owner.0,epoch:proposal.epoch,goal:[goal.x,goal.z],
                pin_class_hash:pin_key.as_ref().map(|k|k.class_hash),pin_goal_bits:pin_key.as_ref().map(|k|[k.goal_bits.0,k.goal_bits.1]),
                prior_selected_tick,prior_geometry_signature,prior_selection_signature,geometry_signature,selection_signature,
                geometry_revalidated:geometry_valid,
                selection_age_due:prior_selected_tick.is_none_or(|t|snapshot.tick.0.saturating_sub(t)>=SELECTION_REFRESH_TICKS),
                selection_signature_changed:prior_selection_signature!=Some(selection_signature),direct_segment_proved:direct,
                required_searches,searches_before,searches_after:searches_before,maximum_searches:MAX_SEARCHES,
                refresh_deferred,reused,candidates:std::array::from_fn(|_|crate::terrain_route_diagnostics::CandidateGeometry::NotProduced {
                    reason:if reused {"cache_reuse_no_search"} else {"producer_not_invoked"}.into()
                }),
            }));
            if !reused && self.prepared_only {
                self.routes.remove(&unit_id);replacements.insert(index,unit.position);
                report.entries.push(empty_decision(unit_id,goal,snapshot.tick,"prepared_pair_unavailable"));
                continue;
            }
            if !reused {
                self.routes.remove(&unit_id);
                let mut failures = [None, None];
                let allows_segment = |a, b| {
                    legal_point(order, a)
                        && legal_point(order, b)
                        && guard.allows_segment(unit.position, a, b)
                };
                let needs_shortest = !direct;
                let needs_safer = !threats.is_empty() && mode != TerrainNavigation::Shortest;
                let query_key: Option<QueryKey> = sharing_enabled.then(|| {
                    query_cell(map, class, unit.position)
                        .zip(query_cell(map, class, goal))
                        .map(|(start, end)| (class.clone(), radius.to_bits(), start, end))
                }).flatten();
                let search_mark = report.searches;
                // Overflow only: below the cap every unit searches exactly as before.
                // A unit the budget cannot serve may borrow a route searched this pass
                // for the same class, radius, start cell and goal cell. The borrowed
                // polyline is re-anchored at this unit and every segment must pass this
                // unit's own legality, guard and body-clearance checks; otherwise it
                // is deferred as before.
                let mut borrowed: Option<(Option<TerrainRoute>, Option<TerrainRoute>)> = None;
                if report.searches + required_searches > MAX_SEARCHES {
                    borrowed = query_key
                        .as_ref()
                        .and_then(|key| shared_queries.get(key))
                        .and_then(|donor| {
                            let take = |route: &Option<TerrainRoute>| {
                                route
                                    .as_ref()
                                    .and_then(|r| rebase_shared(r, unit.position, goal, &threats))
                                    .filter(|r| {
                                        r.waypoints.windows(2).all(|w| {
                                            allows_segment(w[0], w[1])
                                                && service
                                                    .segment_with_obstacles_passable(
                                                        class, w[0], w[1], radius, &obstacles,
                                                    )
                                                    .ok()
                                                    == Some(Some(true))
                                        })
                                    })
                            };
                            let shortest = if needs_shortest {
                                if !donor.has_shortest { return None; }
                                Some(take(&donor.shortest)?)
                            } else {
                                None
                            };
                            let safer = if needs_safer {
                                if !donor.has_safer { return None; }
                                Some(take(&donor.safer)?)
                            } else {
                                None
                            };
                            Some((shortest, safer))
                        });
                    if borrowed.is_none() {
                        if sharing_enabled {
                            first_unserved.get_or_insert(index);
                        }
                        replacements.insert(index, unit.position);
                        report.entries.push(empty_decision(
                            unit_id,
                            goal,
                            snapshot.tick,
                            "search_deferred",
                        ));
                        continue;
                    }
                    report.shared_queries += 1;
                    report.borrowed_route_units.push(unit_id);
                }
                let mut shortest = if direct {
                    Some(TerrainRoute {
                        waypoints: vec![unit.position, goal],
                        cells: vec![],
                        length: f64::from(unit.position.distance(goal)),
                        straight_line_distance: f64::from(unit.position.distance(goal)),
                        detour_ratio: 1.,
                        threat_cost: 0.,
                        weighted_cost: f64::from(unit.position.distance(goal)),
                        expanded: 0,
                    })
                } else if let Some(route) = borrowed.as_ref().and_then(|b| b.0.clone()) {
                    Some(route)
                } else {
                    report.searches += 1;
                    match service.route_with_constraints(
                        class,
                        unit.position,
                        goal,
                        radius,
                        &[],
                        &obstacles,
                        allows_segment,
                    ) {
                        Ok(route) => Some(route),
                        Err(error) => {
                            failures[0] = Some(error.to_string());
                            None
                        }
                    }
                };
                if let Some(route) = &mut shortest {
                    route.threat_cost =
                        path_threat_cost(&route.waypoints, &threats).unwrap_or(f64::INFINITY);
                    route.weighted_cost = route.length + route.threat_cost;
                }
                let safer = if mode == TerrainNavigation::Shortest {
                    failures[1] = Some("SearchNotRequested".into());
                    None
                } else if threats.is_empty() {
                    failures[1] = failures[0].clone();
                    shortest.clone()
                } else if let Some(route) = borrowed.as_ref().and_then(|b| b.1.clone()) {
                    Some(route)
                } else {
                    report.searches += 1;
                    match service.route_with_constraints(
                        class,
                        unit.position,
                        goal,
                        radius,
                        &threats,
                        &obstacles,
                        allows_segment,
                    ) {
                        Ok(route) => Some(route),
                        Err(error) => {
                            failures[1] = Some(error.to_string());
                            None
                        }
                    }
                };
                // Remember this unit's real searches (never a borrowed route) so later
                // units that the budget cannot serve may reuse them this pass.
                if borrowed.is_none()
                    && report.searches > search_mark
                    && (!needs_shortest || shortest.is_some())
                    && (!needs_safer || safer.is_some())
                    && let Some(key) = query_key
                {
                    let better = shared_queries
                        .get(&key)
                        .is_none_or(|old| needs_shortest && !old.has_shortest);
                    if better && shared_queries.len() < MAX_SEARCHES {
                        shared_queries.insert(
                            key,
                            SharedQuery {
                                shortest: shortest.clone(),
                                safer: safer.clone(),
                                has_shortest: needs_shortest,
                                has_safer: needs_safer,
                            },
                        );
                    }
                }
                let bounded = |route: &TerrainRoute| {
                    route.waypoints.len() <= MAX_PATH_POINTS
                        && route.waypoints.iter().all(|p| legal_point(order, *p))
                        && guard.allows_path(unit.position, &route.waypoints)
                };
                let shortest = shortest.filter(bounded);
                let safer = safer.filter(bounded);
                if let Some(i)=evidence_index {
                    let e=&mut report.producer_evidence.as_mut().unwrap().updates[i];
                    e.searches_after=report.searches;
                    if borrowed.is_none() {
                        e.candidates=std::array::from_fn(|kind|crate::terrain_route_diagnostics::CandidateGeometry::observed(
                            [shortest.as_ref(),safer.as_ref()][kind].map(|r|r.waypoints.as_slice()),failures[kind].as_deref()));
                    } else {
                        e.candidates=std::array::from_fn(|_|crate::terrain_route_diagnostics::CandidateGeometry::NotProduced {
                            reason: "borrowed_route_no_search".into(),
                        });
                    }
                }
                let candidates = [
                    shortest.as_ref().map(|r| candidate_facts(&service, r)),
                    safer.as_ref().map(|r| candidate_facts(&service, r)),
                ];
                let Ok(features) = route_features(&RoutePolicyInput {
                    mission: order.kind,
                    speed: unit.speed,
                    radius,
                    remaining_ticks,
                    map_size: snapshot.map_size,
                    start_elevation: service.elevation(unit.position),
                    known_threats: threats.len(),
                    unknown_threats: report.unknown_threats,
                    shortest: candidates[0].as_ref(),
                    safer: candidates[1].as_ref(),
                }) else {
                    report.entries.push(empty_decision(
                        unit_id,
                        goal,
                        snapshot.tick,
                        "invalid_candidate_facts",
                    ));
                    continue;
                };
                if self.paired_kind.is_some() {
                    let legs=[shortest.as_ref(),safer.as_ref()].map(|route|route.map(|route|CachedRoute{
                        mission:order.key(),owner:proposal.owner,epoch:proposal.epoch,class:class.clone(),radius,goal,
                        geometry_signature,selection_signature,selected:snapshot.tick,route:route.waypoints.clone(),next:1,
                        choice:0,candidates:candidates.clone(),features:features.clone(),candidate_failures:failures.clone(),speed:unit.speed,
                    }));
                    let mut legs=legs;for (kind,leg) in legs.iter_mut().enumerate(){if let Some(leg)=leg{leg.choice=kind;}}
                    self.paired_geometry.insert(unit_id,PairedGeometry{geometry_signature,selection_signature,selected:snapshot.tick,legs});
                }
                let rule_choice = match mode {
                    TerrainNavigation::Learned => {
                        model.and_then(|m| select_route(m, &features).ok().flatten())
                    }
                    TerrainNavigation::Safer => {
                        let useful = match (&shortest, &safer) {
                            (Some(a), Some(b)) => {
                                b.threat_cost + 1. < a.threat_cost
                                    && b.length <= a.length * 1.75 + 64.
                            }
                            (None, Some(_)) => true,
                            _ => false,
                        };
                        if useful && features.action_mask[1] {
                            Some(1)
                        } else if features.action_mask[0] {
                            Some(0)
                        } else {
                            None
                        }
                    }
                    _ => features.action_mask[0].then_some(0),
                };
                let hashes = [shortest.as_ref().map(|r| crate::terrain_choice_capture::route_hash(&r.waypoints)),
                    safer.as_ref().map(|r| crate::terrain_choice_capture::route_hash(&r.waypoints))];
                let refresh = self.pin_mode.action().zip(pin_key.as_ref()).and_then(|(action, key)| {
                    // Before designation the matched arms use the same Safer
                    // rule. Identical/masked candidates cannot consume the one
                    // intervention or bind it to a premature local goal.
                    if self.pin.is_none() && features.action_mask == [true, true]
                        && matches!((hashes[0], hashes[1]), (Some(a), Some(b)) if a != b)
                    {
                        self.pin = Some((unit_id,
                            crate::terrain_choice::RoutePin::new_route_v1(*key, action)
                                .expect("fixed route action")));
                    }
                    // Matched arms keep one declared fallback, independent of
                    // the current threat-sensitive Safer rule. An unavailable
                    // Shortest fallback produces no selected action.
                    self.pin.as_mut().filter(|(id, _)| *id == unit_id).map(|(_, pin)|
                        pin.refresh_route_v1(key, features.action_mask, hashes, crate::terrain_choice::V1_SHORTEST))
                });
                let choice=if let Some(kind)=self.paired_kind {features.action_mask[kind].then_some(kind)}else{refresh.as_ref().map_or(rule_choice,|r|r.action)};
                // No legal action produces no selection sample.
                if self.capture && borrowed.is_none() && choice.is_some()
                    && let Some(key) = pin_key.as_ref()
                        && let Ok(mut row) = crate::terrain_choice_capture::SelectionRecord::capture(
                            unit_id.0, snapshot.tick.0, key, &features, hashes, rule_choice, refresh.as_ref()) {
                            row.path_facts = Some([shortest.as_ref(), safer.as_ref()].map(|route| route.map(|route|
                                crate::terrain_choice_facts::measure_path(snapshot,unit_id,class,radius,&route.waypoints,2048))));
                            row.proposal_id = Some(proposal.id.0);
                            row.mission_id = Some(order.id.0);
                            row.mission_revision = Some(u64::from(order.revision));
                            report.selections.push(row);
                        }
                let Some(choice) = choice else {
                    // Unknown/search-limited geometry is not proof of NoRoute.
                    // Only a currently proved direct segment may retain the
                    // original movement command when selection is unavailable.
                    let mut entry =
                        empty_decision(unit_id, goal, snapshot.tick, "no_admissible_candidate");
                    entry.candidates = candidates;
                    entry.candidate_failures = failures;
                    entry.features = Some(features);
                    entry.movement_guard = Some(guard.clone());
                    if !direct {
                        replacements.insert(index, unit.position);
                        entry.waypoint = Some(unit.position);
                        if !guard.allows_path(unit.position, &[goal]) {
                            entry.status = "positioning_guard".into();
                        }
                    }
                    report.entries.push(entry);
                    continue;
                };
                let route =
                    if choice == 0 { shortest } else { safer }.expect("masked candidate exists");
                self.routes.insert(
                    unit_id,
                    CachedRoute {
                        mission: order.key(),
                        owner: proposal.owner,
                        epoch: proposal.epoch,
                        class: class.clone(),
                        radius,
                        goal,
                        geometry_signature,
                        selection_signature,
                        selected: snapshot.tick,
                        route: route.waypoints,
                        next: 1,
                        choice,
                        candidates,
                        features,
                        candidate_failures: failures,
                        speed: unit.speed,
                    },
                );
            } else {
                report.cache_hits += 1;
            }
            if self.paired_kind.is_some() && !self.routes.contains_key(&unit_id) {
                replacements.insert(index,unit.position);
                report.entries.push(empty_decision(unit_id,goal,snapshot.tick,"cached_pair_no_candidate"));
                continue;
            }
            let Some(cache) = self.routes.get_mut(&unit_id) else {
                continue;
            };
            while cache.next + 1 < cache.route.len()
                && unit.position.distance(cache.route[cache.next]) <= radius.max(8.)
            {
                cache.next += 1;
            }
            let mut waypoint = None;
            // Visibility shortcutting must preserve the disclosed-threat cost
            // of the replaced path, rather than cutting across a safer detour.
            let end = (cache.next + 16).min(cache.route.len());
            for next in (cache.next..end).rev() {
                let point = if next + 1 == cache.route.len() {
                    goal
                } else {
                    cache.route[next]
                };
                if service
                    .segment_with_obstacles_passable(
                        class,
                        unit.position,
                        point,
                        radius,
                        &obstacles,
                    )
                    .ok()
                    != Some(Some(true))
                {
                    continue;
                }
                if !guard.allows_path(unit.position, &[point]) {
                    continue;
                }
                if cache.choice == 1 {
                    let mut planned = vec![unit.position];
                    planned.extend_from_slice(&cache.route[cache.next..=next]);
                    let allowed = path_threat_cost(&planned, &threats).unwrap_or(0.);
                    if path_threat_cost(&[unit.position, point], &threats).unwrap_or(f64::INFINITY)
                        > allowed + 1e-5
                    {
                        continue;
                    }
                }
                cache.next = next;
                waypoint = Some(point);
                break;
            }
            if let Some(point) = waypoint {
                replacements.insert(index, point);
            } else {
                self.routes.remove(&unit_id);
                replacements.insert(index, unit.position);
                let mut entry =
                    empty_decision(unit_id, goal, snapshot.tick, "corridor_invalidated");
                entry.waypoint = Some(unit.position);
                entry.movement_guard = Some(guard.clone());
                report.entries.push(entry);
                continue;
            }
            report.entries.push(RouteUnitDecision {
                unit: unit_id,
                goal,
                waypoint,
                choice: Some(cache.choice),
                candidates: if refresh_deferred {
                    [None, None]
                } else {
                    cache.candidates.clone()
                },
                candidate_failures: if refresh_deferred {
                    [None, None]
                } else {
                    cache.candidate_failures.clone()
                },
                movement_guard: None,
                features: (!refresh_deferred).then(|| cache.features.clone()),
                status: if refresh_deferred {
                    "refresh_deferred"
                } else if reused {
                    "cached"
                } else {
                    "selected"
                }
                .into(),
                selected_at: cache.selected,
                selection_refresh_deferred: refresh_deferred,
                selected_path_known_threat_exposure: path_threat_cost(
                    &remaining_polyline(cache, unit.position, goal),
                    &threats,
                )
                .ok(),
            });
        }
        // Fair rotation of unserved search slots: resume at the first unit the
        // budget left without a route or refresh. Passes with no such unit keep
        // the original fixed stride, so their order and fingerprints are unchanged.
        self.cursor = first_unserved.unwrap_or((begin + 16) % count.max(1));
        // A grid corner is a route fact, not a station shared by a squad.
        // Allocate nearby body-clear lanes, or queue at a separated position.
        // The original per-unit final goals remain in cache/report untouched.
        spread_route_stations(
            &service,
            order,
            snapshot,
            self.team_body_reservations,
            self.combat_egress_recovery,
            &obstacles,
            &threats,
            guards,
            &commands,
            &mut replacements,
            &mut report,
        );
        for (index, point) in replacements {
            if let CoreCommand::CombatIntent { destination, .. } = &mut commands[index].command {
                *destination = Some(point);
            }
        }
        for row in &mut report.selections {
            row.proposed_waypoint = commands.iter().find(|p| Some(p.id.0) == row.proposal_id)
                .and_then(|p| if let CoreCommand::CombatIntent { destination, .. } = &p.command { *destination } else { None });
        }
        (commands, report)
    }
}
fn execution_leg(geometry:&CachedRoute,previous:Option<&CachedRoute>,position:Point2)->CachedRoute {
    let mut leg=geometry.clone();
    if let Some(previous)=previous.filter(|p|p.choice==leg.choice && p.selected==leg.selected && p.route==leg.route) {
        leg.next=previous.next;
    }else if let Some((index,_))=leg.route.iter().enumerate().skip(1).min_by(|(_,a),(_,b)|position.distance(**a).total_cmp(&position.distance(**b))) {
        leg.next=index;
    }
    leg
}
#[allow(clippy::too_many_arguments)]
fn spread_route_stations(
    service: &TerrainService<'_>,
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    team_body_reservations: bool,
    combat_egress_recovery: bool,
    obstacles: &[TerrainObstacle],
    threats: &[DisclosedThreat],
    guards: &BTreeMap<UnitId, RouteMovementGuard>,
    commands: &[CommandProposal],
    replacements: &mut BTreeMap<usize, Point2>,
    report: &mut TerrainNavigationReport,
) {
    let spacing = snapshot
        .current_contacts()
        .filter_map(|contact| snapshot.profile_for_contact(contact))
        .map(|profile| profile.combat.splash_radius * 2. + 36.)
        .fold(96., f32::max)
        .min(192.);
    let radius_of = |unit: &OwnUnit| {
        snapshot
            .profiles
            .get(&unit.definition)
            .map_or(0., |p| p.combat.radius)
    };
    // These units have no local proposed station: their currently observed
    // bodies remain reserved for this context's movement, independent of
    // sibling ownership or reserve/scout status. Static bodies are already
    // supplied to the terrain service as obstacles.
    let commanded: BTreeSet<_> = commands.iter().map(|p| p.command.unit()).collect();
    let team_bodies: Vec<_> = snapshot
        .units
        .iter()
        .filter(|unit| {
            team_body_reservations
                && unit.health > 0.
                && unit.speed > 0.
                && !matches!(unit.role, UnitRole::Structure | UnitRole::Factory)
                && !commanded.contains(&unit.id)
        })
        .map(|unit| (unit.position, radius_of(unit), unit.role))
        .collect();
    let mut reserved: Vec<(Point2, f32)> = commands
        .iter()
        .enumerate()
        .filter(|(index, _)| !replacements.contains_key(index))
        .filter_map(|(_, p)| {
            snapshot.own(p.command.unit()).map(|unit| {
                let point = match p.command {
                    CoreCommand::CombatIntent {
                        destination: Some(point),
                        ..
                    } => point,
                    _ => unit.position,
                };
                (point, radius_of(unit))
            })
        })
        .collect();
    let mut indices: Vec<_> = replacements.keys().copied().collect();
    indices.sort_by(|a, b| {
        let distance = |index: &usize| {
            snapshot
                .own(commands[*index].command.unit())
                .map_or(f32::INFINITY, |unit| {
                    unit.position.distance(replacements[index])
                })
        };
        distance(a).total_cmp(&distance(b)).then(
            commands[*a]
                .command
                .unit()
                .cmp(&commands[*b].command.unit()),
        )
    });
    for &index in &indices {
        let proposal = &commands[index];
        let id = proposal.command.unit();
        let Some(unit) = snapshot.own(id) else {
            continue;
        };
        let radius = radius_of(unit);
        let raw = replacements[&index];
        let Some(class) = snapshot.own_movement_classes.get(&id) else {
            continue;
        };
        let distance = unit.position.distance(raw);
        let dir = if distance > 0.01 {
            Point2::new(
                (raw.x - unit.position.x) / distance,
                (raw.z - unit.position.z) / distance,
            )
        } else {
            Point2::new(1., 0.)
        };
        let normal = Point2::new(-dir.z, dir.x);
        let mut candidates = vec![raw];
        for offset in [16., -16., 32., -32., 48., -48., 64., -64.] {
            candidates.push(Point2::new(
                raw.x + normal.x * offset,
                raw.z + normal.z * offset,
            ));
        }
        for back in [spacing, spacing * 2., spacing * 3.] {
            let length = (distance - back).max(0.);
            let point = Point2::new(
                unit.position.x + dir.x * length,
                unit.position.z + dir.z * length,
            );
            // Back-off candidates collapse onto the unit's own pose once the waypoint is nearer than the
            // offset. A hold is always the last resort (appended below), never an early candidate that
            // hides a real move; a waypoint that already IS the pose stays the first candidate.
            if point != unit.position {
                candidates.push(point);
            }
        }
        // A retained body that cannot clear the way on its own is a mutual wait, not ordinary queueing: a unit
        // still being released from its factory (positive health, not yet active), or a builder that stands
        // still (it only moves on builder work, and here it is waiting for this very escort). Every candidate
        // above heads for the route waypoint and its chord passes closer to such a body than the unit already
        // is, so all are rejected and both wait for the rest of the order. Offer a bounded ring of short steps,
        // nearest to the waypoint first; every step must still pass the SAME legality, guard, spacing,
        // clearance and body checks below, so this adds candidates, never authority. Only bodies within the
        // ring's reach are considered, and never active combat neighbours, which resolve by moving.
        let blocked_by_immovable = snapshot.units.iter().any(|other| {
            team_body_reservations
                && (!other.active || other.role == UnitRole::Builder)
                && other.health > 0.
                && other.speed > 0.
                && other.id != id
                && !matches!(other.role, UnitRole::Structure | UnitRole::Factory)
                && !commanded.contains(&other.id)
                && unit.position.distance(other.position) + 0.001
                    < spacing.max(radius + radius_of(other) + 8.)
                        + ESCAPE_STEPS[ESCAPE_STEPS.len() - 1]
        });
        let escape_from = candidates.len();
        if blocked_by_immovable {
            let mut ring = Vec::with_capacity(ESCAPE_DIRECTIONS * ESCAPE_STEPS.len());
            for step in ESCAPE_STEPS {
                for direction in 0..ESCAPE_DIRECTIONS {
                    let angle = direction as f32 * std::f32::consts::TAU / ESCAPE_DIRECTIONS as f32;
                    ring.push(Point2::new(
                        unit.position.x + angle.cos() * step,
                        unit.position.z + angle.sin() * step,
                    ));
                }
            }
            ring.sort_by(|a, b| a.distance(raw).total_cmp(&b.distance(raw)));
            candidates.extend(ring);
        }
        let escape_to = candidates.len();
        candidates.push(unit.position);
        let safer = report
            .entries
            .iter()
            .find(|e| e.unit == id)
            .is_some_and(|e| e.choice == Some(1));
        let prior_cost = path_threat_cost(&[unit.position, raw], threats).unwrap_or(0.);
        let candidate_allowed = |point: Point2, escape: bool, relax_combat_spacing: bool| {
            // Escape steps reroute from the next pose, so only the issued segment is subject to the guard.
            legal_point(order, point)
                && guards.get(&id).is_none_or(|guard| {
                    if escape {
                        guard.allows_path(unit.position, &[point])
                    } else {
                        guard.allows_path(unit.position, &[point, raw])
                    }
                })
                && reserved.iter().all(|(other, other_radius)| {
                    point.distance(*other) + 0.001 >= spacing.max(radius + other_radius + 8.)
                })
                && team_bodies.iter().all(|(other, other_radius, other_role)| {
                    // Existing spacing debt caps the required clearance at its initial value.
                    // Check the whole segment so a clear endpoint cannot hide a crossing.
                    let initial_clearance = crate::formation_slots::segment_distance(
                        unit.position,
                        unit.position,
                        *other,
                    );
                    let physical = radius + other_radius + 8.;
                    // A stationary builder can be waiting for this escort. On retry, combat peers
                    // also yield their soft spacing while retaining physical clearance.
                    let clearance = if escape
                        && (*other_role == UnitRole::Builder
                            || (relax_combat_spacing && *other_role == UnitRole::Combat))
                    {
                        physical
                    } else {
                        spacing.max(physical)
                    };
                    crate::formation_slots::segment_distance(unit.position, point, *other) + 0.001
                        >= f64::from(clearance).min(initial_clearance)
                })
                && service
                    .segment_with_obstacles_passable(class, unit.position, point, radius, obstacles)
                    .ok()
                    == Some(Some(true))
                && (escape
                    || service
                        .segment_with_obstacles_passable(class, point, raw, radius, obstacles)
                        .ok()
                        == Some(Some(true)))
                && (!safer
                    || path_threat_cost(&[unit.position, point], threats).unwrap_or(f64::INFINITY)
                        <= prior_cost + 1e-5)
        };
        let primary = candidates
            .iter()
            .copied()
            .enumerate()
            .find(|&(index, point)| {
                candidate_allowed(point, (escape_from..escape_to).contains(&index), false)
            })
            .map(|(_, point)| point);
        // Retry the escape ring only when an immovable body would otherwise cause spacing_wait.
        let would_wait = primary.is_none_or(|point| point == unit.position && point != raw);
        let choice = if combat_egress_recovery && blocked_by_immovable && would_wait {
            candidates[escape_from..escape_to]
                .iter()
                .copied()
                .find(|&point| candidate_allowed(point, true, true))
                .or(primary)
        } else {
            primary
        };
        if let Some(point) = choice {
            replacements.insert(index, point);
            reserved.push((point, radius));
            if let Some(entry) = report.entries.iter_mut().find(|e| e.unit == id) {
                entry.waypoint = Some(point);
                if point == unit.position && point != raw {
                    // Holding the observed pose is a wait, not a spaced waypoint.
                    entry.status = "spacing_wait".into();
                } else if point != raw {
                    entry.status = "spaced_waypoint".into();
                }
            }
        } else {
            // Do not invent a passable detour when local capacity is exhausted.
            replacements.insert(index, unit.position);
            reserved.push((unit.position, radius));
            if let Some(entry) = report.entries.iter_mut().find(|e| e.unit == id) {
                entry.waypoint = Some(unit.position);
                entry.status = "spacing_wait".into();
            }
        }
    }
    // A late queue fallback can occupy a point near an earlier moving station.
    // Propagate those stationary reservations instead of treating a later hold
    // as permission to invalidate spacing already checked for the force.
    // Each replacement becomes stationary at most once: at most N queued holds
    // and N scans of the replacement list, with no new geometry search.
    let mut holds: Vec<_> = indices
        .iter()
        .filter_map(|index| {
            let unit = snapshot.own(commands[*index].command.unit())?;
            (replacements[index] == unit.position).then_some((
                unit.id,
                unit.position,
                radius_of(unit),
            ))
        })
        .collect();
    let mut next_hold = 0;
    while next_hold < holds.len() {
        let (held_id, held_point, held_radius) = holds[next_hold];
        next_hold += 1;
        for &index in &indices {
            let id = commands[index].command.unit();
            let Some(unit) = snapshot.own(id) else {
                continue;
            };
            let point = replacements[&index];
            let radius = radius_of(unit);
            if id == held_id || point == unit.position {
                continue;
            }
            // Existing spacing debt permits outward recovery, not an inward
            // or crossing shortcut. Anchor the allowance to this observed pose;
            // initially separated units retain the full required clearance.
            let initial_clearance = (f64::from(unit.position.x) - f64::from(held_point.x))
                .hypot(f64::from(unit.position.z) - f64::from(held_point.z));
            let required_clearance =
                f64::from(spacing.max(radius + held_radius + 8.)).min(initial_clearance);
            if crate::formation_slots::segment_distance(unit.position, point, held_point) + 0.001
                >= required_clearance
            {
                continue;
            }
            // Retaining the observed pose adds no movement, path, or authority;
            // the final goal, route cache and movement guards are unchanged.
            replacements.insert(index, unit.position);
            holds.push((id, unit.position, radius));
            if let Some(entry) = report.entries.iter_mut().find(|entry| entry.unit == id) {
                entry.waypoint = Some(unit.position);
                entry.status = "spacing_wait_cascade".into();
            }
        }
    }
}
/// Bounded short-step ring offered only while the unit is already inside a retained body's spacing.
const ESCAPE_DIRECTIONS: usize = 16;
const ESCAPE_STEPS: [f32; 3] = [16., 32., 48.];
fn empty_decision(unit: UnitId, goal: Point2, tick: Tick, status: &str) -> RouteUnitDecision {
    RouteUnitDecision {
        unit,
        goal,
        waypoint: None,
        choice: None,
        candidates: [None, None],
        candidate_failures: [None, None],
        movement_guard: None,
        features: None,
        status: status.into(),
        selected_at: tick,
        selection_refresh_deferred: false,
        selected_path_known_threat_exposure: None,
    }
}
fn remaining_polyline(cache: &CachedRoute, start: Point2, goal: Point2) -> Vec<Point2> {
    let mut points = Vec::with_capacity(cache.route.len() - cache.next + 1);
    points.push(start);
    points.extend(
        cache
            .route
            .iter()
            .enumerate()
            .skip(cache.next)
            .map(|(index, &point)| {
                if index + 1 == cache.route.len() {
                    goal
                } else {
                    point
                }
            }),
    );
    points
}
#[allow(clippy::too_many_arguments)]
fn remaining_path_valid(
    cache: &CachedRoute,
    start: Point2,
    goal: Point2,
    order: &MissionOrder,
    guard: &RouteMovementGuard,
    service: &TerrainService<'_>,
    class: &str,
    radius: f32,
    obstacles: &[TerrainObstacle],
) -> bool {
    let points = remaining_polyline(cache, start, goal);
    guard.allows_path(start, &points)
        && points.iter().all(|point| legal_point(order, *point))
        // The caller already matched the exact static geometry signature,
        // class, radius and goal. Every suffix segment retains its original
        // body-clear proof; only the connector from the current pose is new.
        // Guard and region limits above are still proved over the whole path.
        && points.get(1).is_some_and(|&next| {
            service
                .segment_with_obstacles_passable(class, start, next, radius, obstacles)
                .ok()
                == Some(Some(true))
        })
}
fn remaining_length(cache: &CachedRoute, start: Point2, goal: Point2) -> f64 {
    let mut length = 0.;
    let mut previous = start;
    for (index, &stored) in cache.route.iter().enumerate().skip(cache.next) {
        let point = if index + 1 == cache.route.len() {
            goal
        } else {
            stored
        };
        length += f64::from(previous.distance(point));
        previous = point;
    }
    length
}
fn legal_point(order: &MissionOrder, point: Point2) -> bool {
    order.region.contains(point)
        && order.constraints.iter().all(|constraint| match constraint {
            HardConstraint::StayWithin { region } => region.contains(point),
            _ => true,
        })
}
fn current_firing(unit: &OwnUnit, target: Option<&Target>, snapshot: &ActorSnapshot) -> bool {
    let Some(Target::Entity { unit: id }) = target else {
        return false;
    };
    snapshot
        .current_contacts()
        .any(|c| c.id == *id && unit.position.distance(c.position) + c.position_error <= unit.range)
}
fn candidate_facts(service: &TerrainService<'_>, route: &TerrainRoute) -> RouteCandidateFacts {
    let elevations: Option<Vec<_>> = route
        .waypoints
        .iter()
        .map(|p| service.elevation(*p))
        .collect();
    RouteCandidateFacts {
        length: route.length,
        threat_cost: route.threat_cost,
        maximum_elevation: elevations.and_then(|v| v.into_iter().max_by(f32::total_cmp)),
        minimum_width: None,
        waypoints: route.waypoints.len(),
    }
}
fn geometry_signature(obstacles: &[TerrainObstacle], snapshot: &ActorSnapshot) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Some(map) = &snapshot.known_terrain {
        (std::sync::Arc::as_ptr(map) as usize).hash(&mut h);
        map.heights.cols.hash(&mut h);
        map.heights.rows.hash(&mut h);
        for value in [
            map.heights.origin_x,
            map.heights.origin_z,
            map.heights.step_x,
            map.heights.step_z,
            map.map_size.x,
            map.map_size.z,
        ] {
            value.to_bits().hash(&mut h);
        }
        for value in &map.heights.values {
            value.to_bits().hash(&mut h);
        }
        for layer in &map.passability {
            layer.movement_class.hash(&mut h);
            layer.cols.hash(&mut h);
            layer.rows.hash(&mut h);
            layer.cell_size_x.to_bits().hash(&mut h);
            layer.cell_size_z.to_bits().hash(&mut h);
            layer.passable.hash(&mut h);
        }
    }
    for obstacle in obstacles {
        obstacle.center.x.to_bits().hash(&mut h);
        obstacle.center.z.to_bits().hash(&mut h);
        obstacle.radius.to_bits().hash(&mut h);
    }
    h.finish()
}
fn selection_signature(
    mode: TerrainNavigation,
    model: Option<&policy::DensePolicy>,
    snapshot: &ActorSnapshot,
) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    mode.hash(&mut h);
    // Unknown radar positions cannot price a threat. Deterministic shortest
    // selection does not depend on threat motion; safer/learned prices do.
    // A changed selection signature schedules refresh without revoking geometry.
    if mode != TerrainNavigation::Shortest {
        for contact in snapshot.current_contacts() {
            contact.id.hash(&mut h);
            contact.identity.hash(&mut h);
            if let Some(profile) = snapshot
                .profile_for_contact(contact)
                .filter(|profile| profile.damage > 0. && profile.range > 0.)
            {
                contact.position.x.to_bits().hash(&mut h);
                contact.position.z.to_bits().hash(&mut h);
                contact.position_error.to_bits().hash(&mut h);
                profile.range.to_bits().hash(&mut h);
                profile.damage.to_bits().hash(&mut h);
            }
        }
    }
    if let Some(model) = model {
        for p in &model.parameters {
            p.to_bits().hash(&mut h);
        }
    }
    h.finish()
}
