//! Pure risk facts from public source definitions and legal actor observations.
use ach_core::*;
use ach_minibar::{fixtures, opening::*};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::sync::Arc;

fn fixture() -> (ActorSnapshot, Arc<CompiledMap>, Arc<WorldCatalog>) {
    let json = serde_json::json!({"map_name":"risk facts","map_size":[2048,2048],"water_level":-10,"terrain":{"heights":vec![vec![0.;33];33],"movement_classes":{"BOT":vec![vec![true;32];32]}},"metal_spots":[],"geothermal_spots":[]});
    let map = Arc::new(
        CompiledMap::compile(
            MapSource::from_hello_json(&json.to_string(), Default::default()).unwrap(),
        )
        .unwrap(),
    );
    let unit = |name: &str, damage: f32, range: f32| {
        let mut d = fixtures::synthetic_unit(name, range);
        d.health = 1000.;
        d.strategic.target_categories = vec!["LAND".into(), "SURFACE".into()];
        d.strategic.flanking.mode = 0;
        d.weapons[0].damage = damage;
        d.weapons[0].reload = 1.;
        d.weapons[0].hitscan = true;
        d.weapons[0].firing_origin = Some([0., 30., 0.]);
        d
    };
    let mut builder = unit("builder", 100., 400.);
    builder.strategic.is_builder = true;
    builder.strategic.armor_class = "builder".into();
    let mut project = unit("project", 0., 0.);
    project.weapons.clear();
    project.strategic.is_mobile = false;
    project.strategic.is_building = true;
    project.strategic.footprint = [4, 4];
    project.strategic.armor_class = "building".into();
    project.movement.max_speed = 0.;
    let mut scout = unit("scout", 10., 180.);
    scout.health = 100.;
    let tank = unit("tank", 100., 500.);
    let mut tower = unit("tower", 200., 600.);
    tower.strategic.is_mobile = false;
    tower.strategic.is_building = true;
    tower.strategic.footprint = [2, 2];
    tower.movement.max_speed = 0.;
    let mut wall = project.clone();
    wall.name = "wall".into();
    wall.movement.height = 300.;
    let catalog =
        Arc::new(WorldCatalog::new(vec![builder, project, scout, tank, tower, wall]).unwrap());
    let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(2048., 2048.));
    s.resources = ResourceAmount::new(1000., 1000.);
    own(&mut s, &catalog, 1, "builder", Point2::new(800., 1000.));
    own(&mut s, &catalog, 2, "tower", Point2::new(750., 900.));
    (s, map, catalog)
}
fn own(s: &mut ActorSnapshot, c: &WorldCatalog, id: u64, name: &str, position: Point2) {
    let d = c.get_by_name(name).unwrap().1;
    s.units.push(OwnUnit {
        id: UnitId(id),
        definition: name.into(),
        position,
        health: d.health,
        max_health: d.health,
        active: true,
        role: if name == "builder" {
            UnitRole::Builder
        } else {
            UnitRole::Structure
        },
        range: d.weapons.iter().map(|w| w.range).fold(0., f32::max),
        speed: d.movement.max_speed,
    });
    s.own_kinematics.insert(
        UnitId(id),
        OwnKinematics {
            heading: 0.,
            realized_velocity: None,
        },
    );
}
fn contact(name: Option<&str>) -> Contact {
    Contact {
        id: UnitId(90),
        position: Point2::new(1000., 1000.),
        identity: name.map(str::to_owned),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    }
}
fn observe(
    s: &ActorSnapshot,
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
) -> ConstructionRiskObservation {
    ConstructionRiskObserver::new(map, catalog)
        .observe(s, UnitId(1), "project", Point2::new(840., 1000.))
        .unwrap()
}

#[test]
fn known_scout_is_source_priced_anonymous_is_finite_and_disables_cover() {
    let (mut s, map, catalog) = fixture();
    s.contacts.push(contact(Some("scout")));
    let known = observe(&s, map.clone(), catalog.clone());
    assert!(matches!(known.threats[0],RiskThreat::Known{dps,..} if (dps-10.).abs()<1e-6));
    assert!(known.self_dps > 0.);
    assert!(!known.cover.is_empty());
    assert_eq!(known.threat_salvo_bounds.len(), known.threats.len());
    assert_eq!(known.threat_salvo_bounds[0], 10.);
    s.contacts[0].identity = None;
    s.contacts[0].visibility = Visibility::Radar;
    let unknown = observe(&s, map, catalog);
    assert!(matches!(unknown.threats[0], RiskThreat::Anonymous { .. }));
    assert_eq!(unknown.self_dps, 0.);
    assert!(unknown.cover.is_empty());
    assert!(
        unknown.anonymous_range_bound.is_finite()
            && unknown.anonymous_worst_dps_bound >= 100.
            && unknown.anonymous_health_bound >= 1000.
            && unknown.anonymous_salvo_bound >= 100.
    );
}

#[test]
fn ghosts_and_remembered_contacts_create_no_pressure() {
    let (mut s, map, catalog) = fixture();
    for (i, v) in [Visibility::Ghost, Visibility::Remembered]
        .into_iter()
        .enumerate()
    {
        let mut c = contact(Some("tank"));
        c.id = UnitId(90 + i as u64);
        c.visibility = v;
        s.contacts.push(c);
    }
    let facts = observe(&s, map, catalog);
    assert!(facts.threats.is_empty());
    assert!(facts.cover.is_empty());
    assert_eq!(facts.self_dps, 0.);
}

#[test]
fn aa_manual_stockpile_finite_slew_and_unfunded_weapons_do_not_gain_cover_credit() {
    for mode in ["aa", "manual", "stockpile", "finite_slew", "unfunded"] {
        let (mut s, map, catalog) = fixture();
        let mut definitions = catalog.definitions().to_vec();
        let tower = definitions.iter_mut().find(|d| d.name == "tower").unwrap();
        match mode {
            "aa" => tower.weapons[0].only_target_categories = vec!["AIR".into()],
            "manual" => tower.weapons[0].manual_fire = true,
            "stockpile" => {
                tower.weapons[0].stockpile = true;
                tower.weapons[0].stockpile_time = 1.;
            }
            "finite_slew" => tower.weapons[0].turret_yaw_speed = Some(100.),
            _ => {
                tower.weapons[0].energy_cost = 2000.;
            }
        }
        s.contacts.push(contact(Some("scout")));
        let facts = observe(&s, map, Arc::new(WorldCatalog::new(definitions).unwrap()));
        assert!(facts.cover.is_empty(), "mode={mode}");
    }
}

#[test]
fn actual_heading_and_static_fire_obstruction_gate_expected_support() {
    let (mut s, map, catalog) = fixture();
    let mut definitions = catalog.definitions().to_vec();
    let tower = definitions.iter_mut().find(|d| d.name == "tower").unwrap();
    tower.weapons[0].max_angle_difference = Some(60.);
    tower.weapons[0].turret_yaw_limit_degrees = Some(30.);
    let catalog = Arc::new(WorldCatalog::new(definitions).unwrap());
    s.contacts.push(contact(Some("scout")));
    s.own_kinematics.get_mut(&UnitId(2)).unwrap().heading = std::f32::consts::PI;
    assert!(observe(&s, map.clone(), catalog.clone()).cover.is_empty());
    s.own_kinematics.get_mut(&UnitId(2)).unwrap().heading = 0.;
    assert!(!observe(&s, map.clone(), catalog.clone()).cover.is_empty());
    own(&mut s, &catalog, 3, "wall", Point2::new(875., 950.));
    assert!(observe(&s, map, catalog).cover.is_empty());
}

#[test]
fn long_reload_salvo_and_receiving_armour_flanking_are_preserved() {
    let (mut s, map, catalog) = fixture();
    let mut definitions = catalog.definitions().to_vec();
    let scout = definitions.iter_mut().find(|d| d.name == "scout").unwrap();
    scout.weapons[0].damage = 500.;
    scout.weapons[0].reload = 100.;
    scout.weapons[0]
        .damage_by_armor
        .insert("building".into(), 1000.);
    definitions
        .iter_mut()
        .find(|d| d.name == "project")
        .unwrap()
        .strategic
        .flanking
        .max_damage = 2.;
    definitions
        .iter_mut()
        .find(|d| d.name == "project")
        .unwrap()
        .strategic
        .flanking
        .mode = 1;
    s.contacts.push(contact(Some("scout")));
    let facts = observe(&s, map, Arc::new(WorldCatalog::new(definitions).unwrap()));
    assert!(matches!(facts.threats[0],RiskThreat::Known{dps,..} if (dps-20.).abs()<1e-6));
    assert_eq!(facts.threat_salvo_bounds[0], 2000.);
}

#[test]
fn invalid_and_over_capacity_actor_inputs_fail_closed() {
    let (mut s, map, catalog) = fixture();
    let observer = ConstructionRiskObserver::new(map, catalog);
    assert!(
        observer
            .observe(&s, UnitId(1), "project", Point2::new(f32::NAN, 1.))
            .is_err()
    );
    for id in 100..229 {
        let mut c = contact(None);
        c.id = UnitId(id);
        s.contacts.push(c);
    }
    assert!(
        observer
            .observe(&s, UnitId(1), "project", Point2::new(840., 1000.))
            .is_err()
    );
}

#[test]
fn aa_and_manual_incoming_guns_do_not_inflate_ground_pressure_or_closed_catalog_bounds() {
    let (mut s, map, catalog) = fixture();
    let mut definitions = catalog.definitions().to_vec();
    let tank = definitions.iter_mut().find(|d| d.name == "tank").unwrap();
    tank.weapons[0].only_target_categories = vec!["AIR".into()];
    tank.weapons[0].damage = 10000.;
    tank.weapons[0].range = 5000.;
    let scout = definitions.iter_mut().find(|d| d.name == "scout").unwrap();
    scout.weapons[0].manual_fire = true;
    scout.weapons[0].damage = 20000.;
    scout.weapons[0].range = 8000.;
    s.contacts.push(contact(Some("tank")));
    let mut manual = contact(Some("scout"));
    manual.id = UnitId(91);
    s.contacts.push(manual);
    let facts = observe(&s, map, Arc::new(WorldCatalog::new(definitions).unwrap()));
    assert!(facts.threats.is_empty());
    assert!(facts.anonymous_worst_dps_bound <= 200.);
    assert!(facts.anonymous_range_bound <= 600.);
}
