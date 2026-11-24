//! Conditional route evidence from public passability and disclosed bodies.
//! Public static blockers are consulted only when the snapshot carries an inventory (ACH-1219): absent is the
//! legacy unknown, an unknown inventory never reads as clear. No full-world route, safe journey, future occupancy
//! or actual arrival is certified here.
use crate::armed_refuge::*;
use crate::static_footprint::PhysicalShapeFacts;
use crate::terrain::{TerrainError, TerrainObstacle,TerrainService};
use crate::terrain_route_guards::RouteMovementGuard;
use crate::*;

#[derive(Clone, Debug)]
pub struct RefugeUnitRouteEvidence {
    pub unit: UnitId,
    pub complete_polyline: Vec<Point2>,
    pub physical_static_shapes: PhysicalShapeFacts,
    pub nominal_disclosed_threat_cost: Option<f64>,
    pub current_bodies_clear:Option<bool>,
    pub used_local_fallback:bool,
    pub coarse_expanded:Option<usize>,
    pub rejected_coarse_path:Option<Vec<Point2>>,
    pub rejected_coarse_shapes:Option<PhysicalShapeFacts>,
    pub rejected_coarse_current_bodies_clear:Option<bool>,
}
/// Aggregate route searches one assessment may run (ACH-1218). One search is one `route_with_constraints` call, i.e.
/// one station of one site; 64 sites x 128 stations would otherwise be 8192. A proposal, not a measured value.
pub const MAX_ROUTE_QUERIES_PER_ASSESSMENT: usize = 256;
pub const MAX_LOCAL_PATHS_PER_ASSESSMENT:usize=8192;
pub const MAX_LOCAL_SEGMENTS_PER_ASSESSMENT:usize=24576;
#[derive(Clone,Debug)]
pub struct RefugeLocalRouteBudget {remaining_paths:usize,remaining_segments:usize,discovery:crate::brains::refuge_formation::DiscoveryBudget}
impl Default for RefugeLocalRouteBudget {
    fn default()->Self{Self::with_limits(MAX_LOCAL_PATHS_PER_ASSESSMENT,MAX_LOCAL_SEGMENTS_PER_ASSESSMENT)}
}
impl RefugeLocalRouteBudget {
    /// Callers may tighten the engineering cap; they cannot raise it.
    pub fn with_limits(paths:usize,segments:usize)->Self{Self{remaining_paths:paths.min(MAX_LOCAL_PATHS_PER_ASSESSMENT),remaining_segments:segments.min(MAX_LOCAL_SEGMENTS_PER_ASSESSMENT),discovery:Default::default()}}
    pub fn remaining(&self)->(usize,usize){(self.remaining_paths,self.remaining_segments)}
    pub fn with_discovery_limit(paths:usize,segments:usize,operations:usize)->Self{
        Self{discovery:crate::brains::refuge_formation::DiscoveryBudget::with_limit(operations),..Self::with_limits(paths,segments)}
    }
    pub fn discovery_remaining(&self)->usize{self.discovery.remaining()}
    pub fn discovery_operations(&self)->usize{self.discovery.used()}
    pub fn discovery_scratch_capacity_bytes(&self)->usize{self.discovery.peak_scratch_bytes()}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum RefugeRouteFailure {
    InvalidAuthorityOrGoal,MissingFacts,CoarseNoRoute,CoarseSearchLimit,
    CoarseUnknown,CoarseQueryBudget,LocalWorkBudget,LocalRouteSearchLimit,LocalFactsUnknown,
    PhysicalBlocked,PhysicalFactsUnknown,DiscoveryWorkBudget,DiscoveryStorageLimit,
}
#[derive(Clone,Debug)]
pub struct RefugeSiteRouteDiagnostic {
    pub support:UnitId,pub route:RefugeRoute,pub failed_unit:Option<UnitId>,
    pub failure:Option<RefugeRouteFailure>,pub coarse_failure:Option<RefugeRouteFailure>,
    pub completed_members:usize,pub coarse_queries:usize,
    pub local_candidate_paths:usize,pub local_segment_checks:usize,
    pub coarse_deferred:bool,pub local_deferred:bool,
    pub local_routes:usize,pub replaced_physically_invalid_coarse_paths:usize,
    pub discovery_operations:usize,pub discovery_scratch_capacity_bytes:usize,
}
impl RefugeRouteEvidence {
    pub fn diagnostic(&self,support:UnitId)->RefugeSiteRouteDiagnostic{
        RefugeSiteRouteDiagnostic{support,route:self.route,failed_unit:self.failed_unit,failure:self.failure,coarse_failure:self.coarse_failure,completed_members:self.units.iter().filter(|u|u.physical_static_shapes.admission_clear()==Some(true)&&u.current_bodies_clear!=Some(false)).count(),coarse_queries:self.coarse_queries,local_candidate_paths:self.local_candidate_paths,local_segment_checks:self.local_segment_checks,coarse_deferred:self.route_budget_deferred,local_deferred:self.local_budget_deferred,local_routes:self.units.iter().filter(|u|u.used_local_fallback).count(),replaced_physically_invalid_coarse_paths:self.units.iter().filter(|u|u.rejected_coarse_path.is_some()).count(),discovery_operations:self.discovery_operations,discovery_scratch_capacity_bytes:self.discovery_scratch_capacity_bytes}
    }
}

/// What an assessment's route work actually cost, and what it left undone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RouteBudgetReport {
    pub budget: usize,
    pub queries: usize,
    /// Sites whose route stayed UNKNOWN because the budget ran out before every station was searched.
    pub deferred_sites: usize,
    pub local_candidate_paths:usize,
    pub local_segment_checks:usize,
    pub local_deferred_sites:usize,
    pub discovery_operations:usize,
    pub discovery_scratch_capacity_bytes:usize,
}

#[derive(Clone, Debug)]
pub struct RefugeRouteEvidence {
    pub observed_at: Tick,
    pub route: RefugeRoute,
    pub scope: &'static str,
    pub public_static_blockers_known: bool,
    pub exposure_unknown: bool,
    pub unknown_current_threats: usize,
    pub units: Vec<RefugeUnitRouteEvidence>,
    /// The route search budget ran out before every station was searched; the route is then UNKNOWN, never clear.
    pub route_budget_deferred: bool,
    pub local_budget_deferred:bool,
    pub coarse_queries:usize,
    pub local_candidate_paths:usize,
    pub local_segment_checks:usize,
    pub failed_unit:Option<UnitId>,
    pub failure:Option<RefugeRouteFailure>,
    pub coarse_failure:Option<RefugeRouteFailure>,
    pub discovery_operations:usize,
    pub discovery_scratch_capacity_bytes:usize,
}

pub fn assess_site_route(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    site: &RefugeSite,
) -> RefugeRoute {
    measure_site_route(snapshot, order, site).route
}

pub fn measure_site_route(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    site: &RefugeSite,
) -> RefugeRouteEvidence {
    let mut budget = usize::MAX;
    measure_site_route_budgeted(snapshot, order, site, &mut budget)
}

/// `measure_site_route` with a shared search budget: each station search spends one unit, and a site whose stations
/// cannot all be searched is UNKNOWN (deferred), never blocked and never clear.
pub fn measure_site_route_budgeted(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    site: &RefugeSite,
    budget: &mut usize,
 ) -> RefugeRouteEvidence {
    measure_site_route_mode(snapshot,order,site,budget,None)
}
/// Only the explicit settled-intake consumer opts into this NoRoute fallback.
/// The original active Reach order remains the admission authority.
pub fn measure_settled_site_route_budgeted(snapshot:&ActorSnapshot,order:&MissionOrder,site:&RefugeSite,budget:&mut usize,local:&mut RefugeLocalRouteBudget)->RefugeRouteEvidence {
    measure_site_route_mode(snapshot,order,site,budget,Some(local))
}
fn measure_site_route_mode(snapshot:&ActorSnapshot,order:&MissionOrder,site:&RefugeSite,budget:&mut usize,mut local:Option<&mut RefugeLocalRouteBudget>)->RefugeRouteEvidence {
    let initial=*budget;let before=local.as_deref().map(RefugeLocalRouteBudget::remaining);
    let discovery_before=local.as_deref().map_or(0,RefugeLocalRouteBudget::discovery_operations);
    let mut evidence = RefugeRouteEvidence {
        observed_at: snapshot.tick,
        route: RefugeRoute::Unknown,
        scope: "modeled public passability and current disclosed body shapes; nominal disclosed-threat guards",
        // True only for a KNOWN inventory (known-empty or bounded-complete); absent or unknown stays false.
        public_static_blockers_known: snapshot
            .known_static_blockers
            .as_ref()
            .is_some_and(|inventory| inventory.kind() != crate::static_blockers::InventoryKind::Unknown),
        exposure_unknown: true,
        unknown_current_threats: 0,
        units: vec![],
        route_budget_deferred: false,
        local_budget_deferred:false,coarse_queries:0,local_candidate_paths:0,local_segment_checks:0,failed_unit:None,failure:Some(RefugeRouteFailure::MissingFacts),coarse_failure:None,discovery_operations:0,discovery_scratch_capacity_bytes:0,
    };
    evidence.route = query_route(snapshot, order, site, &mut evidence, budget,local.as_deref_mut());
    evidence.coarse_queries=initial-*budget;
    if let(Some((p,q)),Some(after))=(before,local.as_deref().map(RefugeLocalRouteBudget::remaining)){evidence.local_candidate_paths=p-after.0;evidence.local_segment_checks=q-after.1;}
    if let Some(local)=local{evidence.discovery_operations=local.discovery_operations()-discovery_before;evidence.discovery_scratch_capacity_bytes=local.discovery_scratch_capacity_bytes();}
    evidence
}

fn original_point_allowed(order:&MissionOrder,p:Point2)->bool{
        order.region.contains(p)
            && order.constraints.iter().all(|c| match c {
                HardConstraint::StayWithin { region } => region.contains(p),
                HardConstraint::NoPursuit => true,
                _ => false,
            })
}
fn query_route(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    site: &RefugeSite,
    evidence: &mut RefugeRouteEvidence,
    budget: &mut usize,
    mut local:Option<&mut RefugeLocalRouteBudget>,
) -> RefugeRoute {
    let legal=|p|original_point_allowed(order,p);
    // This cache cannot survive this immutable site query. Shared discovery
    // credits remain in `local` across all sites in the assessment.
    let mut roadmap=None;
    let graph_radius=site.stations.iter().map(|s|s.radius).fold(0.,f32::max);
    if order.kind != MissionKind::Withdraw
        || order.validate(snapshot.tick).is_err()
        || snapshot.tick >= order.deadline
        || !order.deviations.contains(&PermittedDeviation::Reposition)
        || !site.arrival.valid()
        || !legal(site.entry)
        || site.arrival.center.distance(order.region.center) + site.arrival.radius
            > order.region.radius
        || site.stations.iter().any(|s| !legal(s.position))
    {
        evidence.failure=Some(RefugeRouteFailure::InvalidAuthorityOrGoal);
        return RefugeRoute::Blocked;
    }
    let Some(map) = snapshot.known_terrain.as_ref() else {
        return RefugeRoute::Unknown;
    };
    let Ok(service) = map.service() else {
        return RefugeRoute::Unknown;
    };
    if site.stations.is_empty() || site.stations.len() > 128 {
        return RefugeRoute::Unknown;
    }
    let (threats, unknown) = crate::terrain_choice_facts::current_nominal_threats(snapshot);
    evidence.unknown_current_threats = unknown;
    let mut guard = RouteMovementGuard::default();
    for contact in snapshot.current_contacts() {
        if let Some(profile) = snapshot
            .profile_for_contact(contact)
            .filter(|p| p.damage > 0. && p.range > 0.)
        {
            let radius = profile.range + contact.position_error;
            if !radius.is_finite() || radius < 0. || !contact.position.finite() {
                return RefugeRoute::Unknown;
            }
            guard.minimum_ranges.push((contact.position, radius));
        }
    }
    for station in &site.stations {
        evidence.failed_unit=Some(station.unit);
        evidence.coarse_failure=None;
        let Some(unit) = snapshot
            .own(station.unit)
            .filter(|u| u.role == UnitRole::Combat && u.active && u.health > 0.)
        else {
            return RefugeRoute::Unknown;
        };
        let Some(radius) = snapshot
            .profiles
            .get(&unit.definition)
            .map(|p| p.combat.radius)
            .filter(|r| r.is_finite() && *r > 0.)
        else {
            return RefugeRoute::Unknown;
        };
        if !legal(unit.position) || !station.radius.is_finite() || station.radius < radius {
            return RefugeRoute::Blocked;
        }
        let Some(class) = snapshot.own_movement_classes.get(&unit.id) else {
            return RefugeRoute::Unknown;
        };
        let mut obstacles = vec![];
        for body in snapshot
            .units
            .iter()
            .filter(|u| u.id != unit.id && u.health > 0.)
        {
            let Some(body_radius) = snapshot
                .profiles
                .get(&body.definition)
                .map(|p| p.combat.radius)
                .filter(|r| r.is_finite() && *r > 0.)
            else {
                return RefugeRoute::Unknown;
            };
            obstacles.push(TerrainObstacle {
                center: body.position,
                radius: body_radius,
            });
        }
        if obstacles.len() > crate::terrain::MAX_TERRAIN_OBSTACLES {
            return RefugeRoute::Unknown;
        }
        if *budget == 0 {
            evidence.route_budget_deferred = true;
            evidence.failure=Some(RefugeRouteFailure::CoarseQueryBudget);
            return RefugeRoute::Unknown;
        }
        *budget -= 1;
        let result = service.route_with_constraints(
            class,
            unit.position,
            station.position,
            radius,
            &threats,
            &obstacles,
            |a, b| legal(a) && legal(b) && guard.allows_segment(unit.position, a, b),
        );
        let mut used_local=false;let mut coarse_expanded=None;
        let mut path=match result {
            Ok(route)=>{coarse_expanded=Some(route.expanded);let mut path=vec![unit.position];path.extend(route.waypoints);path},
            Err(TerrainError::NoRoute)=>{
                evidence.coarse_failure=Some(RefugeRouteFailure::CoarseNoRoute);
                let Some(local)=local.as_deref_mut()else{evidence.failure=Some(RefugeRouteFailure::CoarseNoRoute);return RefugeRoute::Blocked;};
                match perform_local_detour(snapshot,order,unit.id,station.position,radius,graph_radius,class,&service,&guard,local,&mut roadmap){
                    Ok(Some(path))=>{used_local=true;path},
                    Ok(None)=>{evidence.failure=Some(RefugeRouteFailure::CoarseNoRoute);return RefugeRoute::Blocked;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::PerRouteLimit)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::LocalRouteSearchLimit);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::SharedBudget)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::LocalWorkBudget);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::UnknownGeometry)=>{evidence.failure=Some(RefugeRouteFailure::LocalFactsUnknown);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::DiscoveryBudget)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::DiscoveryWorkBudget);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::DiscoveryStorage)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::DiscoveryStorageLimit);return RefugeRoute::Unknown;},
                }
            },
            Err(TerrainError::SearchLimit)=>{evidence.coarse_failure=Some(RefugeRouteFailure::CoarseSearchLimit);evidence.failure=evidence.coarse_failure;return RefugeRoute::Unknown;},
            Err(_)=>{evidence.coarse_failure=Some(RefugeRouteFailure::CoarseUnknown);evidence.failure=evidence.coarse_failure;return RefugeRoute::Unknown;},
        };
        let mut shapes=crate::terrain_choice_facts::measure_path_shapes(snapshot,unit.id,radius,&path);
        let mut current_bodies=if local.is_some(){crate::brains::refuge_formation::current_body_path_clear(snapshot,unit.id,radius,&path)}else{None};
        let mut rejected_path=None;let mut rejected_shapes=None;let mut rejected_bodies=None;
        // A returned coarse polyline is a proposal, never physical permission.
        // Only a KNOWN invalid coarse path may invoke the approved second trigger.
        if local.is_some()&&!used_local {
            if shapes.admission_clear().is_none()||current_bodies.is_none(){evidence.failure=Some(RefugeRouteFailure::PhysicalFactsUnknown);return RefugeRoute::Unknown;}
            if shapes.admission_clear()==Some(false)||current_bodies==Some(false){
                rejected_path=Some(path.clone());rejected_shapes=Some(shapes.clone());rejected_bodies=current_bodies;
                let shared=local.as_deref_mut().unwrap();
                match perform_local_detour(snapshot,order,unit.id,station.position,radius,graph_radius,class,&service,&guard,shared,&mut roadmap){
                    Ok(Some(replacement))=>{path=replacement;used_local=true;shapes=crate::terrain_choice_facts::measure_path_shapes(snapshot,unit.id,radius,&path);current_bodies=crate::brains::refuge_formation::current_body_path_clear(snapshot,unit.id,radius,&path);},
                    Ok(None)=>{evidence.failure=Some(RefugeRouteFailure::PhysicalBlocked);return RefugeRoute::Blocked;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::PerRouteLimit)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::LocalRouteSearchLimit);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::SharedBudget)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::LocalWorkBudget);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::UnknownGeometry)=>{evidence.failure=Some(RefugeRouteFailure::LocalFactsUnknown);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::DiscoveryBudget)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::DiscoveryWorkBudget);return RefugeRoute::Unknown;},
                    Err(crate::brains::refuge_formation::LocalDetourFailure::DiscoveryStorage)=>{evidence.local_budget_deferred=true;evidence.failure=Some(RefugeRouteFailure::DiscoveryStorageLimit);return RefugeRoute::Unknown;},
                }
            }
        }
        if local.is_some()&&current_bodies!=Some(true){evidence.failure=Some(if current_bodies==Some(false){RefugeRouteFailure::PhysicalBlocked}else{RefugeRouteFailure::PhysicalFactsUnknown});return if current_bodies==Some(false){RefugeRoute::Blocked}else{RefugeRoute::Unknown};}
        let clear=shapes.admission_clear();
        evidence.units.push(RefugeUnitRouteEvidence {
            unit: unit.id,
            nominal_disclosed_threat_cost: crate::terrain::path_threat_cost(&path, &threats).ok(),
            complete_polyline: path,
            physical_static_shapes: shapes,
            current_bodies_clear:current_bodies,used_local_fallback:used_local,coarse_expanded,rejected_coarse_path:rejected_path,rejected_coarse_shapes:rejected_shapes,rejected_coarse_current_bodies_clear:rejected_bodies,
        });
        match clear {
            Some(true) => {}
            Some(false) => {evidence.failure=Some(RefugeRouteFailure::PhysicalBlocked);return RefugeRoute::Blocked;},
            None => {evidence.failure=Some(RefugeRouteFailure::PhysicalFactsUnknown);return RefugeRoute::Unknown;},
        };
    }
    evidence.failed_unit=None;evidence.failure=None;
    RefugeRoute::KnownClear
}

#[expect(clippy::too_many_arguments, reason = "The local route boundary keeps geometry, mission authority, and charged search budgets explicit.")]
fn perform_local_detour(snapshot:&ActorSnapshot,order:&MissionOrder,unit:UnitId,to:Point2,radius:f32,graph_radius:f32,class:&str,service:&TerrainService<'_>,guard:&RouteMovementGuard,local:&mut RefugeLocalRouteBudget,roadmap:&mut Option<crate::brains::refuge_formation::Roadmap>)->Result<Option<Vec<Point2>>,crate::brains::refuge_formation::LocalDetourFailure>{
    let origin=snapshot.own(unit).ok_or(crate::brains::refuge_formation::LocalDetourFailure::UnknownGeometry)?.position;
    crate::brains::refuge_formation::bounded_body_detour_with_roadmap(snapshot,unit,to,radius,graph_radius,order.region,&mut local.remaining_paths,&mut local.remaining_segments,&mut local.discovery,roadmap,|a,b|{
        if !original_point_allowed(order,a)||!original_point_allowed(order,b)||!guard.allows_segment(origin,a,b){return Some(false);}
        let terrain=service.segment_passable(class,a,b,radius).ok().flatten();
        if terrain!=Some(true){return terrain;}
        crate::terrain_choice_facts::measure_path_shapes(snapshot,unit,radius,&[a,b]).admission_clear()
    })
}

/// Overwrites proposed route labels using fresh legal queries. KnownClear is
/// conditional on the explicit modeled scope; exposure remains unknown.
pub fn assess_actor_refuges(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    table: &ArmedDefinitionTable,
    request: &RefugeRequest,
    readiness: &[ReadinessFact],
) -> Result<ArmedRefugeAssessment, RefugeError> {
    assess_actor_refuges_budgeted(
        snapshot,
        order,
        table,
        request,
        readiness,
        &mut MAX_ROUTE_QUERIES_PER_ASSESSMENT.clone(),
    )
    .map(|(assessment, _)| assessment)
}

/// As `assess_actor_refuges`, with the aggregate route search budget explicit and a report of what it cost. A malformed
/// request is refused before the first search. Sites the budget cannot cover keep an UNKNOWN route, which the selector
/// reports as missing facts; nothing is silently scheduled beyond the budget. The caller's `budget` is spent in place,
/// so a request refused by validation leaves it untouched: proof that no search ran.
pub fn assess_actor_refuges_budgeted(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    table: &ArmedDefinitionTable,
    request: &RefugeRequest,
    readiness: &[ReadinessFact],
    budget: &mut usize,
) -> Result<(ArmedRefugeAssessment, RouteBudgetReport), RefugeError> {
    if order.key() != request.mission || order.roster_revision != request.roster_revision {
        return Err(RefugeError::InvalidFacts);
    }
    // Validate everything that needs no map BEFORE any route work.
    validate_request(snapshot, request)?;
    let initial = *budget;
    let mut report = RouteBudgetReport {
        budget: initial,
        ..RouteBudgetReport::default()
    };
    let mut legal_request = request.clone();
    for site in &mut legal_request.sites {
        let evidence = measure_site_route_budgeted(snapshot, order, site, budget);
        report.deferred_sites += usize::from(evidence.route_budget_deferred);
        site.route = evidence.route;
    }
    report.queries = initial - *budget;
    assess_refuges(snapshot, table, &legal_request, readiness).map(|a| (a, report))
}
