//! Bounded conservative swept-tube facts. Never a total corridor/capacity claim.
use crate::static_footprint::{
    CircleBody, Orientation, PhysicalShapeFacts, PublicBlockerInput, body_rect,
    evaluate_path_with_blockers,
};
use crate::{ActorSnapshot, Point2, Tick, UnitId, UnitRole, terrain::TerrainObstacle};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathFacts {
    pub observed_at: Tick,
    pub guaranteed_symmetric_tube_width: Option<f32>,
    pub own_structure_clear: Option<bool>,
    pub disclosed_static_bodies_clear: Option<bool>,
    pub disclosed_static_bodies: usize,
    pub nominal_disclosed_threat_cost: Option<f64>,
    pub known_threats: usize,
    pub unknown_threats: usize,
    pub own_bodies: usize,
    pub body_inventory_hash: Option<u64>,
    pub queried_body_radius: Option<f32>,
    pub probe_radius_cap: f32,
    pub width_resolution: f32,
    pub query_budget: usize,
    pub segment_queries: usize,
    pub reason: Option<String>,
    /// Complete-polyline facts for disclosed static catalog shapes. This is
    /// separate from the nominal-circle tube above. `clear` covers the known
    /// body inventory only; public map blockers remain explicitly unavailable.
    /// Legacy omitted facts are unknown and cannot enable a station choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_static_shapes: Option<PhysicalShapeFacts>,
}

/// Probe a COMPLETE polyline, including its current start and final endpoint.
/// Width is a conservative circular swept-tube lower bound, capped at512;
/// it is never fed to corridor capacity or to the route policy minimum_width.
pub fn measure_path(
    snapshot: &ActorSnapshot,
    unit: UnitId,
    class: &str,
    radius: f32,
    path: &[Point2],
    budget: usize,
) -> PathFacts {
    let mut facts = PathFacts {
        observed_at: snapshot.tick,
        guaranteed_symmetric_tube_width: None,
        own_structure_clear: None,
        disclosed_static_bodies_clear: None,
        disclosed_static_bodies: 0,
        nominal_disclosed_threat_cost: None,
        known_threats: 0,
        unknown_threats: 0,
        own_bodies: 0,
        body_inventory_hash: None,
        queried_body_radius: radius.is_finite().then_some(radius),
        probe_radius_cap: 256.,
        width_resolution: 0.125,
        query_budget: budget,
        segment_queries: 0,
        reason: None,
        physical_static_shapes: Some(measure_path_shapes(snapshot, unit, radius, path)),
    };
    macro_rules! unknown {
        ($why:expr) => {{
            facts.reason = Some($why.into());
            return facts;
        }};
    }
    if path.len() < 2
        || path.len() > 129
        || path.iter().any(|p| !p.finite())
        || !radius.is_finite()
        || radius <= 0.
    {
        unknown!("invalid_or_unsupported_complete_polyline");
    }
    let (threats, unknown) = current_nominal_threats(snapshot);
    facts.known_threats = threats.len();
    facts.unknown_threats = unknown;
    facts.nominal_disclosed_threat_cost = crate::terrain::path_threat_cost(path, &threats).ok();
    let mut bodies = Vec::new();
    let mut inventory = Vec::new();
    for own in &snapshot.units {
        if own.id == unit || own.health <= 0. {
            continue;
        }
        if matches!(own.role, UnitRole::Structure | UnitRole::Factory) || !own.active {
            if !own.health.is_finite() {
                unknown!("own_body_health_unknown");
            }
            let Some(body_radius) = snapshot
                .profiles
                .get(&own.definition)
                .map(|p| p.combat.radius)
                .filter(|r| r.is_finite() && *r > 0.)
            else {
                unknown!("own_body_radius_unknown");
            };
            if !own.position.finite() || bodies.len() >= crate::terrain::MAX_TERRAIN_OBSTACLES {
                unknown!("own_body_inventory_invalid_or_exhausted");
            }
            bodies.push(TerrainObstacle {
                center: own.position,
                radius: body_radius,
            });
            inventory.push((
                0u64,
                own.id.0,
                own.position.x.to_bits(),
                own.position.z.to_bits(),
                body_radius.to_bits(),
            ));
        }
    }
    facts.own_bodies = bodies.len();
    facts.own_structure_clear = Some(path.windows(2).all(|segment| {
        bodies.iter().all(|body| {
            crate::formation_slots::segment_distance(segment[0], segment[1], body.center)
                > f64::from(radius) + f64::from(body.radius)
        })
    }));
    for contact in snapshot.current_contacts() {
        let Some(profile) = snapshot.profile_for_contact(contact) else {
            continue;
        };
        if !matches!(profile.role, UnitRole::Structure | UnitRole::Factory) {
            continue;
        }
        if !profile.combat.radius.is_finite()
            || profile.combat.radius <= 0.
            || !contact.position.finite()
            || !contact.position_error.is_finite()
            || contact.position_error < 0.
        {
            unknown!("disclosed_static_body_facts_unknown");
        }
        let body_radius = profile.combat.radius + contact.position_error;
        if !body_radius.is_finite() || bodies.len() >= crate::terrain::MAX_TERRAIN_OBSTACLES {
            unknown!("disclosed_static_inventory_invalid_or_exhausted");
        }
        bodies.push(TerrainObstacle {
            center: contact.position,
            radius: body_radius,
        });
        inventory.push((
            1u64,
            contact.id.0,
            contact.position.x.to_bits(),
            contact.position.z.to_bits(),
            body_radius.to_bits(),
        ));
    }
    facts.disclosed_static_bodies = bodies.len();
    facts.disclosed_static_bodies_clear = Some(path.windows(2).all(|segment| {
        bodies.iter().all(|body| {
            crate::formation_slots::segment_distance(segment[0], segment[1], body.center)
                > f64::from(radius) + f64::from(body.radius)
        })
    }));
    inventory.sort_unstable();
    let mut hash = 0xcbf29ce484222325u64;
    for (kind, id, x, z, r) in inventory {
        for word in [kind, id, u64::from(x), u64::from(z), u64::from(r)] {
            for byte in word.to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
    }
    facts.body_inventory_hash = Some(hash);
    let Some(terrain) = snapshot.known_terrain.as_ref() else {
        unknown!("terrain_unknown");
    };
    let Ok(service) = terrain.service() else {
        unknown!("terrain_invalid");
    };
    let mut low = 0.0f32;
    let mut high = 256.0f32;
    // Twelve bisections give a lower bound with <=0.125 width precision.
    // Exhaustion anywhere leaves the COMPLETE-path width unknown.
    for probe in 0..=12 {
        let tested = if probe == 0 { 0.0 } else { (low + high) * 0.5 };
        let mut clear = true;
        for segment in path.windows(2) {
            if facts.segment_queries >= budget {
                unknown!("whole_path_probe_budget_exhausted");
            }
            facts.segment_queries += 1;
            match service
                .segment_with_obstacles_passable(class, segment[0], segment[1], tested, &bodies)
            {
                Ok(Some(true)) => (),
                Ok(Some(false)) => clear = false,
                _ => {
                    unknown!("whole_path_geometry_unknown");
                }
            }
        }
        if probe == 0 && !clear {
            unknown!("centerline_not_proved_clear");
        }
        if clear {
            low = tested;
        } else {
            high = tested;
        }
    }
    facts.guaranteed_symmetric_tube_width = Some(low * 2.0);
    facts
}

/// Physical static-shape facts for a COMPLETE polyline (ACH-1215). A structure with a disclosed catalog footprint is
/// a rectangle (union of both cardinal orientations: no owned facing is proven here), expanded by the legal position
/// uncertainty of an identified contact; an inactive mobile frame stays a circle; a structure without a disclosed
/// footprint is unknown and can never make the answer positive. `measure_path`
/// captures this separately from nominal-circle numbers. Diagnostic station
/// admission requires its known-body result; it is not full-world clearance,
/// route policy, group capacity, or a reward.
pub fn measure_path_shapes(
    snapshot: &ActorSnapshot,
    unit: UnitId,
    radius: f32,
    path: &[Point2],
) -> PhysicalShapeFacts {
    let usable_radius = |r: Option<f32>| r.filter(|r| r.is_finite() && *r > 0.);
    let mut rectangles = Vec::new();
    let mut circles = Vec::new();
    // Circle-model equivalents of the rectangles, in the same order, for the understatement comparison.
    let mut structure_circles = Vec::new();
    let mut structure_circles_known = true;
    let mut unknown = 0usize;
    for own in &snapshot.units {
        if own.id == unit || own.health <= 0. {
            continue;
        }
        let structure = matches!(own.role, UnitRole::Structure | UnitRole::Factory);
        if !structure && own.active {
            continue;
        }
        let profile = snapshot.profiles.get(&own.definition);
        let body_radius = usable_radius(profile.map(|p| p.combat.radius));
        if !own.health.is_finite() || !own.position.finite() {
            unknown += 1;
            continue;
        }
        if structure {
            let rectangle = profile
                .and_then(|p| p.combat.static_footprint)
                .and_then(|f| body_rect(own.position, f, Orientation::UnionOfCardinals, 0.));
            let Some(rectangle) = rectangle else {
                unknown += 1;
                continue;
            };
            rectangles.push(rectangle);
            match body_radius {
                Some(r) => structure_circles.push(CircleBody {
                    center: own.position,
                    radius: r,
                }),
                None => structure_circles_known = false,
            }
        } else {
            match body_radius {
                Some(r) => circles.push(CircleBody {
                    center: own.position,
                    radius: r,
                }),
                None => unknown += 1,
            }
        }
    }
    for contact in snapshot.current_contacts() {
        let Some(profile) = snapshot.profile_for_contact(contact) else {
            continue;
        };
        if !matches!(profile.role, UnitRole::Structure | UnitRole::Factory) {
            continue;
        }
        let rectangle = profile.combat.static_footprint.and_then(|f| {
            body_rect(
                contact.position,
                f,
                Orientation::UnionOfCardinals,
                contact.position_error,
            )
        });
        let Some(rectangle) = rectangle else {
            unknown += 1;
            continue;
        };
        rectangles.push(rectangle);
        match usable_radius(Some(profile.combat.radius)) {
            Some(r) if contact.position_error.is_finite() && contact.position_error >= 0. => {
                structure_circles.push(CircleBody {
                    center: contact.position,
                    radius: r + contact.position_error,
                })
            }
            _ => structure_circles_known = false,
        }
    }
    let union_orientation_bodies = rectangles.len();
    // A movement class is a KNOWN ground class only when the actor's own class for this unit names a terrain layer.
    let class_known = snapshot
        .own_movement_classes
        .get(&unit)
        .zip(snapshot.known_terrain.as_ref())
        .is_some_and(|(class, terrain)| {
            terrain.passability.iter().any(|layer| layer.movement_class == *class)
        });
    evaluate_path_with_blockers(
        path,
        radius,
        &rectangles,
        &circles,
        structure_circles_known.then_some(structure_circles.as_slice()),
        unknown,
        union_orientation_bodies,
        snapshot
            .known_static_blockers
            .as_deref()
            .map(|inventory| PublicBlockerInput {
                inventory,
                class_known,
            }),
    )
}

/// Same nominal legal-contact penalty used by the route navigator; never a
/// height-aware safety or complete enemy-coverage guarantee.
pub(crate) fn current_nominal_threats(
    snapshot: &ActorSnapshot,
) -> (Vec<crate::terrain::DisclosedThreat>, usize) {
    let mut threats = Vec::new();
    let mut unknown = 0;
    for contact in snapshot.current_contacts() {
        let Some(profile) = snapshot.profile_for_contact(contact) else {
            unknown += 1;
            continue;
        };
        if profile.damage <= 0. || profile.range <= 0. {
            continue;
        }
        if threats.len() >= 256 {
            unknown += 1;
            continue;
        }
        match crate::terrain::DisclosedThreat::from_contact(snapshot, contact.id, 8.) {
            Ok(threat) => threats.push(threat),
            Err(_) => unknown += 1,
        }
    }
    (threats, unknown)
}
