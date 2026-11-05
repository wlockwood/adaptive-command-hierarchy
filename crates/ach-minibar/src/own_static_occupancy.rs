//! Own footprint disclosure only; foreign occupancy contributions never enter output.
use crate::*;
use ach_core::*;
use std::collections::BTreeMap;
const MAX_CELL_QUERIES: usize = 65536;
/// No World construction; only owned source identities and their native cell records.
pub fn project(
    catalog: &minibar::WorldCatalog,
    grid: &minibar::OccupancyGrid,
    s: &ActorSnapshot,
) -> Result<BTreeMap<UnitId, OwnStaticOccupancy>, AdapterError> {
    s.validate()?;
    let mut out = BTreeMap::new();
    let mut queried = 0usize;
    let size = grid.cell_size();
    if size != 16. || grid.width() < s.map_size.x || grid.depth() < s.map_size.z {
        return Err(err("unsupported own occupancy grid"));
    }
    for u in s.units.iter().filter(|u| {
        u.health > 0.
            && u.speed == 0.
            && matches!(
                u.role,
                UnitRole::Structure | UnitRole::Factory | UnitRole::Builder
            )
    }) {
        let (_, d) = catalog
            .get_by_name(&u.definition)
            .ok_or_else(|| err("owned occupancy definition missing"))?;
        if d.strategic.is_mobile || !d.strategic.is_building {
            continue;
        }
        let Some(fp) = static_footprint::StaticFootprint::from_catalog_cells(
            d.strategic.footprint[0].into(),
            d.strategic.footprint[1].into(),
        ) else {
            continue;
        };
        let occupant = minibar::OccupantId(u.id.0);
        if grid.occupant_owner(occupant) != Some(s.side) {
            continue;
        }
        let half = f32::from(fp.cells_x.max(fp.cells_z)) * 8. + size;
        let lo_x = ((u.position.x - half).max(0.) / size).floor() as u32;
        let lo_z = ((u.position.z - half).max(0.) / size).floor() as u32;
        let hi_x = (((u.position.x + half) / size).floor() as u32).min(grid.cols() - 1);
        let hi_z = (((u.position.z + half) / size).floor() as u32).min(grid.rows() - 1);
        let count = (hi_x - lo_x + 1) as usize * (hi_z - lo_z + 1) as usize;
        if count > MAX_CELL_QUERIES.saturating_sub(queried) {
            return Err(err(
                "own occupancy query bound exceeded; no partial disclosure",
            ));
        }
        queried += count;
        let mut cells = vec![];
        for row in lo_z..=hi_z {
            for col in lo_x..=hi_x {
                if grid.cell(col, row).is_some_and(|c| {
                    c.contributions
                        .iter()
                        .any(|c| c.occupant_id == occupant && c.layers.blocks_movement)
                }) {
                    cells.push((col, row));
                }
            }
        }
        if cells.is_empty() {
            continue;
        }
        // A touching scan boundary cannot certify complete own occupancy.
        if cells.iter().any(|(x, z)| {
            (*x == lo_x && lo_x > 0)
                || (*z == lo_z && lo_z > 0)
                || (*x == hi_x && hi_x + 1 < grid.cols())
                || (*z == hi_z && hi_z + 1 < grid.rows())
        }) {
            continue;
        }
        let min = Point2::new(
            cells.iter().map(|c| c.0).min().unwrap() as f32 * size,
            cells.iter().map(|c| c.1).min().unwrap() as f32 * size,
        );
        let max = Point2::new(
            (cells.iter().map(|c| c.0).max().unwrap() + 1) as f32 * size,
            (cells.iter().map(|c| c.1).max().unwrap() + 1) as f32 * size,
        );
        let fact = OwnStaticOccupancy {
            definition: u.definition.clone(),
            reported_center: u.position,
            min,
            max,
        };
        if fact.valid_for(s, u.id) {
            out.insert(u.id, fact);
        }
    }
    Ok(out)
}

/// Public native routing geometry only. Never examines a cell contribution.
pub fn route_grid(
    grid: &minibar::OccupancyGrid,
    s: &ActorSnapshot,
) -> Result<OwnRouteGrid, AdapterError> {
    let fact = OwnRouteGrid {
        cell_size: grid.cell_size(),
        cols: grid.cols(),
        rows: grid.rows(),
    };
    if !fact.valid_for(s.map_size) {
        return Err(err("native routing grid extent differs from public map"));
    }
    Ok(fact)
}

/// Supplement only already disclosed owned ground actors through the native
/// own-scoped facts API. Never obtains an enemy or a private drive scalar.
pub fn ground_updates(
    world: &minibar::World,
    s: &ActorSnapshot,
) -> Result<BTreeMap<UnitId, OwnGroundUpdate>, AdapterError> {
    if s.tick.0 != world.tick {
        return Err(err("native ground status frame mismatch"));
    }
    let mut out = BTreeMap::new();
    for u in &s.units {
        if !s
            .profiles
            .get(&u.definition)
            .is_some_and(|p| p.combat.ground_movement)
        {
            continue;
        }
        let Some(f) = world.own_weapon_facts(s.side, minibar::EntityId::from_raw(u.id.0)) else {
            continue;
        };
        let fact = OwnGroundUpdate {
            observed_at: Tick(f.tick),
            combat_time: f.combat_time,
            definition: f.definition,
            alive: f.alive,
            active: f.active,
            enabled: f.enabled,
            powered: f.powered,
            building: f.building,
            stunned: f.stunned,
        };
        if fact.valid_for(s, u.id) {
            out.insert(u.id, fact);
        }
    }
    Ok(out)
}
