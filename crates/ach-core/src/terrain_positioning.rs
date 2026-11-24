//! Opt-in terrain geometry preference. No combat-stat bonus is inferred.
use crate::formation_slots::SlotRequest;
use crate::terrain::TerrainService;
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainPositioning {
    #[default]
    Off,
    MobilityRefuge,
    TacticalHighGround,
}
impl TerrainPositioning {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

/// The ordinary F request remains immutable for complete ordinary fallback.
/// This typed view selects only its additional preferred-distance tempo check;
/// every actual range, minimum, exclusion, authority and path predicate remains.
#[derive(Clone)]
pub(crate) struct SecondaryCompatibility {
    original: SlotRequest,
    tempo: SecondaryTempo,
    safety_only: bool,
}
#[derive(Clone, Copy)]
enum SecondaryTempo {
    PreferredDistance,
    ObjectiveTempo,
}
impl SecondaryCompatibility {
    pub(crate) fn new(original: &SlotRequest, mode: RaidManeuverAnchor) -> Self {
        Self {
            original: original.clone(),
            safety_only: false,
            tempo: if mode == RaidManeuverAnchor::ObservedObjectiveTempo {
                SecondaryTempo::ObjectiveTempo
            } else {
                SecondaryTempo::PreferredDistance
            },
        }
    }
    pub(crate) fn objective_safety(original:&SlotRequest, actual_f:Point2, raid:bool)->Option<Self> {
        let (center,outer)=original.firing_limit?;
        if !raid || original.fixed || original.movement_limit.is_some() || center!=actual_f
            || !outer.is_finite() || outer<=0. || !original.minimum_firing_distance.is_finite()
            || original.minimum_firing_distance<0. || original.minimum_firing_distance>outer {return None;}
        let mut view=Self::new(original,RaidManeuverAnchor::ObservedObjectiveTempo);
        view.safety_only=true; Some(view)
    }
    pub(crate) fn allows_endpoint(&self, point: Point2, region: Region, map: Point2) -> bool {
        if self.safety_only {
            let r=&self.original; let Some((f,_))=r.firing_limit else {return false;};
            return point.finite() && region.contains(point)
                && point.x>=r.boundary_margin && point.z>=r.boundary_margin
                && point.x<=map.x-r.boundary_margin && point.z<=map.z-r.boundary_margin
                && point.distance(f)>=r.minimum_firing_distance
                && r.forward_limit.is_none_or(|(a,b)|(point.x-a.x)*(b.x-a.x)+(point.z-a.z)*(b.z-a.z)<=0.001)
                && r.exclusion_zones.iter().all(|(c,d)|point.distance(*c)>=*d
                    && r.path_start.is_none_or(|start|crate::formation_slots::segment_distance(start,point,*c)+0.001>=f64::from(*d).min(f64::from(start.distance(*c)))));
        }
        geometry_conjunction(&self.original, point, region, map,
            matches!(self.tempo, SecondaryTempo::PreferredDistance))
    }
    fn allows_path(&self, start: Point2, path: &[Point2]) -> bool {
        route_safe(&self.original, start, path)
    }
}

/// One validated map borrow and bounded route budget per execution pass.
pub(crate) struct TerrainPass<'a> {
    terrain: &'a TerrainKnowledge,
    service: TerrainService<'a>,
    checks: BTreeMap<UnitId, usize>,
    compatibility: BTreeMap<UnitId, SecondaryCompatibility>,
    verified: BTreeMap<(UnitId, u32, u32), bool>,
    route_lengths: BTreeMap<(UnitId, u32, u32), f64>,
    capture_paths: bool,
    route_paths: BTreeMap<(UnitId, u32, u32), Vec<Point2>>,
    reserved: BTreeMap<UnitId, (Point2, f32)>,
    region: Option<Region>,
    excluded: BTreeMap<UnitId, Point2>,
    mode: TerrainPositioning,
    tactical: Option<HeightValue>,
    enemy_checks: BTreeMap<UnitId, usize>,
    enemy_access: BTreeMap<EnemyAccessKey, bool>,
}

// Static access results are shared across own units, but include the disclosed
// enemy origin and body so another focus never inherits an old proof.
type EnemyAccessKey = (String, u32, u32, u32, u32, u32);

#[derive(Clone, Default)]
struct HeightValue {
    weight: f32,
    speed: f32,
    enemy_class: Option<String>,
    enemy_radius: f32,
    enemy_position: Option<Point2>,
    enemy_position_error: f32,
}
impl HeightValue {
    fn score(&self, gain: f32, extra_distance: f32, enemy_excluded: bool) -> f32 {
        self.weight * gain / 16.0 - extra_distance.max(0.0) / self.speed.max(1.0) * 0.5
            + if enemy_excluded { 4.0 } else { 0.0 }
    }
}
impl<'a> TerrainPass<'a> {
    pub(crate) fn new(terrain: &'a TerrainKnowledge) -> Option<Self> {
        Some(Self {
            terrain,
            service: terrain.service().ok()?,
            checks: BTreeMap::new(),
            compatibility: BTreeMap::new(),
            verified: BTreeMap::new(),
            route_lengths: BTreeMap::new(),
            capture_paths: false,
            route_paths: BTreeMap::new(),
            reserved: BTreeMap::new(),
            region: None,
            excluded: BTreeMap::new(),
            mode: TerrainPositioning::MobilityRefuge,
            tactical: None,
            enemy_checks: BTreeMap::new(),
            enemy_access: BTreeMap::new(),
        })
    }
    pub(crate) fn for_mode(
        terrain: &'a TerrainKnowledge,
        mode: TerrainPositioning,
    ) -> Option<Self> {
        let mut pass = Self::new(terrain)?;
        pass.mode = mode;
        Some(pass)
    }
    pub(crate) fn conjoin_requests(&mut self, requests: &BTreeMap<UnitId, SecondaryCompatibility>) {
        self.compatibility = requests.clone();
        self.capture_paths = true;
    }
    pub(crate) fn certified_path(
        &mut self,
        r: &SlotRequest,
        class: &str,
        start: Point2,
        to: Point2,
        max_length: f64,
    ) -> Option<Vec<Point2>> {
        self.capture_paths = true;
        if !self.reachable(r, class, start, to) {
            return None;
        }
        let key = (r.unit, to.x.to_bits(), to.z.to_bits());
        (self
            .route_lengths
            .get(&key)
            .is_some_and(|length| *length <= max_length))
        .then(|| self.route_paths.get(&key).cloned())
        .flatten()
    }
    pub(crate) fn reachable(
        &mut self,
        request: &SlotRequest,
        class: &str,
        start: Point2,
        point: Point2,
    ) -> bool {
        if self.compatibility.get(&request.unit).is_some_and(|other| {
            !other.allows_endpoint(point,
                self.region.unwrap_or(Region { center: point, radius: 0. }),
                self.terrain.map_size)
        }) {
            return false;
        }
        let key = (request.unit, point.x.to_bits(), point.z.to_bits());
        if let Some(valid) = self.verified.get(&key) {
            return *valid;
        }
        let checks = self.checks.entry(request.unit).or_default();
        if *checks >= 16 {
            return false;
        }
        *checks += 1;
        // Prove the actual straight body corridor before asking the coarse
        // cardinal router, whose cell centers can overshoot a safe endpoint
        // into an exclusion ring. This changes no global routing behavior.
        let direct = [start, point];
        let direct_safe = self
            .service
            .segment_passable(class, start, point, request.radius)
            .ok()
            == Some(Some(true))
            && route_safe(request, start, &direct)
            && self
                .compatibility
                .get(&request.unit)
                .is_none_or(|other| other.allows_path(start, &direct))
            && self
                .region
                .is_none_or(|region| direct.iter().all(|p| region.contains(*p)));
        if direct_safe {
            self.route_lengths
                .insert(key, f64::from(start.distance(point)));
            if self.capture_paths { self.route_paths.insert(key, direct.to_vec()); }
            self.verified.insert(key, true);
            return true;
        }
        let route = self
            .service
            .route(class, start, point, request.radius, &[])
            .ok();
        if let Some(route) = &route {
            self.route_lengths.insert(key, route.length);
            if self.capture_paths { self.route_paths.insert(key, route.waypoints.clone()); }
        }
        let valid = self.service.passable(class, point, request.radius).ok() == Some(Some(true))
            && route.is_some_and(|r| {
                r.length <= f64::from(start.distance(point)) * 1.75 + 64.0
                    && route_safe(request, start, &r.waypoints)
                    && self
                        .compatibility
                        .get(&request.unit)
                        .is_none_or(|other| other.allows_path(start, &r.waypoints))
                    && self
                        .region
                        .is_none_or(|region| r.waypoints.iter().all(|p| region.contains(*p)))
            });
        self.verified.insert(key, valid);
        valid
    }
    fn exclusive(&self, class: &str, point: Point2, radius: f32) -> bool {
        self.terrain.passability.iter().any(|layer| {
            layer.movement_class != class
                && self
                    .service
                    .passable(&layer.movement_class, point, radius)
                    .ok()
                    == Some(Some(false))
        })
    }
    fn enemy_excluded(&mut self, unit: UnitId, point: Point2) -> bool {
        let Some(value) = self.tactical.clone() else {
            return false;
        };
        let Some(class) = value.enemy_class.as_deref() else {
            return false;
        };
        match self.service.passable(class, point, value.enemy_radius) {
            Ok(Some(false)) => return true,
            Ok(Some(true)) => {}
            _ => return false,
        }
        // Endpoint blockage is independent of uncertain radar origins. A route
        // failure requires an exact current contact and a valid starting body.
        let Some(start) = value.enemy_position else {
            return false;
        };
        if value.enemy_position_error != 0.0
            || self.service.passable(class, start, value.enemy_radius).ok() != Some(Some(true))
        {
            return false;
        }
        let key = (
            class.to_owned(),
            value.enemy_radius.to_bits(),
            start.x.to_bits(),
            start.z.to_bits(),
            point.x.to_bits(),
            point.z.to_bits(),
        );
        if let Some(excluded) = self.enemy_access.get(&key) {
            return *excluded;
        }
        if self
            .service
            .segment_passable(class, start, point, value.enemy_radius)
            .ok()
            == Some(Some(true))
        {
            self.enemy_access.insert(key, false);
            return false;
        }
        let checks = self.enemy_checks.entry(unit).or_default();
        if *checks >= 8 {
            return false;
        }
        *checks += 1;
        let excluded = matches!(
            self.service
                .route(class, start, point, value.enemy_radius, &[]),
            Err(crate::terrain::TerrainError::NoRoute)
        );
        // Search exhaustion and all other errors provide no protection proof.
        self.enemy_access.insert(key, excluded);
        excluded
    }
    fn tactical_value(
        &mut self,
        unit: UnitId,
        point: Point2,
        baseline: f32,
        extra_distance: f32,
    ) -> Option<f32> {
        let value = self.tactical.clone()?;
        let height = self.service.elevation(point)?;
        let excluded = self.enemy_excluded(unit, point);
        if height < baseline + 8.0 && !(height >= baseline && excluded) {
            return None;
        }
        let score = value.score(height - baseline, extra_distance, excluded);
        (score > 0.0).then_some(score)
    }
    #[allow(clippy::too_many_arguments)]
    fn choose(
        &mut self,
        class: &str,
        start: Point2,
        request: &SlotRequest,
        region: Region,
        baseline: f32,
        max_travel: f32,
        approach: bool,
    ) -> Option<Point2> {
        self.region = Some(region);
        let query = Region {
            center: start,
            radius: max_travel.min(384.0),
        };
        let mut candidates = self
            .service
            .high_ground_candidates(class, query, request.radius, 128)
            .ok()?;
        let general = self.mode == TerrainPositioning::TacticalHighGround;
        let value = self.tactical.clone().unwrap_or(HeightValue {
            weight: 1.0,
            speed: 50.0,
            enemy_class: None,
            enemy_radius: 0.0,
            ..Default::default()
        });
        let enemy_excluded = |point| {
            value.enemy_class.as_ref().is_some_and(|enemy_class| {
                self.service
                    .passable(enemy_class, point, value.enemy_radius)
                    .ok()
                    == Some(Some(false))
            })
        };
        if general {
            let score = |candidate: &crate::terrain::HighGroundCandidate| {
                value.score(
                    candidate.elevation - baseline,
                    start.distance(candidate.position) - start.distance(request.preferred),
                    enemy_excluded(candidate.position),
                )
            };
            candidates.sort_by(|a, b| score(b).total_cmp(&score(a)));
        }
        let mut best: Option<(f32, Point2)> = None;
        for c in candidates {
            if (c.elevation < baseline + 8.0 && !(general && c.elevation >= baseline))
                || self
                    .excluded
                    .get(&request.unit)
                    .is_some_and(|point| point.distance(c.position) < 12.0)
                || self.reserved.values().any(|(point, radius)| {
                    point.distance(c.position) < request.radius + radius + 8.0
                })
                || start.distance(c.position) > max_travel
                || (!approach
                    && start.distance(c.position) > start.distance(request.preferred) + 96.0)
                || !geometry_legal(request, c.position, region, self.terrain.map_size)
                || self.compatibility.get(&request.unit).is_some_and(|other| {
                    !other.allows_endpoint(c.position, region, self.terrain.map_size)
                })
                || (!general && !self.exclusive(class, c.position, request.radius))
                || (general
                    && value.score(
                        c.elevation - baseline,
                        start.distance(c.position) - start.distance(request.preferred),
                        true,
                    ) <= 0.0)
            {
                continue;
            }
            // Reserve two of the 16 route checks for post-allocation and transit validation.
            if self.checks.get(&request.unit).copied().unwrap_or(0) >= 14 {
                break;
            }
            if self.reachable(request, class, start, c.position)
                && self
                    .route_lengths
                    .get(&(request.unit, c.position.x.to_bits(), c.position.z.to_bits()))
                    .is_some_and(|length| *length <= f64::from(max_travel))
            {
                if !general {
                    return Some(c.position);
                }
                let length = self.route_lengths
                    [&(request.unit, c.position.x.to_bits(), c.position.z.to_bits())]
                    as f32;
                let inaccessible = self.enemy_excluded(request.unit, c.position);
                if c.elevation < baseline + 8.0 && !inaccessible {
                    continue;
                }
                let score = value.score(
                    c.elevation - baseline,
                    length - start.distance(request.preferred),
                    inaccessible,
                );
                if score > 0.0 && best.is_none_or(|(old, _)| score > old) {
                    best = Some((score, c.position));
                }
            }
        }
        best.map(|(_, point)| point)
    }
}

fn route_safe(request: &SlotRequest, start: Point2, points: &[Point2]) -> bool {
    let mut previous = start;
    for &point in points {
        if request.movement_limit.is_some_and(|(center, range)| {
            point.distance(center) > range.max(start.distance(center))
        }) || request.forward_limit.is_some_and(|(a, b)| {
            let projection = |p: Point2| (p.x - a.x) * (b.x - a.x) + (p.z - a.z) * (b.z - a.z);
            projection(point) > projection(start).max(0.0) + 0.001
        }) || request.firing_limit.is_some_and(|(target, _)| {
            // Final goals retain their useful maximum range. Intermediate
            // cardinal cell centers may move slightly outward; only the hard
            // minimum ring is a segment exclusion, not maximum weapon reach.
            crate::formation_slots::segment_distance(previous, point, target) + 0.001
                < f64::from(request.minimum_firing_distance.min(start.distance(target)))
        }) || request.exclusion_zones.iter().any(|(center, range)| {
            crate::formation_slots::segment_distance(previous, point, *center) + 0.001
                < f64::from((*range).min(start.distance(*center)))
        }) {
            return false;
        }
        previous = point;
    }
    true
}

pub(crate) fn geometry_legal(r: &SlotRequest, p: Point2, region: Region, map_size: Point2) -> bool {
    geometry_conjunction(r, p, region, map_size, true)
}
fn geometry_conjunction(r: &SlotRequest, p: Point2, region: Region, map_size: Point2, preferred_tempo: bool) -> bool {
    region.contains(p)
        && p.x >= r.boundary_margin
        && p.z >= r.boundary_margin
        && p.x <= map_size.x - r.boundary_margin
        && p.z <= map_size.z - r.boundary_margin
        && r.firing_limit.is_some_and(|(target, range)| {
            p.distance(target) <= range
                && p.distance(target) >= r.minimum_firing_distance
                && (!preferred_tempo || p.distance(target) <= r.preferred.distance(target) + 64.0)
        })
        && r.movement_limit
            .is_none_or(|(center, range)| p.distance(center) <= range)
        && r.forward_limit
            .is_none_or(|(a, b)| (p.x - a.x) * (b.x - a.x) + (p.z - a.z) * (b.z - a.z) <= 0.001)
        && r.exclusion_zones.iter().all(|(center, range)| {
            p.distance(*center) >= *range
                && r.path_start.is_none_or(|start| {
                    crate::formation_slots::segment_distance(start, p, *center) + 0.001
                        >= f64::from(*range).min(f64::from(start.distance(*center)))
                })
        })
}

#[derive(Clone)]
struct CachedRefuge {
    point: Point2,
    class: String,
    baseline: f32,
    owner: ControllerId,
    epoch: u64,
    focus: UnitId,
    focus_position: Point2,
    approach: bool,
    selected: Tick,
}
#[derive(Clone, Default)]
pub(crate) struct TerrainState {
    choice: crate::terrain_station_capture::TerrainStationChoice,
    choice_captures: Vec<crate::terrain_station_capture::StationSelectionRecord>,
    mission: Option<MissionKey>,
    terrain_address: usize,
    cached: BTreeMap<UnitId, CachedRefuge>,
    consumed: BTreeMap<UnitId, (Point2, ControllerId, u64, UnitId)>,
}
impl TerrainState {
    pub(crate) fn configure_choice(&mut self, choice: crate::terrain_station_capture::TerrainStationChoice) -> bool {
        if choice == self.choice { return false; }
        self.clear();
        self.choice = choice;
        true
    }
    pub(crate) fn choice_enabled(&self) -> bool { !self.choice.is_off() }
    pub(crate) fn take_choice_captures(&mut self) -> Vec<crate::terrain_station_capture::StationSelectionRecord> {
        std::mem::take(&mut self.choice_captures)
    }
    pub(crate) fn contains(&self, id: UnitId) -> bool {
        self.cached.contains_key(&id)
    }
    pub(crate) fn clear(&mut self) {
        let choice = self.choice;
        *self = Self { choice, ..Self::default() };
    }
    pub(crate) fn forget(&mut self, id: UnitId) {
        self.cached.remove(&id);
    }
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    pub(crate) fn prefer(
        &mut self,
        pass: &mut TerrainPass<'_>,
        snapshot: &ActorSnapshot,
        order: &MissionOrder,
        focus: &Contact,
        requests: &mut [SlotRequest],
        tokens: &BTreeMap<UnitId, (ControllerId, u64)>,
        engagement: &BTreeSet<UnitId>,
        held: &BTreeSet<UnitId>,
    ) -> BTreeMap<UnitId, Point2> {
        self.prefer_with_baselines(pass,snapshot,order,focus,requests,tokens,engagement,held,None)
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prefer_with_baselines(
        &mut self,
        pass: &mut TerrainPass<'_>,
        snapshot: &ActorSnapshot,
        order: &MissionOrder,
        focus: &Contact,
        requests: &mut [SlotRequest],
        tokens: &BTreeMap<UnitId, (ControllerId, u64)>,
        engagement: &BTreeSet<UnitId>,
        held: &BTreeSet<UnitId>,
        baselines: Option<&[SlotRequest]>,
    ) -> BTreeMap<UnitId, Point2> {
        self.choice_captures.clear();
        pass.capture_paths |= !self.choice.is_off();
        pass.region = Some(order.region);
        if snapshot.tick >= order.deadline.min(order.expires) || order.kind == MissionKind::Withdraw
        {
            self.clear();
            return BTreeMap::new();
        }
        let address = pass.terrain as *const TerrainKnowledge as usize;
        if self.mission != Some(order.key()) || self.terrain_address != address {
            self.clear();
            self.mission = Some(order.key());
            self.terrain_address = address;
        }
        self.cached.retain(|id, _| {
            tokens.contains_key(id) && engagement.contains(id) && !held.contains(id)
        });
        let mut selected = BTreeMap::new();
        for r in requests
            .iter_mut()
            .filter(|r| !r.fixed && engagement.contains(&r.unit) && !held.contains(&r.unit))
        {
            let Some(u) = snapshot
                .own(r.unit)
                .filter(|u| u.active && u.health > 0.0 && u.range > 0.0 && u.speed > 0.0)
            else {
                continue;
            };
            if !snapshot
                .profiles
                .get(&u.definition)
                .is_some_and(|p| p.combat.ground_movement)
            {
                continue;
            }
            let (Some(class), Some(&(owner, epoch))) = (
                snapshot.own_movement_classes.get(&r.unit),
                tokens.get(&r.unit),
            ) else {
                continue;
            };
            let approach = r.firing_limit.is_none();
            if let Some(&(point, previous_owner, previous_epoch, previous_focus)) =
                self.consumed.get(&r.unit)
                && previous_owner == owner
                && previous_epoch == epoch
                && previous_focus == focus.id
            {
                pass.excluded.insert(r.unit, point);
            }
            if approach
                && self.cached.get(&r.unit).is_some_and(|old| {
                    old.approach
                        && old.owner == owner
                        && old.epoch == epoch
                        && old.focus == focus.id
                        && old.focus_position.distance(focus.position) <= 32.0
                        && (u.position.distance(old.point) <= 8.0
                            || snapshot.tick.0.saturating_sub(old.selected.0) >= 330)
                })
            {
                let point = self.cached[&r.unit].point;
                self.consumed
                    .insert(r.unit, (point, owner, epoch, focus.id));
                self.cached.remove(&r.unit);
                continue;
            }
            let Some(current_height) = pass.service.elevation(u.position) else {
                continue;
            };
            let general = pass.mode == TerrainPositioning::TacticalHighGround;
            let height = if general {
                pass.service
                    .elevation(r.preferred)
                    .unwrap_or(current_height)
            } else {
                current_height
            };
            if general {
                let Some(combat) = snapshot.profiles.get(&u.definition).map(|p| p.combat) else {
                    continue;
                };
                pass.tactical = Some(HeightValue {
                    weight: if combat.primary_ballistic {
                        if combat.primary_high_trajectory {
                            4.0
                        } else {
                            2.0
                        }
                    } else {
                        1.0
                    },
                    speed: u.speed,
                    enemy_class: focus
                        .current()
                        .then(|| {
                            let profile = snapshot.profile_for_contact(focus)?;
                            if profile.role != UnitRole::Combat || !profile.combat.ground_movement {
                                return None;
                            }
                            snapshot
                                .known_movement_classes
                                .get(focus.identity.as_ref()?)
                                .cloned()
                        })
                        .flatten(),
                    enemy_radius: snapshot
                        .profile_for_contact(focus)
                        .map_or(0.0, |profile| profile.combat.radius),
                    enemy_position: Some(focus.position),
                    enemy_position_error: focus.position_error,
                });
            }
            let max_travel = (u.speed * 8.0).min(384.0).min(
                u.speed
                    * (order
                        .deadline
                        .min(order.expires)
                        .0
                        .saturating_sub(snapshot.tick.0) as f32
                        / 30.0),
            );
            let mut effective = r.clone();
            if approach {
                let distance = u.position.distance(focus.position);
                let cached = self.cached.get(&r.unit).is_some_and(|old| {
                    old.approach
                        && old.owner == owner
                        && old.epoch == epoch
                        && old.focus == focus.id
                        && old.focus_position.distance(focus.position) <= 32.0
                });
                let maximum = if cached {
                    distance + 8.0
                } else {
                    distance - 32.0
                };
                let minimum = (u.range * 0.75).max(r.radius + 24.0);
                if maximum < minimum {
                    continue;
                }
                effective.firing_limit = Some((focus.position, maximum));
                effective.minimum_firing_distance = minimum;
                let step = 32.0_f32.min(distance);
                effective.preferred = Point2::new(
                    u.position.x + (focus.position.x - u.position.x) * step / distance,
                    u.position.z + (focus.position.z - u.position.z) * step / distance,
                );
            }
            // This preference must not trade away the last currently useful
            // LOS observer. Radar range is deliberately not evidence here.
            if focus.visibility == Visibility::LineOfSight
                && let Some(&sight) = snapshot.own_sight_ranges.get(&r.unit)
                && u.position.distance(focus.position) + focus.position_error <= sight
                && !snapshot.units.iter().any(|peer| {
                    peer.id != r.unit
                        && peer.active
                        && peer.health > 0.0
                        && snapshot
                            .own_sight_ranges
                            .get(&peer.id)
                            .is_some_and(|peer_sight| {
                                peer.position.distance(focus.position) + focus.position_error
                                    <= *peer_sight
                                    && selected.get(&peer.id).is_none_or(|point: &Point2| {
                                        point.distance(focus.position) + focus.position_error
                                            <= *peer_sight
                                    })
                            })
                })
                && let Some((_, maximum)) = &mut effective.firing_limit
            {
                *maximum = maximum.min((sight - focus.position_error - 16.0).max(0.0));
            }
            let retained = self
                .cached
                .get(&r.unit)
                .filter(|old| {
                    old.owner == owner
                        && old.epoch == epoch
                        && (self.choice.is_off() || old.class == *class)
                        && old.focus == focus.id
                        && (!approach || old.approach)
                        && old.focus_position.distance(focus.position) <= 32.0
                        && pass
                            .service
                            .elevation(old.point)
                            .is_some_and(|h| general || h >= old.baseline + 8.0)
                        && u.position.distance(old.point) <= max_travel
                        && geometry_legal(&effective, old.point, order.region, snapshot.map_size)
                        && (general || pass.exclusive(class, old.point, r.radius))
                        && pass.reachable(&effective, class, u.position, old.point)
                        && pass
                            .route_lengths
                            .get(&(r.unit, old.point.x.to_bits(), old.point.z.to_bits()))
                            .copied()
                            .is_some_and(|length| {
                                length <= f64::from(max_travel)
                                    && (!general
                                        || pass
                                            .tactical_value(
                                                r.unit,
                                                old.point,
                                                height,
                                                length as f32
                                                    - u.position.distance(effective.preferred),
                                            )
                                            .is_some())
                            })
                })
                .map(|old| old.point);
            let chosen = retained.or_else(|| {
                pass.choose(
                    class,
                    u.position,
                    &effective,
                    order.region,
                    height,
                    max_travel,
                    approach,
                )
            });
            if !self.choice.is_off() {
                let baseline_request = baselines.and_then(|rs| rs.iter().find(|base| base.unit == r.unit)).unwrap_or(r);
                let baseline = baseline_request.preferred;
                let baseline_key = (r.unit, baseline.x.to_bits(), baseline.z.to_bits());
                let baseline_valid = pass.reachable(baseline_request, class, u.position, baseline);
                let station_key =
                    chosen.map(|point| (r.unit, point.x.to_bits(), point.z.to_bits()));
                let lengths = [
                    baseline_valid
                        .then(|| pass.route_lengths.get(&baseline_key).copied())
                        .flatten(),
                    station_key.and_then(|key| pass.route_lengths.get(&key).copied()),
                ];
                let paths = [
                    baseline_valid
                        .then(|| pass.route_paths.get(&baseline_key))
                        .flatten(),
                    station_key.and_then(|key| pass.route_paths.get(&key)),
                ];
                let measured = paths.map(|path| {
                    path.map(|path| {
                        crate::terrain_choice_facts::measure_path(
                            snapshot, r.unit, class, r.radius, path, 2048,
                        )
                    })
                });
                let row = crate::terrain_station_capture::capture(
                    snapshot,
                    order,
                    u,
                    owner,
                    epoch,
                    self.choice,
                    baseline,
                    chosen,
                    lengths,
                    measured,
                    retained.is_some(),
                );
                let select_station = row
                    .as_ref()
                    .is_some_and(|row| row.selected_slot == Some(crate::terrain_choice::STATION));
                self.choice_captures.extend(row);
                if !select_station {
                    self.cached.remove(&r.unit);
                    continue;
                }
            }
            if let Some(point) = chosen {
                pass.reserved.insert(r.unit, (point, r.radius));
                let (baseline, selected_tick) = if retained.is_some() {
                    let old = &self.cached[&r.unit];
                    (old.baseline, old.selected)
                } else {
                    (height, snapshot.tick)
                };
                self.cached.insert(
                    r.unit,
                    CachedRefuge {
                        point,
                        class: class.clone(),
                        baseline,
                        owner,
                        epoch,
                        focus: focus.id,
                        focus_position: focus.position,
                        approach,
                        selected: selected_tick,
                    },
                );
                *r = effective;
                r.preferred = point;
                selected.insert(r.unit, point);
            } else {
                self.cached.remove(&r.unit);
            }
        }
        selected
    }
}

#[cfg(test)]
fn candidate(
    terrain: &TerrainKnowledge,
    class: &str,
    start: Point2,
    request: &SlotRequest,
    region: Region,
    baseline_height: f32,
) -> Option<Point2> {
    TerrainPass::new(terrain)?.choose(class, start, request, region, baseline_height, 384.0, false)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::terrain::{ElevationGrid, MovementLayer};
    pub(crate) fn fixture() -> (TerrainKnowledge, SlotRequest, Region) {
        let mut values = vec![0.0; 81];
        values[4 * 9 + 5] = 40.0;
        let mut blocked = vec![true; 64];
        blocked[4 * 8 + 5] = false;
        let terrain = TerrainKnowledge {
            schema_version: 1,
            map_size: Point2::new(512.0, 512.0),
            heights: ElevationGrid {
                cols: 9,
                rows: 9,
                origin_x: 0.0,
                origin_z: 0.0,
                step_x: 64.0,
                step_z: 64.0,
                values,
            },
            passability: vec![
                MovementLayer {
                    movement_class: "arbitrary-capable".into(),
                    cols: 8,
                    rows: 8,
                    cell_size_x: 64.0,
                    cell_size_z: 64.0,
                    passable: vec![true; 64],
                },
                MovementLayer {
                    movement_class: "arbitrary-limited".into(),
                    cols: 8,
                    rows: 8,
                    cell_size_x: 64.0,
                    cell_size_z: 64.0,
                    passable: blocked,
                },
            ],
            metal_nodes: vec![],
        };
        let r = SlotRequest {
            unit: UnitId(1),
            preferred: Point2::new(300.0, 256.0),
            radius: 8.0,
            boundary_margin: 32.0,
            firing_limit: Some((Point2::new(400.0, 256.0), 200.0)),
            minimum_firing_distance: 40.0,
            exclusion_zones: vec![],
            movement_limit: None,
            path_start: Some(Point2::new(128.0, 256.0)),
            fixed: false,
            forward_limit: None,
            allow_annulus_recovery: false,
        };
        (
            terrain,
            r,
            Region {
                center: Point2::new(256.0, 256.0),
                radius: 350.0,
            },
        )
    }
    #[test]
    fn tactical_plateau_uses_enemy_route_failure_not_local_top_passability() {
        let (terrain, request, region) = route_plateau();
        let service = terrain.service().unwrap();
        let top = Point2::new(192.0, 256.0);
        let enemy = Point2::new(32.0, 256.0);
        for class in ["arbitrary-capable", "arbitrary-limited"] {
            assert_eq!(service.passable(class, top, 8.0).unwrap(), Some(true));
        }
        assert!(
            service
                .route("arbitrary-capable", enemy, top, 8.0, &[])
                .is_ok()
        );
        assert_eq!(
            service.route("arbitrary-limited", enemy, top, 8.0, &[]),
            Err(crate::terrain::TerrainError::NoRoute)
        );
        assert_eq!(service.elevation(request.preferred), Some(8.0));
        let chosen = plateau_choice(
            &terrain,
            &request,
            region,
            enemy,
            0.0,
            Some("arbitrary-limited"),
        );
        assert!(
            !chosen.is_empty(),
            "equal height is useful only through genuine enemy route failure"
        );
        assert!(chosen.values().all(|point| {
            service.passable("arbitrary-limited", *point, 8.0).unwrap() == Some(true)
        }));
    }

    #[test]
    fn tactical_plateau_open_ramp_and_uncertain_or_invalid_origin_give_no_bonus() {
        let (mut terrain, request, region) = route_plateau();
        let enemy = Point2::new(32.0, 256.0);
        for (position, error, class) in [
            (enemy, 8.0, Some("arbitrary-limited")),
            (enemy, 0.0, None),
            (enemy, 0.0, Some("missing")),
            (Point2::new(96.0, 256.0), 0.0, Some("arbitrary-limited")),
            (Point2::new(-1.0, 256.0), 0.0, Some("arbitrary-limited")),
        ] {
            assert!(plateau_choice(&terrain, &request, region, position, error, class).is_empty());
        }
        // A remote ramp connects both sides despite the direct cliff segment.
        terrain.passability[1].passable[1] = true;
        terrain.passability[1].passable[8 + 1] = true;
        assert!(
            terrain
                .service()
                .unwrap()
                .route(
                    "arbitrary-limited",
                    enemy,
                    Point2::new(192.0, 256.0),
                    8.0,
                    &[]
                )
                .is_ok()
        );
        assert!(
            plateau_choice(
                &terrain,
                &request,
                region,
                enemy,
                0.0,
                Some("arbitrary-limited")
            )
            .is_empty()
        );
    }

    #[test]
    fn tactical_plateau_search_limit_is_not_inaccessibility() {
        let (mut terrain, mut request, region) = route_plateau();
        let enemy = &mut terrain.passability[1];
        enemy.cols = 512;
        enemy.rows = 512;
        enemy.cell_size_x = 1.0;
        enemy.cell_size_z = 1.0;
        enemy.passable = vec![true; 512 * 512];
        for row in 0..512 {
            enemy.passable[row * 512 + 300] = false;
        }
        let origin = Point2::new(32.0, 256.0);
        let goal = Point2::new(384.0, 256.0);
        assert_eq!(
            terrain
                .service()
                .unwrap()
                .route("arbitrary-limited", origin, goal, 8.0, &[]),
            Err(crate::terrain::TerrainError::SearchLimit)
        );
        // Only the eastern top satisfies the useful firing geometry.
        request.firing_limit = Some((Point2::new(480.0, 256.0), 180.0));
        assert!(
            plateau_choice(
                &terrain,
                &request,
                region,
                origin,
                0.0,
                Some("arbitrary-limited")
            )
            .is_empty()
        );
    }

    #[test]
    fn tactical_plateau_route_proofs_are_bounded_shared_and_rechecked() {
        let (terrain, _, _) = route_plateau();
        let mut pass =
            TerrainPass::for_mode(&terrain, TerrainPositioning::TacticalHighGround).unwrap();
        pass.tactical = Some(HeightValue {
            weight: 1.0,
            speed: 50.0,
            enemy_class: Some("arbitrary-limited".into()),
            enemy_radius: 8.0,
            enemy_position: Some(Point2::new(32.0, 256.0)),
            enemy_position_error: 0.0,
        });
        for offset in 0..8 {
            assert!(pass.enemy_excluded(UnitId(1), Point2::new(192.0 + offset as f32, 256.0)));
        }
        assert!(!pass.enemy_excluded(UnitId(1), Point2::new(208.0, 256.0)));
        assert_eq!(pass.enemy_checks[&UnitId(1)], 8);
        let top = Point2::new(192.0, 256.0);
        assert!(pass.enemy_excluded(UnitId(2), top));
        assert!(
            !pass.enemy_checks.contains_key(&UnitId(2)),
            "the same static proof is shared"
        );
        pass.tactical.as_mut().unwrap().enemy_position_error = 8.0;
        assert!(
            pass.tactical_value(UnitId(1), top, 8.0, 0.0).is_none(),
            "retained utility needs current exact evidence"
        );
        pass.tactical.as_mut().unwrap().enemy_position_error = 0.0;
        pass.tactical.as_mut().unwrap().enemy_position = Some(top);
        assert!(
            !pass.enemy_excluded(UnitId(1), top),
            "a current enemy on the plateau can reach it"
        );
        pass.tactical.as_mut().unwrap().enemy_position_error = 8.0;
        assert!(
            pass.enemy_excluded(UnitId(1), Point2::new(96.0, 256.0)),
            "endpoint blockage is origin independent"
        );
    }

    fn route_plateau() -> (TerrainKnowledge, SlotRequest, Region) {
        let (mut terrain, mut request, region) = fixture();
        terrain.heights.values.fill(0.0);
        for col in [3, 4, 6] {
            terrain.heights.values[4 * 9 + col] = 8.0;
        }
        terrain.passability[1].passable.fill(true);
        for row in 0..8 {
            terrain.passability[1].passable[row * 8 + 1] = false;
        }
        request.preferred = Point2::new(232.0, 256.0);
        (terrain, request, region)
    }

    fn plateau_choice(
        terrain: &TerrainKnowledge,
        request: &SlotRequest,
        region: Region,
        position: Point2,
        position_error: f32,
        enemy_class: Option<&str>,
    ) -> BTreeMap<UnitId, Point2> {
        let mut snapshot = snapshot(request);
        let enemy = snapshot.profiles["not-a-unit-name-rule"].clone();
        snapshot.profiles.insert("enemy".into(), enemy);
        if let Some(class) = enemy_class {
            snapshot
                .known_movement_classes
                .insert("enemy".into(), class.into());
        }
        let focus = Contact {
            id: UnitId(99),
            position,
            identity: Some("enemy".into()),
            visibility: Visibility::Radar,
            health_fraction: None,
            age_seconds: 0.0,
            position_error,
        };
        TerrainState::default().prefer(
            &mut TerrainPass::for_mode(terrain, TerrainPositioning::TacticalHighGround).unwrap(),
            &snapshot,
            &MissionOrder::new(
                MissionId(1),
                1,
                MissionKind::Raid,
                Tick(0),
                Tick(600),
                region,
            ),
            &focus,
            &mut [request.clone()],
            &BTreeMap::from([(request.unit, (ControllerId(11), 1))]),
            &BTreeSet::from([request.unit]),
            &BTreeSet::new(),
        )
    }

    #[test]
    fn tactical_height_trades_small_gain_for_travel_but_artillery_values_it_more() {
        let (mut terrain, mut request, region) = fixture();
        terrain.heights.values[4 * 9 + 5] = 8.0;
        request.preferred = Point2::new(232.0, 256.0);
        let choose = |weight, enemy: Option<&str>| {
            let mut pass =
                TerrainPass::for_mode(&terrain, TerrainPositioning::TacticalHighGround).unwrap();
            pass.tactical = Some(HeightValue {
                weight,
                speed: 50.0,
                enemy_class: enemy.map(str::to_owned),
                enemy_radius: 0.0,
                ..Default::default()
            });
            pass.choose(
                "arbitrary-capable",
                request.path_start.unwrap(),
                &request,
                region,
                0.0,
                384.0,
                false,
            )
        };
        assert_eq!(
            choose(1.0, None),
            None,
            "a small hill does not justify the ordinary unit's detour"
        );
        assert_eq!(choose(4.0, None), Some(Point2::new(320.0, 256.0)));
        assert_eq!(
            choose(1.0, Some("arbitrary-limited")),
            Some(Point2::new(320.0, 256.0))
        );
        assert_eq!(
            choose(1.0, Some("arbitrary-capable")),
            None,
            "an unrelated blocked layer is not enemy exclusion"
        );
        assert_eq!(choose(1.0, Some("missing")), None, "unknown is not blocked");
    }

    #[test]
    fn tactical_height_can_retain_a_current_peak_over_a_lower_ordinary_destination() {
        let (terrain, mut request, region) = fixture();
        let mut snapshot = snapshot(&request);
        snapshot.units[0].position = Point2::new(320.0, 256.0);
        request.path_start = Some(snapshot.units[0].position);
        request.preferred = Point2::new(232.0, 256.0);
        let order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(600),
            region,
        );
        let focus = Contact {
            id: UnitId(99),
            position: Point2::new(400.0, 256.0),
            identity: None,
            visibility: Visibility::Radar,
            health_fraction: None,
            age_seconds: 0.0,
            position_error: 0.0,
        };
        let selected = TerrainState::default().prefer(
            &mut TerrainPass::for_mode(&terrain, TerrainPositioning::TacticalHighGround).unwrap(),
            &snapshot,
            &order,
            &focus,
            &mut [request.clone()],
            &BTreeMap::from([(request.unit, (ControllerId(11), 1))]),
            &BTreeSet::from([request.unit]),
            &BTreeSet::new(),
        );
        assert_eq!(
            selected.get(&request.unit),
            Some(&snapshot.units[0].position)
        );
    }

    #[test]
    fn known_enemy_exclusion_can_choose_an_equally_high_refuge() {
        let (mut terrain, mut request, region) = fixture();
        for col in 3..=5 {
            terrain.heights.values[4 * 9 + col] = 8.0;
        }
        request.preferred = Point2::new(232.0, 256.0);
        let mut pass =
            TerrainPass::for_mode(&terrain, TerrainPositioning::TacticalHighGround).unwrap();
        pass.tactical = Some(HeightValue {
            weight: 1.0,
            speed: 50.0,
            enemy_class: Some("arbitrary-limited".into()),
            enemy_radius: 0.0,
            ..Default::default()
        });
        assert_eq!(pass.service.elevation(request.preferred), Some(8.0));
        assert_eq!(
            pass.choose(
                "arbitrary-capable",
                request.path_start.unwrap(),
                &request,
                region,
                8.0,
                384.0,
                false
            ),
            Some(Point2::new(320.0, 256.0))
        );
    }

    #[test]
    fn tactical_exclusion_uses_the_enemy_body_not_the_larger_own_body() {
        let (mut terrain, mut request, region) = fixture();
        terrain.heights.values[4 * 9 + 5] = 8.0;
        let enemy = &mut terrain.passability[1];
        enemy.cols = 7;
        enemy.cell_size_x = 512.0 / 7.0;
        enemy.passable = vec![true; 7 * 8];
        enemy.passable[4 * 7 + 3] = false;
        request.radius = 32.0;
        request.preferred = Point2::new(232.0, 256.0);
        let mut pass =
            TerrainPass::for_mode(&terrain, TerrainPositioning::TacticalHighGround).unwrap();
        pass.tactical = Some(HeightValue {
            weight: 1.0,
            speed: 50.0,
            enemy_class: Some("arbitrary-limited".into()),
            enemy_radius: 8.0,
            ..Default::default()
        });
        let hill = Point2::new(320.0, 256.0);
        assert_eq!(
            pass.service
                .passable("arbitrary-limited", hill, 8.0)
                .unwrap(),
            Some(true)
        );
        assert_eq!(
            pass.service
                .passable("arbitrary-limited", hill, 32.0)
                .unwrap(),
            Some(false)
        );
        assert_eq!(
            pass.choose(
                "arbitrary-capable",
                request.path_start.unwrap(),
                &request,
                region,
                0.0,
                384.0,
                false
            ),
            None
        );
    }

    #[test]
    fn tactical_cache_rechecks_current_enemy_access_value() {
        let (mut terrain, mut request, region) = fixture();
        terrain.heights.values[4 * 9 + 5] = 8.0;
        request.preferred = Point2::new(232.0, 256.0);
        let mut snapshot = snapshot(&request);
        let mut enemy = snapshot.profiles["not-a-unit-name-rule"].clone();
        enemy.name = "enemy".into();
        snapshot.profiles.insert("enemy".into(), enemy);
        snapshot
            .known_movement_classes
            .insert("enemy".into(), "arbitrary-limited".into());
        let order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(600),
            region,
        );
        let mut focus = Contact {
            id: UnitId(99),
            position: Point2::new(400.0, 256.0),
            identity: Some("enemy".into()),
            visibility: Visibility::Radar,
            health_fraction: None,
            age_seconds: 0.0,
            position_error: 0.0,
        };
        let mut state = TerrainState::default();
        let mut choose = |focus: &Contact| {
            state.prefer(
                &mut TerrainPass::for_mode(&terrain, TerrainPositioning::TacticalHighGround)
                    .unwrap(),
                &snapshot,
                &order,
                focus,
                &mut [request.clone()],
                &BTreeMap::from([(request.unit, (ControllerId(11), 1))]),
                &BTreeSet::from([request.unit]),
                &BTreeSet::new(),
            )
        };
        assert!(!choose(&focus).is_empty());
        focus.identity = None;
        assert!(
            choose(&focus).is_empty(),
            "losing identity must not preserve an uneconomic hill through cached enemy protection"
        );
    }

    #[test]
    fn tactical_enemy_access_bonus_requires_a_current_identified_ground_contact() {
        let (mut terrain, mut request, region) = fixture();
        terrain.heights.values[4 * 9 + 5] = 8.0;
        request.preferred = Point2::new(232.0, 256.0);
        let mut snapshot = snapshot(&request);
        let mut enemy = snapshot.profiles["not-a-unit-name-rule"].clone();
        enemy.name = "enemy".into();
        snapshot.profiles.insert("enemy".into(), enemy);
        snapshot
            .known_movement_classes
            .insert("enemy".into(), "arbitrary-limited".into());
        let order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(600),
            region,
        );
        let mut focus = Contact {
            id: UnitId(99),
            position: Point2::new(400.0, 256.0),
            identity: Some("enemy".into()),
            visibility: Visibility::Radar,
            health_fraction: None,
            age_seconds: 0.0,
            position_error: 0.0,
        };
        let choose = |snapshot: &ActorSnapshot, focus: &Contact| {
            TerrainState::default().prefer(
                &mut TerrainPass::for_mode(&terrain, TerrainPositioning::TacticalHighGround)
                    .unwrap(),
                snapshot,
                &order,
                focus,
                &mut [request.clone()],
                &BTreeMap::from([(request.unit, (ControllerId(11), 1))]),
                &BTreeSet::from([request.unit]),
                &BTreeSet::new(),
            )
        };
        assert!(!choose(&snapshot, &focus).is_empty());
        focus.identity = None;
        assert!(choose(&snapshot, &focus).is_empty());
        focus.identity = Some("enemy".into());
        focus.visibility = Visibility::Remembered;
        assert!(choose(&snapshot, &focus).is_empty());
        focus.visibility = Visibility::Radar;
        snapshot
            .profiles
            .get_mut("enemy")
            .unwrap()
            .combat
            .ground_movement = false;
        assert!(choose(&snapshot, &focus).is_empty());
    }
    #[test]
    fn selects_higher_exclusive_body_position_using_arbitrary_class() {
        let (t, r, region) = fixture();
        assert_eq!(
            candidate(
                &t,
                "arbitrary-capable",
                r.path_start.unwrap(),
                &r,
                region,
                0.0
            ),
            Some(Point2::new(320.0, 256.0))
        );
        assert!(
            candidate(
                &t,
                "arbitrary-limited",
                r.path_start.unwrap(),
                &r,
                region,
                0.0
            )
            .is_none()
        );
        assert!(candidate(&t, "unknown", r.path_start.unwrap(), &r, region, 0.0).is_none());
    }
    #[test]
    fn rejects_flat_disconnected_or_useless_hill() {
        let (mut t, mut r, region) = fixture();
        t.heights.values.fill(0.0);
        assert!(
            candidate(
                &t,
                "arbitrary-capable",
                r.path_start.unwrap(),
                &r,
                region,
                0.0
            )
            .is_none()
        );
        t.heights.values[4 * 9 + 5] = 40.0;
        for row in 0..8 {
            t.passability[0].passable[row * 8 + 3] = false;
        }
        assert!(
            candidate(
                &t,
                "arbitrary-capable",
                r.path_start.unwrap(),
                &r,
                region,
                0.0
            )
            .is_none()
        );
        t.passability[0].passable.fill(true);
        r.firing_limit = Some((Point2::new(100.0, 256.0), 100.0));
        assert!(
            candidate(
                &t,
                "arbitrary-capable",
                r.path_start.unwrap(),
                &r,
                region,
                0.0
            )
            .is_none()
        );
    }

    #[test]
    fn actual_route_segments_preserve_exclusion_and_leash_not_just_goal() {
        let (_, mut r, _) = fixture();
        let start = Point2::new(128.0, 128.0);
        r.firing_limit = None;
        r.path_start = Some(start);
        r.exclusion_zones = vec![(Point2::new(256.0, 256.0), 40.0)];
        let goal = Point2::new(384.0, 128.0);
        assert!(
            crate::formation_slots::segment_distance(start, goal, r.exclusion_zones[0].0) > 40.0
        );
        assert!(!route_safe(
            &r,
            start,
            &[start, Point2::new(256.0, 256.0), goal]
        ));
        assert!(route_safe(
            &r,
            start,
            &[start, Point2::new(256.0, 128.0), goal]
        ));
        r.exclusion_zones.clear();
        r.movement_limit = Some((start, 300.0));
        assert!(!route_safe(
            &r,
            start,
            &[start, Point2::new(384.0, 384.0), goal]
        ));
        r.movement_limit = None;
        r.forward_limit = Some((start, Point2::new(128.0, 256.0)));
        assert!(!route_safe(
            &r,
            start,
            &[start, Point2::new(128.0, 200.0), goal]
        ));
    }

    #[test]
    fn cardinal_cell_center_can_step_outward_without_crossing_minimum_ring() {
        let (mut t, mut r, region) = fixture();
        for layer in &mut t.passability {
            layer.cols = 32;
            layer.rows = 32;
            layer.cell_size_x = 16.0;
            layer.cell_size_z = 16.0;
            layer.passable = vec![true; 1024];
        }
        let start = Point2::new(232.0, 256.0);
        let point = Point2::new(320.0, 256.0);
        let target = Point2::new(480.0, 256.0);
        r.path_start = Some(start);
        r.firing_limit = Some((target, 196.0));
        r.minimum_firing_distance = 150.0;
        let route = t
            .service()
            .unwrap()
            .route("arbitrary-capable", start, point, r.radius, &[])
            .unwrap();
        assert!(
            route
                .waypoints
                .iter()
                .any(|p| p.distance(target) > start.distance(target))
        );
        assert!(point.distance(target) <= 196.0);
        assert!(route_safe(&r, start, &route.waypoints));
        let mut pass = TerrainPass::new(&t).unwrap();
        pass.region = Some(region);
        assert!(pass.reachable(&r, "arbitrary-capable", start, point));
    }

    #[test]
    fn approach_refuge_releases_on_arrival_and_is_not_reselected() {
        let (t, mut r, region) = fixture();
        r.firing_limit = None;
        let mut s = snapshot(&r);
        s.units[0].range = 120.0;
        let mut order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(1200),
            region,
        );
        order.deadline = Tick(1000);
        let focus = Contact {
            id: UnitId(99),
            position: Point2::new(480.0, 256.0),
            identity: None,
            health_fraction: None,
            visibility: Visibility::Radar,
            age_seconds: 0.0,
            position_error: 8.0,
        };
        let mut state = TerrainState::default();
        let mut tokens = BTreeMap::from([(r.unit, (ControllerId(11), 1))]);
        let engaged = BTreeSet::from([r.unit]);
        let mut requests = vec![r.clone()];
        let selected = state.prefer(
            &mut TerrainPass::new(&t).unwrap(),
            &s,
            &order,
            &focus,
            &mut requests,
            &tokens,
            &engaged,
            &BTreeSet::new(),
        );
        let hill = selected[&r.unit];
        assert!(hill.distance(focus.position) > s.units[0].range);
        // An old authority's expired approach must not consume the hill for
        // a new epoch before that epoch has even selected its own job.
        tokens.insert(r.unit, (ControllerId(11), 2));
        s.tick = Tick(330);
        requests[0] = r.clone();
        let renewed = state.prefer(
            &mut TerrainPass::new(&t).unwrap(),
            &s,
            &order,
            &focus,
            &mut requests,
            &tokens,
            &engaged,
            &BTreeSet::new(),
        );
        assert_eq!(renewed.get(&r.unit), Some(&hill));
        assert!(!state.consumed.contains_key(&r.unit));
        s.units[0].position = hill;
        s.tick = Tick(336);
        requests[0] = r.clone();
        requests[0].path_start = Some(hill);
        assert!(
            state
                .prefer(
                    &mut TerrainPass::new(&t).unwrap(),
                    &s,
                    &order,
                    &focus,
                    &mut requests,
                    &tokens,
                    &engaged,
                    &BTreeSet::new()
                )
                .is_empty()
        );
        s.tick = Tick(342);
        requests[0] = r.clone();
        requests[0].path_start = Some(hill);
        assert!(
            state
                .prefer(
                    &mut TerrainPass::new(&t).unwrap(),
                    &s,
                    &order,
                    &focus,
                    &mut requests,
                    &tokens,
                    &engaged,
                    &BTreeSet::new()
                )
                .is_empty()
        );
    }

    #[test]
    fn terrain_must_not_remove_only_current_los_observer() {
        let (t, mut r, region) = fixture();
        let start = Point2::new(416.0, 256.0);
        r.path_start = Some(start);
        r.firing_limit = Some((Point2::new(480.0, 256.0), 196.0));
        r.minimum_firing_distance = 150.0;
        let mut s = snapshot(&r);
        s.own_sight_ranges.insert(r.unit, 140.0);
        let mut order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(600),
            region,
        );
        order.deadline = Tick(500);
        let mut focus = Contact {
            id: UnitId(99),
            position: Point2::new(480.0, 256.0),
            identity: None,
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        };
        let tokens = BTreeMap::from([(r.unit, (ControllerId(11), 1))]);
        let engaged = BTreeSet::from([r.unit]);
        let choose = |snapshot: &ActorSnapshot, contact: &Contact| {
            TerrainState::default().prefer(
                &mut TerrainPass::new(&t).unwrap(),
                snapshot,
                &order,
                contact,
                &mut [r.clone()],
                &tokens,
                &engaged,
                &BTreeSet::new(),
            )
        };
        assert!(
            choose(&s, &focus).is_empty(),
            "a 160-away hill cannot replace the only 140-sight observer"
        );
        let mut peer = s.units[0].clone();
        peer.id = UnitId(2);
        peer.position = Point2::new(400.0, 256.0);
        s.units.push(peer);
        // A radar-only peer carries no own_sight_ranges evidence.
        assert!(choose(&s, &focus).is_empty());
        s.own_sight_ranges.insert(UnitId(2), 100.0);
        assert_eq!(
            choose(&s, &focus).get(&r.unit),
            Some(&Point2::new(320.0, 256.0))
        );
        // Radar is not represented as an existing LOS witness.
        s.units.pop();
        focus.visibility = Visibility::Radar;
        focus.health_fraction = None;
        assert_eq!(
            choose(&s, &focus).get(&r.unit),
            Some(&Point2::new(320.0, 256.0))
        );
    }

    #[test]
    fn reachable_refuge_search_is_centered_on_actual_unit_not_distant_flank() {
        let (mut t, mut r, _) = fixture();
        t.map_size = Point2::new(1024.0, 1024.0);
        t.heights.cols = 17;
        t.heights.rows = 17;
        t.heights.values = vec![0.0; 289];
        t.heights.values[4 * 17 + 8] = 40.0;
        for layer in &mut t.passability {
            layer.cols = 16;
            layer.rows = 16;
            layer.passable = vec![true; 256];
        }
        t.passability[1].passable[4 * 16 + 8] = false;
        r.preferred = Point2::new(800.0, 600.0);
        r.path_start = Some(Point2::new(320.0, 256.0));
        r.firing_limit = Some((Point2::new(800.0, 256.0), 400.0));
        r.minimum_firing_distance = 240.0;
        let hill = Point2::new(512.0, 256.0);
        assert!(hill.distance(r.preferred) > 384.0);
        assert_eq!(
            candidate(
                &t,
                "arbitrary-capable",
                r.path_start.unwrap(),
                &r,
                Region {
                    center: Point2::new(512.0, 512.0),
                    radius: 700.0
                },
                0.0
            ),
            Some(hill)
        );
    }

    #[test]
    fn direct_body_clear_refuge_avoids_unsafe_grid_cell_center_overshoot() {
        let (mut t, mut r, _) = fixture();
        t.map_size = Point2::new(4096.0, 2048.0);
        t.heights.cols = 33;
        t.heights.rows = 17;
        t.heights.step_x = 128.0;
        t.heights.step_z = 128.0;
        t.heights.values = vec![0.0; 561];
        for layer in &mut t.passability {
            layer.cols = 32;
            layer.rows = 16;
            layer.cell_size_x = 128.0;
            layer.cell_size_z = 128.0;
            layer.passable = vec![true; 512];
        }
        let start = Point2::new(2420.0, 1216.0);
        let goal = Point2::new(2688.0, 1024.0);
        let target = Point2::new(3328.0, 1216.0);
        r.radius = 22.5;
        r.preferred = goal;
        r.path_start = Some(start);
        r.firing_limit = Some((target, 684.0));
        r.minimum_firing_distance = 637.0;
        let service = t.service().unwrap();
        let grid = service
            .route("arbitrary-capable", start, goal, r.radius, &[])
            .unwrap();
        assert!(
            !route_safe(&r, start, &grid.waypoints),
            "coarse cell center crosses minimum ring"
        );
        assert!(route_safe(&r, start, &[start, goal]));
        assert_eq!(
            service
                .segment_passable("arbitrary-capable", start, goal, r.radius)
                .unwrap(),
            Some(true)
        );
        let mut pass = TerrainPass::new(&t).unwrap();
        pass.region = Some(Region {
            center: Point2::new(2048.0, 1024.0),
            radius: 2200.0,
        });
        assert!(
            pass.reachable(&r, "arbitrary-capable", start, goal),
            "safe full-body direct segment must not be rejected for unrelated grid detour"
        );
    }

    fn snapshot(r: &SlotRequest) -> ActorSnapshot {
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(512.0, 512.0));
        s.units.push(OwnUnit {
            id: r.unit,
            definition: "not-a-unit-name-rule".into(),
            position: r.path_start.unwrap(),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 200.0,
            speed: 50.0,
        });
        s.profiles.insert(
            "not-a-unit-name-rule".into(),
            UnitProfile {
                name: "anything".into(),
                health: 100.0,
                cost: ResourceAmount::default(),
                build_time: 0.0,
                build_power: 0.0,
                speed: 50.0,
                range: 200.0,
                damage: 10.0,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 8.0,
                    ground_movement: true,
                    ..Default::default()
                },
            },
        );
        s.own_movement_classes
            .insert(r.unit, "arbitrary-capable".into());
        s
    }
    #[test]
    fn sticky_after_arrival_but_epoch_deadline_held_and_capability_invalidate() {
        let (t, r, region) = fixture();
        let mut s = snapshot(&r);
        let mut order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(600),
            region,
        );
        order.deadline = Tick(300);
        let focus = Contact {
            id: UnitId(99),
            position: Point2::new(400.0, 256.0),
            identity: None,
            health_fraction: None,
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        };
        let mut state = TerrainState::default();
        let mut tokens = BTreeMap::from([(r.unit, (ControllerId(11), 1))]);
        let engaged = BTreeSet::from([r.unit]);
        let mut requests = vec![r.clone()];
        let selected = state.prefer(
            &mut TerrainPass::new(&t).unwrap(),
            &s,
            &order,
            &focus,
            &mut requests,
            &tokens,
            &engaged,
            &BTreeSet::new(),
        );
        let hill = selected[&r.unit];
        s.units[0].position = hill;
        s.tick = Tick(30);
        requests[0] = r.clone();
        requests[0].path_start = Some(hill);
        assert_eq!(
            state.prefer(
                &mut TerrainPass::new(&t).unwrap(),
                &s,
                &order,
                &focus,
                &mut requests,
                &tokens,
                &engaged,
                &BTreeSet::new()
            )[&r.unit],
            hill
        );
        tokens.insert(r.unit, (ControllerId(11), 2));
        requests[0] = r.clone();
        requests[0].path_start = Some(hill);
        assert!(
            state
                .prefer(
                    &mut TerrainPass::new(&t).unwrap(),
                    &s,
                    &order,
                    &focus,
                    &mut requests,
                    &tokens,
                    &engaged,
                    &BTreeSet::new()
                )
                .is_empty()
        );
        s.units[0].position = r.path_start.unwrap();
        s.tick = Tick(300);
        requests[0] = r.clone();
        assert!(
            state
                .prefer(
                    &mut TerrainPass::new(&t).unwrap(),
                    &s,
                    &order,
                    &focus,
                    &mut requests,
                    &tokens,
                    &engaged,
                    &BTreeSet::new()
                )
                .is_empty()
        );
        s.tick = Tick(0);
        s.profiles
            .get_mut("not-a-unit-name-rule")
            .unwrap()
            .combat
            .ground_movement = false;
        assert!(
            state
                .prefer(
                    &mut TerrainPass::new(&t).unwrap(),
                    &s,
                    &order,
                    &focus,
                    &mut requests,
                    &tokens,
                    &engaged,
                    &BTreeSet::new()
                )
                .is_empty()
        );
        s.profiles
            .get_mut("not-a-unit-name-rule")
            .unwrap()
            .combat
            .ground_movement = true;
        assert!(
            state
                .prefer(
                    &mut TerrainPass::new(&t).unwrap(),
                    &s,
                    &order,
                    &focus,
                    &mut requests,
                    &tokens,
                    &engaged,
                    &engaged
                )
                .is_empty()
        );
    }
}

#[cfg(test)]
#[path = "terrain_station_choice_tests.rs"]
mod station_choice_tests;
