//! ACH-1125 pure checks: idle reasons, the local bound for unidentified echoes,
//! the trip budget and the opt-in config. Never creates or steps a World.
use ach_core::{terrain::*, *};
use ach_minibar::{fixtures, opening::*};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::{collections::BTreeSet, sync::Arc};

fn fixture() -> (ActorSnapshot, CompiledMap, WorldCatalog, BuilderWorkEconomy) {
    let passable: Vec<_> = (0..32).map(|_| vec![true; 32]).collect();
    let json = serde_json::json!({"map_name":"scheduling fixture","map_size":[1024,1024],"water_level":-10,
        "terrain":{"heights":vec![vec![0.;17];17],"movement_classes":{"BOT":passable}},"metal_spots":[],"geothermal_spots":[]});
    let map = CompiledMap::compile(
        MapSource::from_hello_json(&json.to_string(), Default::default()).unwrap(),
    )
    .unwrap();
    let mut builder = fixtures::synthetic_unit("builder", 0.);
    builder.weapons.clear();
    builder.strategic.is_builder = true;
    builder.strategic.can_assist = true;
    builder.strategic.build_speed = 100.;
    builder.strategic.build_distance = 128.;
    let mut frame = fixtures::synthetic_unit("frame", 0.);
    frame.weapons.clear();
    frame.strategic.is_mobile = false;
    frame.strategic.is_building = true;
    frame.strategic.can_be_assisted = true;
    frame.strategic.build_time = 100.;
    frame.strategic.footprint = [2, 2];
    frame.movement.radius = 16.;
    frame.movement.max_speed = 0.;
    frame.metal_cost = 100.;
    frame.energy_cost = 100.;
    let catalog = WorldCatalog::new(vec![builder, frame]).unwrap();
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(1024., 1024.));
    snapshot.resources = ResourceAmount::new(1000., 1000.);
    snapshot
        .units
        .push(own(1, "builder", 128., true, UnitRole::Builder));
    snapshot
        .own_movement_classes
        .insert(UnitId(1), "BOT".into());
    snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: snapshot.map_size,
        heights: ElevationGrid {
            cols: 17,
            rows: 17,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 64.,
            step_z: 64.,
            values: vec![0.; 289],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 32,
            rows: 32,
            cell_size_x: 32.,
            cell_size_z: 32.,
            passable: vec![true; 1024],
        }],
        metal_nodes: vec![],
    }));
    let economy = BuilderWorkEconomy {
        capacity: ResourceAmount::new(1000., 1000.),
        income_per_second: ResourceAmount::default(),
        upkeep_per_second: ResourceAmount::default(),
        committed_per_second: ResourceAmount::default(),
        repair_cost_factor: ResourceAmount::default(),
    };
    (snapshot, map, catalog, economy)
}
fn own(id: u64, definition: &str, x: f32, active: bool, role: UnitRole) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: definition.into(),
        position: Point2::new(x, 512.),
        health: 100.,
        max_health: 200.,
        active,
        role,
        range: 0.,
        speed: if role == UnitRole::Structure { 0. } else { 50. },
    }
}
fn profile(name: &str, role: UnitRole, range: f32, speed: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 200.,
        cost: ResourceAmount::new(40., 20.),
        build_time: 30.,
        build_power: 0.,
        speed,
        range,
        damage: 40.,
        role,
        build_options: vec![],
        combat: CombatProfile::default(),
    }
}
fn echo(x: f32, identity: Option<&str>) -> Contact {
    Contact {
        id: UnitId(90),
        position: Point2::new(x, 512.),
        identity: identity.map(Into::into),
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 20.,
    }
}
fn explain(
    s: &ActorSnapshot,
    m: &CompiledMap,
    c: &WorldCatalog,
    e: &BuilderWorkEconomy,
    reclaim: &[ReclaimOpportunity],
    busy: &BTreeSet<UnitId>,
    options: SelectionOptions,
) -> Selection {
    select_builder_work_explained(
        s,
        m,
        c,
        UnitId(1),
        busy,
        reclaim,
        &BTreeSet::from([UnitId(2)]),
        e,
        options,
    )
    .unwrap()
}
fn bounded() -> SelectionOptions {
    SelectionOptions {
        local_unidentified_bound: true,
        trip_budget: None,
    }
}

#[test]
fn every_no_work_exit_names_its_reason_and_the_wrapper_agrees_with_it() {
    let (mut s, m, c, e) = fixture();
    let none = BTreeSet::new();
    let off = SelectionOptions::default();

    let busy = explain(&s, &m, &c, &e, &[], &BTreeSet::from([UnitId(1)]), off);
    assert_eq!(busy.idle, Some(IdleReason::BusyPrimary));

    // Nothing to help: a clean, countable "no candidate".
    let quiet = explain(&s, &m, &c, &e, &[], &none, off);
    assert_eq!(
        quiet.idle,
        Some(IdleReason::NoCandidate {
            assist_seen: 0,
            repair_seen: 0,
            reclaim_seen: 0,
            unaffordable: 0,
            unreachable: 0,
            over_budget: 0
        })
    );

    // An unfinished frame the builder cannot afford to help is counted as such.
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    s.resources = ResourceAmount::default();
    let mut poor = e.clone();
    poor.committed_per_second = ResourceAmount::new(100., 100.);
    let unaffordable = explain(&s, &m, &c, &poor, &[], &none, off);
    assert!(matches!(
        unaffordable.idle,
        Some(IdleReason::NoCandidate {
            assist_seen: 1,
            unaffordable: 1,
            ..
        })
    ));

    let unidentified = {
        let (mut s, m, c, e) = fixture();
        s.contacts.push(echo(900., None));
        explain(&s, &m, &c, &e, &[], &none, off)
    };
    assert_eq!(unidentified.idle, Some(IdleReason::UnidentifiedContact));

    s.known_terrain = None;
    assert_eq!(
        explain(&s, &m, &c, &e, &[], &none, off).idle,
        Some(IdleReason::MissingTerrain)
    );

    // The wrapper still returns exactly the selection's choice.
    let (mut s, m, c, e) = fixture();
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    let wrapped = select_builder_work(
        &s,
        &m,
        &c,
        UnitId(1),
        &none,
        &[],
        &BTreeSet::from([UnitId(2)]),
        &e,
    )
    .unwrap();
    assert_eq!(wrapped, explain(&s, &m, &c, &e, &[], &none, off).choice);
    assert!(wrapped.is_some());
}

#[test]
fn local_bound_prices_an_unidentified_echo_without_guessing_its_identity() {
    let (mut s, m, c, e) = fixture();
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    s.profiles.insert(
        "gunboat".into(),
        profile("gunboat", UnitRole::Combat, 400., 50.),
    );
    // A far unidentified echo: frozen behavior fails closed, the bound does not.
    s.contacts.push(echo(900., None));
    let none = BTreeSet::new();
    assert_eq!(
        explain(&s, &m, &c, &e, &[], &none, SelectionOptions::default()).idle,
        Some(IdleReason::UnidentifiedContact)
    );
    let far = explain(&s, &m, &c, &e, &[], &none, bounded());
    assert_eq!(
        far.choice.unwrap().work,
        BuilderWorkKind::Assist { target: UnitId(2) }
    );

    // The disc is catalog maximum range + error + body radius + 32.
    let body = c.get_by_name("builder").unwrap().1.movement.radius;
    let reach = 400. + 20. + body + 32.;
    s.contacts[0].position = Point2::new(128. - (reach - 1.), 512.);
    assert_eq!(
        explain(&s, &m, &c, &e, &[], &none, bounded()).idle,
        Some(IdleReason::InsideThreat)
    );
    s.contacts[0].position = Point2::new(128. - (reach + 1.), 512.);
    assert!(
        explain(&s, &m, &c, &e, &[], &none, bounded())
            .choice
            .is_some()
    );

    // The bound is the profile maximum, not the echo's: a known short-range
    // identity at the same place is priced by its own range instead.
    s.profiles
        .insert("flea".into(), profile("flea", UnitRole::Combat, 140., 130.));
    s.contacts[0].identity = Some("flea".into());
    s.contacts[0].position = Point2::new(128. - (140. + 20. + body + 32. - 1.), 512.);
    assert_eq!(
        explain(&s, &m, &c, &e, &[], &none, bounded()).idle,
        Some(IdleReason::InsideThreat)
    );
    s.contacts[0].position = Point2::new(128. - (140. + 20. + body + 32. + 1.), 512.);
    assert!(
        explain(&s, &m, &c, &e, &[], &none, bounded())
            .choice
            .is_some()
    );
}

#[test]
fn without_an_armed_mobile_profile_the_bound_stays_closed() {
    let (mut s, m, c, e) = fixture();
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    s.contacts.push(echo(900., None));
    // Static defenses and unarmed units do not define how far an unknown unit shoots.
    s.profiles.insert(
        "tower".into(),
        profile("tower", UnitRole::Structure, 900., 0.),
    );
    s.profiles
        .insert("scout".into(), profile("scout", UnitRole::Combat, 0., 130.));
    assert_eq!(unidentified_reach(&s), None);
    assert_eq!(
        explain(&s, &m, &c, &e, &[], &BTreeSet::new(), bounded()).idle,
        Some(IdleReason::UnidentifiedContact)
    );
    s.profiles.insert(
        "gunboat".into(),
        profile("gunboat", UnitRole::Combat, 475., 50.),
    );
    s.profiles.insert(
        "skirmisher".into(),
        profile("skirmisher", UnitRole::Combat, 300., 80.),
    );
    assert_eq!(unidentified_reach(&s), Some(475.));
}

#[test]
fn trip_budget_bounds_the_route_and_the_reclaim_yield_per_second() {
    let (mut s, m, c, e) = fixture();
    s.resources = ResourceAmount::new(500., 500.);
    let none = BTreeSet::new();
    // A frame far enough away that the builder must travel.
    s.units
        .push(own(2, "frame", 768., false, UnitRole::Structure));
    let free = explain(&s, &m, &c, &e, &[], &none, SelectionOptions::default());
    assert!(free.choice.is_some(), "frozen behavior travels");
    let budget = |seconds: f64, metal: f64| SelectionOptions {
        local_unidentified_bound: false,
        trip_budget: Some(TripBudget {
            max_one_way_seconds: seconds,
            min_reclaim_metal_per_second: metal,
            min_reclaim_energy_per_second: 0.,
        }),
    };
    let tight = explain(&s, &m, &c, &e, &[], &none, budget(0.5, 0.));
    assert!(matches!(
        tight.idle,
        Some(IdleReason::NoCandidate { over_budget: 1, .. })
    ));
    let loose = explain(&s, &m, &c, &e, &[], &none, budget(1000., 0.));
    assert_eq!(
        loose.choice, free.choice,
        "a generous budget changes nothing"
    );

    // Reclaim: the same wreck passes or fails by its declared yield floor.
    s.units.pop();
    let wreck = ReclaimOpportunity {
        unit: UnitId(77),
        position: Point2::new(768., 512.),
        metal: 50.,
        energy: 0.,
    };
    let low_floor = explain(&s, &m, &c, &e, std::slice::from_ref(&wreck), &none, budget(1000., 0.1));
    assert_eq!(
        low_floor.choice.unwrap().work,
        BuilderWorkKind::Reclaim { target: UnitId(77) }
    );
    let high_floor = explain(&s, &m, &c, &e, std::slice::from_ref(&wreck), &none, budget(1000., 50.));
    assert!(matches!(
        high_floor.idle,
        Some(IdleReason::NoCandidate {
            reclaim_seen: 1,
            over_budget: 1,
            ..
        })
    ));
    // The same wreck next to the builder needs no trip and passes any floor
    // that one second of work satisfies.
    let near = ReclaimOpportunity {
        position: Point2::new(160., 512.),
        ..wreck
    };
    assert!(
        explain(&s, &m, &c, &e, &[near], &none, budget(1000., 50.))
            .choice
            .is_some()
    );
}

#[test]
fn scheduling_options_are_off_by_default_and_require_builder_work() {
    let base = || {
        serde_json::json!({"schema_version":1,"name":"smoke","catalog_path":"catalog.json","map_path":"map.json",
            "map_size":{"x":4096,"z":2048},"max_ticks":1800,"seed":1,
            "starting_resources":{"metal":1000,"energy":1000},"total_starting_storage":{"metal":1000,"energy":1000},
            "investment_limit":{"metal":10000,"energy":100000},"decision_interval_ticks":10,
            "starts":[{"definition":"armcom","position":{"x":320,"z":512}},{"definition":"armcom","position":{"x":3776,"z":1536}}],
            "plans":[[{"definition":"armmex","position":{"x":512,"z":512},"facing":"east","deadline_ticks":900}],[]]})
    };
    let c: OpeningConfig = serde_json::from_value(base()).unwrap();
    assert!(c.builder_scheduling.is_default());
    assert!(c.validate().is_ok());
    assert!(
        !serde_json::to_string(&c)
            .unwrap()
            .contains("builder_scheduling"),
        "default scheduling leaves recorded configs unchanged"
    );

    let mut v = base();
    v["builder_scheduling"] = serde_json::json!({"local_unidentified_bound": true});
    let c: OpeningConfig = serde_json::from_value(v.clone()).unwrap();
    assert!(c.validate().is_err(), "needs builder_work");
    v["builder_work"] = serde_json::json!(true);
    let c: OpeningConfig = serde_json::from_value(v.clone()).unwrap();
    assert!(c.validate().is_ok());

    for bad in [
        serde_json::json!({"trip_budget": {"max_one_way_seconds": 0.0}}),
        serde_json::json!({"trip_budget": {"max_one_way_seconds": 30.0, "min_reclaim_metal_per_second": -1.0}}),
        serde_json::json!({"incremental_extractors": {"max_additional": 0, "max_one_way_seconds": 30.0, "min_seconds_after_completion": 20.0}}),
        serde_json::json!({"incremental_extractors": {"max_additional": 2, "max_one_way_seconds": f64::NAN, "min_seconds_after_completion": 20.0}}),
    ] {
        let mut w = v.clone();
        w["builder_scheduling"] = bad;
        // NaN is not representable in JSON; it must also be rejected at parse.
        if let Ok(c) = serde_json::from_value::<OpeningConfig>(w) {
            assert!(c.validate().is_err());
        }
    }
    let mut w = v;
    w["builder_scheduling"] = serde_json::json!({"surprise": true});
    assert!(serde_json::from_value::<OpeningConfig>(w).is_err());
}

#[test]
fn shared_threat_scan_reports_unbounded_unknowns_and_clear_segments() {
    let (mut s, ..) = fixture();
    s.profiles.insert(
        "gunboat".into(),
        profile("gunboat", UnitRole::Combat, 400., 50.),
    );
    s.contacts.push(echo(500., None));
    assert_eq!(
        scan_threats(&s, 5., None).unwrap(),
        ThreatScan::UnboundedUnknown
    );
    let ThreatScan::Discs(discs) = scan_threats(&s, 5., Some(400.)).unwrap() else {
        panic!("a declared bound must produce discs");
    };
    assert_eq!(discs.len(), 1);
    assert_eq!(discs[0].radius, 400. + 20. + 5. + 32.);
    assert!(!segment_clear(
        &discs,
        Point2::new(0., 512.),
        Point2::new(1000., 512.)
    ));
    assert!(segment_clear(
        &discs,
        Point2::new(0., 0.),
        Point2::new(1000., 0.)
    ));
}

fn extractor_world() -> (ActorSnapshot, WorldCatalog) {
    let (mut s, _, c, _) = fixture();
    let mut cons = profile("builder", UnitRole::Builder, 0., 40.);
    cons.build_power = 80.;
    cons.build_options = vec!["armmex".into()];
    s.profiles.insert("builder".into(), cons);
    let mut mex = profile("armmex", UnitRole::Structure, 0., 0.);
    mex.build_time = 1800.;
    mex.cost = ResourceAmount::new(50., 500.);
    s.profiles.insert("armmex".into(), mex);
    let mut terrain = (**s.known_terrain.as_ref().unwrap()).clone();
    terrain.metal_nodes = vec![
        PublicMetalNode {
            x: 300.,
            y: 0.,
            z: 512.,
            yield_value: 2000.,
        },
        PublicMetalNode {
            x: 700.,
            y: 0.,
            z: 512.,
            yield_value: 2000.,
        },
        PublicMetalNode {
            x: 900.,
            y: 0.,
            z: 900.,
            yield_value: 2000.,
        },
    ];
    s.known_terrain = Some(Arc::new(terrain));
    (s, c)
}
fn extractor_context<'a>(
    s: &'a ActorSnapshot,
    c: &'a WorldCatalog,
    busy: &'a BTreeSet<UnitId>,
    tried: &'a BTreeSet<usize>,
    claimed: &'a [Point2],
) -> ExtractorContext<'a> {
    ExtractorContext {
        snapshot: s,
        catalog: c,
        config: IncrementalExtractors {
            max_additional: 2,
            max_one_way_seconds: 30.,
            min_seconds_after_completion: 20.,
        },
        local_unidentified_bound: false,
        busy,
        tried,
        claimed,
        horizon_tick: 9000,
    }
}

#[test]
fn incremental_extractor_picks_the_nearest_safe_timely_public_site() {
    let (s, c) = extractor_world();
    let (busy, tried) = (BTreeSet::new(), BTreeSet::new());
    let offer = choose_incremental_extractor(&extractor_context(&s, &c, &busy, &tried, &[]))
        .unwrap()
        .unwrap();
    assert_eq!((offer.node, offer.builder), (0, UnitId(1)));
    assert_eq!(offer.position, Point2::new(300., 512.));

    // Never retried, never on a claimed site, never beside an own unit or a ghost.
    let tried = BTreeSet::from([0usize]);
    let next = choose_incremental_extractor(&extractor_context(&s, &c, &busy, &tried, &[]))
        .unwrap()
        .unwrap();
    assert_eq!(next.node, 1);
    let claimed = [Point2::new(700., 520.)];
    let after_claim =
        choose_incremental_extractor(&extractor_context(&s, &c, &busy, &tried, &claimed))
            .unwrap()
            .unwrap();
    assert_eq!(after_claim.node, 2);
    let mut ghost = s.clone();
    ghost.contacts.push(Contact {
        visibility: Visibility::Ghost,
        ..echo(300., Some("armmex"))
    });
    ghost.profiles.insert(
        "gunboat".into(),
        profile("gunboat", UnitRole::Combat, 0.1, 10.),
    );
    let skipped =
        choose_incremental_extractor(&extractor_context(&ghost, &c, &busy, &BTreeSet::new(), &[]))
            .unwrap()
            .unwrap();
    assert_ne!(
        skipped.node, 0,
        "a remembered enemy structure occupies the site"
    );

    // A busy builder or a missing menu entry offers nothing.
    let all_busy = BTreeSet::from([UnitId(1)]);
    assert!(
        choose_incremental_extractor(&extractor_context(&s, &c, &all_busy, &BTreeSet::new(), &[]))
            .unwrap()
            .is_none()
    );
    let mut no_menu = s.clone();
    no_menu
        .profiles
        .get_mut("builder")
        .unwrap()
        .build_options
        .clear();
    assert!(
        choose_incremental_extractor(&extractor_context(
            &no_menu,
            &c,
            &busy,
            &BTreeSet::new(),
            &[]
        ))
        .unwrap()
        .is_none()
    );
}

#[test]
fn incremental_extractor_respects_the_horizon_and_trip_bound() {
    let (s, c) = extractor_world();
    let (busy, tried) = (BTreeSet::new(), BTreeSet::new());
    let mut late = extractor_context(&s, &c, &busy, &tried, &[]);
    // Builder at x=128: node 0 is 172 away, 5.4 s at 40 u/s with the allowance,
    // plus 22.5 s of work, plus 20 s after completion = 47.9 s.
    late.horizon_tick = 30 * 47;
    assert!(choose_incremental_extractor(&late).unwrap().is_none());
    late.horizon_tick = 30 * 49;
    assert!(choose_incremental_extractor(&late).unwrap().is_some());
    let mut short = extractor_context(&s, &c, &busy, &tried, &[]);
    short.config.max_one_way_seconds = 1.;
    assert!(choose_incremental_extractor(&short).unwrap().is_none());
}

#[test]
fn incremental_extractor_obeys_the_same_threat_bound_as_utility_work() {
    let (mut s, c) = extractor_world();
    let (busy, tried) = (BTreeSet::new(), BTreeSet::new());
    s.contacts.push(echo(900., None));
    // Frozen rule: an unidentified echo anywhere blocks construction offers.
    assert!(
        choose_incremental_extractor(&extractor_context(&s, &c, &busy, &tried, &[]))
            .unwrap()
            .is_none()
    );
    s.profiles.insert(
        "gunboat".into(),
        profile("gunboat", UnitRole::Combat, 200., 50.),
    );
    let mut bounded = extractor_context(&s, &c, &busy, &tried, &[]);
    bounded.local_unidentified_bound = true;
    // The echo at x=900 casts a 200+20+body+32 disc: it covers node 1 (x=700,
    // 200 away) but not node 2 (346 from the route), so nodes 0 and 2 qualify.
    let offer = choose_incremental_extractor(&bounded).unwrap().unwrap();
    assert_eq!(offer.node, 0);
    let tried = BTreeSet::from([0usize]);
    let mut bounded = extractor_context(&s, &c, &busy, &tried, &[]);
    bounded.local_unidentified_bound = true;
    assert_eq!(
        choose_incremental_extractor(&bounded)
            .unwrap()
            .unwrap()
            .node,
        2,
        "the node inside the disc is skipped even though it is nearer"
    );
    let tried = BTreeSet::from([0usize, 2]);
    let mut bounded = extractor_context(&s, &c, &busy, &tried, &[]);
    bounded.local_unidentified_bound = true;
    assert!(
        choose_incremental_extractor(&bounded).unwrap().is_none(),
        "no safe site remains once nodes 0 and 2 are spent"
    );
}
