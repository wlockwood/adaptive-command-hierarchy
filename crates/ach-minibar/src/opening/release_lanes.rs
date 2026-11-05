//! Extract ephemeral no-parking facts from existing public factory geometry.
use super::FactoryEgressCheck;
use ach_core::{
    factory_release_lanes::{FactoryReleaseLane, FactoryReleaseLanes, FactoryStaticBodyBounds},
    *,
};
use minibar::{BuildFacing, CompiledMap, WorldCatalog};
use std::collections::BTreeMap;

/// Only identified current own factories contribute. Missing source geometry
/// supplies no proof; a stale/empty result explicitly clears earlier facts.
/// Static layout approval is separate from this physical release prefix.
pub fn opening_factory_release_lanes(
    s: &ActorSnapshot,
    check: &FactoryEgressCheck,
    catalog: &WorldCatalog,
    map: &CompiledMap,
) -> Result<FactoryReleaseLanes, CoreError> {
    s.validate()?;
    if s.map_size != Point2::new(map.width, map.depth) {
        return Err(CoreError::InvalidInput);
    }
    let mut result = FactoryReleaseLanes {
        tick: s.tick,
        lanes: vec![],
        static_bodies: static_body_bounds(s, catalog),
        public_map_rectangles: public_map_rectangles(map),
    };
    for corridor in &check.corridors {
        let Some(id) = corridor.factory else {
            continue;
        };
        let Some(own) = s
            .own(id)
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Factory)
        else {
            continue;
        };
        if own.position != corridor.factory_position {
            return Err(CoreError::InvalidInput);
        }
        let (start, end, product_radius) = match (corridor.release_prefix, corridor.release_radius)
        {
            (Some([start, end]), Some(radius)) => (start, end, radius),
            (None, None) => continue,
            _ => return Err(CoreError::InvalidInput),
        };
        let lane = FactoryReleaseLane {
            factory: id,
            start,
            end,
            product_radius,
        };
        if !result.lanes.contains(&lane) {
            result.lanes.push(lane);
        }
    }
    result.validate()?;
    Ok(result)
}

fn public_map_rectangles(map: &CompiledMap) -> Option<Vec<FactoryStaticBodyBounds>> {
    let mut rectangles = Vec::new();
    for blocker in map.static_blockers.iter().filter(|b| b.blocks_movement) {
        if rectangles.len() >= 4096 {
            return None;
        }
        let b = FactoryStaticBodyBounds {
            min: Point2::new(blocker.min_x, blocker.min_z),
            max: Point2::new(blocker.max_x, blocker.max_z),
        };
        if !b.min.finite() || !b.max.finite() || b.min.x >= b.max.x || b.min.z >= b.max.z {
            return None;
        }
        rectangles.push(b);
    }
    Some(rectangles)
}

fn static_body_bounds(
    s: &ActorSnapshot,
    catalog: &WorldCatalog,
) -> Option<BTreeMap<UnitId, FactoryStaticBodyBounds>> {
    let mut bodies = BTreeMap::new();
    let bounds = |name: &str, position: Point2, heading: Option<f32>, error: f32| {
        let (_, definition) = catalog.get_by_name(name)?;
        if !definition.strategic.is_building || definition.strategic.footprint.contains(&0) {
            return None;
        }
        let facing = heading.and_then(|h| {
            [
                BuildFacing::East,
                BuildFacing::South,
                BuildFacing::West,
                BuildFacing::North,
            ]
            .into_iter()
            .find(|f| (h - f.heading()).sin().abs() < 0.001 && (h - f.heading()).cos() > 0.)
        });
        // An unknown/noncardinal orientation uses the union of all cardinal
        // rectangles, never an invented narrow facing.
        let [x, z] = facing.map_or_else(
            || {
                let m = definition.strategic.footprint[0].max(definition.strategic.footprint[1]);
                [m, m]
            },
            |f| f.rotated_footprint(definition.strategic.footprint),
        );
        Some(FactoryStaticBodyBounds {
            min: Point2::new(
                position.x - x as f32 * 8. - error,
                position.z - z as f32 * 8. - error,
            ),
            max: Point2::new(
                position.x + x as f32 * 8. + error,
                position.z + z as f32 * 8. + error,
            ),
        })
    };
    for own in s
        .units
        .iter()
        .filter(|u| u.health > 0. && matches!(u.role, UnitRole::Factory | UnitRole::Structure))
    {
        bodies.insert(
            own.id,
            bounds(
                &own.definition,
                own.position,
                s.own_kinematics.get(&own.id).map(|k| k.heading),
                0.,
            )?,
        );
    }
    for contact in s.current_contacts() {
        let Some(profile) = s.profile_for_contact(contact) else {
            continue;
        };
        if matches!(profile.role, UnitRole::Factory | UnitRole::Structure) {
            bodies.insert(
                contact.id,
                bounds(
                    contact.identity.as_deref()?,
                    contact.position,
                    None,
                    contact.position_error,
                )?,
            );
        }
    }
    Some(bodies)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opening::{FactoryEgressBounds, FactoryEgressCorridor, FactoryEgressStats};
    fn catalog() -> WorldCatalog {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/bar-opening/wind-inputs/catalog.json");
        WorldCatalog::new(
            minibar::catalog::load_catalog(&path)
                .unwrap()
                .units
                .into_iter()
                .map(|(_, d)| d)
                .collect(),
        )
        .unwrap()
    }
    #[test]
    fn release_lanes_public_map_rectangles_cover_actual05_and_refuse_overflow() {
        let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runs/ach-1208/curriculum-inputs-v2/layouts/maps/serpentine.gapz1792-flank@high-wind.json");
        let (mut map, _) = CompiledMap::load_path(&path, Default::default()).unwrap();
        let rectangles = public_map_rectangles(&map).unwrap();
        assert_eq!(
            rectangles.len(),
            4,
            "all four actual05 public movement rectangles retained"
        );
        for (b, r) in map.static_blockers.iter().zip(&rectangles) {
            assert!(b.blocks_movement);
            assert_eq!(
                *r,
                FactoryStaticBodyBounds {
                    min: Point2::new(b.min_x, b.min_z),
                    max: Point2::new(b.max_x, b.max_z)
                }
            );
            assert!(
                map.passability
                    .iter()
                    .any(|layer| layer
                        .is_passable((b.min_x + b.max_x) * 0.5, (b.min_z + b.max_z) * 0.5)),
                "a passable mask center cannot erase public feature geometry"
            );
        }
        let blocker = map.static_blockers[0].clone();
        map.static_blockers[0].blocks_movement = false;
        assert_eq!(
            public_map_rectangles(&map).unwrap().len(),
            3,
            "only nonmovement geometry omitted"
        );
        map.static_blockers = vec![blocker; 4097];
        assert!(
            public_map_rectangles(&map).is_none(),
            "overflow is unknown, never a truncated complete proof"
        );
        map.static_blockers.truncate(4096);
        assert_eq!(public_map_rectangles(&map).unwrap().len(), 4096);
        map.static_blockers[0].min_x = f32::NAN;
        assert!(public_map_rectangles(&map).is_none());
    }
    #[test]
    fn release_lanes_static_bounds_use_cardinal_source_footprints_and_current_contact_error() {
        // Deliberately nonsquare independent profile exercises orientation;
        // actual orientation05 tests above/below keep raw source armlab unchanged.
        let mut definition = crate::fixtures::synthetic_unit("rectangle", 0.);
        definition.strategic.is_building = true;
        definition.strategic.is_mobile = false;
        definition.movement.max_speed = 0.;
        definition.strategic.footprint = [2, 6];
        let profile = crate::profile(&definition);
        let catalog = WorldCatalog::new(vec![definition]).unwrap();
        let mut s = ActorSnapshot::empty(0, Tick(7), Point2::new(4096., 4096.));
        s.profiles.insert("rectangle".into(), profile);
        s.units.push(OwnUnit {
            id: UnitId(10),
            definition: "rectangle".into(),
            position: Point2::new(100., 100.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Structure,
            range: 0.,
            speed: 0.,
        });
        s.own_kinematics.insert(
            UnitId(10),
            OwnKinematics {
                heading: BuildFacing::East.heading(),
                realized_velocity: None,
            },
        );
        s.contacts.push(Contact {
            id: UnitId(20),
            identity: Some("rectangle".into()),
            position: Point2::new(300., 300.),
            health_fraction: None,
            visibility: Visibility::Radar,
            age_seconds: 0.,
            position_error: 7.,
        });
        let bodies = static_body_bounds(&s, &catalog).unwrap();
        let [x, z] = BuildFacing::East.rotated_footprint([2, 6]);
        assert_eq!(
            bodies[&UnitId(10)],
            FactoryStaticBodyBounds {
                min: Point2::new(100. - x as f32 * 8., 100. - z as f32 * 8.),
                max: Point2::new(100. + x as f32 * 8., 100. + z as f32 * 8.)
            }
        );
        assert_eq!(
            bodies[&UnitId(20)],
            FactoryStaticBodyBounds {
                min: Point2::new(245., 245.),
                max: Point2::new(355., 355.)
            }
        );
        s.contacts[0].visibility = Visibility::Ghost;
        assert!(
            !static_body_bounds(&s, &catalog)
                .unwrap()
                .contains_key(&UnitId(20))
        );
        s.units[0].definition = "missing".into();
        assert!(static_body_bounds(&s, &catalog).is_none());
    }
    #[test]
    fn release_lanes_only_accept_current_owned_factory_prefixes_and_clear_removed() {
        let mut s = ActorSnapshot::empty(0, Tick(7), Point2::new(4096., 4096.));
        s.units.push(OwnUnit {
            id: UnitId(10),
            definition: "armlab".into(),
            position: Point2::new(2976., 3360.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Factory,
            range: 0.,
            speed: 0.,
        });
        let corridor = FactoryEgressCorridor {
            factory: Some(UnitId(10)),
            factory_position: s.units[0].position,
            facing: opening::BuildFacing::West,
            movement_class: "TANK".into(),
            radius: 27.,
            release_prefix: Some([s.units[0].position, Point2::new(2916.99, 3360.)]),
            release_radius: Some(11.),
            apron: FactoryEgressBounds {
                min: Point2::new(2788., 3333.),
                max: Point2::new(2917., 3387.),
            },
            waypoints: vec![],
        };
        let mut check = FactoryEgressCheck {
            allowed: false,
            reason: "static route remains separate".into(),
            stats: FactoryEgressStats::default(),
            corridors: vec![corridor.clone(), corridor],
        };
        let catalog = catalog();
        let map = crate::fixtures::flat_map(4096., 4096.);
        let facts = opening_factory_release_lanes(&s, &check, &catalog, &map).unwrap();
        assert_eq!(
            catalog.get_by_name("armlab").unwrap().1.movement.radius,
            42.
        );
        assert_eq!(
            facts.static_bodies.as_ref().unwrap()[&UnitId(10)],
            FactoryStaticBodyBounds {
                min: Point2::new(2928., 3312.),
                max: Point2::new(3024., 3408.)
            }
        );
        assert_eq!(facts.tick, s.tick);
        assert_eq!(facts.lanes.len(), 1);
        assert_eq!(facts.lanes[0].product_radius, 11.);
        check.corridors[0].factory = None;
        check.corridors[1].release_prefix = None;
        check.corridors[1].release_radius = None;
        assert!(
            opening_factory_release_lanes(&s, &check, &catalog, &map)
                .unwrap()
                .lanes
                .is_empty()
        );
        s.units.clear();
        assert!(
            opening_factory_release_lanes(&s, &check, &catalog, &map)
                .unwrap()
                .lanes
                .is_empty()
        );
    }

    #[test]
    fn release_lanes_refuse_nonfinite_or_unpaired_geometry_and_wrong_own_pose() {
        let mut s = ActorSnapshot::empty(0, Tick(7), Point2::new(4096., 4096.));
        s.units.push(OwnUnit {
            id: UnitId(10),
            definition: "armlab".into(),
            position: Point2::new(100., 100.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Factory,
            range: 0.,
            speed: 0.,
        });
        let corridor = FactoryEgressCorridor {
            factory: Some(UnitId(10)),
            factory_position: s.units[0].position,
            facing: opening::BuildFacing::West,
            movement_class: "TANK".into(),
            radius: 27.,
            release_prefix: Some([s.units[0].position, Point2::new(40., 100.)]),
            release_radius: Some(f32::NAN),
            apron: FactoryEgressBounds {
                min: Point2::new(0., 0.),
                max: Point2::new(100., 100.),
            },
            waypoints: vec![],
        };
        let mut check = FactoryEgressCheck {
            allowed: true,
            reason: String::new(),
            stats: FactoryEgressStats::default(),
            corridors: vec![corridor],
        };
        let catalog = catalog();
        let map = crate::fixtures::flat_map(4096., 4096.);
        assert!(opening_factory_release_lanes(&s, &check, &catalog, &map).is_err());
        check.corridors[0].release_radius = None;
        assert!(opening_factory_release_lanes(&s, &check, &catalog, &map).is_err());
        check.corridors[0].release_radius = Some(11.);
        check.corridors[0].factory_position.x += 1.;
        assert!(opening_factory_release_lanes(&s, &check, &catalog, &map).is_err());
    }
}
