#[path = "observation_profile.rs"]
pub mod observation_profile;
pub use observation_profile::{ObservationProfile, apply_observation_profile};
#[path="own_static_occupancy.rs"]
pub mod own_static_occupancy;
use crate::*;
use ach_core::*;
#[path = "reserve_motion.rs"]
pub(crate) mod reserve_motion;
/// Attach an adapter-validated immutable public map without rebuilding it every
/// native tick. No dynamic enemy state participates in this supplement.
pub fn from_observation_with_terrain(
    world: &minibar::World,
    observation: &minibar::StrategyObservation,
    terrain: std::sync::Arc<TerrainKnowledge>,
) -> Result<ActorSnapshot, AdapterError> {
    let mut snapshot = from_observation(world, observation)?;
    if terrain.map_size != snapshot.map_size || terrain.schema_version != 1 {
        return Err(err("public terrain context does not match actor map"));
    }
    snapshot.known_terrain = Some(terrain);
    Ok(snapshot)
}
/// Terrain plus the public static-blocker inventory (ACH-1219). Both are immutable prepared-scenario facts.
pub fn from_observation_with_public_map(
    world: &minibar::World,
    observation: &minibar::StrategyObservation,
    terrain: std::sync::Arc<TerrainKnowledge>,
    blockers: std::sync::Arc<ach_core::static_blockers::StaticBlockerInventory>,
) -> Result<ActorSnapshot, AdapterError> {
    let mut snapshot = from_observation_with_terrain(world, observation, terrain)?;
    if blockers.map_size != snapshot.map_size || blockers.validate().is_err() {
        return Err(err("public blocker inventory does not match actor map"));
    }
    snapshot.known_static_blockers = Some(blockers);
    Ok(snapshot)
}
pub fn actor_snapshot(world: &minibar::World, side: u8) -> Result<ActorSnapshot, AdapterError> {
    let observation = world.observation(side).map_err(err)?;
    from_observation(world, &observation)
}
pub fn from_observation(
    world: &minibar::World,
    o: &minibar::StrategyObservation,
) -> Result<ActorSnapshot, AdapterError> {
    use minibar::{ObservationVisibility as V, StrategyEntityKind};
    let mut s = ActorSnapshot::empty(
        o.side,
        Tick(o.tick),
        Point2::new(o.map_size.x, o.map_size.z),
    );
    s.resources = ResourceAmount::new(o.metal.stored, o.energy.stored);
    // This is public catalog configuration, not private entity occupancy.
    // Keep historical nominal observations byte-identical, while ensuring even
    // unarmed legally known targets have an aim point in opted-in catalogs.
    let height_aware_catalog = world.catalog.definitions().iter().any(|definition| {
        definition
            .weapons
            .iter()
            .any(|weapon| !weapon.range_model.is_nominal())
    });
    let mut known = std::collections::BTreeSet::new();
    for entity in &o.entities {
        if entity.kind == StrategyEntityKind::Feature {
            continue;
        }
        if entity.visibility == V::Own {
            let own = world
                .entities
                .get(entity.id)
                .filter(|e| e.owner == o.side)
                .ok_or_else(|| err("owned observation does not match own state"))?;
            let def = world
                .catalog
                .get(own.definition)
                .ok_or_else(|| err("missing own definition"))?;
            known.insert(def.name.clone());
            for product in &def.strategic.build_options {
                known.insert(product.clone());
            }
            s.units.push(OwnUnit {
                id: UnitId(entity.id.to_raw()),
                definition: def.name.clone(),
                position: Point2::new(entity.position.x, entity.position.z),
                health: own.health as f32,
                max_health: def.health,
                active: own.is_active(),
                role: role(def),
                range: def.weapons.iter().map(|w| w.range).fold(0.0, f32::max),
                speed: def.movement.max_speed,
            });
            s.own_kinematics.insert(
                UnitId(entity.id.to_raw()),
                OwnKinematics {
                    heading: own.heading,
                    realized_velocity: None,
                },
            );
            if own.is_active() && role(def)==UnitRole::Combat && def.flight.is_none()
                && world.combat_enabled() {
                s.own_ground_motion.insert(UnitId(entity.id.to_raw()),OwnGroundMotion {
                    // The public own World API has no drive-speed scalar.
                    // Even tick0 alone cannot certify fresh initialization
                    // (World.tick is mutable). A real correlated braking
                    // history must establish any narrower native bound.
                    drive_speed:None,
                    route_destination:world.planned_route(entity.id).first().map(|p|Point2::new(p.x,p.z)),
                    braking_only:own_braking_only(world,o,entity.id,own,def),
                });
            }
            // Only supplement an owned entity already disclosed by the legal
            // observation. This uses effective native fallback/override rules.
            s.own_sight_ranges.insert(
                UnitId(entity.id.to_raw()),
                world.entity_sensor_ranges(entity.id, own).0,
            );
            if let Some(class) = &def.strategic.movement_class {
                s.own_movement_classes
                    .insert(UnitId(entity.id.to_raw()), class.clone());
            }
        } else if entity.side < 2 && entity.side != o.side {
            if let Some(name) = &entity.definition {
                known.insert(name.clone());
            }
            s.contacts.push(Contact {
                id: UnitId(entity.id.to_raw()),
                position: Point2::new(entity.position.x, entity.position.z),
                identity: entity.definition.clone(),
                health_fraction: entity.health_fraction,
                visibility: match entity.visibility {
                    V::LineOfSight => Visibility::LineOfSight,
                    V::Radar => Visibility::Radar,
                    V::Sonar => Visibility::Sonar,
                    V::Ghost => Visibility::Ghost,
                    _ => Visibility::Remembered,
                },
                age_seconds: entity.age_seconds,
                position_error: entity.position_error,
            });
        }
    }
    for name in known {
        if let Some((_, d)) = world.catalog.get_by_name(&name) {
            if let Some(class) = &d.strategic.movement_class {
                s.known_movement_classes.insert(name.clone(), class.clone());
            }
            let mut projected = profile(d);
            if height_aware_catalog {
                projected.combat.aim_height = Some(d.movement.collision_mid_y());
                // Same opted-in catalogs only: every historical profile and fingerprint stays byte-identical.
                projected.combat.static_footprint = static_footprint(d);
            }
            s.profiles.insert(name, projected);
        }
    }
    s.units.sort_by_key(|u| u.id);
    s.contacts.sort_by_key(|c| c.id);
    s.validate()?;
    Ok(s)
}
fn own_braking_only(world:&minibar::World,o:&minibar::StrategyObservation,id:minibar::EntityId,
    own:&minibar::world::WorldEntity,definition:&minibar::UnitDef)->bool {
    if !world.planned_route(id).is_empty() || world.attack_order(id).is_some() {return false;}
    // Exclude every automatic acquisition candidate conservatively, without
    // reading an enemy entity/definition. Native target compatibility/neutral
    // filters can only remove candidates. Union nominal flying reach with the
    // ground envelope evaluated at the same public ground aim height used by
    // World::automatic_target_candidate.
    for contact in &o.entities {
        if contact.side>=2 || contact.side==o.side || !matches!(contact.visibility,
            minibar::ObservationVisibility::LineOfSight|minibar::ObservationVisibility::Radar|minibar::ObservationVisibility::Sonar) {continue;}
        let distance=(own.position.distance_squared(contact.position)).sqrt()-contact.position_error.max(0.);
        if !distance.is_finite() {return false;}
        for weapon in &definition.weapons {
            if weapon.manual_fire || weapon.range<=0. {continue;}
            let mount=weapon.firing_origin.map_or_else(||definition.movement.collision_mid_y(),|p|p[1]);
            let origin=world.map.ground_height(own.position.x,own.position.z)+mount;
            let aim=world.map.ground_height(contact.position.x,contact.position.z);
            let reach=minibar::range_envelope::horizontal_reach(weapon,origin,aim,minibar::range_envelope::TargetKind::Unit).max(weapon.range);
            if !reach.is_finite() || distance.max(0.)<=reach {return false;}
        }
    }
    true
}
/// Catalog footprint (cells) of a non-mobile building, exactly as disclosed; `None` (unknown) for a mobile unit or
/// a stated zero/out-of-range footprint. Never derived from the radius.
fn static_footprint(d: &minibar::UnitDef) -> Option<ach_core::static_footprint::StaticFootprint> {
    if d.strategic.is_mobile || !matches!(role(d), UnitRole::Structure | UnitRole::Factory) {
        return None;
    }
    ach_core::static_footprint::StaticFootprint::from_catalog_cells(
        u32::from(d.strategic.footprint[0]),
        u32::from(d.strategic.footprint[1]),
    )
}
/// Explicit opt-in public catalog geometry for profiles ALREADY disclosed by
/// the actor snapshot. Adds no identities/occupancy and infers no armedness or
/// readiness. Nominal/default observation projection remains byte-identical.
pub fn disclose_static_footprints(catalog:&minibar::WorldCatalog,snapshot:&mut ActorSnapshot)->Result<(),AdapterError> {
    snapshot.validate()?;
    if snapshot.profiles.len()>4096 {return Err(err("static footprint profile bound exceeded"));}
    let facts=snapshot.profiles.iter().map(|(name,profile)| {
        let (_,definition)=catalog.get_by_name(name).ok_or_else(||err("disclosed definition absent from current catalog"))?;
        if profile.name!=definition.name || profile.role!=role(definition) {return Err(err("disclosed definition identity/role differs from catalog"));}
        let footprint=(!definition.strategic.is_mobile&&definition.strategic.is_building).then(||
            ach_core::static_footprint::StaticFootprint::from_catalog_cells(
                u32::from(definition.strategic.footprint[0]),u32::from(definition.strategic.footprint[1]))).flatten();
        Ok((name.clone(),footprint))
    }).collect::<Result<Vec<_>,AdapterError>>()?;
    for (name,footprint) in facts {snapshot.profiles.get_mut(&name).expect("validated profile").combat.static_footprint=footprint;}
    Ok(())
}
pub fn role(d: &minibar::UnitDef) -> UnitRole {
    if d.strategic.is_factory {
        UnitRole::Factory
    } else if d.strategic.is_builder {
        UnitRole::Builder
    } else if !d.strategic.is_mobile && d.movement.max_speed <= 0.0 {
        UnitRole::Structure
    } else {
        UnitRole::Combat
    }
}
/// Launch-to-impact seconds of the unit's fastest damaging shot at its maximum
/// range. Hitscan, guided, speedless and unknown shots are 0 (never "slow");
/// an unguided high-trajectory shell uses its ballistic high arc.
pub fn shot_flight_seconds(d: &minibar::UnitDef) -> f32 {
    let flight = |w: &minibar::WeaponDef| -> f32 {
        if w.hitscan
            || w.tracks
            || !w.projectile_speed.is_finite()
            || w.projectile_speed <= 0.0
            || !w.range.is_finite()
            || w.range <= 0.0
        {
            return 0.0;
        }
        let (v, g, r) = (w.projectile_speed, w.projectile_gravity, w.range);
        if w.high_trajectory && g > 0.0 {
            let x = g * r / (v * v);
            if x < 1.0 {
                let angle = 0.5 * (std::f32::consts::PI - x.asin());
                return 2.0 * v * angle.sin() / g;
            }
        }
        r / v
    };
    d.weapons
        .iter()
        .filter(|w| w.damage > 0.0)
        .map(flight)
        .fold(None, |best: Option<f32>, t| {
            Some(best.map_or(t, |b| b.min(t)))
        })
        .unwrap_or(0.0)
}
pub fn profile(d: &minibar::UnitDef) -> UnitProfile {
    // Keep physical mount facts tied to the same strongest damaging primary.
    let primary = d
        .weapons
        .iter()
        .filter(|w| w.damage > 0.0)
        .max_by(|a, b| a.paper_dps().total_cmp(&b.paper_dps()));
    // Native WeaponDef exports weapon_type, projectile_gravity, hitscan,
    // tracks and enforced high_trajectory directly from the source catalog.
    let primary_ballistic = primary.is_some_and(|w| {
        w.weapon_type.eq_ignore_ascii_case("Cannon")
            && w.projectile_gravity > 0.0
            && !w.hitscan
            && !w.tracks
    });
    UnitProfile {
        name: d.name.clone(),
        health: d.health,
        cost: ResourceAmount::new(d.metal_cost as f64, d.energy_cost as f64),
        build_time: d.strategic.build_time as f64,
        build_power: d.strategic.build_speed as f64,
        speed: d.movement.max_speed,
        range: d.weapons.iter().map(|w| w.range).fold(0.0, f32::max),
        damage: d.weapons.iter().map(|w| w.damage).sum(),
        role: role(d),
        build_options: d.strategic.build_options.clone(),
        combat: CombatProfile {
            radius: d.movement.radius,
            nominal_dps: d.weapons.iter().map(|w| w.paper_dps()).sum(),
            // Native World catalog definitions do not morph; the entity handle
            // includes its generation. A mounted zero-damage weapon is NOT an
            // empty list (armour/status/impulse effects remain outside this fact).
            immutable_unarmed_static: !d.strategic.is_mobile
                && d.movement.max_speed == 0.
                && role(d) == UnitRole::Factory
                && d.weapons.is_empty(),
            // Native MiniBAR engine::emit_shot passes area_of_effect directly
            // as Impact::radius. It is already the exported radius, not diameter.
            splash_radius: d
                .weapons
                .iter()
                .map(|w| w.area_of_effect)
                .fold(0.0, f32::max),
            turn_rate_degrees: d.movement.turn_rate,
            reverse_speed: d.movement.reverse_speed,
            ground_movement: d.flight.is_none(),
            acceleration: d.movement.acceleration,
            braking: d.movement.braking,
            turn_in_place: d.movement.turn_in_place,
            turn_in_place_angle_limit: d.movement.turn_in_place_angle_limit,
            shot_flight_seconds: shot_flight_seconds(d),
            primary_ballistic,
            primary_high_trajectory: primary_ballistic
                && primary.is_some_and(|w| w.high_trajectory),
            // Use the strongest damaging mount; a restricted auxiliary weapon
            // must not classify an otherwise freely aiming primary weapon.
            front_limited: primary.is_some_and(|w| {
                !w.turret
                    || w.max_angle_difference.is_some_and(|a| a < 360.0)
                    || w.turret_yaw_limit_degrees.is_some_and(|a| a < 180.0)
            }),
            range_envelope: primary.and_then(|w| primary_range_envelope(w, d)),
            ..Default::default()
        },
    }
}

/// Legal height-aware reach facts for the strongest damaging mount, or `None`
/// when that mount uses the historical nominal range (so historical profiles,
/// recordings and fingerprints are unchanged). The values are Recoil's
/// per-weapon-type defaults resolved by MiniBAR; nothing here reads enemy state.
pub fn primary_range_envelope(
    w: &minibar::WeaponDef,
    d: &minibar::UnitDef,
) -> Option<range_envelope::PrimaryRangeEnvelope> {
    if w.range_model.is_nominal() || !w.range.is_finite() || w.range <= 0.0 {
        return None;
    }
    let ballistic = w.weapon_type.eq_ignore_ascii_case("Cannon")
        && !w.hitscan
        && w.projectile_speed.is_finite()
        && w.projectile_speed > 0.0
        && w.projectile_gravity.is_finite()
        && w.projectile_gravity > 0.0;
    Some(range_envelope::PrimaryRangeEnvelope {
        version: range_envelope::RANGE_ENVELOPE_VERSION,
        ballistic,
        nominal_range: w.range,
        // The engine measures from the catalog firing origin, else the collision mid-height.
        mount_height: w
            .firing_origin
            .map_or_else(|| d.movement.collision_mid_y(), |origin| origin[1]),
        height_mod: minibar::range_envelope::resolved_height_mod(w),
        cylinder_targeting: minibar::range_envelope::resolved_cylinder_targeting(w),
        projectile_speed: if ballistic { w.projectile_speed } else { 0.0 },
        projectile_gravity: if ballistic { w.projectile_gravity } else { 0.0 },
        height_boost_factor: w.height_boost_factor.unwrap_or(-1.0),
    })
}
