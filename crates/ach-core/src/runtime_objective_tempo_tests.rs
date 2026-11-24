//! Private pure-source policy checks; retained native inputs are never edited.
use super::*;
use crate::combat_positioning::CombatPositioner;

#[test]
fn objective_tempo_new_wire_reaches_real_runtime_with_unchanged_default() {
    let (_, c, _) = config(true, None);
    let mut wire = serde_json::to_value(&c).unwrap();
    wire["platoons"][0]["settings"]["raid_maneuver_anchor"] =
        serde_json::json!("observed_objective_tempo");
    let new: crate::team::TeamConfig =
        serde_json::from_value(wire.clone()).expect("new explicit tempo policy must deserialize");
    crate::team::TeamRuntime::new(new).expect("supported existing objective scope must validate");
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<crate::team::TeamConfig>(wire).unwrap())
            .unwrap()["platoons"][0]["settings"]["raid_maneuver_anchor"],
        "observed_objective_tempo"
    );
    let (_, old, _) = config(false, None);
    assert!(
        serde_json::to_value(old).unwrap()["platoons"][0]["settings"]
            .get("raid_maneuver_anchor")
            .is_none()
    );
}

fn objective_tempo_mode() -> RaidManeuverAnchor {
    serde_json::from_str("\"observed_objective_tempo\"").unwrap()
}
fn objective_tempo_prefix_fixture(
    tick: u64,
) -> (
    ActorSnapshot,
    MissionOrder,
    Vec<CommandProposal>,
    BTreeSet<UnitId>,
) {
    let rows: serde_json::Value = serde_json::from_str(include_str!(
        "../tests/fixtures/objective-tempo-p-prefix.json"
    ))
    .unwrap();
    let rows = rows.as_array().unwrap();
    let first = &rows.iter().find(|r| r.get("input").is_some()).unwrap()["input"]["snapshot"];
    let input = rows
        .iter()
        .find(|r| r["input"]["snapshot"]["tick"] == tick)
        .unwrap();
    let seq = &input["input"]["sequence"];
    let step = &rows
        .iter()
        .find(|r| r["output"]["sequence"] == *seq)
        .unwrap()["output"]["step"];
    let mut snapshot = input["input"]["snapshot"].clone();
    for k in ["known_terrain", "known_static_blockers"] {
        if snapshot[k].is_null() {
            snapshot[k] = first[k].clone();
        }
    }
    let child = &step["decision"]["platoons"][0]["decision"];
    let order: MissionOrder = serde_json::from_value(child["mission"].clone()).unwrap();
    let row: serde_json::Value = serde_json::from_str(
        child["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["event"] == "coherent_terrain_execution")
            .unwrap()["detail"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let mut proposals = vec![];
    let mut members = BTreeSet::new();
    for (i, m) in row["bindings"].as_array().unwrap().iter().enumerate() {
        let unit = UnitId(m["unit"].as_str().unwrap().parse().unwrap());
        members.insert(unit);
        let mut command = m["original_request"].clone();
        command["unit"] = serde_json::json!(unit.0);
        proposals.push(CommandProposal {
            id: ProposalId(i as u64 + 1),
            owner: ControllerId(1027),
            epoch: 1,
            mission: Some(order.key()),
            valid_until: order.expires,
            command: serde_json::from_value(command).unwrap(),
        });
    }
    (
        serde_json::from_value(snapshot).unwrap(),
        order,
        proposals,
        members,
    )
}
fn objective_tempo_positioner(mode: RaidManeuverAnchor) -> CombatPositioner {
    let mut p = CombatPositioner::default();
    p.configure_maneuver_anchor(mode);
    p.configure_navigation_guards(true);
    p
}
#[test]
fn objective_tempo_actual_initial_request_uses_f_outer_not_f_tempo() {
    let (s, o, commands, members) = objective_tempo_prefix_fixture(0);
    let mut old = objective_tempo_positioner(RaidManeuverAnchor::ObservedObjective);
    let (_, report) = old.process(&o, &s, commands.clone(), false, &members, &BTreeSet::new());
    assert!(
        report.unwrap().maneuver_anchor.unwrap().applied,
        "real old full-group anchor precondition"
    );
    assert_eq!(
        old.navigation_guards()[&UnitId(4294967296)]
            .movement_limit
            .unwrap()
            .1,
        761.
    );
    let mut new = objective_tempo_positioner(objective_tempo_mode());
    let (_, report) = new.process(&o, &s, commands, false, &members, &BTreeSet::new());
    assert!(report.unwrap().maneuver_anchor.unwrap().applied);
    assert_eq!(
        new.navigation_guards()[&UnitId(4294967296)]
            .movement_limit
            .unwrap()
            .1,
        833.,
        "ONLY new policy must preserve F actual outer without its preferred+64 tempo sublimit"
    );
}

fn objective_tempo_run_prefix(
    mode: Option<&str>,
    fire: Option<&str>,
    exact: bool,
) -> crate::team::TeamStep {
    let rows: serde_json::Value = serde_json::from_str(include_str!(
        "../tests/fixtures/objective-tempo-p-prefix.json"
    ))
    .unwrap();
    let mut team = None;
    let mut terrain = None;
    let mut blockers = None;
    let mut last = None;
    for row in rows.as_array().unwrap() {
        if let Some(h) = row.get("header") {
            let mut c = h["config"].clone();
            if let Some(mode) = mode {
                c["platoons"][0]["settings"]["raid_maneuver_anchor"] = serde_json::json!(mode);
            }
            if let Some(fire) = fire {
                c["platoons"][0]["settings"]["shared_fire_target"] = serde_json::json!(fire);
            }
            team = Some(crate::team::TeamRuntime::new(serde_json::from_value(c).unwrap()).unwrap());
        } else if let Some(i) = row.get("input") {
            let mut s: ActorSnapshot = serde_json::from_value(i["snapshot"].clone()).unwrap();
            if i["reuse_terrain"] == true {
                s.known_terrain.clone_from(&terrain);
            }
            if i["reuse_blockers"] == true {
                s.known_static_blockers.clone_from(&blockers);
            }
            terrain.clone_from(&s.known_terrain);
            blockers.clone_from(&s.known_static_blockers);
            let f = serde_json::from_value(i["feedback"].clone()).unwrap();
            last = Some(team.as_mut().unwrap().step(&s, &f).unwrap());
        } else if let Some(o) = row.get("output") {
            let expected: crate::team::TeamStep =
                serde_json::from_value(o["step"].clone()).unwrap();
            if exact {
                assert_eq!(
                    serde_json::to_vec(last.as_ref().unwrap()).unwrap(),
                    serde_json::to_vec(&expected).unwrap(),
                    "old observed-objective actual-prefix output changed"
                );
            } else if fire.is_none() && expected.decision.tick < Tick(75) {
                assert_eq!(
                    last.as_ref().unwrap().commands,
                    expected.commands,
                    "before diagnostic boundary, new policy must retain every actually issued original command supporting replayed feedback"
                );
            }
        }
    }
    last.unwrap()
}
fn objective_tempo_coherent(step: &crate::team::TeamStep) -> serde_json::Value {
    let event = step.decision.platoons[0]
        .decision
        .events
        .iter()
        .find(|e| e.event == "coherent_terrain_execution")
        .unwrap();
    serde_json::from_str(&event.detail).unwrap()
}
#[test]
fn objective_tempo_old_actual_tick75_prefix_and_cutoff_remain_exact() {
    let step = objective_tempo_run_prefix(None, None, true);
    let row = objective_tempo_coherent(&step);
    assert_eq!(step.decision.tick, Tick(75));
    assert_eq!(row["selected"], "default");
    assert_eq!(row["mask"][3], false);
}
#[test]
fn objective_tempo_actual_tick75_is_source_headroom_not_a_native_claim() {
    let step = objective_tempo_run_prefix(Some("observed_objective_tempo"), None, false);
    let row = objective_tempo_coherent(&step);
    eprintln!("NEW_TEMPO_TICK75 {}", row);
    // No positive is assumed: both whole-group outcomes are retained. The mode
    // must still export the real ordinary combat focus and the original P.
    let p = positioning(&step);
    assert_eq!(p["focus"], 4294967299u64);
    assert_eq!(p["maneuver_anchor"]["objective"], 4294967298u64);
    assert!(row["requested_station_holds"].is_array());
}
#[test]
fn objective_tempo_secondary_view_changes_only_f_tempo() {
    use crate::terrain_positioning::{SecondaryCompatibility, geometry_legal};
    let (s, o, _, _) = objective_tempo_prefix_fixture(75);
    let f = s
        .contacts
        .iter()
        .find(|x| x.id == UnitId(4294967299))
        .unwrap()
        .position;
    let ordinary = crate::formation_slots::SlotRequest {
        unit: UnitId(4294967296),
        preferred: Point2::new(909.78094, 383.37018),
        radius: 22.5,
        boundary_margin: 32.,
        firing_limit: Some((f, 833.)),
        minimum_firing_distance: 637.5,
        exclusion_zones: vec![],
        movement_limit: None,
        path_start: Some(s.own(UnitId(4294967296)).unwrap().position),
        fixed: false,
        forward_limit: None,
        allow_annulus_recovery: false,
    };
    let original_debug = format!("{:?}", ordinary);
    let full = SecondaryCompatibility::new(&ordinary, RaidManeuverAnchor::ObservedObjective);
    let tempo = SecondaryCompatibility::new(&ordinary, objective_tempo_mode());
    let c = Point2::new(640., 576.);
    assert!(!geometry_legal(&ordinary, c, o.region, s.map_size));
    assert!(!full.allows_endpoint(c, o.region, s.map_size));
    assert!(tempo.allows_endpoint(c, o.region, s.map_size));
    assert_eq!(
        format!("{:?}", ordinary),
        original_debug,
        "secondary view cannot mutate fallback/preferred point"
    );
    for point in [f, Point2::new(f.x - 834., f.z), Point2::new(-1., 576.)] {
        assert!(
            !tempo.allows_endpoint(point, o.region, s.map_size),
            "real F range/minimum/authority must remain: {point:?}"
        );
    }
    let mut stricter = ordinary.clone();
    stricter.movement_limit = Some((c, 1.));
    assert!(
        !SecondaryCompatibility::new(&stricter, objective_tempo_mode()).allows_endpoint(
            Point2::new(642., 576.),
            o.region,
            s.map_size
        )
    );
    stricter = ordinary.clone();
    stricter.exclusion_zones.push((c, 10.));
    assert!(
        !SecondaryCompatibility::new(&stricter, objective_tempo_mode())
            .allows_endpoint(c, o.region, s.map_size)
    );
    stricter = ordinary.clone();
    stricter.forward_limit = Some((Point2::new(639., 576.), Point2::new(650., 576.)));
    assert!(
        !SecondaryCompatibility::new(&stricter, objective_tempo_mode())
            .allows_endpoint(c, o.region, s.map_size)
    );
}
#[test]
fn objective_tempo_actual_fire_modes_and_height_fallback_keep_semantics() {
    for fire in ["off", "current_combat_focus", "mission_target_first"] {
        let (s, old, _) = config(true, Some(fire));
        let mut wire = serde_json::to_value(&old).unwrap();
        wire["platoons"][0]["settings"]["raid_maneuver_anchor"] =
            serde_json::json!("observed_objective_tempo");
        let new: crate::team::TeamConfig = serde_json::from_value(wire).unwrap();
        let a = crate::team::TeamRuntime::new(old.clone())
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        let z = crate::team::TeamRuntime::new(new.clone())
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        assert_eq!(fire_requests(&a), fire_requests(&z));
        let a = positioning(&a);
        let z = positioning(&z);
        for k in [
            "focus",
            "phase",
            "enemy_to_own_power",
            "minimum_spacing",
            "objective_conflict",
            "height_range_unknown",
        ] {
            assert_eq!(a.get(k), z.get(k), "fire-consumed {k} changed for {fire}");
        }
        let mut bad = s.clone();
        bad.profiles
            .get_mut("legsrail")
            .unwrap()
            .combat
            .range_envelope = Some(crate::range_envelope::PrimaryRangeEnvelope {
            version: 1,
            ballistic: false,
            nominal_range: 850.,
            mount_height: 0.,
            height_mod: 1.,
            cylinder_targeting: 0.,
            projectile_speed: 0.,
            projectile_gravity: 0.,
            height_boost_factor: 1.,
        });
        let a = crate::team::TeamRuntime::new(old)
            .unwrap()
            .step(&bad, &Default::default())
            .unwrap();
        let z = crate::team::TeamRuntime::new(new)
            .unwrap()
            .step(&bad, &Default::default())
            .unwrap();
        assert_eq!(
            serde_json::to_vec(&a).unwrap(),
            serde_json::to_vec(&z).unwrap(),
            "height-unsupported entire ordinary-F fallback/state must match"
        );
    }
}
#[test]
fn objective_tempo_missing_primary_and_unsupported_scope_match_old_fallback() {
    for missing in [true, false] {
        let (mut s, old, _) = config(true, Some("current_combat_focus"));
        let mut wire = serde_json::to_value(&old).unwrap();
        wire["platoons"][0]["settings"]["raid_maneuver_anchor"] =
            serde_json::json!("observed_objective_tempo");
        let new = serde_json::from_value(wire).unwrap();
        let mut old_runtime = crate::team::TeamRuntime::new(old).unwrap();
        let mut new_runtime = crate::team::TeamRuntime::new(new).unwrap();
        old_runtime.step(&s, &Default::default()).unwrap();
        new_runtime.step(&s, &Default::default()).unwrap();
        s.tick = Tick(15);
        if missing {
            s.contacts.retain(|c| c.id != UnitId(4294967298));
        } else {
            s.profiles
                .get_mut("legsrail")
                .unwrap()
                .combat
                .range_envelope = Some(crate::range_envelope::PrimaryRangeEnvelope {
                version: 1,
                ballistic: false,
                nominal_range: 850.,
                mount_height: 0.,
                height_mod: 1.,
                cylinder_targeting: 0.,
                projectile_speed: 0.,
                projectile_gravity: 0.,
                height_boost_factor: 1.,
            });
        }
        let a = old_runtime.step(&s, &Default::default()).unwrap();
        let z = new_runtime.step(&s, &Default::default()).unwrap();
        assert_eq!(
            serde_json::to_vec(&a).unwrap(),
            serde_json::to_vec(&z).unwrap()
        );
    }
    let (_, mut c, _) = config(true, None);
    c.platoons[0].settings.raid_maneuver_anchor = objective_tempo_mode();
    c.platoons[0].settings.terrain_positioning = TerrainPositioning::TacticalHighGround;
    assert!(
        crate::team::TeamRuntime::new(c).is_err(),
        "both objective roles share unsupported-public-terrain config guard"
    );
}

use crate::coherent_terrain::CoherentTerrainChoice as Requested;
use crate::coherent_terrain::CoherentTerrainExecution;
use crate::terrain::*;
use std::sync::Arc;
fn objective_tempo_scene() -> (BotConfig, ActorSnapshot) {
    let size = Point2::new(1024., 768.);
    let mut s = ActorSnapshot::empty(0, Tick(0), size);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 768.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 16,
            rows: 12,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 192],
        }],
        metal_nodes: vec![],
    }));
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        size,
        vec![],
    )));
    let profile = UnitProfile {
        name: "fighter".into(),
        health: 100.,
        cost: ResourceAmount::new(100., 100.),
        build_time: 1.,
        build_power: 0.,
        speed: 60.,
        range: 80.,
        damage: 10.,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            radius: 12.,
            ground_movement: true,
            acceleration: 60.,
            braking: 90.,
            turn_rate_degrees: 180.,
            nominal_dps: 10.,
            ..Default::default()
        },
    };
    s.profiles.insert(profile.name.clone(), profile);
    for id in 1..=3 {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fighter".into(),
            position: Point2::new(160., 280. + id as f32 * 56.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 80.,
            speed: 60.,
        });
        s.own_movement_classes.insert(UnitId(id), "BOT".into());
    }
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(900., 384.),
        identity: Some("fighter".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let mut config = BotConfig {
        mission: MissionKind::Raid,
        target: Some(UnitId(90)),
        platoon_policy: PlatoonPolicy::Direct,
        region: Region {
            center: Point2::new(512., 384.),
            radius: 700.,
        },
        rally: Point2::new(160., 384.),
        terrain_navigation: TerrainNavigation::Safer,
        deadline: Tick(2800),
        expires: Tick(3000),
        ..Default::default()
    };
    config.cadences.execution = 1;
    // Separate source-fixture gate: real MissionBook and ordinary movement must
    // be active BEFORE any new candidate/event assertion.
    objective_tempo_fixture_precondition(&config, &s);
    (config, s)
}
fn objective_tempo_fixture_precondition(config: &BotConfig, s: &ActorSnapshot) {
    let mut ordinary = config.clone();
    ordinary.coherent_terrain_execution = None;
    let step = HierarchyBot::new(ordinary)
        .unwrap()
        .step(s, &Default::default())
        .unwrap();
    assert!(
        step.decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted),
        "fixture must pass real MissionBook gate"
    );
    assert_eq!(
        step.decision.mission.as_ref().map(|m| (m.kind, m.target)),
        Some((MissionKind::Raid, Some(UnitId(90))))
    );
    let movers = step
        .commands
        .iter()
        .filter_map(|p| {
            if let CoreCommand::CombatIntent {
                unit,
                destination: Some(_),
                ..
            } = p.command
            {
                Some(unit)
            } else {
                None
            }
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        movers,
        std::collections::BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]),
        "ordinary Default must emit full named movement group"
    );
}

fn objective_tempo_maneuver_scene() -> (BotConfig, ActorSnapshot) {
    let (mut c, mut s) = objective_tempo_scene();
    s.units.retain(|u| u.id.0 <= 2);
    s.own_movement_classes.retain(|id, _| id.0 <= 2);
    s.profiles.get_mut("fighter").unwrap().range = 180.;
    for u in &mut s.units {
        u.range = 180.;
    }
    s.contacts[0].position = Point2::new(280., 384.);
    let mut other = s.contacts[0].clone();
    other.id = UnitId(91);
    other.position = Point2::new(260., 384.);
    s.contacts.push(other);
    c.station_recovery = StationRecovery::Supported;
    c.cadences.execution = 15;
    c.coherent_terrain_execution = Some(CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Default,
    });
    (c, s)
}
fn objective_tempo_navigation_fixture() -> (ActorSnapshot, MissionOrder, Roster, CommandProposal) {
    let size = Point2::new(1024., 768.);
    let mut s = ActorSnapshot::empty(0, Tick(10), size);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 768.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 16,
            rows: 12,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 192],
        }],
        metal_nodes: vec![],
    }));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: Point2::new(160., 384.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 80.,
        speed: 60.,
    });
    s.profiles.insert(
        "mover".into(),
        UnitProfile {
            name: "mover".into(),
            health: 100.,
            cost: ResourceAmount::new(100., 100.),
            build_time: 1.,
            build_power: 0.,
            speed: 60.,
            range: 80.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 12.,
                ground_movement: true,
                ..Default::default()
            },
        },
    );
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    let mut order = MissionOrder::new(
        MissionId(10),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        Region {
            center: Point2::new(512., 384.),
            radius: 800.,
        },
    );
    order.deadline = Tick(2900);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let command = CommandProposal {
        id: ProposalId(7),
        owner: ControllerId(10),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(2999),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(864., 384.)),
            target: None,
            pursuit: false,
        },
    };
    (s, order, roster, command)
}
#[test]
fn objective_tempo_mode_change_and_nonselected_transaction_state_are_real() {
    let (mut c, mut s) = objective_tempo_maneuver_scene();
    c.raid_maneuver_anchor = objective_tempo_mode();
    let mut bot = HierarchyBot::new(c).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    assert!(
        first
            .decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted)
    );
    let binding = bot.combat_positioner.maneuver_binding_for_test();
    assert!(binding.is_some());
    let order = first.decision.mission.unwrap();
    s.tick = Tick(15);
    s.own_movement_classes.insert(UnitId(1), "UNKNOWN".into());
    let request = CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Station,
    };
    bot.config.coherent_terrain_execution = Some(request.clone());
    let prepared = bot
        .prepare_coherent_terrain(
            &request,
            &order,
            &s,
            first.commands,
            &BTreeSet::from([UnitId(1), UnitId(2)]),
            &BTreeSet::new(),
            BTreeMap::new(),
        )
        .unwrap();
    assert_eq!(
        bot.combat_positioner.maneuver_binding_for_test(),
        binding,
        "unselected clone must not change actual selected cache"
    );
    prepared.commit(&mut bot, &order, &s).unwrap();
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_none());
    let (mut c, s) = objective_tempo_maneuver_scene();
    c.raid_maneuver_anchor = objective_tempo_mode();
    let mut bot = HierarchyBot::new(c).unwrap();
    bot.step(&s, &Default::default()).unwrap();
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_some());
    bot.combat_positioner
        .configure_maneuver_anchor(RaidManeuverAnchor::ObservedObjective);
    assert!(
        bot.combat_positioner.maneuver_binding_for_test().is_none(),
        "mode transition must clear selected role proof immediately"
    );
}
#[test]
fn objective_tempo_final_navigator_rejects_invalid_old_polyline_with_legal_endpoint() {
    use crate::terrain_navigation::TerrainNavigator;
    use crate::terrain_route_guards::RouteMovementGuard;
    let (mut s, o, roster, p) = objective_tempo_navigation_fixture();
    // Existing pure navigation fixture plus one declared wall with a top gap.
    // This forces a real cached detour outside a disk containing both endpoints.
    let terrain = Arc::make_mut(s.known_terrain.as_mut().unwrap());
    for row in 1..12 {
        terrain.passability[0].passable[row * 16 + 8] = false;
    }
    let start = s.own(UnitId(1)).unwrap().position;
    let mut nav = TerrainNavigator::default();
    let (old, _) = nav.process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &o,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
        &BTreeMap::new(),
    );
    let old_path = nav.prepared_path(&s, &old[0]).unwrap();
    let endpoint = match p.command {
        CoreCommand::CombatIntent {
            destination: Some(to),
            ..
        } => to,
        _ => panic!(),
    };
    // Synthetic guard geometry, not a new exported/native scenario. P's
    // endpoint remains legal; the real cached route must be rejected when its
    // intermediate detour leaves the independently retained F maximum disk.
    let r = crate::formation_slots::SlotRequest {
        unit: UnitId(1),
        preferred: endpoint,
        radius: 12.,
        boundary_margin: 32.,
        firing_limit: Some((Point2::new(500., 400.), 833.)),
        minimum_firing_distance: 0.,
        exclusion_zones: vec![],
        movement_limit: Some((Point2::new(512., 384.), 352.)),
        path_start: Some(start),
        fixed: false,
        forward_limit: None,
        allow_annulus_recovery: false,
    };
    assert!(crate::terrain_positioning::geometry_legal(
        &r, endpoint, o.region, s.map_size
    ));
    let guard = RouteMovementGuard::from_slot_request(&r, &s);
    assert!(
        !guard.allows_path(start, &old_path),
        "must establish actual cached polyline is invalid despite valid goal"
    );
    let (out, report) = nav.process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &o,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
        &BTreeMap::from([(UnitId(1), guard.clone())]),
    );
    if matches!(
        out[0].command,
        CoreCommand::CombatIntent {
            destination: Some(_),
            ..
        }
    ) {
        let prepared = nav.prepared_path(&s, &out[0]).unwrap();
        assert!(
            guard.allows_path(start, &prepared),
            "final actual navigation must not restore a forbidden current path"
        );
        assert_ne!(prepared, old_path);
    } else {
        assert!(matches!(out[0].command, CoreCommand::CancelOrders { .. }));
    }
    assert!(!report.entries.is_empty());
}

#[test]
fn objective_tempo_partial_group_restores_whole_real_ordinary_executor() {
    let (s, o, mut commands, members) = objective_tempo_prefix_fixture(0);
    commands[1].command = CoreCommand::CancelOrders {
        unit: commands[1].command.unit(),
    };
    let mut ordinary = objective_tempo_positioner(RaidManeuverAnchor::CombatFocus);
    let (expected, baseline) =
        ordinary.process(&o, &s, commands.clone(), false, &members, &BTreeSet::new());
    let mut new = objective_tempo_positioner(objective_tempo_mode());
    let (actual, report) = new.process(&o, &s, commands, false, &members, &BTreeSet::new());
    assert_eq!(
        actual, expected,
        "an unsupported partial group must retain every real ordinary-F command"
    );
    let report = report.unwrap();
    let baseline = baseline.unwrap();
    assert_eq!(
        report.maneuver_anchor.as_ref().unwrap().reason,
        crate::combat_positioning::ManeuverAnchorReason::IncompleteMovingGroup
    );
    assert!(!report.maneuver_anchor.as_ref().unwrap().applied);
    assert_eq!(report.stations, baseline.stations);
    assert_eq!(report.focus, baseline.focus);
    assert_eq!(report.phase, baseline.phase);
    assert_eq!(new.navigation_guards(), ordinary.navigation_guards());
    assert!(new.maneuver_binding_for_test().is_none());
}
