//! Cross-check of the `ach-core` copy of the height-aware reach math against
//! MiniBAR's authoritative `range_envelope` (ACH-1073 boundary), over a dense grid
//! of weapons, resolved overrides, heights and target kinds. This is the guard
//! against the two independent implementations drifting apart.
use ach_core::range_envelope::TargetKind as CoreKind;
use ach_minibar::{fixtures::synthetic_unit, profile};
use minibar::range_envelope::{self as native, RangeModel, TargetKind as NativeKind};

const WEAPON_TYPES: [&str; 4] = ["Cannon", "BeamLaser", "LaserCannon", "MissileLauncher"];
const RANGES: [f32; 4] = [60.0, 100.0, 350.0, 710.0];
const SPEEDS: [f32; 3] = [0.0, 150.0, 600.0];
const GRAVITIES: [f32; 4] = [0.0, 100.0, 130.0, 248.4];
const HEIGHT_MODS: [Option<f32>; 4] = [None, Some(0.0), Some(0.5), Some(1.0)];
const BOOSTS: [Option<f32>; 4] = [None, Some(-1.0), Some(0.5), Some(2.0)];
const CYLINDERS: [Option<f32>; 4] = [None, Some(0.5), Some(1.0), Some(200.0)];
const DELTAS: [f32; 10] = [
    -400.0, -150.0, -100.0, -40.0, -5.0, 0.0, 5.0, 40.0, 150.0, 400.0,
];

fn weapon(kind: &str, range: f32, speed: f32, gravity: f32, hitscan: bool) -> minibar::WeaponDef {
    minibar::WeaponDef {
        name: "w".into(),
        weapon_type: kind.into(),
        damage: 10.0,
        range,
        reload: 1.0,
        projectile_speed: speed,
        projectile_gravity: gravity,
        hitscan,
        range_model: RangeModel::Recoil,
        ..Default::default()
    }
}

fn unit_with(weapons: Vec<minibar::WeaponDef>) -> minibar::UnitDef {
    let mut unit = synthetic_unit("parity", 100.0);
    unit.weapons = weapons;
    unit
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-3 * (1.0 + a.abs().max(b.abs()))
}

#[test]
fn the_core_copy_matches_minibar_over_a_dense_grid() {
    let mut compared = 0_u32;
    for kind in WEAPON_TYPES {
        for range in RANGES {
            for speed in SPEEDS {
                for gravity in GRAVITIES {
                    for hitscan in [false, true] {
                        for height_mod in HEIGHT_MODS {
                            for boost in BOOSTS {
                                for cylinder in CYLINDERS {
                                    let mut w = weapon(kind, range, speed, gravity, hitscan);
                                    w.height_mod = height_mod;
                                    w.height_boost_factor = boost;
                                    w.cylinder_targeting = cylinder;
                                    let combat = profile(&unit_with(vec![w.clone()])).combat;
                                    let block = combat
                                        .range_envelope
                                        .expect("height-aware primary must project a block");
                                    assert!(
                                        block.valid(),
                                        "{kind} {range} {speed} {gravity} {block:?}"
                                    );
                                    for source_y in [0.0_f32, 50.0] {
                                        for delta in DELTAS {
                                            let target_y = source_y + delta;
                                            for (core_kind, native_kind) in [
                                                (CoreKind::Unit, NativeKind::Unit),
                                                (CoreKind::Position, NativeKind::Position),
                                            ] {
                                                let expected = native::horizontal_reach(
                                                    &w,
                                                    source_y,
                                                    target_y,
                                                    native_kind,
                                                );
                                                let actual = block.horizontal_reach(
                                                    source_y, target_y, core_kind,
                                                );
                                                assert!(
                                                    close(expected, actual),
                                                    "{kind} range {range} speed {speed} gravity {gravity} hitscan {hitscan} \
                                                     mod {height_mod:?} boost {boost:?} cyl {cylinder:?} \
                                                     {source_y}->{target_y} {native_kind:?}: native {expected} core {actual}"
                                                );
                                                compared += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(compared > 100_000, "grid unexpectedly small: {compared}");
}

#[test]
fn nominal_primaries_project_no_block_and_the_scalar_range_is_unchanged() {
    let mut w = weapon("Cannon", 350.0, 600.0, 130.0, false);
    w.range_model = RangeModel::Nominal;
    let p = profile(&unit_with(vec![w]));
    assert_eq!(p.combat.range_envelope, None);
    assert_eq!(p.range, 350.0);
    assert!(
        serde_json::to_value(p.combat)
            .unwrap()
            .get("range_envelope")
            .is_none()
    );
}

#[test]
fn only_the_strongest_damaging_mount_decides_the_block() {
    let mut strong_nominal = weapon("Cannon", 400.0, 600.0, 130.0, false);
    strong_nominal.range_model = RangeModel::Nominal;
    strong_nominal.damage = 500.0;
    let weak_height_aware = weapon("BeamLaser", 200.0, 0.0, 0.0, true);
    assert_eq!(
        profile(&unit_with(vec![
            strong_nominal.clone(),
            weak_height_aware.clone()
        ]))
        .combat
        .range_envelope,
        None
    );

    let mut strong_height_aware = weapon("Cannon", 400.0, 600.0, 130.0, false);
    strong_height_aware.damage = 500.0;
    let mut weak_nominal = weapon("BeamLaser", 200.0, 0.0, 0.0, true);
    weak_nominal.range_model = RangeModel::Nominal;
    let block = profile(&unit_with(vec![weak_nominal, strong_height_aware]))
        .combat
        .range_envelope
        .expect("the strongest mount is height-aware");
    assert!(block.ballistic);
    assert_eq!(block.nominal_range, 400.0);
}

#[test]
fn type_defaults_are_resolved_by_minibar_not_guessed_by_ach() {
    let cannon = profile(&unit_with(vec![weapon(
        "Cannon", 100.0, 150.0, 100.0, false,
    )]))
    .combat
    .range_envelope
    .unwrap();
    assert_eq!(cannon.height_mod, 0.8);
    let beam = profile(&unit_with(vec![weapon("BeamLaser", 200.0, 0.0, 0.0, true)]))
        .combat
        .range_envelope
        .unwrap();
    assert_eq!(beam.height_mod, 1.0);
    assert!(!beam.ballistic);
    let missile = profile(&unit_with(vec![weapon(
        "MissileLauncher",
        300.0,
        400.0,
        0.0,
        false,
    )]))
    .combat
    .range_envelope
    .unwrap();
    assert_eq!(missile.height_mod, 0.2);
    // A supplied override wins over the type default.
    let mut overridden = weapon("Cannon", 100.0, 150.0, 100.0, false);
    overridden.height_mod = Some(0.3);
    assert_eq!(
        profile(&unit_with(vec![overridden]))
            .combat
            .range_envelope
            .unwrap()
            .height_mod,
        0.3
    );
}

#[test]
fn the_mount_height_is_the_firing_origin_else_the_collision_mid_height() {
    let mut with_origin = weapon("Cannon", 100.0, 150.0, 100.0, false);
    with_origin.firing_origin = Some([0.0, 19.5, 0.0]);
    let unit = unit_with(vec![with_origin]);
    assert_eq!(
        profile(&unit).combat.range_envelope.unwrap().mount_height,
        19.5
    );
    let mut without_origin = weapon("Cannon", 100.0, 150.0, 100.0, false);
    without_origin.firing_origin = None;
    let unit = unit_with(vec![without_origin]);
    assert_eq!(
        profile(&unit).combat.range_envelope.unwrap().mount_height,
        unit.movement.collision_mid_y()
    );
}

#[test]
fn a_gravity_free_cannon_projects_a_spherical_block() {
    let block = profile(&unit_with(vec![weapon("Cannon", 100.0, 150.0, 0.0, false)]))
        .combat
        .range_envelope
        .unwrap();
    assert!(!block.ballistic);
    assert_eq!(block.projectile_gravity, 0.0);
    assert!(block.valid());
}
