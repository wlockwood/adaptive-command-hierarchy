//! Ground-area coverage from owned sensors and immutable public terrain only.
//! This certifies observed samples, never absence of cloaked/hidden blockers;
//! native placement remains final authority after any admitted build attempt.
use ach_core::*;
use minibar::{CompiledMap, Vec2, WorldCatalog, sensors::SensorUnit};

/// Check the source build-square lattice, including edges, of a bounded plot.
/// Missing effective own sight is unknown. Radar never contributes coverage.
pub fn footprint_in_ground_los(
    snapshot: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    center: Point2,
    half_extent: f32,
) -> Result<bool, CoreError> {
    Ok(footprint_ground_los_witness(snapshot, map, catalog, center, half_extent)?.is_some())
}

/// Return the owned sensor that covers the source plot samples. A single
/// disclosed witness avoids attributing combined or merely radar coverage to it.
pub fn footprint_ground_los_witness(
    snapshot: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    center: Point2,
    half_extent: f32,
) -> Result<Option<UnitId>, CoreError> {
    snapshot.validate()?;
    if !center.finite()
        || !half_extent.is_finite()
        || !(0. ..=128.).contains(&half_extent)
        || snapshot.map_size != Point2::new(map.width, map.depth)
        || center.x - half_extent < 0.
        || center.z - half_extent < 0.
        || center.x + half_extent > map.width
        || center.z + half_extent > map.depth
    {
        return Err(CoreError::InvalidInput);
    }
    let observers = snapshot
        .units
        .iter()
        .filter(|u| u.active && u.health > 0.)
        .filter_map(|u| {
            let sight = *snapshot.own_sight_ranges.get(&u.id)?;
            if sight <= 0. {
                return None;
            }
            let (_, def) = catalog.get_by_name(&u.definition)?;
            let mut sensor = SensorUnit::from_definition(
                u.id.0,
                snapshot.side,
                Vec2::new(u.position.x, u.position.z),
                map.ground_height(u.position.x, u.position.z) - map.water_level,
                def,
            );
            sensor.sight = sight;
            Some(sensor)
        })
        .collect::<Vec<_>>();
    if observers.is_empty() {
        return Ok(None);
    }
    let divisions = ((half_extent * 2. / 8.).ceil() as u32).max(1);
    for observer in &observers {
        let mut all_covered = true;
        'points: for x in 0..=divisions {
            for z in 0..=divisions {
                let point = Vec2::new(
                    center.x - half_extent + 2. * half_extent * x as f32 / divisions as f32,
                    center.z - half_extent + 2. * half_extent * z as f32 / divisions as f32,
                );
                let ground = map.ground_height(point.x, point.z) - map.water_level;
                if ground <= 0. {
                    return Ok(None);
                } // ground LOS alone cannot certify submerged occupancy.
                let covered = {
                    let mut target = *observer;
                    target.position = point;
                    target.ground_height = ground;
                    target.use_air_los = false;
                    minibar::sensors::visual_coverage(
                        observer,
                        &target,
                        &|from, from_y, to, to_y| {
                            let delta = to - from;
                            let distance = delta.length();
                            if distance <= f32::EPSILON {
                                return true;
                            }
                            // Match native filtered ground-sensor sampling, not a weapon ray.
                            let spacing =
                                (map.heights.step_x.min(map.heights.step_z) * 0.5).max(0.5);
                            let steps = (distance / spacing).ceil().max(1.) as u32;
                            (1..steps).all(|step| {
                                let along = step as f32 / steps as f32;
                                let p = from + delta * along;
                                let y = from_y + map.water_level + (to_y - from_y) * along;
                                map.ground_height(p.x, p.z) < y - 1e-4
                            })
                        },
                    )
                };
                if !covered {
                    all_covered = false;
                    break 'points;
                }
            }
        }
        if all_covered {
            return Ok(Some(UnitId(observer.key)));
        }
    }
    Ok(None)
}
