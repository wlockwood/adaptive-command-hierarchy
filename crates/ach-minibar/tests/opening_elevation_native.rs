//! Controlled supplied-unit weapon probe, not a commander opening or proof of
//! artillery affordability. Only the stepping test spends one registered call.
use ach_core::{UnitId, Visibility};
use ach_minibar::actor_snapshot;
use minibar::economy::Resources;
use minibar::occupancy::{CellLayers, OccupancyGrid, OccupantId};
use minibar::placement::{PlacementRequest, execute_placement, validate_placement};
use minibar::range_envelope::{RangeModel, TargetKind, horizontal_reach};
use minibar::{
    BuildFacing, CompiledMap, MapSource, ObservationPolicy, ScalarGridSource, Vec2, World,
    WorldCatalog, WorldConfig, WorldEvent,
};
use std::{path::Path, sync::Arc};

const GUARD: Vec2 = Vec2::new(640.0, 512.0);
const RADAR: Vec2 = Vec2::new(592.0, 640.0);
const TARGET: Vec2 = Vec2::new(2080.0, 512.0);
const SHELF: f32 = 400.0;
const HORIZON: u64 = 900;

struct Probe {
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
    distance: f32,
    nominal: f32,
    reach: f32,
    muzzle_y: f32,
    target_y: f32,
}

fn geometry() -> Probe {
    let inputs =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/terrain-inputs");
    let loaded = minibar::catalog::load_catalog(&inputs.join("catalog.json"))
        .expect("source-derived elevation catalog");
    let catalog = Arc::new(WorldCatalog::new(loaded.units.into_values().collect()).unwrap());
    let mut source = MapSource::from_json(
        &std::fs::read_to_string(inputs.join("flat-map.json")).unwrap(),
        Default::default(),
    )
    .unwrap()
    .0;
    assert_eq!((source.width, source.depth), (4096.0, 4096.0));
    assert!(
        source.static_blockers.is_empty(),
        "fixed probe must not inherit extra obstacles"
    );
    source.map_name = "ACH declared supplied armguard downhill mechanic probe".into();
    source.content_hash =
        "synthetic:ach-supplied-guard-elevation-v1:shelf400-edge704-grid32".into();
    // Canonical row-major public geometry: broad high shelf, then a short
    // downhill ramp strictly east of the whole guard footprint. The edge is
    // also clear of the lower straight segment, a conservative launch check.
    let size = 129;
    source.heights = ScalarGridSource {
        cols: size,
        rows: size,
        origin_x: 0.0,
        origin_z: 0.0,
        step_x: 32.0,
        step_z: 32.0,
        values: (0..size)
            .flat_map(|_| (0..size).map(|x| if x * 32 <= 704 { SHELF } else { 0.0 }))
            .collect(),
    };
    source.water_level = -10.0;
    let map = Arc::new(CompiledMap::compile(source).unwrap());
    let (_, guard) = catalog.get_by_name("armguard").unwrap();
    let (_, radar) = catalog.get_by_name("armrad").unwrap();
    let (_, target) = catalog.get_by_name("armlab").unwrap();
    assert_eq!(
        guard.weapons.len(),
        1,
        "probe binds the source low-mode primary, not a synthesized mount"
    );
    let weapon = &guard.weapons[0];
    assert_eq!(weapon.range_model, RangeModel::Recoil);
    assert!(
        weapon.weapon_type.eq_ignore_ascii_case("Cannon")
            && !weapon.high_trajectory
            && !weapon.manual_fire
    );
    assert!(weapon.projectile_speed > 0.0 && weapon.projectile_gravity > 0.0);
    let origin = weapon
        .firing_origin
        .unwrap_or([0.0, guard.movement.collision_mid_y(), 0.0]);
    // East-facing means forward +X and right +Z, matching the native convention.
    let muzzle = GUARD + Vec2::new(origin[2], origin[0]);
    let muzzle_y = map.ground_height(GUARD.x, GUARD.z) + origin[1];
    let target_y = map.ground_height(TARGET.x, TARGET.z) + target.movement.collision_mid_y();
    let distance = muzzle.distance(TARGET);
    let reach = horizontal_reach(weapon, muzzle_y, target_y, TargetKind::Unit);
    assert!(
        distance > weapon.range + 32.0,
        "probe must exceed actual source nominal range"
    );
    assert!(
        distance < reach - 32.0,
        "fixed probe needs a disclosed uncertainty margin inside the downhill envelope"
    );
    let mut nominal = weapon.clone();
    nominal.range_model = RangeModel::Nominal;
    assert!(distance > horizontal_reach(&nominal, muzzle_y, target_y, TargetKind::Unit));
    let delta = TARGET - muzzle;
    let axis = weapon.main_direction.unwrap_or([0.0, 0.0, 1.0]);
    if let Some(angle) = weapon.max_angle_difference {
        let length = (delta.length_squared() + (target_y - muzzle_y).powi(2)).sqrt();
        let axis_length = (axis[0].powi(2) + axis[1].powi(2) + axis[2].powi(2)).sqrt();
        assert!(
            (delta.x * axis[2] + (target_y - muzzle_y) * axis[1] + delta.z * axis[0])
                / (length * axis_length)
                > (angle.to_radians() * 0.5).cos(),
            "downhill target must fit actual source mount cone"
        );
    }
    assert!(
        map.to_tactical_terrain("bot2", 16.0)
            .unwrap()
            .has_line_of_sight_3d(muzzle, muzzle_y, TARGET, target_y, 0.0),
        "public shelf must not obstruct the launch chord"
    );
    let radar_distance = RADAR.distance(TARGET);
    assert!(radar.strategic.radar_radius.unwrap() > radar_distance + 64.0);
    assert!(guard.strategic.sight_distance.unwrap() < GUARD.distance(TARGET));
    assert!(
        radar.strategic.sight_distance.unwrap() < radar_distance,
        "target should be radar-only, not supplied LOS"
    );
    assert!(
        target.health >= 2900.0 && target.weapons.is_empty(),
        "real source factory is a substantial nonfiring target"
    );
    let mut known = OccupancyGrid::new(map.width, map.depth, 16.0).unwrap();
    for (index, (definition, position, facing)) in [
        (guard, GUARD, BuildFacing::East),
        (radar, RADAR, BuildFacing::East),
        (target, TARGET, BuildFacing::West),
    ]
    .into_iter()
    .enumerate()
    {
        let request = PlacementRequest::from_unit_def(
            OccupantId(index as u64 + 1),
            definition,
            position,
            facing,
        );
        let resolution = validate_placement(
            &map,
            &known,
            &request,
            CellLayers::building(definition.movement.collision_height()),
        )
        .expect("declared supplied footprint must pass source slope/water/bounds/occupancy");
        assert_eq!(resolution.snapped_position, position);
        assert!(execute_placement(&mut known, &resolution));
    }
    let nominal = weapon.range;
    Probe {
        map,
        catalog,
        distance,
        nominal,
        reach,
        muzzle_y,
        target_y,
    }
}

#[test]
fn pure_source_elevation_probe_geometry_is_legal_and_beyond_nominal() {
    let probe = geometry();
    println!(
        "fixed supplied probe: distance={} nominal={} downhill_reach={} muzzle_y={} target_y={}; no World or native episode",
        probe.distance, probe.nominal, probe.reach, probe.muzzle_y, probe.target_y
    );
}

#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn source_low_mode_guard_automatically_fires_and_damages_beyond_nominal_via_real_radar() {
    ach_minibar::opening::register_native_call("B","supplied-source-armguard-downhill-radar-launch-and-damage",HORIZON,
        "declared supplied armguard explicitly enabled/powered, actual source armrad radar-only contact and source armlab target at fixed 1440 horizontal distance; require automatic native launch and positive target damage beyond nominal using elevation model; not opening activation or affordability proof").unwrap();
    let probe = geometry();
    let config = WorldConfig {
        base_income: Resources::ZERO,
        observation_policy: ObservationPolicy::Filtered {
            line_of_sight_range: 0.0,
            radar_range: 0.0,
            radar_position_resolution: 32.0,
            remember_last_seen: true,
        },
        ..Default::default()
    };
    let mut world = World::new(probe.map, probe.catalog, config).unwrap();
    let guard = world
        .spawn_active(
            0,
            world.catalog.id("armguard").unwrap(),
            GUARD,
            BuildFacing::East,
        )
        .unwrap();
    // Explicit supplied-state exception: activatewhenbuilt=false/onoffable=false
    // in this source export would disable native automatic fire. Do not change
    // source stats or claim that normal commander construction solved this gate.
    {
        let supplied = world.entities.get_mut(guard).unwrap();
        supplied.enabled = true;
        supplied.powered = true;
    }
    world
        .spawn_active(
            0,
            world.catalog.id("armrad").unwrap(),
            RADAR,
            BuildFacing::East,
        )
        .unwrap();
    let target = world
        .spawn_active(
            1,
            world.catalog.id("armlab").unwrap(),
            TARGET,
            BuildFacing::West,
        )
        .unwrap();
    world.enable_combat(1118, "bot2", 16.0).unwrap();
    let first = actor_snapshot(&world, 0).unwrap();
    assert!(
        first
            .contacts
            .iter()
            .any(|c| c.id == UnitId(target.to_raw()) && c.visibility == Visibility::Radar),
        "real source radar must supply the legal target contact"
    );
    let mut launches = 0;
    let mut damage = 0.0;
    let mut radar_seen = false;
    for _ in 0..HORIZON {
        world.step();
        launches = launches.max(
            world
                .weapon_shot_sequences(guard)
                .unwrap_or_default()
                .into_iter()
                .sum::<u64>(),
        );
        radar_seen |= actor_snapshot(&world, 0)
            .unwrap()
            .contacts
            .iter()
            .any(|c| c.id == UnitId(target.to_raw()) && c.visibility == Visibility::Radar);
        for event in &world.events {
            if let WorldEvent::CombatDamage { entity, amount, .. } = event {
                if *entity == target {
                    damage += *amount;
                }
            }
        }
    }
    assert!(radar_seen);
    assert!(
        launches > 0,
        "no automatic source cannon launch: distance={} nominal={} reach={}",
        probe.distance,
        probe.nominal,
        probe.reach
    );
    assert!(
        damage > 0.0,
        "native cannon launched but inflicted no damage on the source factory within registered horizon"
    );
    assert!(
        world.action_decisions.is_empty(),
        "probe must not inject Attack/ground-target/SetFireTarget orders"
    );
    println!(
        "supplied low-mode source probe: ticks={} distance={} nominal={} reach={} launches={} actual_target_damage={}; activation exception only, no economy/affordability claim",
        world.tick, probe.distance, probe.nominal, probe.reach, launches, damage
    );
}
