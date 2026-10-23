use crate::*;
use ach_core::*;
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
            // Only supplement an owned entity already disclosed by the legal
            // observation. This uses effective native fallback/override rules.
            s.own_sight_ranges.insert(
                UnitId(entity.id.to_raw()),
                world.entity_sensor_ranges(entity.id, own).0,
            );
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
            s.profiles.insert(name, profile(d));
        }
    }
    s.units.sort_by_key(|u| u.id);
    s.contacts.sort_by_key(|c| c.id);
    s.validate()?;
    Ok(s)
}
pub fn role(d: &minibar::UnitDef) -> UnitRole {
    if d.strategic.is_factory {
        UnitRole::Factory
    } else if d.strategic.is_builder {
        UnitRole::Builder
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
            // Use the strongest damaging mount; a restricted auxiliary weapon
            // must not classify an otherwise freely aiming primary weapon.
            front_limited: d
                .weapons
                .iter()
                .filter(|w| w.damage > 0.0)
                .max_by(|a, b| a.paper_dps().total_cmp(&b.paper_dps()))
                .is_some_and(|w| {
                    !w.turret
                        || w.max_angle_difference.is_some_and(|a| a < 360.0)
                        || w.turret_yaw_limit_degrees.is_some_and(|a| a < 180.0)
                }),
        },
    }
}
