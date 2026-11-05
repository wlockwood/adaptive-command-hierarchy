//! Ephemeral own-factory no-parking constraints, independent of learned inputs.
use crate::{ActorSnapshot, CoreError, Point2, Tick, UnitId, UnitRole};
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "factory_release_numeric_tests.rs"]
mod numeric_tests;

/// Current disclosed static footprint, separate from the catalog collision circle.
/// An adapter expands contact bounds by its legal position uncertainty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FactoryStaticBodyBounds {
    pub min: Point2,
    pub max: Point2,
}

/// Covers the complete native source-pad-to-release-goal segment.
#[derive(Clone, Debug, PartialEq)]
pub struct FactoryReleaseLane {
    pub factory: UnitId,
    pub start: Point2,
    pub end: Point2,
    pub product_radius: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactoryReleaseLanes {
    pub tick: Tick,
    pub lanes: Vec<FactoryReleaseLane>,
    /// None means footprint proof is unavailable, never an empty-world proof.
    pub static_bodies: Option<BTreeMap<UnitId, FactoryStaticBodyBounds>>,
    /// Complete immutable public map movement blockers. None is unknown.
    pub public_map_rectangles: Option<Vec<FactoryStaticBodyBounds>>,
}

/// CombatPositioner retains a stopped station within 20 units. Include that
/// full tolerance, rather than only its initial 8-unit stopping threshold.
pub(crate) const STOP_MARGIN: f32 = 20.01;

impl FactoryReleaseLanes {
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.lanes.len() > 32
            || self.static_bodies.as_ref().is_some_and(|bodies| {
                bodies.len() > 512
                    || bodies.values().any(|b| {
                        !b.min.finite()
                            || !b.max.finite()
                            || b.min.x >= b.max.x
                            || b.min.z >= b.max.z
                    })
            })
            || self.public_map_rectangles.as_ref().is_some_and(|bodies| {
                bodies.len() > 4096
                    || bodies.iter().any(|b| {
                        !b.min.finite()
                            || !b.max.finite()
                            || b.min.x >= b.max.x
                            || b.min.z >= b.max.z
                    })
            })
            || self.lanes.iter().any(|lane| {
                !lane.start.finite()
                    || !lane.end.finite()
                    || !lane.product_radius.is_finite()
                    || lane.product_radius <= 0.
            })
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }

    /// Disappeared or inactive factories cannot retain old lane reservations.
    pub(crate) fn current(&self, s: &ActorSnapshot) -> Self {
        if self.tick != s.tick {
            return Self::default();
        }
        Self {
            tick: s.tick,
            static_bodies: self.static_bodies.clone(),
            public_map_rectangles: self.public_map_rectangles.clone(),
            lanes: self
                .lanes
                .iter()
                .filter(|lane| {
                    s.own(lane.factory)
                        .is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Factory)
                })
                .cloned()
                .collect(),
        }
    }

    pub(crate) fn allows_station(&self, point: Point2, radius: f32) -> bool {
        point.finite()
            && radius.is_finite()
            && radius > 0.
            && self.lanes.iter().all(|lane| {
                crate::formation_slots::segment_distance(lane.start, lane.end, point)
                    > f64::from(lane.product_radius) + f64::from(radius) + f64::from(STOP_MARGIN)
            })
    }

    /// A unit starting inside a reservation can escape, but may not cross more
    /// deeply through the source prefix. Reservations never replace body guards.
    pub(crate) fn allows_escape(&self, start: Point2, end: Point2, radius: f32) -> bool {
        self.allows_station(end, radius) && self.allows_transit_segment(start, start, end, radius)
    }

    /// Transit vertices need not be parking stations. Every edge retains the
    /// original capsule recovery floor rather than resetting slack per vertex.
    pub(crate) fn allows_transit_segment(
        &self,
        origin: Point2,
        from: Point2,
        to: Point2,
        radius: f32,
    ) -> bool {
        origin.finite()
            && from.finite()
            && to.finite()
            && radius.is_finite()
            && radius > 0.
            && self.lanes.iter().all(|lane| {
                let initial =
                    crate::formation_slots::segment_distance(lane.start, lane.end, origin);
                let clearance =
                    f64::from(lane.product_radius) + f64::from(radius) + f64::from(STOP_MARGIN);
                segment_distance(from, to, lane.start, lane.end) + 0.001 >= initial.min(clearance)
            })
    }
}

fn segment_distance(a: Point2, b: Point2, c: Point2, d: Point2) -> f64 {
    let cross = |p: Point2, q: Point2, r: Point2| {
        (f64::from(q.x) - f64::from(p.x)) * (f64::from(r.z) - f64::from(p.z))
            - (f64::from(q.z) - f64::from(p.z)) * (f64::from(r.x) - f64::from(p.x))
    };
    let (ac, ad, ca, cb) = (
        cross(a, b, c),
        cross(a, b, d),
        cross(c, d, a),
        cross(c, d, b),
    );
    if ac * ad < 0. && ca * cb < 0. {
        return 0.;
    }
    crate::formation_slots::segment_distance(a, b, c)
        .min(crate::formation_slots::segment_distance(a, b, d))
        .min(crate::formation_slots::segment_distance(c, d, a))
        .min(crate::formation_slots::segment_distance(c, d, b))
}

/// Conservative straight-segment proof for a newly displaced quiet station.
/// Every own body (including inactive release frames) and disclosed contact
/// participates. Missing terrain/classes/body/threat facts refuse adjustment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuietGuardRefusal {
    UnknownContact(UnitId),
    HeightDependentContact(UnitId),
}

pub(crate) struct QuietStationGuard<'a> {
    s: &'a ActorSnapshot,
    lanes: &'a FactoryReleaseLanes,
    service: Option<crate::terrain::TerrainService<'a>>,
}
impl<'a> QuietStationGuard<'a> {
    pub(crate) fn new(s: &'a ActorSnapshot, lanes: &'a FactoryReleaseLanes) -> Self {
        Self {
            s,
            lanes,
            service: s.known_terrain.as_ref().and_then(|t| t.service().ok()),
        }
    }
    pub(crate) fn allows(&self, unit: UnitId, goal: Point2) -> bool {
        self.s
            .own(unit)
            .is_some_and(|own| self.allows_segment(unit, own.position, goal))
    }
    pub(crate) fn allows_segment(&self, unit: UnitId, from: Point2, goal: Point2) -> bool {
        self.inspect_segment(unit, from, goal).0
    }
    pub(crate) fn inspect_segment(&self, unit: UnitId, from: Point2, goal: Point2)
        -> (bool, Option<QuietGuardRefusal>) {
        let mut refusal = None;
        let allowed = self.evaluate_segment(unit, from, goal, &mut refusal);
        (allowed, refusal)
    }
    fn evaluate_segment(&self, unit: UnitId, from: Point2, goal: Point2,
        refusal: &mut Option<QuietGuardRefusal>) -> bool {
        if !from.finite() || !goal.finite() {
            return false;
        }
        let s = self.s;
        let Some(own) = s.own(unit) else {
            return false;
        };
        let Some(profile) = s.profiles.get(&own.definition) else {
            return false;
        };
        let radius = profile.combat.radius;
        if !radius.is_finite() || radius <= 0. {
            return false;
        }
        let (Some(service), Some(class)) = (&self.service, s.own_movement_classes.get(&unit))
        else {
            return false;
        };
        if service.segment_passable(class, from, goal, radius) != Ok(Some(true)) {
            return false;
        }
        let Some(rectangles) = &self.lanes.public_map_rectangles else {
            return false;
        };
        if self.lanes.tick != s.tick
            || rectangles.len() > 4096
            || !rectangles
                .iter()
                .all(|b| rectangle_clear(b, from, goal, radius))
        {
            return false;
        }
        for other in s.units.iter().filter(|u| u.id != unit && u.health > 0.) {
            let Some(p) = s.profiles.get(&other.definition) else {
                return false;
            };
            if !p.combat.radius.is_finite() || p.combat.radius <= 0. {
                return false;
            }
            if matches!(other.role, UnitRole::Factory | UnitRole::Structure)
                && !self.static_clear(other.id, from, goal, radius)
            {
                return false;
            }
            let clearance = f64::from(radius) + f64::from(p.combat.radius);
            let nearest = crate::formation_slots::segment_distance(from, goal, other.position);
            if nearest < clearance {
                // Native f32 collision resolution can leave a friendly mobile
                // product a few ULPs inside tangency. Permit only the FIRST
                // escape edge: no deeper than the exact original f64 distance,
                // and fully clear at its end. Later edges remain strict.
                // This is not general penetration slack or an enemy exception.
                let origin_distance = crate::formation_slots::segment_distance(
                    own.position,
                    own.position,
                    other.position,
                );
                let recovering = matches!(other.role, UnitRole::Combat | UnitRole::Builder)
                    && p.speed.is_finite()
                    && p.speed > 0.
                    && from == own.position
                    && origin_distance < clearance
                    && clearance - origin_distance <= 0.001
                    && nearest >= origin_distance
                    && crate::formation_slots::segment_distance(goal, goal, other.position)
                        >= clearance;
                if !recovering {
                    return false;
                }
            }
        }
        for contact in s.current_contacts() {
            let Some(p) = s.profile_for_contact(contact) else {
                *refusal = Some(QuietGuardRefusal::UnknownContact(contact.id));
                return false;
            };
            if !p.combat.radius.is_finite() || p.combat.radius <= 0. {
                return false;
            }
            if matches!(p.role, UnitRole::Factory | UnitRole::Structure)
                && !self.static_clear(contact.id, from, goal, radius)
            {
                return false;
            }
            // A scalar nominal range cannot prove a height-dependent threat band.
            if p.damage > 0. && p.combat.range_envelope.is_some() {
                *refusal = Some(QuietGuardRefusal::HeightDependentContact(contact.id));
                return false;
            }
            let body =
                f64::from(radius) + f64::from(p.combat.radius) + f64::from(contact.position_error);
            let threat = if p.damage > 0. {
                f64::from(radius)
                    + f64::from(p.range)
                    + f64::from(p.combat.splash_radius)
                    + f64::from(contact.position_error)
            } else {
                0.
            };
            if crate::formation_slots::segment_distance(from, goal, contact.position)
                < body.max(threat)
            {
                return false;
            }
        }
        true
    }

    fn static_clear(&self, id: UnitId, start: Point2, end: Point2, radius: f32) -> bool {
        if self.lanes.tick != self.s.tick {
            return false;
        }
        let Some(bounds) = self.lanes.static_bodies.as_ref().and_then(|b| b.get(&id)) else {
            return false;
        };
        rectangle_clear(bounds, start, end, radius)
    }
}

fn rectangle_clear(
    bounds: &FactoryStaticBodyBounds,
    start: Point2,
    end: Point2,
    radius: f32,
) -> bool {
    if !bounds.min.finite()
        || !bounds.max.finite()
        || bounds.min.x >= bounds.max.x
        || bounds.min.z >= bounds.max.z
    {
        return false;
    }
    let inside = |p: Point2| {
        p.x >= bounds.min.x && p.x <= bounds.max.x && p.z >= bounds.min.z && p.z <= bounds.max.z
    };
    if inside(start) || inside(end) {
        return false;
    }
    let corners = [
        bounds.min,
        Point2::new(bounds.max.x, bounds.min.z),
        bounds.max,
        Point2::new(bounds.min.x, bounds.max.z),
    ];
    (0..4).all(|i| {
        segment_distance(start, end, corners[i], corners[(i + 1) % 4]) >= f64::from(radius)
    })
}

#[cfg(test)]
pub(crate) fn quiet_segment_clear(
    s: &ActorSnapshot,
    lanes: &FactoryReleaseLanes,
    unit: UnitId,
    goal: Point2,
) -> bool {
    QuietStationGuard::new(s, lanes).allows(unit, goal)
}

/// Adjust only proposals that the reserve owner already generated. On missing
/// facts or bounded-search failure, stop under that same token; do not claim
/// that the physical obstruction has been removed.
pub(crate) fn adjust_reserve_stations(
    s: &ActorSnapshot,
    region: crate::Region,
    lanes: &FactoryReleaseLanes,
    proposals: &mut [crate::CommandProposal],
) -> Vec<UnitId> {
    use crate::CoreCommand;
    use crate::formation_slots::{SlotRequest, allocate_slots_with_predicate};
    if lanes.lanes.is_empty() {
        return vec![];
    }
    let guard = QuietStationGuard::new(s, lanes);
    let mut reservations: Vec<_> = proposals
        .iter()
        .filter_map(|p| {
            if let CoreCommand::CombatIntent {
                unit,
                destination: Some(goal),
                ..
            } = p.command
            {
                s.own(unit)
                    .and_then(|u| s.profiles.get(&u.definition))
                    .map(|p| (unit, goal, p.combat.radius))
            } else {
                None
            }
        })
        .collect();
    let mut blocked = vec![];
    for proposal in proposals.iter_mut() {
        let CoreCommand::CombatIntent {
            unit,
            destination: Some(goal),
            target: None,
            pursuit: false,
        } = proposal.command
        else {
            continue;
        };
        let Some(own) = s.own(unit) else {
            continue;
        };
        let radius = s
            .profiles
            .get(&own.definition)
            .map_or(0., |p| p.combat.radius);
        if lanes.allows_escape(own.position, goal, radius) {
            continue;
        }
        let selected = if radius.is_finite()
            && radius > 0.
            && s.units.len() <= 256
            && reservations.len() <= 128
        {
            let request = SlotRequest {
                unit,
                preferred: goal,
                radius,
                boundary_margin: radius.max(32.),
                firing_limit: None,
                minimum_firing_distance: 0.,
                exclusion_zones: vec![],
                movement_limit: Some((region.center, region.radius)),
                path_start: Some(own.position),
                fixed: false,
                forward_limit: None,
                allow_annulus_recovery: false,
            };
            let allocation = allocate_slots_with_predicate(
                &[request],
                region,
                s.map_size,
                0.,
                true,
                |r, point| {
                    lanes.allows_escape(own.position, point, r.radius)
                        && guard.allows(unit, point)
                        && reservations.iter().all(|(other, at, body)| {
                            *other == unit
                                || (body.is_finite()
                                    && *body > 0.
                                    && point.distance(*at) > r.radius + *body + 8.)
                        })
                },
            );
            allocation.positions.get(&unit).copied()
        } else {
            None
        };
        if let Some(point) = selected {
            proposal.command = CoreCommand::CombatIntent {
                unit,
                destination: Some(point),
                target: None,
                pursuit: false,
            };
            for (id, at, _) in &mut reservations {
                if *id == unit {
                    *at = point;
                }
            }
        } else {
            proposal.command = CoreCommand::CancelOrders { unit };
            blocked.push(unit);
            for (id, at, _) in &mut reservations {
                if *id == unit {
                    *at = own.position;
                }
            }
        }
    }
    blocked
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn release_lane_segment_guard_checks_actual_edges_not_origin_shortcuts() {
        let (mut s, lanes) = captured_release_fixture();
        s.units[0].position = Point2::new(3050., 3360.);
        let via = Point2::new(3050., 3430.);
        let goal = Point2::new(2901., 3430.);
        let guard = QuietStationGuard::new(&s, &lanes);
        assert!(guard.allows(UnitId(1), via));
        assert!(guard.allows_segment(UnitId(1), via, goal));
        assert!(
            !guard.allows(UnitId(1), goal),
            "invented origin shortcut crosses factory footprint"
        );
    }
    #[test]
    fn release_lane_transit_can_leave_capsule_without_parking_or_deepening() {
        let (_, lanes) = captured_release_fixture();
        let origin = Point2::new(2901., 3360.);
        let via = Point2::new(2901., 3370.);
        assert!(!lanes.allows_station(via, 11.));
        assert!(lanes.allows_transit_segment(origin, origin, via, 11.));
        assert!(lanes.allows_transit_segment(origin, via, Point2::new(2901., 3400.), 11.));
        assert!(!lanes.allows_transit_segment(origin, via, Point2::new(2916., 3370.), 11.));
    }
    #[test]
    fn release_lane_guard_flat_mask_does_not_prove_map_rectangle_clearance() {
        let (s, mut lanes) = captured_release_fixture();
        let goal = Point2::new(2901., 3400.);
        assert!(quiet_segment_clear(&s, &lanes, UnitId(1), goal));
        lanes.public_map_rectangles = Some(vec![FactoryStaticBodyBounds {
            min: Point2::new(2897., 3380.),
            max: Point2::new(2905., 3388.),
        }]);
        assert!(!quiet_segment_clear(&s, &lanes, UnitId(1), goal));
        assert!(quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(2860., 3360.)
        ));
        lanes.public_map_rectangles = None;
        assert!(!quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(2860., 3360.)
        ));
        lanes.public_map_rectangles = Some(vec![
            FactoryStaticBodyBounds {
                min: Point2::new(100., 100.),
                max: Point2::new(110., 110.)
            };
            4097
        ]);
        assert!(!quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(2860., 3360.)
        ));
    }
    #[test]
    fn release_lane_guard_rejects_raw_factory_circle_clear_footprint_crossing() {
        let (mut s, lanes) = captured_release_fixture();
        s.units[0].position = Point2::new(2910., 3290.);
        s.units.retain(|u| u.id != UnitId(11));
        let goal = Point2::new(3050., 3310.);
        assert!(
            crate::formation_slots::segment_distance(
                s.units[0].position,
                goal,
                s.units[1].position
            ) > 53.
        );
        assert_eq!(
            lanes.static_bodies.as_ref().unwrap()[&UnitId(10)],
            FactoryStaticBodyBounds {
                min: Point2::new(2928., 3312.),
                max: Point2::new(3024., 3408.)
            }
        );
        assert!(!quiet_segment_clear(&s, &lanes, UnitId(1), goal));
        assert!(quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(3050., 3270.)
        ));
    }

    #[test]
    fn release_lane_guard_rejects_disclosed_splash_outside_direct_range() {
        let (mut s, lanes) = captured_release_fixture();
        let mut enemy = s.profiles["armpw"].clone();
        enemy.name = "splash".into();
        enemy.range = 50.;
        enemy.combat.splash_radius = 60.;
        s.profiles.insert(enemy.name.clone(), enemy);
        s.contacts.push(Contact {
            id: UnitId(99),
            identity: Some("splash".into()),
            position: Point2::new(2800., 3450.),
            health_fraction: None,
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        assert!(!quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(2901., 3400.)
        ));
        assert!(quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(2901., 3380.)
        ));
    }

    #[test]
    fn release_lane_guard_missing_static_rectangle_is_unknown() {
        let (s, mut lanes) = captured_release_fixture();
        let goal = Point2::new(2901., 3400.);
        assert!(quiet_segment_clear(&s, &lanes, UnitId(1), goal));
        lanes.static_bodies = None;
        assert!(!quiet_segment_clear(&s, &lanes, UnitId(1), goal));
        lanes.static_bodies = Some(BTreeMap::new());
        assert!(!quiet_segment_clear(&s, &lanes, UnitId(1), goal));
    }
    use super::*;
    use crate::*;
    pub(crate) fn captured_release_fixture() -> (ActorSnapshot, FactoryReleaseLanes) {
        let mut s = ActorSnapshot::empty(0, Tick(9000), Point2::new(4096., 4096.));
        for (name, role, radius, speed) in [
            ("armpw", UnitRole::Combat, 11., 87.),
            ("armlab", UnitRole::Factory, 42., 0.),
        ] {
            s.profiles.insert(
                name.into(),
                UnitProfile {
                    name: name.into(),
                    health: 100.,
                    cost: ResourceAmount::default(),
                    build_time: 1.,
                    build_power: 0.,
                    speed,
                    range: 180.,
                    damage: 10.,
                    role,
                    build_options: vec![],
                    combat: CombatProfile {
                        radius,
                        ..Default::default()
                    },
                },
            );
        }
        for (id, name, position, active) in [
            (1, "armpw", Point2::new(2901., 3360.), true),
            (10, "armlab", Point2::new(2976., 3360.), true),
            (11, "armpw", Point2::new(2923., 3360.), false),
        ] {
            let p = &s.profiles[name];
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: name.into(),
                position,
                health: 100.,
                max_health: 100.,
                active,
                role: p.role,
                range: p.range,
                speed: p.speed,
            });
        }
        s.known_terrain = Some(std::sync::Arc::new(crate::terrain::TerrainKnowledge {
            schema_version: 1,
            map_size: s.map_size,
            heights: crate::terrain::ElevationGrid {
                cols: 2,
                rows: 2,
                origin_x: 0.,
                origin_z: 0.,
                step_x: 4096.,
                step_z: 4096.,
                values: vec![0.; 4],
            },
            passability: vec![crate::terrain::MovementLayer {
                movement_class: "TANK".into(),
                cols: 16,
                rows: 16,
                cell_size_x: 256.,
                cell_size_z: 256.,
                passable: vec![true; 256],
            }],
            metal_nodes: vec![],
        }));
        s.own_movement_classes.insert(UnitId(1), "TANK".into());
        let lanes = FactoryReleaseLanes {
            tick: s.tick,
            public_map_rectangles: Some(vec![]),
            static_bodies: Some(BTreeMap::from([(
                UnitId(10),
                FactoryStaticBodyBounds {
                    min: Point2::new(2928., 3312.),
                    max: Point2::new(3024., 3408.),
                },
            )])),
            lanes: vec![FactoryReleaseLane {
                factory: UnitId(10),
                start: Point2::new(2976., 3360.),
                end: Point2::new(2916.99, 3360.),
                product_radius: 11.,
            }],
        };
        (s, lanes)
    }

    #[test]
    fn reserve_release_lane_prevents_first_product_waiting_on_second_release() {
        use crate::team::*;
        let (s, lanes) = captured_release_fixture();
        let mut team = TeamRuntime::new_opening(TeamConfig {
            schema_version: 1,
            platoons: vec![],
            reserve: vec![],
            reserve_region: Region {
                center: s.units[0].position,
                radius: 256.,
            },
            allocation: AllocationPolicy::Fixed,
            operations_interval: 15,
            budget: ResourceAmount::default(),
        })
        .unwrap();
        team.set_opening_factory_release_lanes(lanes.clone())
            .unwrap();
        let out = team.step(&s, &AdapterFeedback::default()).unwrap();
        let p = out
            .commands
            .iter()
            .find(|p| p.command.unit() == UnitId(1))
            .expect("reserve owner must produce a legal clear station");
        team.roster().authorize(p).unwrap();
        assert_eq!(p.mission, None);
        let CoreCommand::CombatIntent {
            destination: Some(goal),
            target: None,
            pursuit: false,
            ..
        } = p.command
        else {
            panic!("expected reserve-owned move")
        };
        assert!(
            lanes.allows_station(goal, 11.),
            "reserve cannot park at {goal:?} in factory release lane"
        );
        assert!(quiet_segment_clear(&s, &lanes, UnitId(1), goal));
    }
    #[test]
    fn release_lane_covers_prefix_and_full_stopped_tolerance() {
        let lanes = FactoryReleaseLanes {
            tick: Tick(0),
            public_map_rectangles: Some(vec![]),
            static_bodies: None,
            lanes: vec![FactoryReleaseLane {
                factory: UnitId(10),
                start: Point2::new(2976., 3360.),
                end: Point2::new(2916.99, 3360.),
                product_radius: 11.,
            }],
        };
        assert!(!lanes.allows_station(Point2::new(2901., 3360.), 11.));
        assert!(!lanes.allows_station(Point2::new(2940., 3402.), 11.));
        assert!(lanes.allows_station(Point2::new(2901., 3400.), 11.));
        assert!(lanes.allows_escape(Point2::new(2901., 3360.), Point2::new(2901., 3400.), 11.));
        assert!(!lanes.allows_escape(Point2::new(2901., 3360.), Point2::new(3000., 3410.), 11.));
        assert!(lanes.validate().is_ok());
    }

    #[test]
    fn release_lane_missing_body_terrain_or_threat_facts_stops_without_changing_authority() {
        let (s, lanes) = captured_release_fixture();
        let make = || CommandProposal {
            id: ProposalId(42),
            owner: ControllerId(9),
            epoch: 7,
            mission: None,
            valid_until: Tick(9030),
            command: CoreCommand::CombatIntent {
                unit: UnitId(1),
                destination: Some(s.units[0].position),
                target: None,
                pursuit: false,
            },
        };
        for missing in [
            "terrain",
            "class",
            "body",
            "contact",
            "blocked terrain",
            "footprint",
        ] {
            let mut snapshot = s.clone();
            let mut current_lanes = lanes.clone();
            match missing {
                "terrain" => snapshot.known_terrain = None,
                "class" => snapshot.own_movement_classes.clear(),
                "footprint" => current_lanes.static_bodies = None,
                "body" => snapshot.profiles.get_mut("armpw").unwrap().combat.radius = 0.,
                "contact" => snapshot.contacts.push(Contact {
                    id: UnitId(90),
                    position: Point2::new(2900., 3400.),
                    identity: None,
                    health_fraction: None,
                    visibility: Visibility::LineOfSight,
                    age_seconds: 0.,
                    position_error: 0.,
                }),
                _ => std::sync::Arc::make_mut(snapshot.known_terrain.as_mut().unwrap()).passability
                    [0]
                .passable
                .fill(false),
            }
            let mut proposals = vec![make()];
            assert_eq!(
                adjust_reserve_stations(
                    &snapshot,
                    Region {
                        center: s.units[0].position,
                        radius: 256.
                    },
                    &current_lanes,
                    &mut proposals
                ),
                vec![UnitId(1)],
                "{missing}"
            );
            assert_eq!(
                proposals[0].command,
                CoreCommand::CancelOrders { unit: UnitId(1) },
                "{missing}"
            );
            let original = make();
            assert_eq!(
                (
                    proposals[0].id,
                    proposals[0].owner,
                    proposals[0].epoch,
                    proposals[0].mission,
                    proposals[0].valid_until
                ),
                (
                    original.id,
                    original.owner,
                    original.epoch,
                    original.mission,
                    original.valid_until
                )
            );
        }
    }

    #[test]
    fn release_lane_facts_expire_and_remove_disappeared_or_inactive_factories() {
        let (mut s, lanes) = captured_release_fixture();
        assert_eq!(lanes.current(&s).lanes.len(), 1);
        s.tick = Tick(9001);
        assert!(lanes.current(&s).lanes.is_empty());
        s.tick = lanes.tick;
        s.units[1].active = false;
        assert!(lanes.current(&s).lanes.is_empty());
        s.units.remove(1);
        assert!(lanes.current(&s).lanes.is_empty());
    }

    #[test]
    fn release_lane_uses_inactive_frame_and_fixed_peer_body_constraints() {
        let (mut s, lanes) = captured_release_fixture();
        assert_eq!(
            crate::formation_slots::segment_distance(
                s.units[0].position,
                s.units[0].position,
                s.units[2].position
            ),
            22.
        );
        assert!(quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(2901., 3400.)
        ));
        assert!(
            quiet_segment_clear(&s, &lanes, UnitId(1), Point2::new(2898.1, 3360.)),
            "moving away from product is clear"
        );
        // Native next product step west would overlap the prior active product.
        assert!((s.units[2].position.x - 2.9 - s.units[0].position.x).abs() < 22.);
        let mut peer = s.units[0].clone();
        peer.id = UnitId(12);
        peer.position = Point2::new(2901., 3390.);
        s.units.push(peer.clone());
        assert!(!quiet_segment_clear(
            &s,
            &lanes,
            UnitId(1),
            Point2::new(2901., 3400.)
        ));
        assert_eq!(s.units.last().unwrap(), &peer);
        assert!(!lanes.allows_station(Point2::new(2940., 3360.), 11.));
    }

    #[test]
    fn release_lane_reserve_does_not_rewrite_targeted_or_pursuing_proposals() {
        let (s, lanes) = captured_release_fixture();
        let mut proposals = vec![CommandProposal {
            id: ProposalId(1),
            owner: ControllerId(9),
            epoch: 7,
            mission: None,
            valid_until: Tick(9030),
            command: CoreCommand::CombatIntent {
                unit: UnitId(1),
                destination: Some(s.units[0].position),
                target: Some(Target::Entity { unit: UnitId(99) }),
                pursuit: false,
            },
        }];
        let before = proposals.clone();
        assert!(
            adjust_reserve_stations(
                &s,
                Region {
                    center: s.units[0].position,
                    radius: 256.
                },
                &lanes,
                &mut proposals
            )
            .is_empty()
        );
        assert_eq!(proposals, before);
    }
}

#[cfg(test)]
#[path = "factory_guard_refusal_tests.rs"]
mod guard_refusal_tests;
