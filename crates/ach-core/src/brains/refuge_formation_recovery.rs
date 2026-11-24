//! One finite escape of an already-overlapped owned footprint. Ordinary
//! movement retains the strict circle + actual occupied-rectangle union.
#[cfg(test)]
#[allow(dead_code, clippy::duplicate_mod, reason = "Each frozen replay uses a different subset of the shared source facts.")]
#[path="../../tests/support/refuge_native53_retarget_v1.rs"]
mod native53_retarget_tests;
use super::*;
use crate::ground_forecast::{self, GroundMotion};
#[path="refuge_formation_pair.rs"]
mod pair;
use pair::{PairControl,PairContact};
#[derive(Clone,Debug,Default,Serialize)]
pub struct InitialCancel {pub proposal:Option<ProposalId>,pub proposed:Option<Tick>,pub issued:Option<Tick>,pub ack:bool}
#[derive(Clone,Debug,Serialize)]
pub struct OwnedCircleFloor {pub unit:UnitId,pub center:Point2,pub radius:f32,pub initial_distance:Option<f64>,pub floor:Option<f64>}
fn original_circles(s:&ActorSnapshot, originals:&[(UnitId,OwnStaticOccupancy)])->Option<Vec<OwnedCircleFloor>> {
    originals.iter().map(|(id,f)|{let u=s.own(*id)?;let profile=s.profiles.get(&u.definition)?;
        (u.speed==0. && u.position==f.reported_center && profile.combat.radius>0.).then_some(OwnedCircleFloor{unit:*id,center:u.position,radius:profile.combat.radius,initial_distance:None,floor:None})}).collect()
}
fn circle_identities_current(a:&Attempt,s:&ActorSnapshot)->bool {
    a.circle_floors.iter().all(|c|s.own(c.unit).is_some_and(|u|u.active&&u.health>0.&&(u.speed==0.||a.pair.as_ref().is_some_and(|p|p.peer==c.unit&&p.speed==u.speed&&p.definition==u.definition))&&u.position==c.center&&s.profiles.get(&u.definition).is_some_and(|p|p.combat.radius==c.radius)))
}
fn other_circles(a:&Attempt,b:&Shapes,radius:f32)->Option<Vec<CircleBody>> {
    let mut omitted=BTreeSet::new();
    for c in &a.circle_floors {
        let index=*b.own_circles.get(&c.unit)?;let actual=b.circles.get(index)?;
        if actual.center!=c.center||actual.radius!=c.radius {return None;}
        if c.floor.is_some_and(|f|f<f64::from(radius)+f64::from(c.radius)) {omitted.insert(index);}
    }
    Some(b.circles.iter().enumerate().filter(|(i,_)|!omitted.contains(i)).map(|(_,c)|*c).collect())
}
fn circle_segment_distance(a:Point2,b:Point2,c:Point2)->f64 {
    let dx=f64::from(b.x)-f64::from(a.x);let dz=f64::from(b.z)-f64::from(a.z);
    let t=if dx*dx+dz*dz>0. {((f64::from(c.x)-f64::from(a.x))*dx+(f64::from(c.z)-f64::from(a.z))*dz)/(dx*dx+dz*dz)} else {0.};let t=t.clamp(0.,1.);
    (f64::from(a.x)+dx*t-f64::from(c.x)).hypot(f64::from(a.z)+dz*t-f64::from(c.z))
}
fn circle_floor_path(a:&Attempt,path:&[Point2],radius:f32)->bool {
    a.circle_floors.iter().filter_map(|c|c.floor.map(|floor|(c,floor))).all(|(c,floor)| {
        if floor>=f64::from(radius)+f64::from(c.radius) {return true;}
        !inside_polygon(path,c.center)&&path.windows(2).all(|w|circle_segment_distance(w[0],w[1],c.center)>=floor)
    })
}
fn union_path(a:&Attempt,path:&[Point2],radius:f32,b:&Shapes)->bool {
    other_circles(a,b,radius).is_some_and(|circles|shape::evaluate_path(path,radius,&other_rectangles(b,&a.originals),&circles,None,0,0).admission_clear()==Some(true)&&circle_floor_path(a,path,radius))
}
/// Exact native immobile-circle pair correction. It is a model, not an action.
fn native_separated_point(p:Point2,radius:f32,center:Point2,other:f32)->Point2 {
    let dx=center.x-p.x;let dz=center.z-p.z;let minimum=radius+other;let d2=dx*dx+dz*dz;
    if d2>=minimum*minimum||d2<=1e-10 {return p;}
    let distance=d2.sqrt();let overlap=minimum-distance;let inverse=distance.recip();
    Point2::new(p.x-(dx*inverse)*overlap,p.z-(dz*inverse)*overlap)
}
fn half_ulp_min(lo:f32,hi:f32)->f32 {
    [lo.next_up()-lo,lo-lo.next_down(),hi.next_up()-hi,hi-hi.next_down()].into_iter().fold(f32::INFINITY,f32::min)*0.5
}
/// Prove native separation is identity for EVERY position in this endpoint box.
/// Unknown/nonidentity correction is masked, never treated as a motor forecast.
fn separation_identity_box(lo:Point2,hi:Point2,radius:f32,center:Point2,other:f32)->bool {
    if !lo.finite()||!hi.finite()||!center.finite()||lo.x>hi.x||lo.z>hi.z||lo.x<0.||lo.z<0.||!radius.is_finite()||!other.is_finite()||radius<=0.||other<=0. {return false;}
    if lo==hi {return native_separated_point(lo,radius,center,other)==lo;}
    let dx=(center.x-hi.x).max(lo.x-center.x).max(0.);let dz=(center.z-hi.z).max(lo.z-center.z).max(0.);let lower_squared=dx*dx+dz*dz;let minimum=radius+other;
    if !lower_squared.is_finite()||!minimum.is_finite(){return false;}
    if lower_squared>=minimum*minimum {return true;}
    if lower_squared<=1e-10 {return false;}
    let distance=lower_squared.sqrt();let overlap=minimum-distance;let inverse=distance.recip();
    let max_dx=(center.x-lo.x).abs().max((center.x-hi.x).abs());let max_dz=(center.z-lo.z).abs().max((center.z-hi.z).abs());
    // Each positive operation is monotone in native f32; next_up only broadens.
    let correction_x=((max_dx*inverse).next_up()*overlap).next_up();let correction_z=((max_dz*inverse).next_up()*overlap).next_up();
    correction_x.is_finite()&&correction_z.is_finite()&&correction_x<half_ulp_min(lo.x,hi.x)&&correction_z<half_ulp_min(lo.z,hi.z)
}

const MAX_PULSES: u8 = 8;
const STARTUP_TICKS: u64 = 120;
// A lease is re-proved every frame; never interrupt a certified turn merely
// because ordinary policy cadence elapsed. The sealed absolute window wins.
const PULSE_TICKS: u64 = STARTUP_TICKS;
/// Invocation-local cache with an immutable snapshot borrow. It cannot be
/// reused for a different/mutated frame; all units share one serialization.
pub(crate) struct RecoveryFrameContext<'a> {
    snapshot: &'a ActorSnapshot,
    key: std::cell::OnceCell<Option<u64>>,
}
impl<'a> RecoveryFrameContext<'a> {
    pub fn new(snapshot: &'a ActorSnapshot) -> Self {
        Self {
            snapshot,
            key: std::cell::OnceCell::new(),
        }
    }
    fn key(&self, s: &ActorSnapshot) -> Option<u64> {
        if !std::ptr::eq(self.snapshot, s) {
            return None;
        }
        *self.key.get_or_init(|| frame_key(self.snapshot))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    WaitingForBraking,
    ProposedMove,
    AwaitingMoveAck,
    Moving,
    Settling,
    Completed,
    Blocked,
}
#[derive(Clone, Copy, Debug, Default)]
enum PeerClearanceWait {
    #[default]
    Unused,
    Holding(Point2),
    Used,
}
#[derive(Clone, Debug)]
struct DriveCertificate {
    at: Tick,
    bound: DriveSpeedInterval,
    accepted: bool,
    pending: Option<(ProposalId, Tick)>,
    expected_native_time: f32,
    basis: (String, f32, CombatProfile),
    headings: [f32; 2],
}
#[derive(Clone, Debug)]
struct Attempt {
    pair: Option<PairControl>,
    key: MissionKey,
    deadline: Tick,
    expires: Tick,
    token: OwnershipToken,
    origin: Point2,
    grid: OwnRouteGrid,
    sealed_pose: Option<Point2>,
    initial_cancel: InitialCancel,
    circle_floors: Vec<OwnedCircleFloor>,
    cell: (u32, u32),
    originals: Vec<(UnitId, OwnStaticOccupancy)>,
    previous: Vec<f64>,
    phase: Phase,
    // A retired Move goal stays historical until its actual Stop is observed.
    retarget_pending: bool,
    observed_goal_blockers: BTreeSet<UnitId>,
    peer_clearance_wait: PeerClearanceWait,
    target: Option<Point2>,
    started: Option<Tick>,
    last_observed: Tick,
    candidate_count: usize,
    pulses: u8,
    pulse_started: Option<Tick>,
    qualified_tick: Option<Tick>,
    qualified_snapshot: Option<u64>,
    next_drive: Option<DriveCertificate>,
    max_envelope: f64,
    move_proposal: Option<ProposalId>,
    move_proposed: Option<Tick>,
    move_issued: Option<Tick>,
    move_ack: bool,
    stop_proposal: Option<ProposalId>,
    stop_proposed: Option<Tick>,
    stop_issued: Option<Tick>,
    stop_ack: bool,
    reason: &'static str,
}
#[derive(Default)]
#[cfg_attr(test,derive(Clone))]
pub(crate) struct RefugeEscapeLedger {
    attempts: BTreeMap<UnitId, Attempt>,
    pair_contacts:BTreeMap<(UnitId,UnitId),PairContact>,
    current_commands:BTreeMap<UnitId,(Tick,ProposalId)>,
}
#[derive(Clone, Debug, Serialize)]
pub struct EscapeReport {
    pub unit: UnitId,
    pub mission: MissionKey,
    pub original_deadline: Tick,
    pub original_expires: Tick,
    pub epoch: u64,
    pub origin: Point2,
    pub route_grid: OwnRouteGrid,
    pub sealed_cell: Option<(u32, u32)>,
    pub sealed_pose: Option<Point2>,
    pub initial_cancel: InitialCancel,
    pub original_own_circles: Vec<OwnedCircleFloor>,
    pub original_own_footprints: Vec<(UnitId, OwnStaticOccupancy)>,
    pub target: Option<Point2>,
    phase: Phase,
    pub reason: &'static str,
    pub candidate_count: usize,
    pub pulses: u8,
    pub max_pulses: u8,
    pub started: Option<Tick>,
    pub startup_ticks: u64,
    pub max_envelope: f64,
    pub qualified_tick: Option<Tick>,
    pub certified_next_drive: Option<(Tick, DriveSpeedInterval, bool)>,
    pub move_proposal: Option<ProposalId>,
    pub move_proposed: Option<Tick>,
    pub move_issued: Option<Tick>,
    pub move_ack: bool,
    pub stop_proposal: Option<ProposalId>,
    pub stop_proposed: Option<Tick>,
    pub stop_issued: Option<Tick>,
    pub stop_ack: bool,
}
fn point_distance(a: Point2, b: Point2) -> f64 {
    (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.z) - f64::from(b.z))
}
fn distance(p: Point2, r: Rect) -> f64 {
    shape::segment_rect_distance(p, p, &r)
}
fn legal(o: &MissionOrder, s: &ActorSnapshot, p: Point2, r: f32) -> bool {
    p.x >= r
        && p.z >= r
        && p.x + r <= s.map_size.x
        && p.z + r <= s.map_size.z
        && o.region.contains(p)
        && o.constraints.iter().all(|c| match c {
            HardConstraint::StayWithin { region } => region.contains(p),
            _ => true,
        })
}
fn known_zero(a: &Attempt, s: &ActorSnapshot, id: UnitId) -> bool {
    effective_motion(a, s, id).is_some_and(|(_, lo, hi)| lo == 0. && hi == 0.)
}
fn update_status(s: &ActorSnapshot, id: UnitId) -> Option<&OwnGroundUpdate> {
    s.own_ground_updates
        .get(&id)
        .filter(|f| f.valid_for(s, id) && f.alive && f.active)
}

fn moving_owned_goal_blockers(
    s: &ActorSnapshot,
    target: Point2,
    radius: f32,
    bodies: &Shapes,
) -> BTreeSet<UnitId> {
    bodies
        .own_circles
        .iter()
        .filter_map(|(&id, &index)| {
            let body = bodies.circles[index];
            (point_distance(target, body.center) <= f64::from(radius) + f64::from(body.radius)
                && s.own(id).is_some_and(|unit| unit.role == UnitRole::Combat && unit.speed > 0.)
                && update_status(s, id)
                    .is_some_and(|status| status.enabled && status.powered && !status.building && !status.stunned)
                && s.own_kinematics.get(&id).and_then(|k| k.realized_velocity)
                    .is_some_and(|v| v.x.hypot(v.z) > 1.))
                .then_some(id)
        })
        .collect()
}

fn goal_blocked_only_by_owned_ids(
    target: Point2,
    radius: f32,
    bodies: &Shapes,
    blockers: &BTreeSet<UnitId>,
) -> bool {
    if blockers.is_empty() {
        return false;
    }
    let ignored: BTreeSet<_> = blockers
        .iter()
        .filter_map(|id| bodies.own_circles.get(id).copied())
        .collect();
    let other = bodies
        .circles
        .iter()
        .enumerate()
        .filter(|(index, _)| !ignored.contains(index))
        .map(|(_, body)| *body)
        .collect::<Vec<_>>();
    shape::evaluate_path(&[target; 2], radius, &bodies.rectangles, &other, None, 0, 0)
        .admission_clear() == Some(true)
}

fn certify_stopped_hold(
    a: &mut Attempt,
    o: &MissionOrder,
    s: &ActorSnapshot,
    p: &FormationStation,
    guard: &RouteMovementGuard,
) -> bool {
    let Some(maximum) = qualify(a, o, s, p, guard, None) else {
        return false;
    };
    a.max_envelope = a.max_envelope.max(maximum);
    a.qualified_tick = Some(s.tick);
    a.qualified_snapshot = frame_key(s);
    a.qualified_snapshot.is_some() && certify_next(a, s, p.unit, None).is_some()
}

fn motion_basis(s: &ActorSnapshot, id: UnitId) -> Option<(String, f32, CombatProfile)> {
    let u = s.own(id)?;
    Some((
        u.definition.clone(),
        u.speed,
        s.profiles.get(&u.definition)?.combat,
    ))
}
fn effective_motion(
    a: &Attempt,
    s: &ActorSnapshot,
    id: UnitId,
) -> Option<(GroundMotion, f32, f32)> {
    let (motion, mut lower, mut upper) = current_motion(s, id)?;
    if let Some(c) = a.next_drive.as_ref().filter(|c| {
        c.at == s.tick
            && c.accepted
            && update_status(s, id).is_some_and(|f| f.combat_time == c.expected_native_time)
            && s.own_kinematics
                .get(&id)
                .is_some_and(|m| c.headings.contains(&m.heading))
            && motion_basis(s, id).as_ref() == Some(&c.basis)
            && s.own_route_grid == Some(a.grid)
            && s.own(id)
                .is_some_and(|u| a.grid.cell(u.position) == Some(a.cell))
    }) {
        lower = lower.max(c.bound.lower);
        upper = upper.min(c.bound.upper);
        if lower > upper {
            return None;
        }
    }
    Some((motion, lower, upper))
}
fn certify_next(
    a: &mut Attempt,
    s: &ActorSnapshot,
    id: UnitId,
    goal: Option<Point2>,
) -> Option<()> {
    let (motion, lower, upper) = effective_motion(a, s, id)?;
    let u = s.own(id)?;
    let status = update_status(s, id)?;
    let expected_native_time = status.combat_time + ground_forecast::STEP;
    if expected_native_time <= status.combat_time {
        return None;
    }
    let updater = true;
    let heading = ground_forecast::native_first_control(u.position, u.speed, goal, motion)?.1;
    let (lower, upper) = ground_forecast::next_control_interval(
        u.position, u.speed, goal, motion, lower, upper, updater,
    )?;
    a.next_drive = Some(DriveCertificate {
        at: Tick(s.tick.0.checked_add(1)?),
        bound: DriveSpeedInterval { lower, upper },
        accepted: if goal.is_some() {
            a.phase == Phase::Moving && a.move_ack
        } else {
            a.stop_ack
        },
        pending: None,
        expected_native_time,
        basis: motion_basis(s, id)?,
        headings: [motion.heading, heading],
    });
    Some(())
}

fn other_rectangles(b: &Shapes, originals: &[(UnitId, OwnStaticOccupancy)]) -> Vec<Rect> {
    let omitted = originals
        .iter()
        .filter_map(|(id, _)| b.own_rectangles.get(id).map(|v| v.0))
        .collect::<BTreeSet<_>>();
    b.rectangles
        .iter()
        .enumerate()
        .filter(|(i, _)| !omitted.contains(i))
        .map(|(_, r)| *r)
        .collect()
}
fn frame_key(s: &ActorSnapshot) -> Option<u64> {
    Some(
        serde_json::to_vec(s)
            .ok()?
            .iter()
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
            }),
    )
}
fn block(a: &mut Attempt, reason: &'static str) {
    if let Some(p)=a.pair.as_mut()&& p.termination.stop_delivery.is_empty(){p.termination.stop_delivery="blocked_stop_delivery_unknown";}
    a.phase = Phase::Blocked;
    a.qualified_tick = None;
    a.reason = reason;
}
fn corners(lo: Point2, hi: Point2) -> [Point2; 4] {
    [lo, Point2::new(lo.x, hi.z), hi, Point2::new(hi.x, lo.z)]
}
fn box_distance(lo: Point2, hi: Point2, r: Rect) -> f64 {
    let dx = (f64::from(r.min.x) - f64::from(hi.x))
        .max(f64::from(lo.x) - f64::from(r.max.x))
        .max(0.);
    let dz = (f64::from(r.min.z) - f64::from(hi.z))
        .max(f64::from(lo.z) - f64::from(r.max.z))
        .max(0.);
    dx.hypot(dz)
}
fn hull(a: (Point2, Point2), b: (Point2, Point2)) -> Vec<Point2> {
    let mut points = corners(a.0, a.1)
        .into_iter()
        .chain(corners(b.0, b.1))
        .collect::<Vec<_>>();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.z.total_cmp(&b.z)));
    points.dedup();
    let cross = |a: Point2, b: Point2, c: Point2| {
        (f64::from(b.x) - f64::from(a.x)) * (f64::from(c.z) - f64::from(a.z))
            - (f64::from(b.z) - f64::from(a.z)) * (f64::from(c.x) - f64::from(a.x))
    };
    let mut lower: Vec<Point2> = vec![];
    for p in &points {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0. {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<Point2> = vec![];
    for p in points.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0. {
            upper.pop();
        }
        upper.push(*p);
    }
    if lower.len() > 1 {
        lower.pop();
        upper.pop();
        lower.extend(upper);
    }
    lower.push(lower[0]);
    lower
}
fn inside_polygon(path: &[Point2], p: Point2) -> bool {
    path.len() >= 4
        && path.windows(2).all(|w| {
            (f64::from(w[1].x) - f64::from(w[0].x)) * (f64::from(p.z) - f64::from(w[0].z))
                - (f64::from(w[1].z) - f64::from(w[0].z)) * (f64::from(p.x) - f64::from(w[0].x))
                >= 0.
        })
}
fn polygon_other(
    path: &[Point2],
    radius: f32,
    rectangles: &[Rect],
    circles: &[CircleBody],
) -> bool {
    // Perimeter distance suffices unless the obstacle lies inside the hull.
    // Intersections and mover vertices inside an obstacle are already caught
    // by the shared complete segment/rectangle predicate.
    !rectangles.iter().any(|r| inside_polygon(path, r.min))
        && !circles.iter().any(|c| inside_polygon(path, c.center))
        && shape::evaluate_path(path, radius, rectangles, circles, None, 0, 0).admission_clear()
            == Some(true)
}
fn current_motion(s: &ActorSnapshot, id: UnitId) -> Option<(GroundMotion, f32, f32)> {
    let u = s.own(id)?;
    let p = &s.profiles.get(&u.definition)?.combat;
    let k = s.own_kinematics.get(&id)?;
    let bound = s.own_ground_motion.get(&id)?.drive_speed?;
    let m = GroundMotion {
        heading: k.heading,
        velocity: Point2::new(0., 0.),
        acceleration: p.acceleration,
        braking: p.braking,
        turn_rate_degrees: p.turn_rate_degrees,
        reverse_speed: p.reverse_speed,
        turn_in_place: p.turn_in_place,
        turn_in_place_angle_limit: p.turn_in_place_angle_limit,
    };
    (p.ground_movement
        && m.valid(u.speed)
        && bound.lower.is_finite()
        && bound.upper.is_finite()
        && bound.lower <= bound.upper
        && bound.lower >= -p.reverse_speed
        && bound.upper <= u.speed)
        .then_some((m, bound.lower, bound.upper))
}
/// Receding one-update safety lease, including synchronous Cancel and the
/// ENTIRE possible braking tail. It is valid only under the opt-in per-frame
/// adapter contract (one physics update, immediate apply, next-frame feedback).
/// Bounds are partitioned for precision; every partition is enclosed, never
/// sampled as an assumed extremum. All current bodies/terrain/guards are used.
fn qualify(
    a: &Attempt,
    o: &MissionOrder,
    s: &ActorSnapshot,
    p: &FormationStation,
    guard: &RouteMovementGuard,
    goal: Option<Point2>,
) -> Option<f64> {
    // Cancel clears orders but native automatic acquisition is independent.
    // With a current hostile contact, a fixed-heading braking promise is not
    // available here. Ordinary strict routing remains available after clear.
    if s.current_contacts().next().is_some() {
        return None;
    }
    let grid = s
        .own_route_grid
        .filter(|g| g.valid_for(s.map_size) && *g == a.grid)?;
    if grid.cell(s.own(p.unit)?.position) != Some(a.cell)
        || goal.is_some_and(|g| grid.cell(g) != Some(a.cell))
    {
        return None;
    }
    a.sealed_pose?;
    let u = s.own(p.unit)?;
    let b = shapes(s, &BTreeSet::from([p.unit]))?;
    let (motion, lower, upper) = effective_motion(a, s, p.unit)?;
    update_status(s, p.unit)?;
    let terrain = s.known_terrain.as_ref()?.service().ok()?;
    let class = s.own_movement_classes.get(&p.unit)?;
    pair::held_geometry(a,o,s,p.unit)?;
    let other = other_rectangles(&b, &a.originals);
    let circles=other_circles(a,&b,p.radius)?;
    let check = |low: f32, high: f32| -> Option<f64> {
        let mut maximum = 0f64;
        for control in if goal.is_some() {
            vec![goal, None]
        } else {
            vec![None]
        } {
            let boxes =
                ground_forecast::stop_envelope(u.position, u.speed, control, motion, low, high)?;
            for w in boxes.windows(2) {
                let lo = Point2::new(w[0].0.x.min(w[1].0.x), w[0].0.z.min(w[1].0.z));
                let hi = Point2::new(w[0].1.x.max(w[1].1.x), w[0].1.z.max(w[1].1.z));
                let swept = hull(w[0], w[1]);
                // A fixed-heading step and its Cancel tail may not move a coordinate
                // toward any originally overlapped rectangle. This is a sufficient
                // monotonic-distance proof, including all interval interiors.
                for (_, f) in &a.originals {
                    let r = f.rectangle();
                    if (u.position.x >= r.max.x && lo.x < u.position.x)
                        || (u.position.x <= r.min.x && hi.x > u.position.x)
                        || (u.position.z >= r.max.z && lo.z < u.position.z)
                        || (u.position.z <= r.min.z && hi.z > u.position.z)
                        || box_distance(lo, hi, r)
                            < distance(u.position, r).min(f64::from(p.radius))
                    {
                        return None;
                    }
                }
                if !polygon_other(&swept, p.radius, &other, &circles)
                    || !circle_floor_path(a,&swept,p.radius)
                    || !a.circle_floors.iter().filter(|c|c.floor.is_some_and(|f|f<f64::from(p.radius)+f64::from(c.radius))).all(|c|
                        w.iter().all(|(lo,hi)|pair::original_identity(a,*lo,*hi,p.radius,c))) {
                    return None;
                }
                for q in corners(lo, hi) {
                    maximum = maximum.max(point_distance(q, a.origin));
                    if maximum > 64. || grid.cell(q) != Some(a.cell) || !legal(o, s, q, p.radius) {
                        return None;
                    }
                }
                if swept
                    .windows(2)
                    .any(|w| !guard.allows_segment(a.origin, w[0], w[1]))
                    || guard
                        .minimum_ranges
                        .iter()
                        .any(|(center, radius)| *radius > 0. && inside_polygon(&swept, *center))
                {
                    return None;
                }
                let center = Point2::new((lo.x + hi.x) * 0.5, (lo.z + hi.z) * 0.5);
                let extent = corners(lo, hi)
                    .iter()
                    .map(|q| point_distance(center, *q))
                    .fold(0f64, f64::max);
                let enclosing = (f64::from(p.radius) + extent) as f32;
                if terrain.passable(class, center, enclosing.next_up()).ok() != Some(Some(true)) {
                    return None;
                }
            }
        }
        Some(maximum)
    };
    let mut ranges = vec![(lower, upper)];
    let mut work = 0usize;
    let mut maximum = 0f64;
    while let Some((low, high)) = ranges.pop() {
        work += 1;
        if work > 256 {
            return None;
        }
        if let Some(bound) = check(low, high) {
            maximum = maximum.max(bound);
            continue;
        }
        // Conservative boxes can lose speed/position correlation near a circle
        // tangency. Refine the COMPLETE interval; no midpoint becomes a fact.
        let middle = ((f64::from(low) + f64::from(high)) * 0.5) as f32;
        if middle <= low || middle >= high {
            return None;
        }
        ranges.push((middle, high));
        ranges.push((low, middle));
    }
    Some(maximum)
}
impl RefugeEscapeLedger {
    pub fn solo_initial_cancel_ids(&self, tick: Tick) -> BTreeSet<ProposalId> {
        self.attempts
            .iter()
            .filter_map(|(unit, attempt)| {
                let cancel = &attempt.initial_cancel;
                let proposal = cancel.proposal?;
                (attempt.pair.is_none()
                    && attempt.phase == Phase::WaitingForBraking
                    && attempt.sealed_pose.is_none()
                    && attempt.last_observed == tick
                    && tick < attempt.deadline.min(attempt.expires)
                    && cancel.proposed == Some(tick)
                    && cancel.issued.is_none()
                    && !cancel.ack
                    && self.current_commands.get(unit) == Some(&(tick, proposal)))
                    .then_some(proposal)
            })
            .collect()
    }

    pub fn completion_ready(&self) -> bool {
        self.attempts.values().all(|a| a.phase == Phase::Completed)
    }
    pub fn active(&self, id: UnitId) -> bool {
        let id=self.pair_owner(id).unwrap_or(id);
        self.attempts
            .get(&id)
            .is_some_and(|a| a.phase != Phase::Completed)
    }
    pub fn observe(
        &mut self,
        o: &MissionOrder,
        s: &ActorSnapshot,
        roster: &Roster,
        feedback: &AdapterFeedback,
    ) {
        for (&id, a) in &mut self.attempts {
            if a.phase==Phase::Blocked {Self::observe_terminal_cancel(a,s,id,feedback);}
            if matches!(a.phase, Phase::Blocked | Phase::Completed) {
                continue;
            }
            a.qualified_tick = None;
            if a.last_observed.0.checked_add(1) != Some(s.tick.0) {
                block(a, "escape_control_cadence_gap");
                continue;
            }
            a.last_observed = s.tick;
            if let Some(peer)=a.pair.as_mut() {
                if !peer.current(o,s,roster) || !peer.stopped(s) {block(a,"pair_peer_binding_pose_or_source_stop_changed");continue;}
                for result in &feedback.commands {
                    if peer.hold.proposal==Some(result.proposal) {
                        if peer.hold.issued.is_none_or(|t| t.0.checked_add(1) != Some(s.tick.0))||!result.accepted {
                            block(a,"pair_hold_rejected_or_transport_unknown");break;
                        }
                        peer.hold.ack=true;
                    }
                }
                if a.phase==Phase::Blocked{continue;}
                let peer=a.pair.as_mut().unwrap();
                if peer.hold.issued.is_some_and(|t|s.tick>t)&&!peer.hold.ack {block(a,"pair_hold_ack_missing");continue;}
                if peer.hold.issued.is_none(){peer.hold.proposal=None;peer.hold.proposed=None;}
            }
            for result in &feedback.commands {
                if a.initial_cancel.proposal == Some(result.proposal) {
                    if a.initial_cancel.issued.is_none_or(|t| t.0.checked_add(1) != Some(s.tick.0)) || !result.accepted {
                        block(a,"initial_cancel_rejected_or_transport_unknown");break;
                    }
                    a.initial_cancel.ack=true;
                    continue;
                }
                let (issued, is_move) = if a.move_proposal == Some(result.proposal) {
                    (a.move_issued, true)
                } else if a.stop_proposal == Some(result.proposal) {
                    (a.stop_issued, false)
                } else {
                    continue;
                };
                if issued.is_none_or(|tick| tick.0.checked_add(1) != Some(s.tick.0)) {
                    block(a, "escape_ack_transport_lag_unsupported");
                    break;
                }
                if !result.accepted {
                    block(a, "native_escape_or_stop_rejected");
                    break;
                }
                if let Some(c) = a.next_drive.as_mut().filter(|c| {
                    c.at == s.tick && c.pending == Some((result.proposal, issued.unwrap()))
                }) {
                    c.accepted = true;
                }
                if is_move {
                    a.move_ack = true;
                    if a.phase == Phase::AwaitingMoveAck {
                        a.phase = Phase::Moving;
                    }
                } else {
                    a.stop_ack = true;
                }
            }
            if a.phase == Phase::Blocked {
                continue;
            }
            if a.sealed_pose.is_none() && a.initial_cancel.issued.is_some_and(|t|s.tick>t) && !a.initial_cancel.ack {
                block(a,"initial_cancel_ack_missing");continue;
            }
            if a.sealed_pose.is_none() && a.initial_cancel.issued.is_none() {
                // A suppressed defensive Cancel is not a Move attempt or a stop proof.
                a.initial_cancel.proposal=None;a.initial_cancel.proposed=None;
            }
            if a.phase == Phase::ProposedMove {
                block(a, "escape_move_proposal_not_issued");
                continue;
            }
            if a.phase == Phase::Settling && a.stop_proposal.is_some() && a.stop_issued.is_none() {
                block(a, "escape_stop_proposal_not_issued");
                continue;
            }
            if a.phase == Phase::AwaitingMoveAck {
                block(a, "escape_move_ack_missing");
                continue;
            }
            if a.stop_issued.is_some_and(|t| s.tick > t) && !a.stop_ack {
                block(a, "escape_stop_ack_missing");
                continue;
            }
            let Some(u) = s.own(id).filter(|u| u.active && u.health > 0.) else {
                block(a, "escape_member_unavailable");
                continue;
            };
            if o.key() != a.key
                || o.deadline != a.deadline || o.expires != a.expires
                || roster.token(id) != Some(a.token)
                || s.tick >= a.deadline.min(a.expires)
                || a.started
                    .is_some_and(|t| s.tick.0.saturating_sub(t.0) > STARTUP_TICKS)
                || point_distance(u.position, a.origin) > 64.
            {
                block(a, "escape_authority_or_original_cap_changed");
                continue;
            }
            if a.next_drive.as_ref().is_some_and(|c| {
                c.at == s.tick
                    && c.accepted
                    && update_status(s, id).is_none_or(|f| f.combat_time != c.expected_native_time)
            }) {
                block(a, "escape_native_update_count_or_status_unknown");
                continue;
            }
            if a.next_drive.as_ref().is_some_and(|c| {
                c.at == s.tick
                    && c.accepted
                    && s.own_kinematics
                        .get(&id)
                        .is_none_or(|m| !c.headings.contains(&m.heading))
            }) {
                block(a, "escape_native_control_heading_deviation");
                continue;
            }
            if s.own_route_grid != Some(a.grid) || a.sealed_pose.is_some() && a.grid.cell(u.position) != Some(a.cell) {
                block(a, "escape_native_grid_or_sealed_cell_changed");
                continue;
            }
            if a.originals
                .iter()
                .any(|(id, f)| s.own_static_occupancy.get(id) != Some(f) || !f.valid_for(s, *id))
            {
                block(a, "escape_own_anchor_changed_or_unknown");
                continue;
            }
            if !circle_identities_current(a,s) {block(a,"escape_original_circle_identity_changed_or_unknown");continue;}
            // Prior native braking is not admitted recovery motion. No control
            // cell or monotonic trajectory exists until a real source-known stop.
            if a.sealed_pose.is_none() {continue;}
            let Some(b) = shapes(s, &BTreeSet::from([id])) else {
                block(a, "escape_body_shape_unknown");
                continue;
            };
            let Some(radius) = s.profiles.get(&u.definition).map(|p| p.combat.radius) else {
                block(a, "escape_body_shape_unknown");
                continue;
            };
            if !union_path(a, &[u.position, u.position], radius, &b) {
                block(a, "escape_other_body_overlap");
                continue;
            }
            let now = a
                .originals
                .iter()
                .map(|(_, f)| distance(u.position, f.rectangle()).min(f64::from(radius)))
                .collect::<Vec<_>>();
            if now.iter().zip(&a.previous).any(|(n, p)| n < p) {
                block(a, "escape_overlap_increased");
                continue;
            }
            a.previous = now;
            for c in &mut a.circle_floors {
                if let Some(floor)=c.floor {
                    let current=point_distance(u.position,c.center);
                    if current<floor {block(a,"escape_original_circle_overlap_increased");break;}
                    c.floor=Some(current.min(f64::from(radius)+f64::from(c.radius)));
                }
            }
            if a.phase==Phase::Blocked {continue;}
            let native_arrival = a.target.is_some_and(|g| {
                let dx = g.x - u.position.x;
                let dz = g.z - u.position.z;
                dx * dx + dz * dz < 0.25
            }) && s
                .own_ground_motion
                .get(&id)
                .is_some_and(|m| m.route_destination.is_none() && m.braking_only);
            if a.phase == Phase::Moving
                && (native_arrival
                    || physical(&[u.position, u.position], radius, &b)
                    || a.pulse_started
                        .is_some_and(|t| s.tick.0.saturating_sub(t.0) >= PULSE_TICKS))
            {
                a.phase = Phase::Settling;
                a.reason = "pulse_wait_actual_stop_and_source_braking";
            }
        }
        self.prepare_pairs(o,s,roster);
    }
    #[cfg(test)]
    pub fn command(
        &mut self,
        o: &MissionOrder,
        s: &ActorSnapshot,
        p: &FormationStation,
        token: OwnershipToken,
        guard: &RouteMovementGuard,
    ) -> Option<CoreCommand> {
        let frame = RecoveryFrameContext::new(s);
        self.command_in_context(o, s, p, token, guard, &frame)
    }
    pub fn command_in_context(
        &mut self,
        o: &MissionOrder,
        s: &ActorSnapshot,
        p: &FormationStation,
        token: OwnershipToken,
        guard: &RouteMovementGuard,
        frame: &RecoveryFrameContext<'_>,
    ) -> Option<CoreCommand> {
        if self.pair_owner(p.unit).is_some(){return self.peer_command(p.unit,o,s,token);}
        // A completed escape is a historical receipt, never a new recovery
        // permission. Ordinary routing/ownership/geometry gates resume under
        // the unchanged live mission; transient recovery proofs are retired.
        if self.attempts.get(&p.unit).is_some_and(|a| a.phase == Phase::Completed
            && a.key == o.key() && a.deadline == o.deadline && a.expires == o.expires
            && a.token == token && s.tick < a.deadline.min(a.expires)) {
            return None;
        }
        let Some(u) = s.own(p.unit) else {
            if let Some(a) = self.attempts.get_mut(&p.unit) {
                block(a, "escape_current_member_unknown");
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            }
            return None;
        };
        let Some(b) = shapes(s, &BTreeSet::from([p.unit])) else {
            if let Some(a) = self.attempts.get_mut(&p.unit) {
                block(a, "escape_current_body_shape_unknown");
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            }
            return None;
        };
        if let std::collections::btree_map::Entry::Vacant(e) = self.attempts.entry(p.unit) {
            if physical(&[u.position, u.position], p.radius, &b) {
                return None;
            }
            let Some(grid) = s.own_route_grid.filter(|g| g.valid_for(s.map_size)) else {
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            };
            let Some(cell) = grid.cell(u.position) else {
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            };
            let originals = b
                .own_rectangles
                .iter()
                .filter(|(_, (_, r))| distance(u.position, *r) <= f64::from(p.radius))
                .filter_map(|(id, _)| s.own_static_occupancy.get(id).map(|f| (*id, f.clone())))
                .collect::<Vec<_>>();
            if originals.is_empty() {
                return None;
            }
            let previous = originals
                .iter()
                .map(|(_, f)| distance(u.position, f.rectangle()).min(f64::from(p.radius)))
                .collect();
            e.insert(Attempt {
                    pair:None,
                    key: o.key(),
                    deadline: o.deadline,
                    expires: o.expires,
                    token,
                    origin: u.position,
                    sealed_pose: None,
                    initial_cancel: InitialCancel::default(),
                    circle_floors: original_circles(s, &originals).unwrap_or_default(),
                    grid,
                    cell,
                    originals,
                    previous,
                    phase: Phase::WaitingForBraking,
                    retarget_pending: false,
                    observed_goal_blockers: Default::default(),
                    peer_clearance_wait: PeerClearanceWait::Unused,
                    target: None,
                    started: None,
                    last_observed: s.tick,
                    candidate_count: 0,
                    pulses: 0,
                    pulse_started: None,
                    qualified_tick: None,
                    qualified_snapshot: None,
                    next_drive: None,
                    max_envelope: 0.,
                    move_proposal: None,
                    move_proposed: None,
                    move_issued: None,
                    move_ack: false,
                    stop_proposal: None,
                    stop_proposed: None,
                    stop_issued: None,
                    stop_ack: false,
                    reason: "wait_source_certified_initial_braking",
                });
        }
        let a = self.attempts.get_mut(&p.unit).unwrap();
        if a.phase == Phase::Blocked {
            return Some(CoreCommand::CancelOrders { unit: p.unit });
        }
        if a.key != o.key() || a.deadline != o.deadline || a.expires != o.expires || s.tick>=a.deadline.min(a.expires) || a.token != token || a.last_observed != s.tick {
            block(a, "escape_key_epoch_or_current_tick_changed");
        }
        if a.phase == Phase::Completed {
            return None;
        }
        if a.sealed_pose.is_none() && a.pair.is_none() && a.circle_floors.len()!=a.originals.len() {
            block(a,"initial_original_circle_identity_unknown");return Some(CoreCommand::CancelOrders{unit:p.unit});
        }
        let stopped = known_zero(a, s, p.unit)
            && s.own_ground_motion
                .get(&p.unit)
                .is_some_and(|m| m.braking_only && m.route_destination.is_none())
            && s.own_kinematics
                .get(&p.unit)
                .and_then(|m| m.realized_velocity)
                .is_some_and(|v| v.x.hypot(v.z) <= 1.);
        if a.phase == Phase::Settling && a.stop_ack && stopped {
            let Some(maximum) = qualify(a, o, s, p, guard, None) else {
                block(a, "escape_stop_boundary_not_currently_qualified");
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            };
            a.max_envelope = a.max_envelope.max(maximum);
            a.qualified_tick = Some(s.tick);
            a.qualified_snapshot = frame.key(s);
            if a.qualified_snapshot.is_none() {
                block(a, "escape_snapshot_context_unavailable");
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            }
            if physical(&[u.position, u.position], p.radius, &b) {
                a.phase = Phase::Completed;
                a.retarget_pending = false;
                a.reason = "actual_full_union_clear_and_source_certified_stop";
                return None;
            }
            if a.retarget_pending {
                // The old goal retires only after the correlated Stop ACK and
                // current source-certified zero drive, within the same attempt.
                a.target = None;
                a.retarget_pending = false;
            }
            a.phase = Phase::WaitingForBraking;
        }
        if let PeerClearanceWait::Holding(goal) = a.peer_clearance_wait {
            if a.phase != Phase::WaitingForBraking || !a.stop_ack || !stopped {
                block(a, "escape_peer_clearance_stop_not_qualified");
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            }
            if physical(&[goal; 2], p.radius, &b) {
                if qualify(a, o, s, p, guard, None).is_none() {
                    block(a, "escape_peer_clearance_stop_not_qualified");
                    return Some(CoreCommand::CancelOrders { unit: p.unit });
                }
                a.peer_clearance_wait = PeerClearanceWait::Used;
            } else {
                if !goal_blocked_only_by_owned_ids(goal, p.radius, &b, &a.observed_goal_blockers) {
                    block(a, "escape_peer_clearance_blocker_changed");
                } else if !certify_stopped_hold(a, o, s, p, guard) {
                    block(a, "escape_peer_clearance_stop_not_qualified");
                }
                return Some(CoreCommand::CancelOrders { unit: p.unit });
            }
        }
        if a.phase == Phase::WaitingForBraking
            && update_status(s, p.unit)
                .is_none_or(|f| !f.enabled || !f.powered || f.building || f.stunned)
        {
            a.reason = "waiting_actual_own_ground_updater_status";
            return Some(CoreCommand::CancelOrders { unit: p.unit });
        }
        if a.phase == Phase::WaitingForBraking
            && a.pulses == 0
            && a.target.is_none()
            && s.current_contacts().next().is_some()
        {
            a.reason = "waiting_current_contact_cannot_certify_cancel_braking";
            return Some(CoreCommand::CancelOrders { unit: p.unit });
        }
        if a.phase == Phase::WaitingForBraking && stopped {
            if a.sealed_pose.is_none() {
                if !a.initial_cancel.ack || a.pair.as_ref().is_some_and(|p|!p.hold.ack||!p.stopped(s)) {a.reason="waiting_real_initial_cancel_ack";return Some(CoreCommand::CancelOrders{unit:p.unit});}
                let Some(cell)=a.grid.cell(u.position) else {block(a,"initial_stopped_cell_unknown");return Some(CoreCommand::CancelOrders{unit:p.unit});};
                a.cell=cell;a.sealed_pose=Some(u.position);
                a.previous=a.originals.iter().map(|(_,f)|distance(u.position,f.rectangle()).min(f64::from(p.radius))).collect();
                for c in &mut a.circle_floors {
                    let d=point_distance(u.position,c.center);
                    if d<=f64::from(p.radius)+f64::from(c.radius) {c.initial_distance=Some(d);c.floor=Some(d);}
                }
                if !circle_identities_current(a,s) || !union_path(a,&[u.position,u.position],p.radius,&b)
                    || !a.circle_floors.iter().filter(|c|c.floor.is_some()).all(|c|pair::original_identity(a,u.position,u.position,p.radius,c)) {
                    block(a,"initial_stopped_union_or_separation_not_certified");return Some(CoreCommand::CancelOrders{unit:p.unit});
                }
                a.reason="initial_cancel_ack_and_source_stop_sealed_motion_cell";
            }
            if physical(&[u.position, u.position], p.radius, &b) {
                let Some(maximum) = qualify(a, o, s, p, guard, None) else {
                    block(a, "escape_braking_boundary_not_currently_qualified");
                    return Some(CoreCommand::CancelOrders { unit: p.unit });
                };
                a.max_envelope = a.max_envelope.max(maximum);
                a.qualified_tick = Some(s.tick);
                a.qualified_snapshot = frame.key(s);
                if a.qualified_snapshot.is_none() {
                    block(a, "escape_snapshot_context_unavailable");
                    return Some(CoreCommand::CancelOrders { unit: p.unit });
                }
                a.phase = Phase::Completed;
                a.reason = "braking_alone_restored_full_union_clear";
                return None;
            }
            if a.pulses > 0
                && a.target.is_some_and(|g| {
                    let dx = g.x - u.position.x;
                    let dz = g.z - u.position.z;
                    dx * dx + dz * dz < 0.25
                })
            {
                block(a, "escape_native_arrival_stopped_before_full_union_clear");
            } else if a.pulses >= MAX_PULSES {
                block(a, "escape_eight_pulse_cap_exhausted");
            } else {
                if a.target.is_none() {
                    // One attempt owns one finite search allowance, including
                    // any later search after an acknowledged safe stop.
                    let mut selected = None;
                    let mut wait_target = None;
                    let mut seen=BTreeSet::new();let mut tested=a.candidate_count;
                    if let Some((motion, 0., 0.)) = effective_motion(a, s, p.unit) {
                        let terrain = s.known_terrain.as_ref().and_then(|t| t.service().ok());
                        let class = s.own_movement_classes.get(&p.unit);
                        if let (Some(terrain), Some(class)) = (terrain, class) {
                            'candidate: for length in [16., 32., 48., 64.] {
                                for (x, z) in [
                                    (1f32, 0f32),
                                    (1., 1.),
                                    (1., -1.),
                                    (0., 1.),
                                    (0., -1.),
                                    (-1., 0.),
                                    (-1., 1.),
                                    (-1., -1.),
                                ] {
                                    let norm = (x * x + z * z).sqrt();
                                    let (low, high) = a.grid.bounds(a.cell);
                                    if low.x > high.x || low.z > high.z {
                                        continue;
                                    }
                                    let base=a.sealed_pose?;
                                    let dx=x/norm;let dz=z/norm;let mut ray_length: f32=length;
                                    for (v,d,l,h) in [(base.x,dx,low.x,high.x),(base.z,dz,low.z,high.z)] {
                                        if d>0. {ray_length=ray_length.min((h-v)/d);}else if d<0. {ray_length=ray_length.min((l-v)/d);}
                                    }
                                    for fraction in [1f32,0.875,0.75,0.5] {
                                    let goal = Point2::new((base.x+dx*ray_length*fraction).clamp(low.x,high.x),(base.z+dz*ray_length*fraction).clamp(low.z,high.z));
                                    if !seen.insert((goal.x.to_bits(),goal.z.to_bits())) {continue;}
                                    if tested>=128 {break 'candidate;} tested+=1;a.candidate_count=tested;
                                    if a.grid.cell(goal) != Some(a.cell) {
                                        continue;
                                    }
                                    if point_distance(goal, a.origin) > 64. || !legal(o, s, goal, p.radius) {
                                        continue;
                                    }
                                    if !physical(&[goal; 2], p.radius, &b) {
                                        if wait_target.is_none()
                                            && a.stop_ack
                                            && matches!(a.peer_clearance_wait, PeerClearanceWait::Unused)
                                            && a.originals.iter().all(|(_, footprint)| {
                                                let rect = footprint.rectangle();
                                                (u.position.x < rect.max.x || goal.x >= u.position.x)
                                                    && (u.position.x > rect.min.x || goal.x <= u.position.x)
                                                    && (u.position.z < rect.max.z || goal.z >= u.position.z)
                                                    && (u.position.z > rect.min.z || goal.z <= u.position.z)
                                            })
                                            && goal_blocked_only_by_owned_ids(
                                                goal, p.radius, &b, &a.observed_goal_blockers,
                                            )
                                        {
                                            wait_target = Some(goal);
                                        }
                                        continue;
                                    }
                                    let Some(curve) = ground_forecast::forecast_drive_ticks(
                                        u.position, u.speed, goal, motion, 0., 120,
                                    ) else {
                                        continue;
                                    };
                                    if curve.iter().any(|q| {
                                        point_distance(*q, a.origin) > 64.
                                            || a.grid.cell(*q) != Some(a.cell)
                                            || !legal(o, s, *q, p.radius)
                                    }) {
                                        continue;
                                    }
                                    if !curve.windows(2).all(|w| {
                                        guard.allows_segment(a.origin, w[0], w[1])
                                            && terrain
                                                .segment_passable(class, w[0], w[1], p.radius)
                                                .ok()
                                                == Some(Some(true))
                                            && union_path(a,w,p.radius,&b)
                                            && w.iter().all(|q|a.circle_floors.iter().filter(|c|c.floor.is_some()).all(|c|pair::original_identity(a,*q,*q,p.radius,c)))
                                            && a.originals.iter().all(|(_, f)| {
                                                let r = f.rectangle();
                                                shape::segment_rect_distance(w[0], w[1], &r)
                                                    >= distance(w[0], r).min(f64::from(p.radius))
                                            })
                                    }) {
                                        continue;
                                    }
                                    // forecast_drive_ticks starts with the origin and
                                    // returns Some only after all 120 steps succeed.
                                    if !physical(
                                        &[*curve.last().unwrap(), *curve.last().unwrap()],
                                        p.radius,
                                        &b,
                                    ) || qualify(a, o, s, p, guard, Some(goal)).is_none()
                                    {
                                        continue;
                                    }
                                    selected = Some(goal);
                                    break 'candidate;
                                    }
                                }
                            }
                        }
                    }
                    a.target = selected;
                    if selected.is_none()
                        && let Some(goal) = wait_target
                        && certify_stopped_hold(a, o, s, p, guard)
                    {
                        a.peer_clearance_wait = PeerClearanceWait::Holding(goal);
                        a.reason = "escape_waiting_for_observed_peer_clearance";
                        return Some(CoreCommand::CancelOrders { unit: p.unit });
                    }
                }
                if a.target.is_none() {
                    block(a, "escape_fixed_target_curve_not_qualified");
                } else {
                    let retarget_from_stop = a.pulses > 0 && a.stop_ack && a.stop_issued.is_some();
                    a.pulse_started = None;
                    a.move_proposal = None;
                    a.move_proposed = None;
                    a.move_issued = None;
                    a.move_ack = false;
                    // Keep the correlated prior-stop proof until a new Move
                    // is actually issued. A proposal cannot erase or create ACK.
                    if !retarget_from_stop {
                        a.stop_proposal = None;
                        a.stop_proposed = None;
                        a.stop_issued = None;
                        a.stop_ack = false;
                    }
                    a.phase = Phase::ProposedMove;
                    a.reason = "sealed_target_proposed_wait_final_scheduler_issue";
                }
            }
        }
        if a.phase == Phase::Settling
            && a.stop_ack
            && s.own_ground_motion
                .get(&p.unit)
                .is_none_or(|m| !m.braking_only || m.route_destination.is_some())
        {
            block(a, "escape_actual_stop_route_unknown_or_changed");
        }
        if matches!(
            a.phase,
            Phase::Moving | Phase::ProposedMove | Phase::AwaitingMoveAck | Phase::Settling
        ) {
            let goal = if a.phase == Phase::Settling {
                None
            } else {
                a.target
            };
            // A retired goal can remain occupied while the actual Stop and
            // its braking tail are being rechecked against all current bodies.
            let checking_retired_solo_stop =
                a.phase == Phase::Settling && a.pair.is_none() && a.retarget_pending;
            let blocked_target = a.target.filter(|target| {
                !checking_retired_solo_stop && !physical(&[*target; 2], p.radius, &b)
            });
            let moving_goal_blockers = blocked_target
                .filter(|_| a.phase == Phase::Moving && a.pair.is_none() && a.move_ack)
                .map(|target| moving_owned_goal_blockers(s, target, p.radius, &b))
                .unwrap_or_default();
            let moving_peer_entered_goal = blocked_target.is_some_and(|target| {
                goal_blocked_only_by_owned_ids(target, p.radius, &b, &moving_goal_blockers)
            });
            // Native route-head mismatch is a deviation, never old-curve proof.
            if a.phase == Phase::Moving
                && s.own_ground_motion
                    .get(&p.unit)
                    .and_then(|m| m.route_destination)
                    != a.target
            {
                block(a, "escape_native_route_head_changed_or_unknown");
            } else if blocked_target.is_some() && !moving_peer_entered_goal {
                block(a, "escape_sealed_destination_now_blocked");
            } else if !moving_peer_entered_goal
                && let Some(maximum) = qualify(a, o, s, p, guard, goal)
            {
                a.max_envelope = a.max_envelope.max(maximum);
                a.qualified_tick = Some(s.tick);
                a.qualified_snapshot = frame.key(s);
                if a.qualified_snapshot.is_none() {
                    block(a, "escape_snapshot_context_unavailable");
                    return Some(CoreCommand::CancelOrders { unit: p.unit });
                }
            } else if a.phase == Phase::Moving && a.move_ack && a.pulses < MAX_PULSES {
                // A Move may lose its lease or its destination may become
                // occupied by moving peers. Only the full Cancel/braking
                // proof can retire the goal within the original attempt.
                if let Some(maximum) = qualify(a, o, s, p, guard, None) {
                    if moving_peer_entered_goal {
                        a.observed_goal_blockers.extend(moving_goal_blockers);
                    }
                    a.phase = Phase::Settling;
                    a.retarget_pending = true;
                    a.stop_proposal = None;
                    a.stop_proposed = None;
                    a.stop_issued = None;
                    a.stop_ack = false;
                    a.max_envelope = a.max_envelope.max(maximum);
                    a.qualified_tick = Some(s.tick);
                    a.qualified_snapshot = frame.key(s);
                    if a.qualified_snapshot.is_none() {
                        block(a, "escape_snapshot_context_unavailable");
                    } else {
                        a.reason = "escape_retired_goal_wait_correlated_stop_before_retarget";
                    }
                } else {
                    block(a, "escape_current_interval_or_braking_tail_not_qualified");
                }
            } else {
                block(a, "escape_current_interval_or_braking_tail_not_qualified");
            }
        }
        if a.qualified_tick == Some(s.tick)
            && matches!(
                a.phase,
                Phase::Moving | Phase::ProposedMove | Phase::AwaitingMoveAck | Phase::Settling
            )
        {
            let goal = if a.phase == Phase::Settling {
                None
            } else {
                a.target
            };
            if certify_next(a, s, p.unit, goal).is_none() {
                block(a, "escape_next_drive_enclosure_unknown");
            }
        }
        Some(
            if matches!(
                a.phase,
                Phase::Moving | Phase::ProposedMove | Phase::AwaitingMoveAck
            ) {
                CoreCommand::CombatIntent {
                    unit: p.unit,
                    destination: a.target,
                    target: None,
                    pursuit: false,
                }
            } else {
                CoreCommand::CancelOrders { unit: p.unit }
            },
        )
    }
    pub fn proposal(
        &mut self,
        id: UnitId,
        proposal: ProposalId,
        command: &CoreCommand,
        tick: Tick,
    ) {
        if matches!(command,CoreCommand::CancelOrders{..}){self.terminal_cancel_proposal(id,proposal,tick);}
        if self.active(id){self.current_commands.insert(id,(tick,proposal));}
        if let Some(mover)=self.pair_owner(id) {
            let a=self.attempts.get_mut(&mover).unwrap();
            let p=a.pair.as_mut().unwrap();
            if a.phase!=Phase::Blocked&&a.sealed_pose.is_none()&&p.hold.proposal.is_none()&&matches!(command,CoreCommand::CancelOrders{..}){
                p.hold.proposal=Some(proposal);p.hold.proposed=Some(tick);
            }
            return;
        }
        if let Some(a) = self.attempts.get_mut(&id) {
            match command {
                CoreCommand::CombatIntent {
                    destination: Some(_),
                    ..
                } if a.phase == Phase::ProposedMove && a.move_proposal.is_none() => {
                    a.move_proposal = Some(proposal);
                    a.move_proposed = Some(tick);
                }
                CoreCommand::CancelOrders { .. } if a.sealed_pose.is_none() && a.initial_cancel.proposal.is_none() => {
                    a.initial_cancel.proposal=Some(proposal);a.initial_cancel.proposed=Some(tick);
                }
                CoreCommand::CancelOrders { .. }
                    if a.phase == Phase::Settling && a.stop_proposal.is_none() =>
                {
                    a.stop_proposal = Some(proposal);
                    a.stop_proposed = Some(tick);
                }
                _ => {}
            }
        }
    }
    /// Actual final scheduler output only. Proposal generation never calls
    /// this and never spends the original native startup window.
    pub fn issued(&mut self, s: &ActorSnapshot, commands: &[CommandProposal]) {
        self.terminal_cancels_issued(s,commands);
        if !commands.iter().any(|p| {
            self.attempts
                .get(&p.command.unit())
                .is_some_and(|a| a.move_proposal == Some(p.id) || a.stop_proposal == Some(p.id) || a.initial_cancel.proposal==Some(p.id))
                || self.pair_owner(p.command.unit()).is_some_and(|m|self.attempts[&m].pair.as_ref().unwrap().hold.proposal==Some(p.id))
        }) {
            return;
        }
        let Some(frame) = frame_key(s) else {
            return;
        };
        for p in commands {
            if let Some(m)=self.pair_owner(p.command.unit()) {
                let a=self.attempts.get_mut(&m).unwrap();let peer=a.pair.as_mut().unwrap();
                if a.phase!=Phase::Blocked&&a.sealed_pose.is_none()&&a.last_observed==s.tick
                    &&peer.hold.proposal==Some(p.id)&&peer.hold.proposed==Some(s.tick)&&peer.hold.issued.is_none()
                    &&p.owner==peer.token.owner&&p.epoch==peer.token.epoch&&p.mission==Some(a.key)&&s.tick<p.valid_until
                    &&matches!(p.command,CoreCommand::CancelOrders{..}) {peer.hold.issued=Some(s.tick);}
                continue;
            }
            let Some(a) = self.attempts.get_mut(&p.command.unit()) else {
                continue;
            };
            if a.phase!=Phase::Blocked && a.sealed_pose.is_none() && a.last_observed==s.tick
                && a.initial_cancel.proposal==Some(p.id) && a.initial_cancel.proposed==Some(s.tick)
                && a.initial_cancel.issued.is_none() && matches!(p.command,CoreCommand::CancelOrders{..})
                && p.owner==a.token.owner && p.epoch==a.token.epoch && p.mission==Some(a.key) && s.tick<p.valid_until {
                a.initial_cancel.issued=Some(s.tick);continue;
            }
            if a.phase == Phase::Blocked
                || a.qualified_tick != Some(s.tick)
                || a.qualified_snapshot != Some(frame)
                || p.owner != a.token.owner
                || p.epoch != a.token.epoch
                || p.mission != Some(a.key)
                || s.tick >= p.valid_until
            {
                continue;
            }
            let matched = match &p.command {
                CoreCommand::CombatIntent {
                    destination: Some(to),
                    target: None,
                    pursuit: false,
                    ..
                } if a.phase == Phase::ProposedMove
                    && a.move_proposal == Some(p.id)
                    && Some(*to) == a.target =>
                {
                    if a.pulses >= MAX_PULSES {
                        block(a, "escape_eight_pulse_cap_exhausted");
                        continue;
                    }
                    a.move_issued = Some(s.tick);
                    // The historical stop was consumed before this second
                    // pulse. Clear active stop slots only on actual dispatch.
                    a.stop_proposal = None;
                    a.stop_proposed = None;
                    a.stop_issued = None;
                    a.stop_ack = false;
                    a.started.get_or_insert(s.tick);
                    a.pulse_started = Some(s.tick);
                    a.pulses += 1;
                    a.phase = Phase::AwaitingMoveAck;
                    a.reason = "actually_issued_wait_native_move_ack";
                    true
                }
                CoreCommand::CancelOrders { .. }
                    if a.phase == Phase::Settling && a.stop_proposal == Some(p.id) =>
                {
                    a.stop_issued = Some(s.tick);
                    true
                }
                _ => false,
            };
            if matched
                && let Some(c) = a
                    .next_drive
                    .as_mut()
                    .filter(|c| Some(c.at.0) == s.tick.0.checked_add(1))
                {
                    c.pending = Some((p.id, s.tick));
                }
        }
    }
    pub fn prequalify(
        &self,
        o: &MissionOrder,
        s: &ActorSnapshot,
        commands: &[CommandProposal],
        guards: &mut BTreeMap<UnitId, RouteMovementGuard>,
    ) {
        if !self
            .attempts
            .values()
            .any(|a| a.qualified_tick == Some(s.tick))
        {
            return;
        }
        let Some(frame) = frame_key(s) else {
            return;
        };
        for p in commands {
            let id = p.command.unit();
            if self.attempts.get(&id).is_some_and(|a| {
                a.qualified_tick == Some(s.tick)
                    && a.qualified_snapshot == Some(frame)
                    && a.qualified_snapshot.is_some()
                    && (a.phase == Phase::Moving && a.move_ack
                        || a.phase == Phase::ProposedMove
                            && a.move_proposed == Some(s.tick)
                            && a.move_proposal == Some(p.id))
            })
                && let CoreCommand::CombatIntent {
                    destination: Some(to),
                    target: None,
                    pursuit: false,
                    ..
                } = p.command
                    && let Some(from) = s.own(id).map(|u| u.position) {
                        guards.entry(id).or_default().prequalified_transit =
                            crate::terrain_route_guards::PrequalifiedTransit::new(
                                s,
                                p,
                                o.key(),
                                from,
                                to,
                            );
                    }
        }
    }
    pub fn reports(&self) -> Vec<EscapeReport> {
        self.attempts
            .iter()
            .map(|(unit, a)| EscapeReport {
                unit: *unit,
                mission: a.key,
                original_deadline: a.deadline,
                original_expires: a.expires,
                epoch: a.token.epoch,
                origin: a.origin,
                route_grid: a.grid,
                sealed_cell: a.sealed_pose.map(|_| a.cell),
                sealed_pose: a.sealed_pose,
                initial_cancel: a.initial_cancel.clone(),
                original_own_circles: a.circle_floors.clone(),
                original_own_footprints: a.originals.clone(),
                target: a.target,
                phase: a.phase,
                reason: a.reason,
                candidate_count: a.candidate_count,
                pulses: a.pulses,
                max_pulses: MAX_PULSES,
                started: a.started,
                startup_ticks: STARTUP_TICKS,
                max_envelope: a.max_envelope,
                qualified_tick: a.qualified_tick,
                certified_next_drive: a.next_drive.as_ref().map(|c| (c.at, c.bound, c.accepted)),
                move_proposal: a.move_proposal,
                move_proposed: a.move_proposed,
                move_issued: a.move_issued,
                move_ack: a.move_ack,
                stop_proposal: a.stop_proposal,
                stop_proposed: a.stop_proposed,
                stop_issued: a.stop_issued,
                stop_ack: a.stop_ack,
            })
            .collect()
    }
}
#[cfg(test)]
mod safety_review_tests {
    use super::*;
    pub(super) fn fixture() -> (
        ActorSnapshot,
        MissionOrder,
        FormationStation,
        OwnershipToken,
        RefugeEscapeLedger,
    ) {
        let v: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/refuge-rectangle-proxy-start.json"
        ))
        .unwrap();
        let mut s: ActorSnapshot = serde_json::from_value(v["snapshot"].clone()).unwrap();
        s.own_route_grid = Some(OwnRouteGrid {
            cell_size: 16.,
            cols: 192,
            rows: 96,
        });
        let o: MissionOrder = serde_json::from_value(v["order"].clone()).unwrap();
        let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
            panic!()
        };
        let p = stations
            .iter()
            .find(|p| p.unit == UnitId(4294967301))
            .unwrap()
            .clone();
        // An explicit synthetic source-certified drive fact; the raw capture
        // contains no such scalar and is never rewritten as native evidence.
        s.own_ground_motion.insert(
            p.unit,
            OwnGroundMotion {
                route_destination: Some(Point2::new(1439.9999, 825.13934)),
                drive_speed: Some(DriveSpeedInterval {
                    lower: 0.,
                    upper: 0.,
                }),
                braking_only: false,
            },
        );
        s.own_ground_updates.insert(
            p.unit,
            OwnGroundUpdate {
                observed_at: s.tick,
                combat_time: 0.,
                definition: "armflash".into(),
                alive: true,
                active: true,
                enabled: true,
                powered: true,
                building: false,
                stunned: false,
            },
        );
        let token = OwnershipToken {
            owner: o.recipient,
            epoch: 1,
        };
        let bodies = shapes(&s, &BTreeSet::from([p.unit])).unwrap();
        let originals = bodies
            .own_rectangles
            .iter()
            .filter(|(_, (_, r))| {
                distance(s.own(p.unit).unwrap().position, *r) <= f64::from(p.radius)
            })
            .map(|(id, _)| (*id, s.own_static_occupancy[id].clone()))
            .collect::<Vec<_>>();
        let origin = s.own(p.unit).unwrap().position;
        let previous = originals
            .iter()
            .map(|(_, f)| distance(origin, f.rectangle()).min(f64::from(p.radius)))
            .collect();
        let mut ledger = RefugeEscapeLedger::default();
        ledger.attempts.insert(
            p.unit,
            Attempt {
                pair:None,
                key: o.key(),
                deadline: o.deadline,
                expires: o.expires,
                token,
                origin,
                sealed_pose: Some(origin),
                initial_cancel: InitialCancel::default(),
                circle_floors: vec![],
                grid: s.own_route_grid.unwrap(),
                cell: s.own_route_grid.unwrap().cell(origin).unwrap(),
                originals,
                previous,
                phase: Phase::Moving,
                retarget_pending: false,
                observed_goal_blockers: Default::default(),
                peer_clearance_wait: PeerClearanceWait::Unused,
                target: Some(Point2::new(1439.9999, 825.13934)),
                started: Some(s.tick),
                last_observed: s.tick,
                candidate_count: 0,
                pulses: 1,
                pulse_started: Some(s.tick),
                qualified_tick: None,
                qualified_snapshot: None,
                next_drive: None,
                max_envelope: 0.,
                move_proposal: Some(ProposalId(500)),
                move_proposed: Some(Tick(s.tick.0 - 1)),
                move_issued: Some(Tick(s.tick.0 - 1)),
                move_ack: true,
                stop_proposal: None,
                stop_proposed: None,
                stop_issued: None,
                stop_ack: false,
                reason: "review_fixture_existing_attempt",
            },
        );
        (s, o, p, token, ledger)
    }
    #[test]
    fn current_unknown_drive_cannot_reuse_initial_curve() {
        let (mut s, o, p, t, mut ledger) = fixture();
        s.own_ground_motion.get_mut(&p.unit).unwrap().drive_speed = None;
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CancelOrders { .. })
        ));
    }
    #[test]
    fn newly_visible_peer_in_remaining_escape_tail_cannot_reuse_initial_curve() {
        let (mut s, o, p, t, mut ledger) = fixture();
        let own = s
            .units
            .iter_mut()
            .find(|u| u.id != p.unit && u.role == UnitRole::Combat)
            .unwrap();
        own.position = Point2::new(1464.5, 825.13934);
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CancelOrders { .. })
        ));
    }
    #[test]
    fn missing_move_answer_stops_instead_of_claiming_execution() {
        let (mut s, o, p, _, mut ledger) = fixture();
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.phase = Phase::AwaitingMoveAck;
        s.tick = Tick(s.tick.0 + 1);
        let mut roster = Roster::default();
        roster
            .insert(p.unit, o.recipient, UnitRole::Combat)
            .unwrap();
        ledger.observe(&o, &s, &roster, &Default::default());
        assert_eq!(ledger.attempts[&p.unit].phase, Phase::Blocked);
        assert_eq!(ledger.attempts[&p.unit].reason, "escape_move_ack_missing");
    }
    #[test]
    fn sparse_controller_updates_block_original_attempt() {
        let (mut s, o, p, _, mut ledger) = fixture();
        s.tick = Tick(s.tick.0 + 2);
        let mut roster = Roster::default();
        roster
            .insert(p.unit, o.recipient, UnitRole::Combat)
            .unwrap();
        ledger.observe(&o, &s, &roster, &Default::default());
        assert_eq!(
            ledger.attempts[&p.unit].reason,
            "escape_control_cadence_gap"
        );
    }
    #[test]
    fn eight_pulses_cannot_rearm_sealed_origin_or_target() {
        let (mut s, o, p, t, mut ledger) = fixture();
        s.own_ground_motion
            .get_mut(&p.unit)
            .unwrap()
            .route_destination = None;
        s.own_ground_motion.get_mut(&p.unit).unwrap().braking_only = true;
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.phase = Phase::WaitingForBraking;
        a.pulses = 8;
        let origin = a.origin;
        let target = a.target;
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CancelOrders { .. })
        ));
        let a = &ledger.attempts[&p.unit];
        assert_eq!(a.phase, Phase::Blocked);
        assert_eq!(a.origin, origin);
        assert_eq!(a.target, target);
        assert_eq!(a.pulses, 8);
    }
    #[test]
    fn original_startup_bound_does_not_reset_on_pulse() {
        let (mut s, o, p, _, mut ledger) = fixture();
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.last_observed = Tick(a.started.unwrap().0 + 120);
        s.tick = Tick(a.last_observed.0 + 1);
        a.pulse_started = Some(Tick(s.tick.0 - 1));
        let mut roster = Roster::default();
        roster
            .insert(p.unit, o.recipient, UnitRole::Combat)
            .unwrap();
        ledger.observe(&o, &s, &roster, &Default::default());
        assert_eq!(
            ledger.attempts[&p.unit].reason,
            "escape_authority_or_original_cap_changed"
        );
    }
    #[test]
    fn cancel_braking_tail_may_not_reduce_original_overlap() {
        let (mut s, o, p, t, mut ledger) = fixture();
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.phase = Phase::Settling;
        s.own_kinematics.get_mut(&p.unit).unwrap().heading = std::f32::consts::PI;
        s.own_ground_motion.get_mut(&p.unit).unwrap().drive_speed = Some(DriveSpeedInterval {
            lower: 30.,
            upper: 40.,
        });
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CancelOrders { .. })
        ));
        assert_eq!(ledger.attempts[&p.unit].phase, Phase::Blocked);
        assert_eq!(ledger.attempts[&p.unit].qualified_tick, None);
    }
    #[test]
    fn no_zero_drive_gift_from_ack_or_stationary_pose() {
        let (mut s, o, p, t, mut ledger) = fixture();
        ledger.attempts.clear();
        s.own_ground_motion.get_mut(&p.unit).unwrap().drive_speed = None;
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CancelOrders { .. })
        ));
        assert_eq!(ledger.attempts[&p.unit].pulses, 0);
    }
    // Synthetic post-stop fixtures still perform the real protocol: actual
    // proposed/final-issued Cancel, then strictly later accepted native answer.
    // Their explicit source-zero fact is independent of that answer.
    fn initial_cancel_ack(s:&mut ActorSnapshot,o:&MissionOrder,p:&FormationStation,t:OwnershipToken,ledger:&mut RefugeEscapeLedger){
        assert!(matches!(ledger.command(o,s,p,t,&Default::default()),Some(CoreCommand::CancelOrders{..})));
        let command=CoreCommand::CancelOrders{unit:p.unit};let id=ProposalId(700000);ledger.proposal(p.unit,id,&command,s.tick);ledger.issued(s,&[CommandProposal{id,owner:t.owner,epoch:t.epoch,mission:Some(o.key()),valid_until:o.expires,command}]);
        s.tick=Tick(s.tick.0+1);for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=ground_forecast::STEP;}
        let mut roster=Roster::default();roster.insert(p.unit,t.owner,UnitRole::Combat).unwrap();ledger.observe(o,s,&roster,&AdapterFeedback{commands:vec![CommandResult{proposal:id,accepted:true,reason:None}],..Default::default()});assert!(ledger.attempts[&p.unit].initial_cancel.ack);
    }
    #[test]
    fn initial_captured_pose_requires_current_known_drive_and_exact_union() {
        let (mut s, o, p, t, mut ledger) = fixture();
        ledger.attempts.clear();
        s.own_ground_motion
            .get_mut(&p.unit)
            .unwrap()
            .route_destination = None;
        s.own_ground_motion.get_mut(&p.unit).unwrap().braking_only = true;
        initial_cancel_ack(&mut s,&o,&p,t,&mut ledger);
        let command = ledger.command(&o, &s, &p, t, &Default::default());
        assert!(
            matches!(
                command,
                Some(CoreCommand::CombatIntent {
                    destination: Some(_),
                    ..
                })
            ),
            "{:?}",
            ledger.reports()
        );
        let a = &ledger.attempts[&p.unit];
        assert_eq!(a.pulses, 0);
        assert_eq!(a.phase, Phase::ProposedMove);
        assert_eq!(a.started, None);
        assert_eq!(a.move_issued, None);
        assert!(!a.move_ack);
        assert!(a.max_envelope <= 64.);
    }
    #[test]
    fn source_kernel_pulses_escape_actual_captured_occupancy_within_fixed_caps() {
        // Pose and snapped rectangles are original raw/native-placement facts.
        // Heading/drive are explicit model inputs, not reconstructed raw motor facts.
        for heading in [0., -70_f32.to_radians()] {
            let (mut s, o, p, t, mut ledger) = fixture();
            ledger.attempts.clear();
            s.own_ground_motion
                .get_mut(&p.unit)
                .unwrap()
                .route_destination = None;
            s.own_ground_motion.get_mut(&p.unit).unwrap().braking_only = true;
            s.own_kinematics.get_mut(&p.unit).unwrap().heading = heading;
            let mut roster = Roster::default();
            roster
                .insert(p.unit, o.recipient, UnitRole::Combat)
                .unwrap();
            let mut feedback = AdapterFeedback::default();
            let mut drive = 0.;
            let mut bound = 0.;
            let mut previous_command = None;
            let mut native_goal: Option<Point2> = None;
            let mut was_braking = true;
            let first = s.tick;
            for step in 0..=120 {
                for f in s.own_ground_updates.values_mut() {
                    f.observed_at = s.tick;
                }
                if step > 0 {
                    ledger.observe(&o, &s, &roster, &feedback);
                }
                let command = ledger.command(&o, &s, &p, t, &Default::default());
                if matches!(
                    ledger.attempts[&p.unit].phase,
                    Phase::Completed | Phase::Blocked
                ) {
                    break;
                }
                let command = command.unwrap();
                let proposed = ProposalId(1000 + step);
                ledger.proposal(p.unit, proposed, &command, s.tick);
                feedback = AdapterFeedback::default();
                if previous_command.as_ref() != Some(&command) {
                    ledger.issued(
                        &s,
                        &[CommandProposal {
                            id: proposed,
                            owner: t.owner,
                            epoch: t.epoch,
                            mission: Some(o.key()),
                            valid_until: o.expires,
                            command: command.clone(),
                        }],
                    );
                    feedback.commands.push(CommandResult {
                        proposal: proposed,
                        accepted: true,
                        reason: None,
                    });
                }
                let newly_issued = previous_command.as_ref() != Some(&command);
                previous_command = Some(command.clone());
                let requested_goal = match command {
                    CoreCommand::CombatIntent { destination, .. } => destination,
                    CoreCommand::CancelOrders { .. } => None,
                    _ => panic!(),
                };
                if newly_issued {
                    native_goal = requested_goal;
                }
                let goal = native_goal;
                let (motion, _, _) = current_motion(&s, p.unit).unwrap();
                let from = s.own(p.unit).unwrap().position;
                let (at, heading, next_drive) = ground_forecast::test_drive_step(
                    from,
                    s.own(p.unit).unwrap().speed,
                    goal,
                    motion,
                    drive,
                )
                .unwrap();
                drive = next_drive;
                let braking = goal.is_none();
                let profile = &s.profiles[&s.own(p.unit).unwrap().definition].combat;
                bound = if braking && was_braking {
                    (bound - profile.braking * (1. / 30.)).max(0.)
                } else {
                    (bound + profile.acceleration * (1. / 30.)).min(s.own(p.unit).unwrap().speed)
                };
                assert!(
                    drive >= 0. && drive <= bound,
                    "source scalar outside declared conservative bound"
                );
                was_braking = braking;
                s.units
                    .iter_mut()
                    .find(|u| u.id == p.unit)
                    .unwrap()
                    .position = at;
                let pose = s.own_kinematics.get_mut(&p.unit).unwrap();
                pose.heading = heading;
                pose.realized_velocity =
                    Some(Point2::new((at.x - from.x) * 30., (at.z - from.z) * 30.));
                if let Some(g) = native_goal {
                    let dx = g.x - at.x;
                    let dz = g.z - at.z;
                    if dx * dx + dz * dz < 0.25 {
                        native_goal = None;
                    }
                }
                let facts = s.own_ground_motion.get_mut(&p.unit).unwrap();
                facts.route_destination = native_goal;
                facts.braking_only = native_goal.is_none();
                facts.drive_speed = Some(DriveSpeedInterval {
                    lower: 0.,
                    upper: bound,
                });
                for f in s.own_ground_updates.values_mut() {
                    f.combat_time += ground_forecast::STEP;
                }
                s.tick = Tick(s.tick.0 + 1);
            }
            let a = &ledger.attempts[&p.unit];
            assert_eq!(
                a.phase,
                Phase::Completed,
                "heading {heading}, elapsed {}, report {:?}",
                s.tick.0 - first.0,
                ledger.reports()
            );
            assert!(a.pulses <= 8 && s.tick.0 - first.0 <= 120 && a.max_envelope <= 64.);
            assert!(physical(
                &[s.own(p.unit).unwrap().position; 2],
                p.radius,
                &shapes(&s, &BTreeSet::from([p.unit])).unwrap()
            ));
        }
    }
    #[test]
    fn hull_covers_endpoint_boxes_without_inventing_inward_diagonal_corner() {
        let path = hull(
            (Point2::new(10., 10.), Point2::new(10., 10.)),
            (Point2::new(12., 8.), Point2::new(13., 9.)),
        );
        assert!(inside_polygon(&path, Point2::new(12.5, 8.5)));
        assert!(!inside_polygon(&path, Point2::new(10., 8.)));
        assert!(!polygon_other(
            &path,
            0.1,
            &[],
            &[CircleBody {
                center: Point2::new(12.5, 8.5),
                radius: 0.1
            }]
        ));
        assert!(!polygon_other(
            &path,
            0.1,
            &[Rect {
                min: Point2::new(12.4, 8.4),
                max: Point2::new(12.6, 8.6)
            }],
            &[]
        ));
    }
    #[test]
    fn automatic_acquisition_contact_invalidates_fixed_heading_cancel_tail() {
        let (mut s, o, p, t, mut ledger) = fixture();
        s.contacts.push(Contact {
            id: UnitId(88),
            position: Point2::new(1700., 1000.),
            identity: Some("armflash".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CancelOrders { .. })
        ));
        assert_eq!(ledger.attempts[&p.unit].phase, Phase::Blocked);
    }
    #[test]
    fn pre_move_hostile_wait_does_not_spend_or_reset_escape_window() {
        let (mut s, o, p, t, mut ledger) = fixture();
        ledger.attempts.clear();
        let origin = s.own(p.unit).unwrap().position;
        s.contacts.push(Contact {
            id: UnitId(88),
            position: Point2::new(1700., 1000.),
            identity: Some("armflash".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        let mut roster = Roster::default();
        roster
            .insert(p.unit, o.recipient, UnitRole::Combat)
            .unwrap();
        for step in 0..=121 {
            if step > 0 {
                s.tick = Tick(s.tick.0 + 1);
                for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=ground_forecast::STEP;}
                ledger.observe(&o, &s, &roster, &Default::default());
            }
            assert!(matches!(
                ledger.command(&o, &s, &p, t, &Default::default()),
                Some(CoreCommand::CancelOrders { .. })
            ));
            let a = &ledger.attempts[&p.unit];
            assert_eq!(a.phase, Phase::WaitingForBraking);
            assert_eq!(a.started, None);
            assert_eq!(a.origin, origin);
            assert_eq!(a.pulses, 0);
        }
        s.contacts.clear();
        for f in s.own_ground_updates.values_mut() {
            f.observed_at = s.tick;
        }
        s.own_ground_motion
            .get_mut(&p.unit)
            .unwrap()
            .route_destination = None;
        s.own_ground_motion.get_mut(&p.unit).unwrap().braking_only = true;
        initial_cancel_ack(&mut s,&o,&p,t,&mut ledger);
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CombatIntent { .. })
        ));
        let a = &ledger.attempts[&p.unit];
        assert_eq!(a.started, None);
        assert_eq!(a.origin, origin);
        assert_eq!(a.pulses, 0);
        assert_eq!(a.phase, Phase::ProposedMove);
    }
    #[test]
    fn unknown_body_in_existing_attempt_emits_cancel_and_never_falls_through() {
        let (mut s, o, p, t, mut ledger) = fixture();
        s.own_static_occupancy.clear();
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &Default::default()),
            Some(CoreCommand::CancelOrders { .. })
        ));
        assert_eq!(
            ledger.attempts[&p.unit].reason,
            "escape_current_body_shape_unknown"
        );
        assert_eq!(ledger.attempts[&p.unit].phase, Phase::Blocked);
    }
    #[test]
    fn full_body_clear_and_zero_drive_do_not_replace_actual_stop_ack() {
        let (mut s, o, p, _, mut ledger) = fixture();
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.phase = Phase::Settling;
        a.stop_proposal = Some(ProposalId(501));
        a.stop_issued = Some(s.tick);
        s.tick = Tick(s.tick.0 + 1);
        s.units
            .iter_mut()
            .find(|u| u.id == p.unit)
            .unwrap()
            .position = Point2::new(1439.75, 825.13934);
        let facts = s.own_ground_motion.get_mut(&p.unit).unwrap();
        facts.route_destination = None;
        facts.braking_only = true;
        let mut roster = Roster::default();
        roster
            .insert(p.unit, o.recipient, UnitRole::Combat)
            .unwrap();
        ledger.observe(&o, &s, &roster, &Default::default());
        assert_eq!(ledger.attempts[&p.unit].reason, "escape_stop_ack_missing");
        assert!(!ledger.completion_ready());
    }
    #[test]
    fn a_same_tick_changed_snapshot_cannot_receive_an_old_transit_certificate() {
        let (mut s, o, p, t, mut ledger) = fixture();
        ledger.attempts.clear();
        let facts = s.own_ground_motion.get_mut(&p.unit).unwrap();
        facts.route_destination = None;
        facts.braking_only = true;
        initial_cancel_ack(&mut s,&o,&p,t,&mut ledger);
        let command = ledger.command(&o, &s, &p, t, &Default::default()).unwrap();
        let id = ProposalId(600);
        ledger.proposal(p.unit, id, &command, s.tick);
        let proposal = CommandProposal {
            id,
            owner: t.owner,
            epoch: t.epoch,
            mission: Some(o.key()),
            valid_until: o.expires,
            command,
        };
        let mut guards = BTreeMap::new();
        ledger.prequalify(&o, &s, std::slice::from_ref(&proposal), &mut guards);
        assert!(guards[&p.unit].prequalified_transit.is_some());
        s.units
            .iter_mut()
            .find(|u| u.id != p.unit && u.role == UnitRole::Combat)
            .unwrap()
            .position
            .x += 1.;
        let mut changed = BTreeMap::new();
        ledger.prequalify(&o, &s, &[proposal], &mut changed);
        assert!(
            changed
                .get(&p.unit)
                .is_none_or(|g| g.prequalified_transit.is_none())
        );
    }
    #[test]
    fn stopped_exit_cannot_complete_after_current_guard_invalidates_boundary() {
        let (mut s, o, p, t, mut ledger) = fixture();
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.phase = Phase::Settling;
        a.stop_ack = true;
        s.units
            .iter_mut()
            .find(|u| u.id == p.unit)
            .unwrap()
            .position = Point2::new(1439.75, 825.13934);
        let motion = s.own_ground_motion.get_mut(&p.unit).unwrap();
        motion.route_destination = None;
        motion.braking_only = true;
        let guard = RouteMovementGuard {
            fixed: true,
            ..Default::default()
        };
        assert!(matches!(
            ledger.command(&o, &s, &p, t, &guard),
            Some(CoreCommand::CancelOrders { .. })
        ));
        assert_eq!(ledger.attempts[&p.unit].phase, Phase::Blocked);
        assert!(!ledger.completion_ready());
    }
    fn proposed_move() -> (
        ActorSnapshot,
        MissionOrder,
        FormationStation,
        OwnershipToken,
        RefugeEscapeLedger,
        CommandProposal,
    ) {
        let (mut s, o, p, t, mut ledger) = fixture();
        ledger.attempts.clear();
        let m = s.own_ground_motion.get_mut(&p.unit).unwrap();
        m.route_destination = None;
        m.braking_only = true;
        initial_cancel_ack(&mut s,&o,&p,t,&mut ledger);
        let command = ledger.command(&o, &s, &p, t, &Default::default()).unwrap();
        assert!(matches!(
            command,
            CoreCommand::CombatIntent {
                destination: Some(_),
                ..
            }
        ));
        let proposal = CommandProposal {
            id: ProposalId(9000),
            owner: t.owner,
            epoch: t.epoch,
            mission: Some(o.key()),
            valid_until: o.expires,
            command,
        };
        ledger.proposal(p.unit, proposal.id, &proposal.command, s.tick);
        (s, o, p, t, ledger, proposal)
    }
    fn roster_for(p: &FormationStation, o: &MissionOrder) -> Roster {
        let mut r = Roster::default();
        r.insert(p.unit, o.recipient, UnitRole::Combat).unwrap();
        r
    }
    fn cache_equivalent(
        s: &ActorSnapshot,
        o: &MissionOrder,
        p: &FormationStation,
        proposal: &CommandProposal,
    ) -> Scheduler {
        let mut scheduler = Scheduler::default();
        scheduler.set_region(Some(o.region));
        scheduler.set_mission(Some(o.key()));
        let mut old = proposal.clone();
        old.id = ProposalId(8999);
        scheduler.submit(old);
        assert_eq!(scheduler.drain(s.tick, &roster_for(p, o)).len(), 1);
        scheduler
            .acknowledge(CommandResult {
                proposal: ProposalId(8999),
                accepted: true,
                reason: None,
            })
            .unwrap();
        scheduler
    }
    #[test]
    fn suppressed_first_move_never_spends_window_or_certifies_native_control() {
        let (mut s, o, p, _, mut ledger, proposal) = proposed_move();
        let mut scheduler = cache_equivalent(&s, &o, &p, &proposal);
        scheduler.submit(proposal);
        let issued = scheduler.drain(s.tick, &roster_for(&p, &o));
        assert!(issued.is_empty());
        ledger.issued(&s, &issued);
        let a = &ledger.attempts[&p.unit];
        assert_eq!(a.move_issued, None);
        assert_eq!(a.started, None);
        assert_eq!(a.pulses, 0);
        assert!(!a.next_drive.as_ref().unwrap().accepted);
        s.tick = Tick(s.tick.0 + 1);
        for f in s.own_ground_updates.values_mut() {
            f.observed_at = s.tick;
            f.combat_time += ground_forecast::STEP;
        }
        ledger.observe(&o, &s, &roster_for(&p, &o), &Default::default());
        assert_eq!(
            ledger.attempts[&p.unit].reason,
            "escape_move_proposal_not_issued"
        );
        assert!(!ledger.completion_ready());
    }
    #[test]
    fn suppressed_stop_never_substitutes_old_scheduler_ack_or_contracts_drive() {
        let (mut s, o, p, t, mut ledger) = fixture();
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.phase = Phase::Settling;
        let m = s.own_ground_motion.get_mut(&p.unit).unwrap();
        m.route_destination = None;
        m.braking_only = true;
        let command = ledger.command(&o, &s, &p, t, &Default::default()).unwrap();
        let proposal = CommandProposal {
            id: ProposalId(9000),
            owner: t.owner,
            epoch: t.epoch,
            mission: Some(o.key()),
            valid_until: o.expires,
            command,
        };
        ledger.proposal(p.unit, proposal.id, &proposal.command, s.tick);
        let mut scheduler = cache_equivalent(&s, &o, &p, &proposal);
        scheduler.submit(proposal);
        let issued = scheduler.drain(s.tick, &roster_for(&p, &o));
        assert!(issued.is_empty());
        ledger.issued(&s, &issued);
        let a = &ledger.attempts[&p.unit];
        assert_eq!(a.stop_issued, None);
        assert!(!a.stop_ack);
        assert!(!a.next_drive.as_ref().unwrap().accepted);
        s.tick = Tick(s.tick.0 + 1);
        for f in s.own_ground_updates.values_mut() {
            f.observed_at = s.tick;
            f.combat_time += ground_forecast::STEP;
        }
        ledger.observe(&o, &s, &roster_for(&p, &o), &Default::default());
        assert_eq!(
            ledger.attempts[&p.unit].reason,
            "escape_stop_proposal_not_issued"
        );
    }
    #[test]
    fn actual_issue_then_ack_and_one_private_native_clock_step_are_required_for_intersection() {
        let (mut s, o, p, _, mut ledger, proposal) = proposed_move();
        assert_eq!(ledger.attempts[&p.unit].pulses, 0);
        ledger.issued(&s, std::slice::from_ref(&proposal));
        let a = &ledger.attempts[&p.unit];
        assert_eq!(a.pulses, 1);
        assert_eq!(a.started, Some(s.tick));
        assert!(!a.next_drive.as_ref().unwrap().accepted);
        let destination = if let CoreCommand::CombatIntent { destination, .. } = proposal.command {
            destination
        } else {
            unreachable!()
        };
        s.tick = Tick(s.tick.0 + 1);
        for f in s.own_ground_updates.values_mut() {
            f.observed_at = s.tick;
            f.combat_time += ground_forecast::STEP;
        }
        let m = s.own_ground_motion.get_mut(&p.unit).unwrap();
        m.route_destination = destination;
        m.braking_only = false;
        m.drive_speed = Some(DriveSpeedInterval {
            lower: 0.,
            upper: 101.,
        });
        ledger.observe(
            &o,
            &s,
            &roster_for(&p, &o),
            &AdapterFeedback {
                commands: vec![CommandResult {
                    proposal: proposal.id,
                    accepted: true,
                    reason: None,
                }],
                ..Default::default()
            },
        );
        assert_eq!(ledger.attempts[&p.unit].phase, Phase::Moving);
        let (_, _, upper) = effective_motion(&ledger.attempts[&p.unit], &s, p.unit).unwrap();
        assert!(
            upper < 3.,
            "public101 bound may intersect only with authenticated fullbranch source enclosure"
        );
        s.own_ground_updates.clear();
        let (_, _, upper) = effective_motion(&ledger.attempts[&p.unit], &s, p.unit).unwrap();
        assert_eq!(upper, 101., "unknown updater must retain old interval");
    }
    #[test]
    fn world_tick_without_native_clock_update_cannot_contract_drive() {
        let (mut s, o, p, _, mut ledger, proposal) = proposed_move();
        ledger.issued(&s, std::slice::from_ref(&proposal));
        s.tick = Tick(s.tick.0 + 1);
        for f in s.own_ground_updates.values_mut() {
            f.observed_at = s.tick;
        }
        ledger.observe(
            &o,
            &s,
            &roster_for(&p, &o),
            &AdapterFeedback {
                commands: vec![CommandResult {
                    proposal: proposal.id,
                    accepted: true,
                    reason: None,
                }],
                ..Default::default()
            },
        );
        assert_eq!(ledger.attempts[&p.unit].phase, Phase::Blocked);
        assert_eq!(
            ledger.attempts[&p.unit].reason,
            "escape_native_update_count_or_status_unknown"
        );
    }
    #[test]
    fn measured_source_proof_cost_for_five_and_fifty_three_bodies() {
        for count in [5usize, 53] {
            let (mut s, o, p, t, _) = fixture();
            let mobile = s.own(p.unit).unwrap().clone();
            let class = s.own_movement_classes[&p.unit].clone();
            let selected = s
                .units
                .iter()
                .filter(|u| u.role == UnitRole::Combat && u.id != p.unit)
                .take(count - 1)
                .map(|u| u.id)
                .collect::<BTreeSet<_>>();
            s.units.retain(|u| {
                u.role != UnitRole::Combat || u.id == p.unit || selected.contains(&u.id)
            });
            while s
                .units
                .iter()
                .filter(|u| u.role == UnitRole::Combat)
                .count()
                < count
            {
                let n = s.units.len();
                let mut u = mobile.clone();
                u.id = UnitId(100000 + n as u64);
                u.position =
                    Point2::new(128. + (n % 16) as f32 * 48., 1000. + (n / 16) as f32 * 48.);
                s.own_kinematics.insert(
                    u.id,
                    OwnKinematics {
                        heading: 0.,
                        realized_velocity: Some(Point2::new(0., 0.)),
                    },
                );
                s.own_movement_classes.insert(u.id, class.clone());
                s.units.push(u);
            }
            s.units.sort_by_key(|u| u.id);
            let keep = s.units.iter().map(|u| u.id).collect::<BTreeSet<_>>();
            s.own_kinematics.retain(|id, _| keep.contains(id));
            s.own_ground_motion.retain(|id, _| keep.contains(id));
            s.own_movement_classes.retain(|id, _| keep.contains(id));
            s.own_sight_ranges.retain(|id, _| keep.contains(id));
            let m = s.own_ground_motion.get_mut(&p.unit).unwrap();
            m.route_destination = None;
            m.braking_only = true;
            s.validate().unwrap();
            let started = std::time::Instant::now();
            for _ in 0..50 {
                let mut ledger = RefugeEscapeLedger::default();
                initial_cancel_ack(&mut s,&o,&p,t,&mut ledger);
                let frame = RecoveryFrameContext::new(&s);
                assert!(matches!(
                    ledger.command_in_context(&o, &s, &p, t, &Default::default(), &frame),
                    Some(CoreCommand::CombatIntent { .. })
                ));
            }
            eprintln!(
                "SOURCE COST only: {count} mobile bodies, one initialCancel+ACK and escape proof/context, flat2x2 terrain,50samples,total_us={},mean_us={}; no native World/episode throughput claim",
                started.elapsed().as_micros(),
                started.elapsed().as_micros() / 50
            );
        }
    }
    #[test]
    fn same_tick_stop_answer_cannot_complete_escape() {
        let (mut s, o, p, _, mut ledger) = fixture();
        let a = ledger.attempts.get_mut(&p.unit).unwrap();
        a.phase = Phase::Settling;
        a.last_observed = Tick(s.tick.0 - 1);
        a.stop_proposal = Some(ProposalId(501));
        a.stop_issued = Some(s.tick);
        s.units
            .iter_mut()
            .find(|u| u.id == p.unit)
            .unwrap()
            .position = Point2::new(1439.75, 825.13934);
        let mut roster = Roster::default();
        roster
            .insert(p.unit, o.recipient, UnitRole::Combat)
            .unwrap();
        ledger.observe(
            &o,
            &s,
            &roster,
            &AdapterFeedback {
                commands: vec![CommandResult {
                    proposal: ProposalId(501),
                    accepted: true,
                    reason: None,
                }],
                ..Default::default()
            },
        );
        assert!(!ledger.attempts[&p.unit].stop_ack);
        assert_ne!(ledger.attempts[&p.unit].phase, Phase::Completed);
    }
}

#[cfg(test)]
pub(crate) mod captured_v6_phase_tests {
    use super::*;
    pub(crate) fn frame(tick:u64)->(ActorSnapshot,MissionOrder,FormationStation,OwnershipToken,AdapterFeedback,Vec<CommandProposal>){
        let trace:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/refuge-braking-v6-raw318-350.json")).unwrap();
        let f=trace["frames"].as_array().unwrap().iter().find(|f|f["tick"]==tick).unwrap();
        let old:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/refuge-rectangle-proxy-start.json")).unwrap();
        let mut s:ActorSnapshot=serde_json::from_value(old["snapshot"].clone()).unwrap();s.tick=Tick(tick);s.contacts.clear();
        for u in &mut s.units {let row=f["own"].as_array().unwrap().iter().find(|r|r["id"]==u.id.0).unwrap();u.position=serde_json::from_value(row["position"].clone()).unwrap();u.health=row["health"].as_f64().unwrap()as f32;u.active=row["active"].as_bool().unwrap();}
        s.own_kinematics=serde_json::from_value(f["actor_kinematics"].clone()).unwrap();s.own_ground_motion=serde_json::from_value(f["actor_ground_motion"].clone()).unwrap();s.own_ground_updates=serde_json::from_value(f["actor_ground_updates"].clone()).unwrap();s.own_static_occupancy=serde_json::from_value(f["actor_static_occupancy"].clone()).unwrap();s.own_route_grid=serde_json::from_value(f["actor_route_grid"].clone()).unwrap();
        let o:MissionOrder=serde_json::from_value(trace["order"].clone()).unwrap();let SuccessCondition::SettleFormation{stations,..}=&o.success else{panic!()};let p=stations.iter().find(|p|p.unit==UnitId(4294967301)).unwrap().clone();let token=OwnershipToken{owner:ControllerId(trace["frames"][0]["issued"].as_array().unwrap().iter().find(|v|v["id"]==1956).unwrap()["owner"].as_u64().unwrap()),epoch:1};
        s.validate().expect("captured actor-owned frame is legal");
        (s,o,p,token,serde_json::from_value(f["feedback"].clone()).unwrap(),serde_json::from_value(f["issued"].clone()).unwrap())
    }
    #[test] fn captured_initial_coast_crosses_cell_without_spending_recovery_authority(){
        let(s,o,p,t,_,issued)=frame(318);let mut l=RefugeEscapeLedger::default();assert!(matches!(l.command(&o,&s,&p,t,&Default::default()),Some(CoreCommand::CancelOrders{..})));l.proposal(p.unit,ProposalId(1956),&CoreCommand::CancelOrders{unit:p.unit},s.tick);l.issued(&s,&issued);let origin=l.attempts[&p.unit].origin;
        let mut roster=Roster::default();roster.insert(p.unit,t.owner,UnitRole::Combat).unwrap();
        for tick in 319..=343 {let(s,o,p,t,feedback,_)=frame(tick);l.observe(&o,&s,&roster,&feedback);assert_ne!(l.attempts[&p.unit].phase,Phase::Blocked,"prior native braking is not a sealed recovery Move at{tick}: {}",l.attempts[&p.unit].reason);assert!(matches!(l.command(&o,&s,&p,t,&Default::default()),Some(CoreCommand::CancelOrders{..})));let a=&l.attempts[&p.unit];assert_eq!(a.origin,origin);assert_eq!(a.pulses,0);assert_eq!(a.started,None);assert!(a.target.is_none());}
    }
    fn initial_braking_before_stop()->(RefugeEscapeLedger,Roster){
        let(s,o,p,t,_,issued)=frame(318);let mut l=RefugeEscapeLedger::default();l.command(&o,&s,&p,t,&Default::default());l.proposal(p.unit,ProposalId(1956),&CoreCommand::CancelOrders{unit:p.unit},s.tick);l.issued(&s,&issued);let mut roster=Roster::default();roster.insert(p.unit,t.owner,UnitRole::Combat).unwrap();
        for tick in 319..=343 {let(s,o,p,t,feedback,_)=frame(tick);l.observe(&o,&s,&roster,&feedback);l.command(&o,&s,&p,t,&Default::default());}
        (l,roster)
    }
    #[test] fn captured_stop344_selects_useful_target_without_moving_origin_or_starting_clock(){
        let(mut l,roster)=initial_braking_before_stop();let(s,o,p,t,f,_)=frame(344);l.observe(&o,&s,&roster,&f);let origin=l.attempts[&p.unit].origin;let command=l.command(&o,&s,&p,t,&Default::default());let a=&l.attempts[&p.unit];
        assert!(matches!(command,Some(CoreCommand::CombatIntent{destination:Some(_),..})),"{} {:?}",a.reason,l.reports());assert_eq!(a.origin,origin);assert_eq!(a.sealed_pose,Some(s.own(p.unit).unwrap().position));assert_eq!(a.cell,(88,52));assert!(a.initial_cancel.ack);assert_eq!(a.initial_cancel.issued,Some(Tick(318)));assert_eq!(a.started,None);assert_eq!(a.pulses,0);
        let c=&a.circle_floors[0];assert!(c.initial_distance.unwrap()<f64::from(p.radius)+f64::from(c.radius));assert!(a.target.unwrap().z<848.);assert!(a.target.unwrap().z>847.5);
    }
    #[test] fn actual_initial_cancel_needs_next_frame_ack(){
        let(s,o,p,t,_,issued)=frame(318);let mut l=RefugeEscapeLedger::default();l.command(&o,&s,&p,t,&Default::default());l.proposal(p.unit,ProposalId(1956),&CoreCommand::CancelOrders{unit:p.unit},s.tick);l.issued(&s,&issued);let mut roster=Roster::default();roster.insert(p.unit,t.owner,UnitRole::Combat).unwrap();let(s,_,_,_,mut f,_)=frame(319);f.commands.retain(|f|f.proposal!=ProposalId(1956));l.observe(&o,&s,&roster,&f);assert_eq!(l.attempts[&p.unit].reason,"initial_cancel_ack_missing");assert_eq!(l.attempts[&p.unit].started,None);
    }
    #[test] fn suppressed_initial_cancel_cannot_seal_cell_or_infer_zero(){
        let(s,o,p,t,_,_)=frame(318);let mut l=RefugeEscapeLedger::default();l.command(&o,&s,&p,t,&Default::default());l.proposal(p.unit,ProposalId(1956),&CoreCommand::CancelOrders{unit:p.unit},s.tick);l.issued(&s,&[]);assert_eq!(l.attempts[&p.unit].initial_cancel.issued,None);let mut roster=Roster::default();roster.insert(p.unit,t.owner,UnitRole::Combat).unwrap();let(s,o,p,t,mut f,_)=frame(319);f.commands.retain(|f|f.proposal!=ProposalId(1956));l.observe(&o,&s,&roster,&f);l.command(&o,&s,&p,t,&Default::default());let a=&l.attempts[&p.unit];assert_eq!(a.sealed_pose,None);assert!(!a.initial_cancel.ack);assert_eq!(a.pulses,0);assert_eq!(a.started,None);
    }
    #[test] fn source_unknown_stop_is_not_private_referee_zero(){
        let(mut l,roster)=initial_braking_before_stop();let(mut s,o,p,t,f,_)=frame(344);s.own_ground_motion.get_mut(&p.unit).unwrap().drive_speed=None;l.observe(&o,&s,&roster,&f);assert!(matches!(l.command(&o,&s,&p,t,&Default::default()),Some(CoreCommand::CancelOrders{..})));assert_eq!(l.attempts[&p.unit].sealed_pose,None);assert_eq!(l.attempts[&p.unit].started,None);
    }
    #[test] fn unrelated_same_coordinate_circle_keeps_strict_owner_identity(){
        let(mut l,roster)=initial_braking_before_stop();let(mut s,o,p,t,f,_)=frame(344);let owner=l.attempts[&p.unit].originals[0].0;let original=s.own(owner).unwrap().clone();let mut profile=s.profiles[&original.definition].clone();profile.name="unrelated equal circle".into();profile.role=UnitRole::Combat;profile.speed=50.;s.profiles.insert(profile.name.clone(),profile);s.units.push(OwnUnit{id:UnitId(900000),definition:"unrelated equal circle".into(),role:UnitRole::Combat,speed:50.,..original});l.observe(&o,&s,&roster,&f);assert!(matches!(l.command(&o,&s,&p,t,&Default::default()),Some(CoreCommand::CancelOrders{..})));assert_eq!(l.attempts[&p.unit].phase,Phase::Blocked);
    }
    #[test]
    #[expect(clippy::excessive_precision, reason = "Preserve the exact recorded native coordinates used to probe rounding boundaries")]
    fn native_nonidentity_and_half_ulp_boundary_are_conservatively_masked(){
        let center=Point2::new(1024.,1024.);let q=Point2::new(1057.5_f32.next_down(),1024.);assert_ne!(native_separated_point(q,15.5,center,18.),q);assert!(!separation_identity_box(q,q,15.5,center,18.));assert!(!separation_identity_box(q,Point2::new(1057.5,1024.),15.5,center,18.));
        let stopped=Point2::new(1412.903564453125,846.9151611328125);assert!(separation_identity_box(stopped,Point2::new(stopped.x.next_up(),stopped.z.next_up()),15.5,Point2::new(1400.,816.),18.));
        let tie=half_ulp_min(1024.,1024_f32.next_up());assert!(tie>0.);assert_ne!(tie.partial_cmp(&half_ulp_min(1024.,1024_f32.next_up())),Some(std::cmp::Ordering::Less),"equality never certifies a rounded identity");
    }

    fn reflect_geometry(s:&mut ActorSnapshot,a:&mut Attempt){
        let reflect=|p:Point2|Point2::new(p.x,1632.-p.z);
        for u in &mut s.units{u.position=reflect(u.position);}
        for k in s.own_kinematics.values_mut(){k.heading= -k.heading;if let Some(v)=&mut k.realized_velocity{v.z= -v.z;}}
        for m in s.own_ground_motion.values_mut(){if let Some(to)=&mut m.route_destination{*to=reflect(*to);}}
        for f in s.own_static_occupancy.values_mut(){f.reported_center=reflect(f.reported_center);let min=f.min;let max=f.max;f.min=Point2::new(min.x,1632.-max.z);f.max=Point2::new(max.x,1632.-min.z);}
        a.origin=reflect(a.origin);for(_,f)in &mut a.originals{f.reported_center=reflect(f.reported_center);let min=f.min;let max=f.max;f.min=Point2::new(min.x,1632.-max.z);f.max=Point2::new(max.x,1632.-min.z);}for c in &mut a.circle_floors{c.center=reflect(c.center);}
    }
    #[test] fn second_reflected_stopped_pose_heading_has_its_own_bounded_useful_ray(){
        let(mut l,roster)=initial_braking_before_stop();let(mut s,o,p,t,f,_)=frame(344);reflect_geometry(&mut s,l.attempts.get_mut(&p.unit).unwrap());s.validate().unwrap();l.observe(&o,&s,&roster,&f);let cmd=l.command(&o,&s,&p,t,&Default::default());let a=&l.attempts[&p.unit];assert!(matches!(cmd,Some(CoreCommand::CombatIntent{destination:Some(_),..})),"{}",a.reason);assert_eq!(a.cell,(88,49));assert!(a.target.unwrap().z>784.&&a.target.unwrap().z<784.5);assert!((1..=128).contains(&a.candidate_count));assert_eq!(a.pulses,0);assert_eq!(a.started,None);
    }
    #[test] fn original64_cap_is_not_moved_to_the_stopped_pose(){
        let(mut l,roster)=initial_braking_before_stop();let(mut s,o,p,_,f,_)=frame(344);let origin=l.attempts[&p.unit].origin;s.units.iter_mut().find(|u|u.id==p.unit).unwrap().position=Point2::new(origin.x-65.,origin.z);l.observe(&o,&s,&roster,&f);assert_eq!(l.attempts[&p.unit].phase,Phase::Blocked);assert_eq!(l.attempts[&p.unit].origin,origin);assert_eq!(l.attempts[&p.unit].pulses,0);
    }
    #[test] fn captured_controlled_escape_composes_move_ack_current_proofs_real_stop_and_full_union(){
        let(mut l,roster)=initial_braking_before_stop();let(mut s,o,p,t,f,_)=frame(344);l.observe(&o,&s,&roster,&f);let origin=l.attempts[&p.unit].origin;let mut command=l.command(&o,&s,&p,t,&Default::default());let mut speed=0.;let mut native_goal=None;let mut next_id=500000u64;let mut completed=None;
        for _ in 0..120{
            let phase=l.attempts[&p.unit].phase;if phase==Phase::Completed{completed=Some(s.tick);break;}assert_ne!(phase,Phase::Blocked,"{} at{}",l.attempts[&p.unit].reason,s.tick.0);
            let mut answers=vec![];
            if phase==Phase::ProposedMove || phase==Phase::Settling&&l.attempts[&p.unit].stop_proposal.is_none(){
                let cmd=command.clone().unwrap();let id=ProposalId(next_id);next_id+=1;l.proposal(p.unit,id,&cmd,s.tick);let proposal=CommandProposal{id,owner:t.owner,epoch:t.epoch,mission:Some(o.key()),valid_until:o.expires,command:cmd.clone()};l.issued(&s,&[proposal]);answers.push(CommandResult{proposal:id,accepted:true,reason:None});match cmd{CoreCommand::CombatIntent{destination,..}=>native_goal=destination,CoreCommand::CancelOrders{..}=>native_goal=None,_=>panic!()}
            }
            let before=s.own(p.unit).unwrap().position;let(m,_,_)=current_motion(&s,p.unit).unwrap();let(position,heading,next_speed)=ground_forecast::native_drive_step(before,s.own(p.unit).unwrap().speed,native_goal,m,speed).unwrap();
            for c in &l.attempts[&p.unit].circle_floors{assert_eq!(native_separated_point(position,p.radius,c.center,c.radius),position,"certified separation cannot change this native motor endpoint");}
            speed=next_speed;if native_goal.is_some_and(|g|{let dx=g.x-position.x;let dz=g.z-position.z;dx*dx+dz*dz<0.25}){native_goal=None;}
            s.tick=Tick(s.tick.0+1);s.units.iter_mut().find(|u|u.id==p.unit).unwrap().position=position;let k=s.own_kinematics.get_mut(&p.unit).unwrap();k.heading=heading;k.realized_velocity=Some(Point2::new((position.x-before.x)*30.,(position.z-before.z)*30.));
            let maximum=s.own(p.unit).unwrap().speed;s.own_ground_motion.insert(p.unit,OwnGroundMotion{drive_speed:Some(DriveSpeedInterval{lower:0.,upper:maximum}),route_destination:native_goal,braking_only:native_goal.is_none()});
            for status in s.own_ground_updates.values_mut(){status.observed_at=s.tick;status.combat_time+=ground_forecast::STEP;}
            s.validate().unwrap();let feedback=AdapterFeedback{commands:answers,..Default::default()};l.observe(&o,&s,&roster,&feedback);command=l.command(&o,&s,&p,t,&Default::default());let a=&l.attempts[&p.unit];assert_eq!(a.origin,origin);assert!(point_distance(position,origin)<=64.);assert_eq!(a.grid.cell(position),Some(a.cell));assert!(a.pulses<=8);assert!(a.started.is_none_or(|start|s.tick.0-start.0<=120));
        }
        assert!(completed.is_some(),"{} {:?}",l.attempts[&p.unit].reason,l.reports());let a=&l.attempts[&p.unit];assert!(a.initial_cancel.ack&&a.move_ack&&a.stop_ack);assert_eq!(a.pulses,1);assert_eq!(a.started,Some(Tick(344)));assert!(a.stop_issued.is_some_and(|stop|s.tick>stop));eprintln!("SOURCE_MODEL_ESCAPE_COMPLETED tick={} initial_cancel=318/319 first_move=344 pulses={} target={:?} final_pose={:?};not native qualification",s.tick.0,a.pulses,a.target,s.own(p.unit).unwrap().position);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let next=super::super::waypoint(&terrain,&s,&o,&p,&Default::default());eprintln!("SOURCE_POST_ESCAPE_WAYPOINT current_actual318_344_peer_layout={next:?};original_station={:?}",p.position);
        let mut stationed=s.clone();if let SuccessCondition::SettleFormation{stations,..}=&o.success{for station in stations{if station.unit!=p.unit{stationed.units.iter_mut().find(|u|u.id==station.unit).unwrap().position=station.position;}}}stationed.validate().unwrap();let next=super::super::waypoint(&terrain,&stationed,&o,&p,&Default::default());eprintln!("SOURCE_POST_ESCAPE_WAYPOINT hypothetical_other_members_at_original_stations={next:?};geometry_only_not_native_outcome");assert!(physical(&[s.own(p.unit).unwrap().position;2],p.radius,&shapes(&s,&BTreeSet::from([p.unit])).unwrap()));
    }
    #[test] fn bounded_target_search_source_cost_small_and_large_flat_map_only(){
        for count in [5usize,53]{let(mut base,roster)=initial_braking_before_stop();let(mut s,o,p,t,f,_)=frame(344);let mut keep=0usize;s.units.retain(|u|{if u.role!=UnitRole::Combat||u.id==p.unit{return true;}keep+=1;keep<count});
            let template=s.own(p.unit).unwrap().clone();while s.units.iter().filter(|u|u.role==UnitRole::Combat).count()<count{let i=s.units.iter().filter(|u|u.role==UnitRole::Combat).count();s.units.push(OwnUnit{id:UnitId(900000+i as u64),position:Point2::new(300.+(i%10)as f32*64.,100.+(i/10)as f32*64.),..template.clone()});}
            let ids=s.units.iter().map(|u|u.id).collect::<BTreeSet<_>>();s.own_kinematics.retain(|id,_|ids.contains(id));s.own_ground_motion.retain(|id,_|ids.contains(id));s.own_ground_updates.retain(|id,_|ids.contains(id));s.own_sight_ranges.retain(|id,_|ids.contains(id));s.own_movement_classes.retain(|id,_|ids.contains(id));s.validate().unwrap();
            base.observe(&o,&s,&roster,&f);let start=std::time::Instant::now();let mut maximum_candidates=0;for _ in 0..20{let mut l=base.clone();let cmd=l.command(&o,&s,&p,t,&Default::default());assert!(matches!(cmd,Some(CoreCommand::CombatIntent{..})));maximum_candidates=maximum_candidates.max(l.attempts[&p.unit].candidate_count);assert!(maximum_candidates<=128);}
            eprintln!("V6_SOURCE_COST {count} mobiles,20samples,one target search+proof,flat2x2,total_us={},mean_us={},maximum_candidates={maximum_candidates};not episode or general-map performance",start.elapsed().as_micros(),start.elapsed().as_micros()/20);
        }
    }

    #[test] fn clipped_duplicate_candidates_are_not_retested_and_search_stays_bounded(){
        let(mut l,roster)=initial_braking_before_stop();let(s,mut o,p,t,f,_)=frame(344);o.region=Region{center:s.own(p.unit).unwrap().position,radius:0.1};l.observe(&o,&s,&roster,&f);l.command(&o,&s,&p,t,&Default::default());let a=&l.attempts[&p.unit];assert_eq!(a.reason,"escape_fixed_target_curve_not_qualified");assert_eq!(a.candidate_count,32,"each first-cell-boundary point/fraction is tested once despite4lengths");assert_eq!(a.pulses,0);assert_eq!(a.started,None);
    }

    #[test] fn same_key_cannot_extend_either_captured_original_cutoff(){
        for expiry in [false,true]{let(mut l,_)=initial_braking_before_stop();let(s,mut o,p,t,_,_)=frame(343);let original=(l.attempts[&p.unit].deadline,l.attempts[&p.unit].expires);if expiry{o.expires=Tick(o.expires.0+1)}else{o.deadline=Tick(o.deadline.0+1)}assert!(matches!(l.command(&o,&s,&p,t,&Default::default()),Some(CoreCommand::CancelOrders{..})));let a=&l.attempts[&p.unit];assert_eq!(a.phase,Phase::Blocked);assert_eq!((a.deadline,a.expires),original);assert_eq!(a.pulses,0);assert_eq!(a.started,None);}
    }
    #[test] fn unknown_stop_cannot_wait_beyond_original_deadline_without_any_move(){
        let(mut l,roster)=initial_braking_before_stop();let(mut s,o,p,t,_,_)=frame(343);s.own_ground_motion.get_mut(&p.unit).unwrap().drive_speed=None;let origin=l.attempts[&p.unit].origin;
        while s.tick<o.deadline{s.tick=Tick(s.tick.0+1);for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=ground_forecast::STEP;}l.observe(&o,&s,&roster,&Default::default());l.command(&o,&s,&p,t,&Default::default());if s.tick<o.deadline{assert_eq!(l.attempts[&p.unit].phase,Phase::WaitingForBraking);}}
        let a=&l.attempts[&p.unit];assert_eq!(a.phase,Phase::Blocked);assert_eq!(a.reason,"escape_authority_or_original_cap_changed");assert_eq!(a.origin,origin);assert_eq!(a.pulses,0);assert_eq!(a.started,None);assert_eq!(a.deadline,Tick(1740));assert_eq!(a.expires,Tick(1800));
    }

}

#[cfg(test)]
#[expect(clippy::nonminimal_bool, clippy::excessive_precision, reason = "Preserve the frozen paired-recovery negative control implementation and coordinates.")]
#[path="../../tests/support/refuge_paired_v10.rs"]
mod paired_v10_tests;
