//! Current source profiles and pure actor snapshots; zero World construction.
use ach_core::{team::*, *};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use std::{collections::BTreeMap, path::PathBuf};

fn fixture(definition: &str) -> (TeamConfig, ActorSnapshot) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut config: EpisodeConfig = serde_json::from_slice(
        &std::fs::read(
            root.join("crates/ach-minibar/tests/fixtures/reserve-delivery/current-scenario.json"),
        )
        .unwrap(),
    )
    .unwrap();
    config.catalog_path = config.catalog_path.map(|path| root.join(path));
    config.map_path = config.map_path.map(|path| root.join(path));
    let catalog = minibar::catalog::load_catalog(config.catalog_path.as_ref().unwrap()).unwrap();
    let native = &catalog.units[definition];
    let source = ach_minibar::observation::profile(native);
    assert!(
        source.combat.range_envelope.is_some(),
        "positive input must retain current source reach metadata"
    );
    assert_eq!(source.combat.primary_ballistic, definition == "armpw");
    let value = source.cost.metal + source.cost.energy / 60.;
    for spawn in &mut config.spawns {
        if spawn.definition == "armpw" {
            spawn.definition = definition.into();
        }
    }
    for bot in &mut config.bots {
        bot.product = definition.into();
    }
    for platoon in &mut config.teams[0].as_mut().unwrap().platoons {
        platoon.settings.product = definition.into();
        platoon.desired_combat_value = value * if platoon.id == PlatoonId(1) { 2. } else { 1. };
    }
    PreparedEpisode::new(&config).unwrap(); // Pure capability/map/catalog preflight.
    let json = std::fs::read_to_string(config.map_path.as_ref().unwrap()).unwrap();
    let (map, _) = minibar::MapSource::from_json(&json, Default::default()).unwrap();
    let map = minibar::CompiledMap::compile(map).unwrap();
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), config.map_size);
    snapshot.resources = config.starting_resources;
    snapshot.known_terrain = Some(ach_minibar::terrain_knowledge::from_compiled_map(&map).unwrap());
    snapshot.known_static_blockers = Some(
        ach_minibar::terrain_knowledge::static_blocker_inventory(&map),
    );
    snapshot.profiles = catalog
        .units
        .iter()
        .map(|(name, definition)| {
            let mut profile = ach_minibar::observation::profile(definition);
            // Match observation::snapshot's opted-in static metadata projection.
            // profile() alone deliberately preserves legacy serialized bytes.
            if !definition.strategic.is_mobile
                && matches!(profile.role, UnitRole::Structure | UnitRole::Factory)
            {
                profile.combat.static_footprint =
                    static_footprint::StaticFootprint::from_catalog_cells(
                        u32::from(definition.strategic.footprint[0]),
                        u32::from(definition.strategic.footprint[1]),
                    );
            }
            (name.clone(), profile)
        })
        .collect();
    let mut names = BTreeMap::new();
    for (index, spawn) in config.spawns.iter().enumerate() {
        let id = UnitId(index as u64 + 1);
        names.insert(spawn.name.clone().unwrap(), (spawn.side, id));
        if spawn.side != 0 {
            continue;
        }
        let native = &catalog.units[&spawn.definition];
        let profile = &snapshot.profiles[&spawn.definition];
        snapshot.units.push(OwnUnit {
            id,
            definition: spawn.definition.clone(),
            position: spawn.position,
            health: native.health,
            max_health: native.health,
            active: true,
            role: profile.role,
            range: profile.range,
            speed: profile.speed,
        });
        if profile.role == UnitRole::Combat {
            let class = native.strategic.movement_class.clone().unwrap();
            assert!(
                snapshot
                    .known_terrain
                    .as_ref()
                    .unwrap()
                    .passability
                    .iter()
                    .any(|m| m.movement_class == class),
                "source class must have explicit map mask"
            );
            snapshot.own_movement_classes.insert(id, class);
            // These pure fixtures explicitly start at rest, facing +X. Supply
            // the own motion facts required by the current delivery guard.
            snapshot.own_kinematics.insert(
                id,
                OwnKinematics {
                    heading: 0.,
                    realized_velocity: Some(Point2::new(0., 0.)),
                },
            );
            snapshot.own_ground_motion.insert(
                id,
                OwnGroundMotion {
                    drive_speed: Some(DriveSpeedInterval { lower: 0., upper: 0. }),
                    route_destination: None,
                    braking_only: true,
                },
            );
        }
    }
    snapshot.validate().unwrap();
    let team = config.teams[0]
        .as_ref()
        .unwrap()
        .resolve(&names, &snapshot)
        .unwrap();
    (team, snapshot)
}

fn contact(definition: Option<&str>) -> Contact {
    Contact {
        id: UnitId(9000),
        position: Point2::new(2390., 2048.),
        identity: definition.map(str::to_owned),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    }
}

#[test]
fn current_recoil_own_profiles_can_enter_nonengagement_delivery_without_inventing_a_firing_station()
{
    for definition in ["armpw", "armrock"] {
        for unarmed in [false, true] {
            let (config, mut snapshot) = fixture(definition);
            if unarmed {
                snapshot.contacts.push(contact(Some("armsolar")));
            }
            let original = snapshot.profiles[definition].clone();
            let mut runtime = TeamRuntime::new(config).unwrap();
            let first = runtime.step(&snapshot, &Default::default()).unwrap();
            let report = first.decision.reserve_delivery.as_ref().unwrap();
            assert_eq!(
                report.admitted_this_tick, 1,
                "{definition},unarmed={unarmed}: {report:?}"
            );
            assert_eq!(report.counts, [1, 0, 0, 0, 0]);
            assert_eq!(first.decision.transfers.len(), 1);
            let transfer = &first.decision.transfers[0];
            assert_eq!(transfer.unit, UnitId(2));
            assert_eq!(transfer.new_epoch, transfer.old_epoch + 1);
            let reset = first
                .commands
                .iter()
                .filter(|p| p.command.unit() == UnitId(2))
                .collect::<Vec<_>>();
            assert_eq!(reset.len(), 2);
            assert!(reset.iter().all(|p| matches!(
                p.command,
                CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
            )));
            let feedback = AdapterFeedback {
                commands: first
                    .commands
                    .iter()
                    .map(|p| CommandResult {
                        proposal: p.id,
                        accepted: true,
                        reason: None,
                    })
                    .collect(),
                ..Default::default()
            };
            snapshot.tick = Tick(1);
            let second = runtime.step(&snapshot, &feedback).unwrap();
            assert!(
                second.commands.iter().any(|p| p.command.unit() == UnitId(2)
                    && matches!(
                        p.command,
                        CoreCommand::CombatIntent {
                            destination: Some(_),
                            target: None,
                            pursuit: false,
                            ..
                        }
                    )),
                "acknowledged pending path must emit real source command"
            );
            assert!(
                second
                    .decision
                    .reserve_delivery
                    .unwrap()
                    .gated_units
                    .contains(&UnitId(2))
            );
            assert_eq!(
                snapshot.profiles[definition], original,
                "source weapon metadata must remain intact"
            );
        }
    }
}

#[test]
fn enemy_reach_unknown_source_and_missing_movement_facts_still_refuse() {
    for case in 0..5 {
        let (config, mut snapshot) = fixture("armpw");
        match case {
            0 => snapshot.contacts.push(contact(None)),
            1 => snapshot.contacts.push(contact(Some("armwar"))),
            2 => {
                snapshot.profiles.remove("armpw");
            }
            3 => {
                snapshot.own_movement_classes.remove(&UnitId(2));
            }
            _ => {
                snapshot.own_kinematics.remove(&UnitId(2));
                snapshot.own_ground_motion.remove(&UnitId(2));
            }
        }
        let result = TeamRuntime::new(config)
            .unwrap()
            .step(&snapshot, &Default::default())
            .unwrap();
        let report = result.decision.reserve_delivery.unwrap();
        assert_eq!(report.transfers, 0, "case{case}");
        if case < 2 {
            assert!(report.defers.iter().any(|d| d.reason == "guard_unknown"));
        }
    }
}

#[test]
fn already_assigned_sources_and_asset_authority_are_never_released_by_own_weapon_metadata() {
    let (mut config, snapshot) = fixture("armpw");
    config.reserve.clear();
    config.platoons[0].members.push(UnitId(2));
    config.platoons[0].desired_combat_value = 207.;
    let result = TeamRuntime::new(config)
        .unwrap()
        .step(&snapshot, &Default::default())
        .unwrap();
    assert_eq!(
        result.decision.reserve_delivery.unwrap().transfers,
        0,
        "assigned tactical/engaged source is not free reserve"
    );
    let (config, mut snapshot) = fixture("armpw");
    snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .position = Point2::new(2650., 2048.);
    let result = TeamRuntime::new(config)
        .unwrap()
        .step(&snapshot, &Default::default())
        .unwrap();
    assert_eq!(
        result.decision.reserve_delivery.unwrap().transfers,
        0,
        "reserve inside asset leash cannot pursue a receiver beyond it"
    );
}
