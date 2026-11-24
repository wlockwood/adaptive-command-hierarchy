//! Explicit named refuge deployment. No change to ordinary center-based Reach.
use crate::static_blockers::BlockerInventory;
use crate::static_footprint::{self as shape, CircleBody, Orientation, Rect};
use crate::terrain::{TerrainObstacle, TerrainService};
use crate::terrain_route_guards::RouteMovementGuard;
use crate::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[path="refuge_formation_recovery.rs"]
mod recovery;
pub(crate) use recovery::RefugeEscapeLedger;
#[cfg(test)]
pub(crate) use recovery::captured_v6_phase_tests::frame as captured_solo_recovery_frame;
pub use recovery::EscapeReport;
#[path="refuge_formation_navigation.rs"]
mod navigation;
pub(crate) use navigation::RefugeNavigationLedger;
pub use navigation::NavigationReport;
pub use navigation::{MAX_DISCOVERY_OPERATIONS,MAX_ROUTE_DISCOVERY_OPERATIONS,MAX_ROADMAP_POINTS};
#[path="refuge_formation_station_matching.rs"]
mod station_matching;
pub use station_matching::{StationMatchingBudget,StationMatchingSiteReport,StationMatchingSummary,
    MAX_STATION_MATCHING_OPERATIONS,MAX_STATION_MATCHING_SCRATCH_BYTES,support_layout_current_occupants};
pub(crate) use station_matching::repair_site_current_occupants;
pub(crate) use navigation::{bounded_body_detour_with_roadmap,LocalDetourFailure,DiscoveryBudget,Roadmap};
pub(crate) fn current_body_path_clear(s:&ActorSnapshot,unit:UnitId,radius:f32,path:&[Point2])->Option<bool>{
    shapes(s,&BTreeSet::from([unit])).map(|b|physical(path,radius,&b))
}

pub const STATION_TOLERANCE: f32 = 4.;
pub const MAX_SETTLE_SPEED: f32 = 1.;

pub fn valid_contract(
    region: Region,
    stations: &[FormationStation],
    spacing: f32,
    tolerance: f32,
    max_speed: f32,
) -> bool {
    region.valid()
        && region.radius > 0.
        && !stations.is_empty()
        && stations.len() <= 128
        && spacing.is_finite()
        && (96. ..=192.).contains(&spacing)
        && tolerance.is_finite()
        && (0.5..=8.).contains(&tolerance)
        && max_speed.is_finite()
        && (0. ..=4.).contains(&max_speed)
        && stations.windows(2).all(|w| w[0].unit < w[1].unit)
        && stations.iter().all(|p| {
            p.unit.0 > 0
                && !p.definition.is_empty()
                && p.definition.len() <= 128
                && p.position.finite()
                && p.radius.is_finite()
                && p.radius > 0.
                && p.radius <= 256.
                && p.position.distance(region.center) + p.radius + tolerance <= region.radius + 0.01
        })
        && stations.iter().enumerate().all(|(i, a)| {
            stations[i + 1..].iter().all(|b| {
                a.position.distance(b.position) + 0.01
                    >= spacing.max(a.radius + b.radius + 8.) + 2. * tolerance
            })
        })
}

/// One canonical deterministic rectangular layout, reused by intake and executor.
/// Bounds are computed before execution; no failure-driven goal resizing.
pub fn layout(
    snapshot: &ActorSnapshot,
    cohort: &[UnitId],
    center: Point2,
    spacing: f32,
) -> Result<(Region, Vec<FormationStation>), CoreError> {
    let ids = cohort.iter().copied().collect::<BTreeSet<_>>();
    if ids.is_empty()
        || ids.len() != cohort.len()
        || ids.len() > 128
        || !center.finite()
        || !spacing.is_finite()
        || !(96. ..=192.).contains(&spacing)
    {
        return Err(CoreError::InvalidInput);
    }
    let mut stations = Vec::with_capacity(ids.len());
    for unit in ids {
        let u = snapshot
            .own(unit)
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Combat)
            .ok_or(CoreError::Missing)?;
        let p = snapshot
            .profiles
            .get(&u.definition)
            .filter(|p| {
                p.role == UnitRole::Combat
                    && p.name == u.definition
                    && p.combat.radius.is_finite()
                    && p.combat.radius > 0.
                    && p.combat.radius <= 256.
            })
            .ok_or(CoreError::Missing)?;
        stations.push(FormationStation {
            unit,
            definition: u.definition.clone(),
            radius: p.combat.radius,
            position: center,
        });
    }
    let largest = stations.iter().map(|p| p.radius).fold(0., f32::max);
    let columns = (stations.len() as f32).sqrt().ceil() as usize;
    let rows = stations.len().div_ceil(columns);
    let stride = spacing.max(2. * largest + 8.) + 2. * STATION_TOLERANCE + 1.;
    let width = (columns - 1) as f32 * stride / 2.;
    let height = (rows - 1) as f32 * stride / 2.;
    for (i, p) in stations.iter_mut().enumerate() {
        p.position = Point2::new(
            center.x + (i % columns) as f32 * stride - width,
            center.z + (i / columns) as f32 * stride - height,
        );
    }
    let radius = stations
        .iter()
        .map(|p| p.position.distance(center) + p.radius + STATION_TOLERANCE + 1.)
        .fold(0., f32::max);
    let region = Region { center, radius };
    if !valid_contract(
        region,
        &stations,
        spacing,
        STATION_TOLERANCE,
        MAX_SETTLE_SPEED,
    ) || stations.iter().any(|p| {
        p.position.x - p.radius - STATION_TOLERANCE < 0.
            || p.position.z - p.radius - STATION_TOLERANCE < 0.
            || p.position.x + p.radius + STATION_TOLERANCE > snapshot.map_size.x
            || p.position.z + p.radius + STATION_TOLERANCE > snapshot.map_size.z
    }) {
        return Err(CoreError::InvalidInput);
    }
    Ok((region, stations))
}

/// Source-sized room around the actual support, including its footprint and
/// other fixed reservations. A bounded nearest-first lattice skips occupied
/// cells rather than pushing a large formation beyond useful support range.
pub fn support_layout(
    snapshot: &ActorSnapshot,
    cohort: &[UnitId],
    support: UnitId,
    spacing: f32,
) -> Result<(Region, Vec<FormationStation>), CoreError> {
    let (_, mut stations) = layout(
        snapshot,
        cohort,
        Point2::new(snapshot.map_size.x / 2., snapshot.map_size.z / 2.),
        spacing,
    )?;
    let unit = snapshot
        .own(support)
        .filter(|u| u.role == UnitRole::Structure && u.active && u.health > 0. && u.speed == 0.)
        .ok_or(CoreError::Missing)?;
    let source = snapshot
        .profiles
        .get(&unit.definition)
        .filter(|p| p.combat.static_footprint.is_some_and(|p| p.valid()))
        .ok_or(CoreError::Missing)?;
    let largest = stations.iter().map(|p| p.radius).fold(0., f32::max);
    let stride = spacing.max(2. * largest + 8.) + 2. * STATION_TOLERANCE + 1.;
    let minimum = spacing.max(largest + source.combat.radius + 8.) + STATION_TOLERANCE;
    let excluded = cohort.iter().copied().collect::<BTreeSet<_>>();
    let bodies = shapes(snapshot, &excluded).ok_or(CoreError::Missing)?;
    let map = snapshot.known_terrain.as_ref().ok_or(CoreError::Missing)?;
    let service = map.service().map_err(|_| CoreError::Missing)?;
    let classes = cohort
        .iter()
        .map(|id| {
            snapshot
                .own_movement_classes
                .get(id)
                .cloned()
                .ok_or(CoreError::Missing)
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut cells = Vec::with_capacity(1089);
    for z in -16_i32..=16 {
        for x in -16_i32..=16 {
            cells.push((x * x + z * z, z, x));
        }
    }
    cells.sort();
    let mut points = vec![];
    for (_, z, x) in cells {
        let at = Point2::new(
            unit.position.x + x as f32 * stride,
            unit.position.z + z as f32 * stride,
        );
        let radius = largest + STATION_TOLERANCE;
        if at.distance(unit.position) < minimum
            || at.x < radius
            || at.z < radius
            || at.x + radius > snapshot.map_size.x
            || at.z + radius > snapshot.map_size.z
        {
            continue;
        }
        if !physical(&[at, at], radius, &bodies)
            || !classes
                .iter()
                .all(|class| service.passable(class, at, radius).ok() == Some(Some(true)))
        {
            continue;
        }
        points.push(at);
        if points.len() == stations.len() {
            break;
        }
    }
    if points.len() != stations.len() {
        return Err(CoreError::NoRoute);
    }
    points.sort_by(|a, b| a.z.total_cmp(&b.z).then(a.x.total_cmp(&b.x)));
    for (p, at) in stations.iter_mut().zip(points) {
        p.position = at;
    }
    let region = Region {
        center: unit.position,
        radius: stations
            .iter()
            .map(|p| p.position.distance(unit.position) + p.radius + STATION_TOLERANCE + 1.)
            .fold(0., f32::max),
    };
    if !valid_contract(
        region,
        &stations,
        spacing,
        STATION_TOLERANCE,
        MAX_SETTLE_SPEED,
    ) || !targets_clear(snapshot, &stations)
    {
        return Err(CoreError::NoRoute);
    }
    Ok((region, stations))
}

/// Fresh actor-legal threat limits for this explicit controller. Stale guards
/// from a previous generic formation never become movement authority.
pub fn movement_guards(
    snapshot: &ActorSnapshot,
    stations: &[FormationStation],
) -> BTreeMap<UnitId, RouteMovementGuard> {
    stations
        .iter()
        .map(|p| {
            let guard = RouteMovementGuard {
                minimum_ranges: snapshot
                .current_contacts()
                .filter_map(|c| {
                    snapshot
                        .profile_for_contact(c)
                        .filter(|d| d.range > 0. && d.damage > 0.)
                        .map(|d| (c.position, d.range + c.position_error + p.radius))
                })
                .collect(),
                ..Default::default()
            };
            (p.unit, guard)
        })
        .collect()
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SettlementReport {
    pub named: usize,
    pub at_station: usize,
    pub exact_scope: bool,
    pub full_bodies_inside: bool,
    pub peer_spacing_clear: bool,
    pub physical_clear: bool,
    pub measured_stationary: bool,
    pub settled: bool,
    pub held: Vec<UnitId>,
    pub targets: BTreeMap<UnitId, Point2>,
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub recovery:Vec<EscapeReport>,
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub navigation:Vec<NavigationReport>,
}

struct Shapes {
    rectangles: Vec<Rect>,
    circles: Vec<CircleBody>,
    obstacles: Vec<TerrainObstacle>,
    own_rectangles:BTreeMap<UnitId,(usize,Rect)>,
    own_circles:BTreeMap<UnitId,usize>,
}
fn shapes(snapshot: &ActorSnapshot, excluded: &BTreeSet<UnitId>) -> Option<Shapes> {
    let inventory = snapshot.known_static_blockers.as_ref()?;
    if inventory.validate().is_err() || inventory.map_size != snapshot.map_size {
        return None;
    }
    let BlockerInventory::Known { blockers } = &inventory.inventory else {
        return None;
    };
    let mut out = Shapes {
        rectangles: vec![],
        circles: vec![],
        obstacles: vec![],
        own_rectangles:BTreeMap::new(),
        own_circles:BTreeMap::new(),
    };
    for b in blockers.iter().filter(|b| b.blocks_movement) {
        out.rectangles.push(Rect {
            min: b.min,
            max: b.max,
        });
    }
    let add = |out:&mut Shapes,position:Point2,profile:&UnitProfile,error:f32,exact:Option<Rect>| -> Option<()> {
        let fixed_body=matches!(profile.role,UnitRole::Factory|UnitRole::Structure)
            || profile.role==UnitRole::Builder && profile.speed==0.;
        if fixed_body {
            profile.combat.static_footprint.filter(|f|f.valid())?;
            // Catalog size alone cannot locate the snapped native occupancy.
            // Unknown static contact anchors remain conservative/unknown.
            out.rectangles.push(exact?);
        }
        let radius=profile.combat.radius+error;
        if !radius.is_finite() || radius<0. || !fixed_body && radius==0. {return None;}
        out.circles.push(CircleBody{center:position,radius});Some(())
    };
    for u in snapshot.units.iter().filter(|u|u.health>0. && !excluded.contains(&u.id)) {
        let p=snapshot.profiles.get(&u.definition)?;
        let fixed=matches!(p.role,UnitRole::Factory|UnitRole::Structure)||p.role==UnitRole::Builder&&p.speed==0.;
        let exact=if fixed {
            let f=snapshot.own_static_occupancy.get(&u.id)?;
            if !f.valid_for(snapshot,u.id){return None;}
            Some(f.rectangle())
        }else{None};
        let index=out.rectangles.len();let circle_index=out.circles.len();add(&mut out,u.position,p,0.,exact)?;
        out.own_circles.insert(u.id,circle_index);
        if let Some(rect)=exact{out.own_rectangles.insert(u.id,(index,rect));}
    }
    for c in snapshot.current_contacts() {
        add(&mut out,c.position,snapshot.profile_for_contact(c)?,c.position_error,None)?;
    }
    // The search predicate below checks exact rectangles on every connector
    // and edge. An enclosing circle is broader than a rectangle and can mark
    // a physically clear corner-adjacent start as occupied before that predicate
    // runs. Keep exact circle-body pruning; never replace rectangles by disks.
    out.obstacles
        .extend(out.circles.iter().map(|c| TerrainObstacle {
            center: c.center,
            radius: c.radius,
        }));
    Some(out)
}
fn physical(path: &[Point2], radius: f32, bodies: &Shapes) -> bool {
    shape::evaluate_path(
        path,
        radius,
        &bodies.rectangles,
        &bodies.circles,
        None,
        0,
        0,
    )
    .admission_clear()
        == Some(true)
}
fn body_matches(snapshot: &ActorSnapshot, p: &FormationStation) -> bool {
    snapshot.own(p.unit).is_some_and(|u| {
        u.active && u.health > 0. && u.role == UnitRole::Combat && u.definition == p.definition
    }) && snapshot.profiles.get(&p.definition).is_some_and(|d| {
        d.name == p.definition
            && d.role == UnitRole::Combat
            && d.combat.radius == p.radius
    })
}
pub fn named_bodies_unchanged(snapshot: &ActorSnapshot, stations: &[FormationStation]) -> bool {
    stations.iter().all(|p| body_matches(snapshot, p))
}

pub fn inspect(
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    controlled: &[UnitId],
) -> SettlementReport {
    let SuccessCondition::SettleFormation {
        region,
        stations,
        spacing,
        tolerance,
        max_speed,
    } = &order.success
    else {
        return SettlementReport::default();
    };
    let named = stations.iter().map(|p| p.unit).collect::<BTreeSet<_>>();
    let current = controlled.iter().copied().collect::<BTreeSet<_>>();
    let mut report = SettlementReport {
        named: stations.len(),
        exact_scope: named == current && current.len() == controlled.len(),
        full_bodies_inside: true,
        peer_spacing_clear: true,
        physical_clear: true,
        measured_stationary: true,
        ..Default::default()
    };
    if !valid_contract(*region, stations, *spacing, *tolerance, *max_speed)
        || snapshot.validate().is_err()
    {
        return SettlementReport {
            exact_scope: false,
            ..report
        };
    }
    let Some(map) = snapshot.known_terrain.as_ref() else {
        return SettlementReport {
            physical_clear: false,
            ..report
        };
    };
    let Ok(service) = map.service() else {
        return SettlementReport {
            physical_clear: false,
            ..report
        };
    };
    for p in stations {
        report.targets.insert(p.unit, p.position);
        if !body_matches(snapshot, p) {
            report.held.push(p.unit);
            report.physical_clear = false;
            report.full_bodies_inside = false;
            report.measured_stationary = false;
            continue;
        }
        let u = snapshot.own(p.unit).unwrap();
        report.full_bodies_inside &=
            u.position.distance(region.center) + p.radius <= region.radius + 0.001;
        report.measured_stationary &= snapshot
            .own_kinematics
            .get(&p.unit)
            .and_then(|k| k.realized_velocity)
            .is_some_and(|v| v.x.hypot(v.z) <= *max_speed);
        report.at_station += usize::from(u.position.distance(p.position) <= *tolerance);
        let clear = shapes(snapshot, &BTreeSet::from([p.unit]));
        report.physical_clear &= snapshot
            .own_movement_classes
            .get(&p.unit)
            .is_some_and(|class| {
                service.passable(class, u.position, p.radius).ok() == Some(Some(true))
            })
            && clear.is_some_and(|b| physical(&[u.position, u.position], p.radius, &b));
    }
    for (i, a) in stations.iter().enumerate() {
        for b in &stations[i + 1..] {
            report.peer_spacing_clear &= snapshot
                .own(a.unit)
                .zip(snapshot.own(b.unit))
                .is_some_and(|(a_unit, b_unit)| {
                    a_unit.position.distance(b_unit.position) + 0.001
                        >= spacing.max(a.radius + b.radius + 8.)
                });
        }
    }
    report.settled = report.exact_scope
        && report.at_station == report.named
        && report.full_bodies_inside
        && report.peer_spacing_clear
        && report.physical_clear
        && report.measured_stationary
        && report.held.is_empty();
    report
}

/// Validate every sealed destination against currently disclosed fixed bodies,
/// public inventory and movement classes; cohort units have explicit authority
/// to move away, other bodies never silently become vacant.
pub fn targets_clear(snapshot: &ActorSnapshot, stations: &[FormationStation]) -> bool {
    let named = stations.iter().map(|p| p.unit).collect::<BTreeSet<_>>();
    let Some(bodies) = shapes(snapshot, &named) else {
        return false;
    };
    let Some(map) = snapshot.known_terrain.as_ref() else {
        return false;
    };
    let Ok(service) = map.service() else {
        return false;
    };
    stations.iter().all(|p| {
        body_matches(snapshot, p)
            && snapshot
                .own_movement_classes
                .get(&p.unit)
                .is_some_and(|class| {
                    service
                        .passable(class, p.position, p.radius + STATION_TOLERANCE)
                        .ok()
                        == Some(Some(true))
                })
            && physical(
                &[p.position, p.position],
                p.radius + STATION_TOLERANCE,
                &bodies,
            )
    })
}

fn coarse_waypoint(
    service: &TerrainService<'_>,
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    p: &FormationStation,
    guard: &RouteMovementGuard,
) -> Option<Point2> {
    if !body_matches(snapshot, p) {
        return None;
    }
    let from = snapshot.own(p.unit)?.position;
    let class = snapshot.own_movement_classes.get(&p.unit)?;
    let bodies = shapes(snapshot, &BTreeSet::from([p.unit]))?;
    let legal = |point: Point2| {
        order.region.contains(point)
            && point.x >= p.radius
            && point.z >= p.radius
            && point.x + p.radius <= snapshot.map_size.x
            && point.z + p.radius <= snapshot.map_size.z
    };
    let allows = |a: Point2, b: Point2| {
        legal(a)
            && legal(b)
            && guard.allows_segment(from, a, b)
            && physical(&[a, b], p.radius, &bodies)
    };
    if service
        .segment_passable(class, from, p.position, p.radius)
        .ok()
        == Some(Some(true))
        && allows(from, p.position)
    {
        return Some(p.position);
    }
    let route = service
        .route_with_constraints(
            class,
            from,
            p.position,
            p.radius,
            &[],
            &bodies.obstacles,
            allows,
        )
        .ok()?;
    if route.waypoints.len() > 129 || !route.waypoints.windows(2).all(|w| allows(w[0], w[1])) {
        return None;
    }
    // Prefer the furthest searched point whose ACTUAL emitted chord is clear.
    // Reintroducing the near-start cell center can reverse a turning mover on
    // every fresh observation. Every skipped point is covered by that chord, not merely
    // by a later searched polyline. Never skip a corner across a static body.
    route
        .waypoints
        .iter()
        .rev()
        .copied()
        .filter(|point| from.distance(*point) > 0.5)
        .find(|point| {
            allows(from, *point)
                && service.segment_passable(class, from, *point, p.radius).ok() == Some(Some(true))
        })
}

fn waypoint(service:&TerrainService<'_>,s:&ActorSnapshot,o:&MissionOrder,p:&FormationStation,g:&RouteMovementGuard)->Option<Point2>{
    navigation::single_waypoint(service,s,o,p,g)
}

/// The actual explicit formation controller. Outputs retain ordinary scheduler
/// ownership checks; no target, pursuit, hidden route or unknown-body bypass.
#[expect(clippy::too_many_arguments, reason = "Formation emission keeps ownership, movement guards, command identity, and optional recovery ledgers explicit.")]
fn commands_inner(
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    controlled: &[UnitId],
    roster: &Roster,
    guards: &BTreeMap<UnitId, RouteMovementGuard>,
    next_id: &mut u64,
    mut escapes:Option<&mut RefugeEscapeLedger>,
    mut navigation:Option<&mut RefugeNavigationLedger>,
) -> Result<(Vec<CommandProposal>, SettlementReport), CoreError> {
    let mut report = inspect(order, snapshot, controlled);
    let SuccessCondition::SettleFormation { stations, .. } = &order.success else {
        return Ok((vec![], report));
    };
    let mut output = vec![];
    if !report.exact_scope
        || order.validate(snapshot.tick).is_err()
        || snapshot.tick >= order.deadline
        || snapshot.tick >= order.expires
    {
        if let Some(nav)=navigation.as_deref_mut(){nav.clear();}
        return Ok((output, report));
    }
    let map = snapshot
        .known_terrain
        .as_ref()
        .and_then(|m| m.service().ok());
    let targets_known = targets_clear(snapshot, stations);
    if let Some(e)=escapes.as_deref_mut(){e.prepare_pairs(order,snapshot,roster);}
    let recovery_frame=recovery::RecoveryFrameContext::new(snapshot);
    for p in stations {
        let token = roster.token(p.unit).ok_or(CoreError::NotOwner)?;
        let default_guard = RouteMovementGuard::default();
        let guard = guards.get(&p.unit).unwrap_or(&default_guard);
        if escapes.as_deref().is_some_and(|e|e.paired_active(p.unit))
            && let Some(nav)=navigation.as_deref_mut(){nav.invalidate(p.unit);}
        let to = if targets_known && !escapes.as_deref().is_some_and(|e|e.paired_active(p.unit)) {
            map.as_ref()
                .and_then(|map| match navigation.as_deref_mut(){
                    Some(nav)=>nav.waypoint(map,snapshot,order,p,token,guard),
                    None=>waypoint(map,snapshot,order,p,guard),
                })
        } else {
            if let Some(nav)=navigation.as_deref_mut(){nav.invalidate(p.unit);}
            None
        };
        if map.is_none() && let Some(nav)=navigation.as_deref_mut(){nav.invalidate(p.unit);}
        let special=if targets_known {escapes.as_deref_mut().and_then(|e|e.command_in_context(order,snapshot,p,token,guard,&recovery_frame))}else{None};
        let command=special.unwrap_or_else(||to.map_or(CoreCommand::CancelOrders{unit:p.unit},|destination|CoreCommand::CombatIntent{unit:p.unit,destination:Some(destination),target:None,pursuit:false}));
        if matches!(command,CoreCommand::CancelOrders{..}) {report.held.push(p.unit);}
        *next_id = next_id.checked_add(1).ok_or(CoreError::InvalidInput)?;
        output.push(CommandProposal {
            id: ProposalId(*next_id),
            owner: token.owner,
            epoch: token.epoch,
            mission: Some(order.key()),
            valid_until: order.expires,
            command:command.clone(),
        });
        if let Some(e)=escapes.as_deref_mut(){e.proposal(p.unit,ProposalId(*next_id),&command,snapshot.tick);}
        if let Some(nav)=navigation.as_deref_mut(){nav.proposal(p.unit,ProposalId(*next_id),&command,snapshot.tick);}
    }
    if let Some(e)=escapes{report.recovery=e.reports();}
    if let Some(nav)=navigation{report.navigation=nav.reports();}
    report.held.sort();
    report.held.dedup();
    Ok((output, report))
}

/// Ordinary station movement stays strict full-union routing.
pub fn commands(order:&MissionOrder,s:&ActorSnapshot,controlled:&[UnitId],roster:&Roster,guards:&BTreeMap<UnitId,RouteMovementGuard>,next:&mut u64)->Result<(Vec<CommandProposal>,SettlementReport),CoreError>{
    commands_inner(order,s,controlled,roster,guards,next,None,None)
}
#[expect(clippy::too_many_arguments, reason = "Recovery emission extends the ordinary owned formation command inputs with both state ledgers.")]
pub(crate) fn commands_with_recovery(order:&MissionOrder,s:&ActorSnapshot,controlled:&[UnitId],roster:&Roster,guards:&BTreeMap<UnitId,RouteMovementGuard>,next:&mut u64,escapes:&mut RefugeEscapeLedger,navigation:&mut RefugeNavigationLedger)->Result<(Vec<CommandProposal>,SettlementReport),CoreError>{
    commands_inner(order,s,controlled,roster,guards,next,Some(escapes),Some(navigation))
}

/// Dedicated one-frame safety controller. Only already sealed escapes run off
/// policy cadence; ordinary station selection and all other policy stay due.
pub(crate) fn recovery_tick(order:&MissionOrder,s:&ActorSnapshot,roster:&Roster,next:&mut u64,
    escapes:&mut RefugeEscapeLedger)->Result<Vec<CommandProposal>,CoreError>{
    let SuccessCondition::SettleFormation{stations,..}=&order.success else{return Ok(vec![])};
    if order.validate(s.tick).is_err() || s.tick>=order.deadline.min(order.expires){return Ok(vec![])}
    let guards=movement_guards(s,stations);let mut out=vec![];
    let frame=recovery::RecoveryFrameContext::new(s);
    for p in stations.iter().filter(|p|escapes.active(p.unit)).cloned().collect::<Vec<_>>() {
        let token=roster.token(p.unit).ok_or(CoreError::NotOwner)?;
        let Some(command)=escapes.command_in_context(order,s,&p,token,&guards[&p.unit],&frame) else{continue};
        *next=next.checked_add(1).ok_or(CoreError::InvalidInput)?;
        escapes.proposal(p.unit,ProposalId(*next),&command,s.tick);
        out.push(CommandProposal{id:ProposalId(*next),owner:token.owner,epoch:token.epoch,
            mission:Some(order.key()),valid_until:order.expires,command});
    }
    Ok(out)
}
