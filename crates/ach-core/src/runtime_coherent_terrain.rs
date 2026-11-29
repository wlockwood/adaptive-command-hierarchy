//! Actual positioner/navigator transaction consumed by HierarchyBot::step.
use super::*;
use crate::coherent_terrain::{CoherentTerrainChoice as Requested, CoherentTerrainExecution};
use crate::combat_positioning::{CombatPositioner, PositioningReport};
use crate::terrain_choice::{self as choice, CandidateFacts, ChoiceContext, Reach};
use crate::terrain_navigation::TerrainNavigator;
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};
#[path = "runtime_station_hold.rs"]
mod station_hold;
const MAX_GROUP: usize = 64;
#[derive(Clone, Debug, Serialize)]
struct MemberBinding {
    unit: UnitId,
    token: Option<(ControllerId, u64)>,
    class: Option<String>,
    position: Option<Point2>,
    definition: Option<String>,
    held: bool,
    fixed: bool,
    original_request: Option<CoreCommand>,
}
#[derive(Clone, Debug, Serialize)]
pub(super) struct GroupBinding {
    tick: Tick,
    side: u8,
    map_size: Point2,
    original_order: MissionOrder,
    members: Vec<MemberBinding>,
    #[serde(skip)]
    actor_frame: Vec<u8>,
    #[serde(skip)]
    configuration: Vec<u8>,
    #[serde(skip)]
    membership_layout: BTreeMap<SquadId, Vec<UnitId>>,
}
struct Candidate {
    binding: Arc<GroupBinding>,
    positioner: CombatPositioner,
    navigator: TerrainNavigator,
    positioned: Vec<CommandProposal>,
    commands: Vec<CommandProposal>,
    positioning: Option<PositioningReport>,
    navigation: Option<crate::terrain_navigation::TerrainNavigationReport>,
    facts: CandidateFacts,
    geometry_hash: Option<u64>,
    complete: bool,
    role: Option<super::station_target_roles::RolePlan>,
}
#[derive(Clone, Debug, Serialize)]
pub(super) struct CoherentRecord {
    schema: &'static str,
    tick: Tick,
    members: Vec<UnitId>,
    bindings: Vec<MemberBinding>,
    original_order: MissionOrder,
    requested: Requested,
    selected: Requested,
    prepared: Vec<&'static str>,
    inputs: Vec<f32>,
    mask: [bool; 5],
    effective_choice: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    requested_station_holds: Vec<station_hold::RequestedStationHold>,
    paired_searches: usize,
    paired_refresh: Vec<(UnitId, Tick)>,
    paired_hashes: Vec<(UnitId, [Option<u64>; 2])>,
    command_hashes: [Option<u64>; 4],
    prepared_commands: Vec<CommandProposal>,
    finally_issued: Vec<CommandProposal>,
    applied_full_group: bool,
    formation_capacity_known: bool,
    traffic_clearance: &'static str,
    acceptance: &'static str,
    reason: &'static str,
}
impl CoherentRecord {
    pub(super) fn finalize(&mut self, issued: &[CommandProposal]) {
        self.finally_issued = issued
            .iter()
            .filter(|p| self.members.contains(&p.command.unit()))
            .cloned()
            .collect();
        self.applied_full_group = self
            .prepared_commands
            .iter()
            .all(|p| self.finally_issued.iter().any(|i| i == p));
        self.effective_choice &= self.applied_full_group;
    }
}
pub(super) struct CoherentPrepared {
    binding: Arc<GroupBinding>,
    pub positioner: CombatPositioner,
    pub navigator: TerrainNavigator,
    pub positioned: Vec<CommandProposal>,
    pub commands: Vec<CommandProposal>,
    pub positioning: Option<PositioningReport>,
    pub navigation: Option<crate::terrain_navigation::TerrainNavigationReport>,
    pub record: CoherentRecord,
    pub role: Option<super::station_target_roles::RolePlan>,
}
pub(super) struct CoherentCommitted {
    pub positioned: Vec<CommandProposal>,
    pub commands: Vec<CommandProposal>,
    pub positioning: Option<PositioningReport>,
    pub navigation: Option<crate::terrain_navigation::TerrainNavigationReport>,
    pub record: CoherentRecord,
    pub role: Option<super::station_target_roles::RolePlan>,
}
impl CoherentPrepared {
    pub(super) fn commit(
        self,
        bot: &mut HierarchyBot,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
    ) -> Result<CoherentCommitted, CoreError> {
        let binding = &self.binding;
        if binding.tick != snapshot.tick
            || binding.side != snapshot.side
            || binding.map_size != snapshot.map_size
            || binding.original_order != *order
            || bot.book.active() != Some(order)
            || binding.membership_layout != bot.members
            || binding.actor_frame != bounded_frame(snapshot)?
            || binding.configuration != bounded_frame(&bot.config)?
            || binding
                .members
                .iter()
                .any(|m| bot.roster.token(m.unit).map(|t| (t.owner, t.epoch)) != m.token)
        {
            return Err(CoreError::StaleRevision);
        }
        if self.role.as_ref().is_some_and(|r|!bot.station_roles.can_prepare(&r.members.keys().copied().collect())) {return Err(CoreError::StaleRevision);}
        if self.role.as_ref().is_some_and(|r|!Arc::ptr_eq(&r.binding,&self.binding)) {return Err(CoreError::StaleRevision);}
        bot.combat_positioner = self.positioner;
        bot.terrain_navigator = self.navigator;
        Ok(CoherentCommitted {
            positioned: self.positioned,
            commands: self.commands,
            positioning: self.positioning,
            navigation: self.navigation,
            record: self.record,
            role: self.role,
        })
    }
}
// Exact actor/config bytes bind every consumed legal fact without hash
// collisions or unbounded temporary allocation. This is opt-in only and is not
// serialized into diagnostic events. Unsupported enormous frames fail closed.
fn bounded_frame(value: &impl Serialize) -> Result<Vec<u8>, CoreError> {
    struct Bounded(Vec<u8>);
    impl std::io::Write for Bounded {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.0.len().saturating_add(bytes.len()) > 16 * 1024 * 1024 {
                return Err(std::io::Error::other("coherent frame exceeds16MiB"));
            }
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut out = Bounded(Vec::new());
    serde_json::to_writer(&mut out, value).map_err(|_| CoreError::InvalidInput)?;
    Ok(out.0)
}
fn configured_positioner(
    base: &CombatPositioner,
    config: &BotConfig,
    limits: BTreeMap<UnitId, Region>,
    plan: Option<usize>,
    witnesses: BTreeSet<UnitId>,
    station: bool,
    capture_guards: bool,
) -> CombatPositioner {
    let mut p = base.clone();
    p.configure_maneuver_anchor(config.raid_maneuver_anchor);
    p.configure_objective_group_role(station && config.coherent_terrain_execution.as_ref().is_some_and(|r|r.station_target_role.is_some() && r.choice==crate::coherent_terrain::CoherentTerrainChoice::Station));
    p.configure(
        config.travel_prediction == TravelPrediction::TurnAware,
        config.station_ordering == StationOrdering::Approach,
        config.travel_formation == TravelFormation::Line && !matches!(plan, Some(2 | 3)),
    );
    p.configure_navigation_guards(capture_guards);
    p.configure_station_recovery(config.station_recovery);
    p.configure_terrain_positioning(if station {
        TerrainPositioning::TacticalHighGround
    } else {
        config.terrain_positioning
    });
    p.configure_terrain_choice(if station {
        crate::terrain_station_capture::TerrainStationChoice::Station
    } else {
        config.terrain_station_choice
    });
    p.configure_target_sight(config.maintain_target_sight);
    p.configure_surround_transit(config.surround_transit, config.cadences.execution);
    p.set_assignment_limits(limits);
    p.configure_ingress_witnesses(config.ingress_witness_capture, witnesses);
    p
}
fn configured_navigator(
    base: &TerrainNavigator,
    config: &BotConfig,
    team: bool,
    focus: Option<UnitId>,
) -> TerrainNavigator {
    let mut n = base.clone();
    n.configure_route_capture(config.terrain_route_pin, config.terrain_selection_capture);
    n.set_team_body_reservations(team);
    n.set_combat_egress_recovery(config.terrain_combat_egress_recovery);
    n.set_engagement_focus(focus);
    n
}
fn command_hash(commands: &[CommandProposal]) -> Option<u64> {
    let mut ordered = commands
        .iter()
        .map(|p| (p.command.unit(), &p.command))
        .collect::<Vec<_>>();
    ordered.sort_by_key(|p| p.0);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_vec(&ordered).ok()?.hash(&mut h);
    Some(h.finish())
}
fn request_slot(request: Requested) -> Option<usize> {
    match request {
        Requested::Default => Some(0),
        Requested::Shortest => Some(1),
        Requested::Safer => Some(2),
        Requested::Station => Some(3),
        Requested::Deterministic | Requested::Refuse => None,
    }
}
fn slot_request(slot: usize) -> Requested {
    match slot {
        1 => Requested::Shortest,
        2 => Requested::Safer,
        3 => Requested::Station,
        _ => Requested::Default,
    }
}
fn exact_commands(binding: &GroupBinding, commands: &[CommandProposal], roster: &Roster) -> bool {
    if commands.len() != binding.members.len() {
        return false;
    }
    let mut seen = BTreeSet::new();
    commands.iter().all(|p| {
        seen.insert(p.command.unit())
            && p.mission == Some(binding.original_order.key())
            && p.valid_until > binding.tick
            && roster.authorize(p).is_ok()
            && binding
                .members
                .iter()
                .find(|m| m.unit == p.command.unit())
                .is_some_and(|m| m.token == Some((p.owner, p.epoch)))
    })
}
// Individual static/foreign-own-body union only. Moving members of this
// selected group and dynamic enemy traffic are NOT a simultaneous passage
// proof. Exact own occupied rectangles and independently reported circles use
// the existing shared closed-shape evaluator; no guessed center is substituted.
#[cfg(test)]
fn body_certified(s:&ActorSnapshot,id:UnitId,radius:f32,path:&[Point2],group:&GroupBinding)->bool {
    body_certified_with_holds(s,id,radius,path,group,&BTreeSet::new())
}
fn body_certified_with_holds(
    s: &ActorSnapshot,
    id: UnitId,
    radius: f32,
    path: &[Point2],
    group: &GroupBinding,
    hold_bodies: &BTreeSet<UnitId>,
) -> bool {
    use crate::static_footprint::{self as shape, CircleBody, Orientation, PublicBlockerInput};
    let Some(inventory) = s.known_static_blockers.as_ref() else {
        return false;
    };
    if !matches!(
        inventory.inventory,
        crate::static_blockers::BlockerInventory::Known { .. }
    ) {
        return false;
    }
    let mut rectangles = Vec::new();
    let mut circles = Vec::new();
    let mut union = 0;
    for u in s.units.iter().filter(|u| u.id != id && u.health > 0.) {
        let Some(p) = s.profiles.get(&u.definition) else {
            return false;
        };
        let fixed = matches!(u.role, UnitRole::Factory | UnitRole::Structure)
            || u.role == UnitRole::Builder && p.speed == 0.;
        let moving_member = group
            .members
            .iter()
            .find(|m| m.unit == u.id)
            .is_some_and(|m| !m.held && !m.fixed)
            && u.active
            && u.speed > 0.
            && !fixed;
        if moving_member && !hold_bodies.contains(&u.id) {
            continue;
        }
        if !p.combat.radius.is_finite() || p.combat.radius <= 0. {
            return false;
        }
        circles.push(CircleBody {
            center: u.position,
            radius: p.combat.radius,
        });
        if fixed {
            if p.combat.static_footprint.is_none_or(|f| !f.valid()) {
                return false;
            }
            let Some(occupancy) = s
                .own_static_occupancy
                .get(&u.id)
                .filter(|f| f.valid_for(s, u.id))
            else {
                return false;
            };
            rectangles.push(occupancy.rectangle());
        }
    }
    for c in &s.contacts {
        let Some(p) = s.profile_for_contact(c) else {
            return false;
        };
        let fixed = matches!(p.role, UnitRole::Factory | UnitRole::Structure)
            || p.role == UnitRole::Builder && p.speed == 0.;
        if !fixed && p.speed > 0. {
            continue;
        }
        if !p.combat.radius.is_finite()
            || p.combat.radius <= 0.
            || !c.position_error.is_finite()
            || c.position_error < 0.
        {
            return false;
        }
        circles.push(CircleBody {
            center: c.position,
            radius: p.combat.radius + c.position_error,
        });
        if fixed {
            // The current backend only certifies immutable empty-mount Factory anchors.
            // Other static contacts and remembered mobile records remain unknown.
            if p.role != UnitRole::Factory
                || !p.combat.immutable_unarmed_static
                || c.visibility == Visibility::Remembered
            {
                return false;
            }
            let Some(rect) = p.combat.static_footprint.and_then(|f| {
                shape::body_rect(
                    c.position,
                    f,
                    Orientation::UnionOfCardinals,
                    c.position_error,
                )
            }) else {
                return false;
            };
            rectangles.push(rect);
            union += 1;
        }
    }
    let class_known = s
        .own_movement_classes
        .get(&id)
        .zip(s.known_terrain.as_ref())
        .is_some_and(|(class, map)| {
            map.passability
                .iter()
                .any(|layer| layer.movement_class == *class)
        });
    shape::evaluate_path_with_blockers(
        path,
        radius,
        &rectangles,
        &circles,
        None,
        0,
        union,
        Some(PublicBlockerInput {
            inventory,
            class_known,
        }),
    )
    .admission_clear()
        == Some(true)
}
fn order_point(order: &MissionOrder, point: Point2) -> bool {
    order.region.contains(point)
        && order.constraints.iter().all(|c| match c {
            HardConstraint::StayWithin { region } => region.contains(point),
            _ => true,
        })
}
fn facts(binding:&GroupBinding,s:&ActorSnapshot,roster:&Roster,n:&TerrainNavigator,use_cache:bool,
    commands:&[CommandProposal],guards:&BTreeMap<UnitId,crate::terrain_route_guards::RouteMovementGuard>)->CandidateFacts {
    facts_with_station_holds(binding,s,roster,n,use_cache,commands,guards,None)
}
#[expect(clippy::too_many_arguments, reason = "Station and movement authority are independent inputs to the shared terrain facts pass.")]
fn facts_with_station_holds(
    binding: &GroupBinding,
    s: &ActorSnapshot,
    roster: &Roster,
    n: &TerrainNavigator,
    use_cache: bool,
    commands: &[CommandProposal],
    guards: &BTreeMap<UnitId, crate::terrain_route_guards::RouteMovementGuard>,
    holds: Option<&station_hold::StationProof<'_>>,
) -> CandidateFacts {
    let mut f = CandidateFacts::unavailable();
    if holds.is_some_and(|proof| !proof.current(binding,s)) { return f; }
    let empty_holds=BTreeSet::new();
    let hold_bodies=holds.map_or(&empty_holds, |proof|proof.bodies());
    if !exact_commands(binding, commands, roster) {
        return f;
    }
    let mut length = 0f64;
    let mut exposure = 0f64;
    let mut height: Option<f32> = None;
    let Some(map) = s.known_terrain.as_ref() else {
        return f;
    };
    let Ok(service) = map.service() else {
        return f;
    };
    for p in commands {
        let id = p.command.unit();
        let Some(own) = s.own(id) else {
            return f;
        };
        let Some(profile) = s.profiles.get(&own.definition) else {
            return f;
        };
        let Some(class) = s.own_movement_classes.get(&id) else {
            return f;
        };
        let radius = profile.combat.radius;
        if matches!(p.command,CoreCommand::CancelOrders {..}) {
            let Some(station)=holds.and_then(|proof|proof.allocated_station(p)) else {return f;};
            // Width probing can return early with body fields already known.
            // A requested zero-motion hold needs explicit full-body class-mask
            // clearance at its REAL pose and its separately bound allocation.
            if !matches!(service.passable(class,own.position,radius),Ok(Some(true)))
                || !matches!(service.passable(class,station,radius),Ok(Some(true))) {return f;}
        }
        let path = if matches!(p.command,CoreCommand::CancelOrders {..}) {
            holds.and_then(|proof|proof.path(binding,s,p))
        } else if use_cache {
            n.prepared_path(s, p)
        } else {
            match p.command {
                CoreCommand::CombatIntent {
                    destination: Some(to),
                    ..
                } => Some(vec![own.position, to]),
                _ => None,
            }
        };
        let Some(path) = path else {
            return f;
        };
        if path
            .iter()
            .any(|point| !order_point(&binding.original_order, *point))
        {
            return f;
        }
        if !guards
            .get(&id)
            .is_none_or(|guard| guard.allows_path(own.position, &path))
        {
            return f;
        }
        let measured = crate::terrain_choice_facts::measure_path(s, id, class, radius, &path, 2048);
        if measured.own_structure_clear != Some(true)
            || measured.disclosed_static_bodies_clear != Some(true)
            || !body_certified_with_holds(s, id, radius, &path, binding, hold_bodies)
        {
            return f;
        }
        let Some(cost) = measured.nominal_disclosed_threat_cost else {
            return f;
        };
        exposure += cost;
        length = length.max(
            path.windows(2)
                .map(|w| f64::from(w[0].distance(w[1])))
                .sum(),
        );
        let Some(start) = service.elevation(own.position) else {
            return f;
        };
        let peaks: Option<Vec<_>> = path.iter().map(|p| service.elevation(*p)).collect();
        let Some(peak) = peaks.and_then(|v| v.into_iter().max_by(f32::total_cmp)) else {
            return f;
        };
        height = Some(height.map_or(peak - start, |h| h.max(peak - start)));
    }
    f.reach = Reach::Reachable;
    f.length = length;
    f.threat_cost = exposure;
    f.height_change = height;
    f.own_structure_clear = Some(true);
    f.retains_final_goal = true;
    f
}
impl HierarchyBot {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_coherent_terrain(
        &self,
        request: &CoherentTerrainExecution,
        order: &MissionOrder,
        s: &ActorSnapshot,
        commands: Vec<CommandProposal>,
        engagement: &BTreeSet<UnitId>,
        held: &BTreeSet<UnitId>,
        limits: BTreeMap<UnitId, Region>,
    ) -> Result<CoherentPrepared, CoreError> {
        crate::coherent_terrain::validate(&self.config)?;
        if self.config.coherent_terrain_execution.as_ref() != Some(request) {
            return Err(CoreError::InvalidInput);
        }
        let names = self
            .members
            .values()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>();
        let witnesses = if self.config.ingress_witness_capture {
            names.clone()
        } else {
            BTreeSet::new()
        };
        let mut base = configured_positioner(
            &self.combat_positioner,
            &self.config,
            limits.clone(),
            self.plan_context.plan,
            witnesses.clone(),
            false,
            true,
        );
        let (positioned, positioning) =
            base.process(order, s, commands.clone(), false, engagement, held);
        let binding = Arc::new(GroupBinding {
            tick: s.tick,
            side: s.side,
            map_size: s.map_size,
            original_order: order.clone(),
            actor_frame: bounded_frame(s)?,
            configuration: bounded_frame(&self.config)?,
            membership_layout: self.members.clone(),
            members: names
                .iter()
                .map(|id| MemberBinding {
                    unit: *id,
                    token: self.roster.token(*id).map(|t| (t.owner, t.epoch)),
                    class: s.own_movement_classes.get(id).cloned(),
                    position: s.own(*id).map(|u| u.position),
                    definition: s.own(*id).map(|u| u.definition.clone()),
                    held: held.contains(id),
                    fixed: base.navigation_guards().get(id).is_some_and(|g| g.fixed),
                    original_request: commands
                        .iter()
                        .find(|p| p.command.unit() == *id)
                        .map(|p| p.command.clone()),
                })
                .collect(),
        });
        let guards = base.navigation_guards().clone();
        let navbase = configured_navigator(
            &self.terrain_navigator,
            &self.config,
            self.binding.is_some(),
            positioning.as_ref().and_then(|r| r.focus),
        );
        // Off means the actual old pipeline does not configure/run navigation.
        // Run its real positioner configuration separately, preserving even its
        // transient guard state; pair alternatives still share one baseline pass.
        let (default_pos, default_positioned, default_positioning) =
            if self.config.terrain_navigation.is_off() {
                let mut p = configured_positioner(
                    &self.combat_positioner,
                    &self.config,
                    limits.clone(),
                    self.plan_context.plan,
                    witnesses.clone(),
                    false,
                    false,
                );
                let (c, r) = p.process(order, s, commands.clone(), false, engagement, held);
                (p, c, r)
            } else {
                (base.clone(), positioned.clone(), positioning.clone())
            };
        let mut default_nav = if self.config.terrain_navigation.is_off() {
            self.terrain_navigator.clone()
        } else {
            navbase.clone()
        };
        let (default_commands, default_report) = if self.config.terrain_navigation.is_off() {
            (default_positioned.clone(), None)
        } else {
            let (c, r) = default_nav.process_with_guards(
                self.config.terrain_navigation,
                self.config.terrain_route_model.as_ref(),
                order,
                s,
                &self.roster,
                default_positioned.clone(),
                held,
                default_pos.navigation_guards(),
            );
            (c, Some(r))
        };
        let default_facts = facts(
            &binding,
            s,
            &self.roster,
            &default_nav,
            !self.config.terrain_navigation.is_off(),
            &default_commands,
            default_pos.navigation_guards(),
        );
        let default = Candidate {
            binding: binding.clone(),
            positioner: default_pos,
            navigator: default_nav,
            positioned: default_positioned,
            commands: default_commands.clone(),
            positioning: default_positioning,
            navigation: default_report,
            facts: default_facts,
            geometry_hash: command_hash(&default_commands),
            role: None,
            complete: exact_commands(&binding, &default_commands, &self.roster)
                && names.len() == self.members.values().map(Vec::len).sum::<usize>(),
        };
        let station_eligible = !names.is_empty()
            && names.len() <= MAX_GROUP
            && names.len() == self.members.values().map(Vec::len).sum::<usize>()
            && exact_commands(&binding, &commands, &self.roster)
            && binding
                .members
                .iter()
                .all(|m| !m.held && !m.fixed && m.position.is_some() && m.class.is_some());
        // Route alternatives retain their exact legacy movement-only gate.
        let eligible = station_eligible && positioned.iter().all(|p| {
                matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        destination: Some(_),
                        ..
                    }
                )
            });
        let mut candidates: Vec<Option<Candidate>> = vec![Some(default), None, None, None];
        let mut requested_station_holds=vec![];
        let mut searches = 0;
        let mut refresh = vec![];
        let mut hashes = vec![];
        if eligible {
            let mut paired_nav = navbase.clone();
            paired_nav.set_team_body_reservations(true);
            let pair = paired_nav.prepare_group_routes(
                order,
                s,
                &self.roster,
                positioned.clone(),
                held,
                &guards,
            );
            searches = pair.searches;
            refresh = pair.refresh;
            hashes = pair.hashes;
            for (kind, p) in pair.alternatives.into_iter().enumerate() {
                let complete = p.report.entries.len() == names.len()
                    && p.report.entries.iter().all(|r| r.choice == Some(kind));
                let measured = if complete {
                    facts(
                        &binding,
                        s,
                        &self.roster,
                        &p.state,
                        true,
                        &p.commands,
                        &guards,
                    )
                } else {
                    CandidateFacts::unavailable()
                };
                candidates[kind + 1] = Some(Candidate {
                    binding: binding.clone(),
                    positioner: base.clone(),
                    navigator: p.state,
                    positioned: positioned.clone(),
                    geometry_hash: command_hash(&p.commands),
                    commands: p.commands,
                    positioning: positioning.clone(),
                    navigation: Some(p.report),
                    facts: measured,
                    complete,
                    role: None,
                });
            }
        }
        if station_eligible {
            let role_required=request.station_target_role.is_some() && request.choice==crate::coherent_terrain::CoherentTerrainChoice::Station;
            let role = (role_required && self.station_roles.can_prepare(&names)).then(||super::station_target_roles::RolePlan::prepare(
                binding.clone(),order,s,&self.roster,&names,engagement,held,&commands,self.config.cadences.execution)).flatten();
            let mut station = configured_positioner(
                &self.combat_positioner,
                &self.config,
                limits,
                self.plan_context.plan,
                witnesses,
                true,
                true,
            );
            if role_required {station.configure_objective_role_signature(role.as_ref().map(|r|r.profile_signature.clone()));}
            let (stationed, station_report) =
                station.process(order, s, commands, false, engagement, held);
            let station_complete = (!role_required || role.is_some()) && station_report.as_ref().is_some_and(|r| {
                (!role_required || r.maneuver_anchor.as_ref().is_some_and(|a|a.applied)) && names.iter().all(|id| {
                    r.stations.iter().filter(|(unit, _)| unit == id).count() == 1
                        && !r.blocked_units.contains(id)
                }) && r.terrain_choices.iter().any(|row| {
                    names.contains(&row.unit)
                        && row.allocation_accepted
                        && row.selected_slot == Some(choice::STATION)
                }) && r
                    .terrain_choices
                    .iter()
                    .filter(|row| names.contains(&row.unit) && row.proposed_station.is_some())
                    .all(|row| {
                        row.allocation_accepted
                            && row
                                .allocated_station
                                .is_some_and(|station| r.stations.contains(&(row.unit, station)))
                    })
            });
            let hold_proof=station_report.as_ref().filter(|_|station_complete).and_then(|report|
                station_hold::prove(&binding,s,&self.roster,&stationed,report,held));
            let station_guards = station.navigation_guards().clone();
            let mut station_nav = configured_navigator(
                &self.terrain_navigator,
                &self.config,
                self.binding.is_some(),
                station_report.as_ref().and_then(|r| r.focus),
            );
            station_nav.set_team_body_reservations(true);
            let (station_commands, station_navigation) = if self.config.terrain_navigation.is_off()
            {
                (stationed.clone(), None)
            } else {
                let (c, r) = station_nav.process_with_guards(
                    self.config.terrain_navigation,
                    self.config.terrain_route_model.as_ref(),
                    order,
                    s,
                    &self.roster,
                    stationed.clone(),
                    held,
                    &station_guards,
                );
                (c, Some(r))
            };
            let measured = if station_complete {
                facts_with_station_holds(
                    &binding,
                    s,
                    &self.roster,
                    &station_nav,
                    !self.config.terrain_navigation.is_off(),
                    &station_commands,
                    &station_guards,
                    hold_proof.as_ref(),
                )
            } else {
                CandidateFacts::unavailable()
            };
            requested_station_holds=hold_proof.as_ref().map_or_else(Vec::new,|proof|proof.records());
            candidates[3] = Some(Candidate {
                binding: binding.clone(),
                positioner: station,
                navigator: station_nav,
                positioned: stationed,
                geometry_hash: command_hash(&station_commands),
                commands: station_commands,
                positioning: station_report,
                navigation: station_navigation,
                facts: measured,
                complete: station_complete,
                role,
            });
        }
        let mut all_facts: [CandidateFacts; 5] =
            std::array::from_fn(|_| CandidateFacts::unavailable());
        for (i, c) in candidates.iter().enumerate() {
            if let Some(c) = c {
                all_facts[i] = c.facts.clone();
            }
        }
        let (threats, unknown) = crate::terrain_choice_facts::current_nominal_threats(s);
        let speed = names
            .iter()
            .filter_map(|id| s.own(*id).map(|u| u.speed))
            .fold(f32::INFINITY, f32::min);
        let radius = names
            .iter()
            .filter_map(|id| {
                s.own(*id)
                    .and_then(|u| s.profiles.get(&u.definition))
                    .map(|p| p.combat.radius)
            })
            .fold(0f32, f32::max);
        let context = ChoiceContext {
            mission: match order.kind {
                MissionKind::Hold => choice::Mission::Hold,
                MissionKind::Withdraw => choice::Mission::Withdraw,
                MissionKind::Delay => choice::Mission::Delay,
                MissionKind::Defend => choice::Mission::Defend,
                MissionKind::Raid => choice::Mission::Raid,
            },
            speed: if speed.is_finite() { speed } else { 0. },
            radius,
            remaining_ticks: order.deadline.min(order.expires).0.saturating_sub(s.tick.0),
            map_diagonal: s.map_size.x.hypot(s.map_size.z),
            known_threats: threats.len(),
            unknown_threats: unknown,
            threats_complete: false,
            force_units: names.len(),
            formation_width: 0.,
            stage_gap_seconds: 0.,
            baseline_legal: true,
            refusal_allowed: false,
        };
        let features =
            choice::choice_features(&context, &all_facts).map_err(|_| CoreError::InvalidInput)?;
        let selected = request_slot(request.choice)
            .filter(|slot| *slot == 0 || features.action_mask[*slot])
            .unwrap_or_else(|| {
                if request.choice == Requested::Deterministic {
                    choice::choose_deterministic(
                        &context,
                        &all_facts,
                        &features,
                        choice::ChooserParams::default(),
                    )
                    .slot
                    .unwrap_or(0)
                } else {
                    0
                }
            });
        let command_hashes =
            std::array::from_fn(|i| candidates[i].as_ref().and_then(|c| c.geometry_hash));
        let distinct = command_hashes
            .iter()
            .enumerate()
            .filter(|(i, _)| features.action_mask[*i])
            .filter_map(|(_, h)| *h)
            .collect::<BTreeSet<_>>();
        let prepared = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.as_ref().is_some_and(|c| c.complete))
            .map(|(i, _)| choice::SLOT_NAMES[i])
            .collect();
        let c = candidates[selected].take().ok_or(CoreError::InvalidInput)?;
        // Opaque same-context binding plus exact current ownership/whole command set.
        // No candidate from another producer call can enter this commit.
        if !Arc::ptr_eq(&binding, &c.binding)
            || binding.tick != s.tick
            || binding.side != s.side
            || binding.original_order != *order
            || !exact_commands(&binding, &c.commands, &self.roster) && selected != 0
        {
            return Err(CoreError::StaleRevision);
        }
        let record = CoherentRecord {
            schema: "ach-coherent-terrain-execution-v1",
            tick: s.tick,
            members: names.into_iter().collect(),
            bindings: binding.members.clone(),
            original_order: order.clone(),
            requested: request.choice,
            selected: slot_request(selected),
            prepared,
            inputs: features.inputs,
            mask: features.action_mask,
            effective_choice: features.action_mask[selected] && distinct.len() > 1,
            requested_station_holds: if selected==3 {requested_station_holds} else {vec![]},
            paired_searches: searches,
            paired_refresh: refresh,
            paired_hashes: hashes,
            command_hashes,
            prepared_commands: c.commands.clone(),
            finally_issued: vec![],
            applied_full_group: false,
            formation_capacity_known: false,
            traffic_clearance: "unknown_simultaneous_passage; individual_route_static_and_foreign_body_facts_only",
            acceptance: "unknown_until_actual_correlated_adapter_receipt; see DecisionRecord.feedback",
            reason: if !eligible && selected!=3 {
                "incomplete_or_held_group_default_retained"
            } else if selected == 0
                && request.choice != Requested::Default
                && request.choice != Requested::Deterministic
            {
                "requested_alternative_unavailable_default_retained"
            } else {
                "complete_selected_transaction"
            },
        };
        Ok(CoherentPrepared {
            binding: c.binding,
            positioner: c.positioner,
            navigator: c.navigator,
            positioned: c.positioned,
            commands: c.commands,
            positioning: c.positioning,
            navigation: c.navigation,
            record,
            role: c.role,
        })
    }
}

#[cfg(test)]
#[path = "coherent_terrain_transaction_tests.rs"]
mod coherent_transaction_tests;

#[cfg(test)]
#[path = "runtime_station_hold_tests.rs"]
mod station_hold_tests;
