//! Actual Operations/free-reserve path under legal synthetic observations.
//! legacy_red executes the V4 baseline without the not-yet-existing opt-in.
use super::*;
use ach_core::strategic_opening::{
    StrategicAssignment, StrategicController, StrategicInput, StrategicOpeningConfig,
};
use minibar::{CompiledMap, MapSource, WorldCatalog};

pub(super) fn sources() -> (Arc<CompiledMap>, Arc<WorldCatalog>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = WorldCatalog::new(
        minibar::catalog::load_catalog(&root.join("examples/bar-opening/wind-inputs/catalog.json"))
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let map_text = std::fs::read_to_string(
        root.join("examples/bar-opening/wind-inputs/flat-map.json"),
    )
    .unwrap();
    let (map, _) = MapSource::from_json(&map_text, Default::default()).unwrap();
    (
        Arc::new(CompiledMap::compile(map).unwrap()),
        Arc::new(catalog),
    )
}
fn actor(s: &mut ActorSnapshot, id: u64, name: &str, x: f32, z: f32) {
    let p = &s.profiles[name];
    s.units.push(OwnUnit {
        id: UnitId(id),
        definition: name.into(),
        position: Point2::new(x, z),
        health: p.health,
        max_health: p.health,
        active: true,
        role: p.role,
        range: p.range,
        speed: p.speed,
    });
    if p.role == UnitRole::Combat {
        s.own_movement_classes.insert(UnitId(id), "bot2".into());
    }
}
pub(super) fn fixture() -> (OpeningOperations, TeamRuntime, ActorSnapshot) {
    let (map, catalog) = sources();
    fixture_with_sources(map, catalog)
}
fn fixture_with_sources(
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
) -> (OpeningOperations, TeamRuntime, ActorSnapshot) {
    fixture_with_initial_sources(map, catalog, &[])
}
fn fixture_with_initial_sources(
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
    extra: &[&str],
) -> (OpeningOperations, TeamRuntime, ActorSnapshot) {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(map.width, map.depth));
    s.resources = ResourceAmount::new(1000., 1000.);
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&map).unwrap());
    s.known_static_blockers = Some(crate::terrain_knowledge::static_blocker_inventory(&map));
    for d in catalog.definitions() {
        s.profiles
            .insert(d.name.clone(), crate::observation::profile(d));
    }
    actor(&mut s, 1, "armlab", 400., 400.);
    actor(&mut s, 2, "armmex", 1500., 400.);
    actor(&mut s, 3, "armpw", 600., 400.);
    actor(&mut s, 4, "armpw", 620., 400.);
    for (index, name) in extra.iter().enumerate() {
        actor(
            &mut s,
            5 + index as u64,
            name,
            700. + index as f32 * 25.,
            400.,
        );
    }
    if !extra.is_empty() {
        actor(&mut s, 50, "armcom", 2500., 2000.);
    }
    s.contacts.push(Contact {
        id: UnitId(900),
        identity: Some("armsolar".into()),
        position: Point2::new(3400., 3400.),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let caps = Arc::new(
        catalog
            .definitions()
            .iter()
            .map(|d| {
                (
                    d.name.clone(),
                    ConstructionCapability {
                        build_distance: d.strategic.build_distance,
                        footprint: [
                            d.strategic.footprint[0] as u32,
                            d.strategic.footprint[1] as u32,
                        ],
                        extracts_metal: d.strategic.extracts_metal,
                        extract_range: d.strategic.extract_range,
                        upkeep: ResourceAmount::default(),
                    },
                )
            })
            .collect(),
    );
    let mut ops = OpeningOperations::new(
        OpeningOperationsConfig {
            authority: Region {
                center: Point2::new(2048., 2048.),
                radius: 5792.,
            },
            enemy_survey: Region {
                center: Point2::new(3400., 3400.),
                radius: 200.,
            },
            deadline: Tick(900),
            scout_definitions: vec!["armflea".into()],
            defend_value: 69.,
            raid_value: 400.,
            seed: 7,
        },
        caps,
    )
    .unwrap();
    ops.configure_supply_readiness(&crate::opening::source_capability_products(&catalog));
    #[cfg(not(legacy_red))]
    ops.configure_selective_commitment(map.clone(), catalog.clone());
    let mut team = TeamRuntime::new_opening(TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: vec![],
        reserve_region: Region {
            center: Point2::new(500., 500.),
            radius: 300.,
        },
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    })
    .unwrap();
    team.step(&s, &Default::default()).unwrap();
    let mut parent = StrategicController::new(StrategicOpeningConfig {
        assignment: StrategicAssignment::MilitaryFirst,
        ..Default::default()
    })
    .unwrap();
    let intent = parent
        .decide(StrategicInput {
            tick: s.tick,
            horizon: Tick(900),
            stocks: s.resources,
            net_energy_flow: 10.,
            lifetime_limit: s.resources,
            lifetime_used: ResourceAmount::default(),
            baseline_charge: Some(ResourceAmount::default()),
            category_charges: Some(Default::default()),
            bootstrap_ready: true,
            bootstrap_economy: None,
            defense_shortfall: Some(100.),
            raid_shortfall: Some(200.),
            visible_opportunity: true,
            urgent_defense: false,
            anonymous_contacts: 0,
        })
        .unwrap()
        .intent
        .unwrap();
    ops.set_strategic_intent(&mut team, &s, &intent).unwrap();
    ops.update(&mut team, &s).unwrap();
    (ops, team, s)
}

#[test]
fn reserve_reinforcement_counts_current_commitments_and_can_replace_a_historical_one() {
    for (historical, credited) in [(false, false), (true, false), (true, true)] {
        let (mut ops, mut team, mut s) = fixture();
        let (platoon, mission, ..) = team
            .missions()
            .into_iter()
            .find(|(_, order, ..)| {
                order.kind == MissionKind::Defend && order.target == Some(UnitId(1))
            })
            .unwrap();
        let old = UnitId(3);
        let new = UnitId(5);
        let historical_reserve = UnitId(6);
        assert_eq!(team.assignments().assignment(old), Some(Some(platoon)));
        let spec = ops.specs[&platoon].clone();
        let close = spec.assembly_region.center;
        s.tick = Tick(1);
        actor(&mut s, new.0, "armpw", 700., 400.);
        actor(&mut s, historical_reserve.0, "armpw", close.x, close.z);
        team.step(&s, &Default::default()).unwrap();
        let mission = mission.key();
        ops.set_observed_supply_readiness(BTreeMap::from([
            (old, credited.then_some(mission)),
            (new, None),
            (historical_reserve, None),
        ]));
        ops.set_bound_supply_missions(BTreeMap::from([
            (old, ObservedSupplyBinding { mission, historical }),
            (
                new,
                ObservedSupplyBinding {
                    mission,
                    historical: false,
                },
            ),
            (
                historical_reserve,
                ObservedSupplyBinding {
                    mission,
                    historical: true,
                },
            ),
        ]));
        assert!(spec.desired_combat_value > 69. && spec.desired_combat_value <= 138.);
        ops.fill_ordinary_combat(&mut team, &s, &spec, &mut Vec::new())
            .unwrap();
        let expected = (historical && !credited).then_some(platoon);
        assert_eq!(
            team.assignments().assignment(new),
            Some(expected),
            "old binding historical {historical}, credit retained {credited}"
        );
        assert_eq!(team.assignments().assignment(historical_reserve), Some(None));
        assert_eq!(team.assignments().assignment(old), Some(Some(platoon)));
    }
}

#[test]
fn operations_identity_preserves_scripted_supply_and_feedback_candidates() {
    use ach_core::operations_policy::{OperationsPolicyDecision, identity_model};

    let (scripted, team, snapshot) = fixture();
    let (mut learned, _, _) = fixture();
    learned
        .set_learned_policy(identity_model().unwrap())
        .unwrap();

    let mut events = Vec::new();
    learned
        .poll_learned_policy(&team, &snapshot, &mut events)
        .unwrap();
    let decision: OperationsPolicyDecision = serde_json::from_str(&events[0].detail).unwrap();
    assert_eq!(decision.action, decision.teacher_action);

    let missions = team.missions();
    assert!(missions.len() > 1);
    for (_, order, ..) in missions {
        assert_eq!(
            learned.allows_new_supply(&order, &snapshot),
            scripted.allows_new_supply(&order, &snapshot),
            "identity changed supply eligibility for {:?}",
            order.key()
        );
    }
    assert_eq!(
        learned.plan_candidates_for_feedback(&team, &snapshot),
        scripted.plan_candidates_for_feedback(&team, &snapshot)
    );
}

#[test]
fn new_free_ground_member_prefers_one_raid_without_stealing_existing_primary_defenders() {
    let (mut ops, mut team, mut s) = fixture();
    let primary = team
        .missions()
        .into_iter()
        .find(|(_, m, _, _)| m.kind == MissionKind::Defend && m.target == Some(UnitId(1)))
        .unwrap()
        .0;
    let raid = team
        .missions()
        .into_iter()
        .find(|(_, m, _, _)| m.kind == MissionKind::Raid)
        .unwrap()
        .0;
    assert_eq!(
        team.assignments().assignment(UnitId(3)),
        Some(Some(primary))
    );
    assert_eq!(
        team.assignments().assignment(UnitId(4)),
        Some(Some(primary))
    );
    #[cfg(not(legacy_red))]
    {
        let row = ops
            .commitment_report()
            .unwrap()
            .current
            .into_iter()
            .find(|r| r.platoon == primary)
            .unwrap();
        assert_eq!(row.nominal_ground_commitment, 138.);
        assert_eq!(row.reset_pending_nominal_ground_commitment, 138.);
        assert_eq!(row.ready_ground_source_value, Some(0.));
        assert_eq!(
            (
                row.assigned_members,
                row.live_assigned_members,
                row.reset_pending_members
            ),
            (2, 2, 2)
        );
    }
    s.tick = Tick(1);
    let reset = team.step(&s, &Default::default()).unwrap();
    let acknowledgments = reset
        .commands
        .iter()
        .filter(|p| {
            matches!(
                p.command,
                CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
            )
        })
        .map(|p| CommandResult {
            proposal: p.id,
            accepted: true,
            reason: None,
        })
        .collect::<Vec<_>>();
    assert_eq!(acknowledgments.len(), 4);
    ops.update(&mut team, &s).unwrap();
    s.tick = Tick(2);
    team.step(
        &s,
        &AdapterFeedback {
            commands: acknowledgments,
            ..Default::default()
        },
    )
    .unwrap();
    ops.update(&mut team, &s).unwrap();
    assert!(team.opening_member_ready(UnitId(3)) && team.opening_member_ready(UnitId(4)));
    #[cfg(not(legacy_red))]
    {
        let row = ops
            .commitment_report()
            .unwrap()
            .current
            .into_iter()
            .find(|r| r.platoon == primary)
            .unwrap();
        assert_eq!(row.nominal_ground_commitment, 138.);
        assert_eq!(row.reset_pending_nominal_ground_commitment, 0.);
        assert_eq!(row.ready_ground_source_value, Some(138.));
    }
    let missions = team
        .missions()
        .into_iter()
        .map(|(id, m, _, _)| (id, m))
        .collect::<BTreeMap<_, _>>();
    let goals = ops
        .specs
        .iter()
        .map(|(id, p)| (*id, (p.priority, p.desired_combat_value)))
        .collect::<BTreeMap<_, _>>();
    let tokens = [
        team.roster().token(UnitId(3)).unwrap(),
        team.roster().token(UnitId(4)).unwrap(),
    ];
    for tick in 3..30 {
        s.tick = Tick(tick);
        team.step(&s, &Default::default()).unwrap();
        ops.update(&mut team, &s).unwrap();
    }
    s.tick = Tick(30);
    actor(&mut s, 5, "armpw", 650., 400.);
    team.step(&s, &Default::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert_eq!(
        team.assignments().assignment(UnitId(5)),
        Some(Some(raid)),
        "legacy high-priority quiet Defend must not consume the new force"
    );
    assert_eq!(
        team.assignments().assignment(UnitId(3)),
        Some(Some(primary))
    );
    assert_eq!(
        team.assignments().assignment(UnitId(4)),
        Some(Some(primary))
    );
    assert_eq!(
        [
            team.roster().token(UnitId(3)).unwrap(),
            team.roster().token(UnitId(4)).unwrap()
        ],
        tokens
    );
    for (id, m, _, _) in team.missions() {
        assert_eq!(&m, &missions[&id]);
    }
    for (id, p) in &ops.specs {
        assert_eq!((p.priority, p.desired_combat_value), goals[id]);
    }
    assert!(
        !team.opening_member_ready(UnitId(5)),
        "new transfer remains reset-gated"
    );
    #[cfg(not(legacy_red))]
    {
        let views = ops.supply_demand_views(&team, &s).unwrap();
        let quiet = views
            .iter()
            .find(|v| v.platoon != primary && v.platoon != raid)
            .unwrap();
        assert_eq!(quiet.priority, 99);
        assert!(quiet.ready_shortfall.unwrap() > 0.);
        assert_eq!(
            views.iter().find(|v| v.platoon == raid).unwrap().priority,
            100
        );
    }
}

#[cfg(not(legacy_red))]
mod facts_tests {
    use super::*;
    use crate::opening::{CommitmentAsset, CommitmentExposureKind, ConstructionRiskObserver};
    fn case(
        age: f32,
        visibility: Visibility,
        long_secondary: bool,
    ) -> (ConstructionRiskObserver, ActorSnapshot) {
        let (map, catalog) = sources();
        let mut definitions = catalog.definitions().to_vec();
        let enemy = definitions.iter_mut().find(|u| u.name == "armpw").unwrap();
        if long_secondary {
            let mut short = enemy.weapons[0].clone();
            short.range = 100.;
            short.damage = 1000.;
            let mut long = short.clone();
            long.range = 1500.;
            long.damage = 1.;
            enemy.weapons = vec![short, long];
        }
        let catalog = Arc::new(WorldCatalog::new(definitions).unwrap());
        let mut s = ActorSnapshot::empty(0, Tick(100), Point2::new(map.width, map.depth));
        for d in catalog.definitions() {
            s.profiles
                .insert(d.name.clone(), crate::observation::profile(d));
        }
        actor(&mut s, 1, "armmex", 400., 400.);
        s.contacts.push(Contact {
            id: UnitId(901),
            identity: Some("armpw".into()),
            position: Point2::new(if long_secondary { 1200. } else { 3000. }, 400.),
            health_fraction: Some(1.),
            visibility,
            age_seconds: age,
            position_error: 0.,
        });
        (ConstructionRiskObserver::new(map, catalog), s)
    }
    #[test]
    fn secondary_mount_and_known_remembered_motion_are_bounded_without_flat_primary_substitution() {
        let assets = [CommitmentAsset {
            unit: UnitId(1),
            approach_radius: 0.,
        }];
        let (observer, s) = case(0., Visibility::LineOfSight, true);
        assert_eq!(
            observer.commitment_exposure(&s, &assets).unwrap()[&UnitId(1)].kind,
            CommitmentExposureKind::Threatened
        );
        let (observer, mut s) = case(1., Visibility::Remembered, false);
        assert_eq!(
            observer.commitment_exposure(&s, &assets).unwrap()[&UnitId(1)].kind,
            CommitmentExposureKind::ObservedQuiet,
            "known remembered source can be bounded far away without blanket uncertainty"
        );
        s.contacts[0].age_seconds = 100.;
        assert_eq!(
            observer.commitment_exposure(&s, &assets).unwrap()[&UnitId(1)].kind,
            CommitmentExposureKind::Threatened
        );
    }
    #[test]
    fn anonymous_and_unbounded_sources_are_globally_uncertain() {
        let (observer, mut s) = case(0., Visibility::Radar, false);
        let assets = [CommitmentAsset {
            unit: UnitId(1),
            approach_radius: 0.,
        }];
        s.contacts[0].identity = None;
        assert_eq!(
            observer.commitment_exposure(&s, &assets).unwrap()[&UnitId(1)].kind,
            CommitmentExposureKind::Uncertain
        );
        s.contacts[0].identity = Some("armpw".into());
        s.contacts[0].age_seconds = f32::MAX;
        assert_eq!(
            observer.commitment_exposure(&s, &assets).unwrap()[&UnitId(1)].kind,
            CommitmentExposureKind::Uncertain
        );
        s.contacts = (0..129)
            .map(|i| Contact {
                id: UnitId(1000 + i),
                identity: None,
                position: Point2::new(3000., 3000.),
                health_fraction: None,
                visibility: Visibility::Radar,
                age_seconds: 0.,
                position_error: 0.,
            })
            .collect();
        assert!(
            observer
                .commitment_exposure(&s, &assets)
                .unwrap()
                .values()
                .all(|v| v.kind == CommitmentExposureKind::Uncertain)
        );
    }

    #[test]
    fn exact_target_tags_and_malformed_mounts_do_not_create_false_priority_facts() {
        let (map, catalog) = sources();
        let mut s = ActorSnapshot::empty(0, Tick(100), Point2::new(map.width, map.depth));
        for d in catalog.definitions() {
            s.profiles
                .insert(d.name.clone(), crate::observation::profile(d));
        }
        actor(&mut s, 1, "armmex", 400., 400.);
        s.contacts.push(Contact {
            id: UnitId(901),
            identity: Some("armpw".into()),
            position: Point2::new(500., 400.),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        let mut defs = catalog.definitions().to_vec();
        let enemy = defs.iter_mut().find(|u| u.name == "armpw").unwrap();
        enemy.weapons[0].only_target_categories = vec!["surface".into()];
        let observer =
            ConstructionRiskObserver::new(map.clone(), Arc::new(WorldCatalog::new(defs).unwrap()));
        let assets = [CommitmentAsset {
            unit: UnitId(1),
            approach_radius: 0.,
        }];
        assert_eq!(
            observer.commitment_exposure(&s, &assets).unwrap()[&UnitId(1)].kind,
            CommitmentExposureKind::ObservedQuiet
        );
        let mut defs = catalog.definitions().to_vec();
        defs.iter_mut().find(|u| u.name == "armpw").unwrap().weapons[0].range = f32::NAN;
        let observer =
            ConstructionRiskObserver::new(map, Arc::new(WorldCatalog::new(defs).unwrap()));
        assert_eq!(
            observer.commitment_exposure(&s, &assets).unwrap()[&UnitId(1)].kind,
            CommitmentExposureKind::Uncertain,
            "malformed source range must not disappear through >0 filtering"
        );
    }
}

#[cfg(not(legacy_red))]
mod rules_tests {
    use super::*;
    fn step(ops: &mut OpeningOperations, team: &mut TeamRuntime, s: &mut ActorSnapshot, tick: u64) {
        s.tick = Tick(tick);
        team.step(s, &Default::default()).unwrap();
        ops.update(team, s).unwrap();
    }
    fn choice(ops: &OpeningOperations, target: u64) -> CommitmentChoice {
        ops.commitment_report()
            .unwrap()
            .current
            .into_iter()
            .find(|c| c.target == Some(UnitId(target)))
            .unwrap()
    }
    #[test]
    fn quiet_delay_threat_interrupt_and_primary_pinning_have_finite_truthful_priorities() {
        let (mut ops, mut team, mut s) = fixture();
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 200);
        for tick in 1..=29 {
            step(&mut ops, &mut team, &mut s, tick);
        }
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 200);
        step(&mut ops, &mut team, &mut s, 30);
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 99);
        assert_eq!(choice(&ops, 1).effective_new_allocation_priority, 200);
        assert_eq!(choice(&ops, 900).effective_new_allocation_priority, 100);
        let goals = ops
            .specs
            .iter()
            .map(|(id, p)| (*id, (p.priority, p.desired_combat_value)))
            .collect::<BTreeMap<_, _>>();
        s.contacts.push(Contact {
            id: UnitId(901),
            identity: None,
            position: Point2::new(3500., 3500.),
            health_fraction: None,
            visibility: Visibility::Radar,
            age_seconds: 0.,
            position_error: 1.,
        });
        step(&mut ops, &mut team, &mut s, 31);
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 200);
        assert_eq!(choice(&ops, 2).reason, "threat_facts_uncertain");
        for (id, p) in &ops.specs {
            assert_eq!((p.priority, p.desired_combat_value), goals[id]);
        }
        s.contacts.retain(|c| c.id != UnitId(901));
        actor(&mut s, 9, "armlab", 2500., 400.);
        step(&mut ops, &mut team, &mut s, 32);
        assert_eq!(
            ops.commitment_report().unwrap().primary_factory,
            Some(UnitId(1))
        );
        for tick in 33..=61 {
            step(&mut ops, &mut team, &mut s, tick);
        }
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 200);
        step(&mut ops, &mut team, &mut s, 62);
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 99);
    }
    #[test]
    fn missing_or_reclaimed_primary_never_selects_an_unapproved_replacement() {
        let (mut ops, mut team, mut s) = fixture();
        actor(&mut s, 9, "armlab", 2500., 400.);
        s.units.retain(|u| u.id != UnitId(1));
        s.tick = Tick(1);
        ops.observe_supply_lifecycle(
            &s,
            &AdapterFeedback {
                own_lifecycle: vec![OwnLifecycleEvent {
                    unit: UnitId(1),
                    side: 0,
                    tick: s.tick,
                    kind: OwnLifecycleKind::Reclaimed,
                }],
                ..Default::default()
            },
        );
        team.step(&s, &Default::default()).unwrap();
        ops.update(&mut team, &s).unwrap();
        assert_eq!(
            ops.commitment_report().unwrap().primary_factory,
            Some(UnitId(1))
        );
        // Use a distinct valid alternative event stream for destruction.
        let (mut ops, mut team, mut s) = fixture();
        actor(&mut s, 9, "armlab", 2500., 400.);
        s.units.retain(|u| u.id != UnitId(1));
        s.tick = Tick(1);
        ops.observe_supply_lifecycle(
            &s,
            &AdapterFeedback {
                own_lifecycle: vec![OwnLifecycleEvent {
                    unit: UnitId(1),
                    side: 0,
                    tick: s.tick,
                    kind: OwnLifecycleKind::Destroyed,
                }],
                ..Default::default()
            },
        );
        team.step(&s, &Default::default()).unwrap();
        ops.update(&mut team, &s).unwrap();
        assert_eq!(
            ops.commitment_report().unwrap().primary_factory,
            Some(UnitId(9))
        );
    }
    #[test]
    fn unsupported_posture_invalid_bands_and_illegal_raid_leave_baseline_ordering() {
        let (mut ops, mut team, mut s) = fixture();
        step(&mut ops, &mut team, &mut s, 30);
        let mut intent = ops.strategic_intent.clone().unwrap();
        intent.epoch += 1;
        intent.revision += 1;
        intent.posture = ach_core::strategic_opening::StrategicPosture::RecoverEnergy;
        ops.set_strategic_intent(&mut team, &s, &intent).unwrap();
        assert_eq!(
            choice(&ops, 2).effective_new_allocation_priority,
            choice(&ops, 2).base_priority
        );
        intent.epoch += 1;
        intent.revision += 1;
        intent.posture = ach_core::strategic_opening::StrategicPosture::ReinforceDefense;
        intent.raid_priority = 219;
        ops.set_strategic_intent(&mut team, &s, &intent).unwrap();
        assert_eq!(
            choice(&ops, 2).effective_new_allocation_priority,
            choice(&ops, 2).base_priority
        );
        intent.epoch += 1;
        intent.revision += 1;
        intent.raid_priority = 180;
        intent.defense_priority = 140;
        intent.posture = ach_core::strategic_opening::StrategicPosture::ApplyPressure;
        ops.set_strategic_intent(&mut team, &s, &intent).unwrap();
        s.contacts[0].visibility = Visibility::Remembered;
        ops.refresh_commitment(&team, &s).unwrap();
        assert!(
            ops.commitment_report()
                .unwrap()
                .current
                .iter()
                .all(|c| c.effective_new_allocation_priority == c.base_priority),
            "no legal competing Raid means baseline for primary and threat bands too"
        );
    }
    #[test]
    fn history_capacity_cannot_change_the_current_force_ranking() {
        let (mut a, mut ta, mut sa) = fixture();
        let (mut b, mut tb, mut sb) = fixture();
        let row = b.commitment_report().unwrap().current[0].clone();
        b.commitment.as_mut().unwrap().history = vec![row; 256];
        for tick in 1..=30 {
            step(&mut a, &mut ta, &mut sa, tick);
            step(&mut b, &mut tb, &mut sb, tick);
        }
        assert_eq!(
            a.commitment_report().unwrap().current,
            b.commitment_report().unwrap().current
        );
        assert!(b.commitment_report().unwrap().history_truncated);
    }
    #[test]
    fn parent_permission_is_default_off_and_requires_feasible_supply() {
        let default = StrategicOpeningConfig::default();
        let value = serde_json::to_value(&default).unwrap();
        assert!(value.get("selective_commitment").is_none());
        let restored: StrategicOpeningConfig = serde_json::from_value(value).unwrap();
        assert!(!restored.selective_commitment);
        assert!(
            StrategicOpeningConfig {
                selective_commitment: true,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            StrategicOpeningConfig {
                selective_commitment: true,
                feasible_supply: true,
                ..Default::default()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn aa_only_ground_movers_remain_free_and_cannot_consume_ordinary_ground_demand() {
        let (map, catalog) = sources();
        let mut defs = catalog.definitions().to_vec();
        let mut aa = catalog.get_by_name("armpw").unwrap().1.clone();
        aa.name = "source_aa_only".into();
        for weapon in &mut aa.weapons {
            weapon.only_target_categories = vec!["AIR".into()];
        }
        defs.push(aa);
        let catalog = Arc::new(WorldCatalog::new(defs).unwrap());
        let (mut ops, mut team, mut s) = fixture_with_sources(map, catalog);
        s.tick = Tick(1);
        let reset = team.step(&s, &Default::default()).unwrap();
        let acks = reset
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect();
        ops.update(&mut team, &s).unwrap();
        s.tick = Tick(2);
        team.step(
            &s,
            &AdapterFeedback {
                commands: acks,
                ..Default::default()
            },
        )
        .unwrap();
        ops.update(&mut team, &s).unwrap();
        for tick in 3..30 {
            step(&mut ops, &mut team, &mut s, tick);
        }
        actor(&mut s, 5, "source_aa_only", 650., 400.);
        actor(&mut s, 6, "source_aa_only", 680., 400.);
        step(&mut ops, &mut team, &mut s, 30);
        assert_eq!(
            team.assignments().assignment(UnitId(5)),
            Some(None),
            "AA-only source is not GroundCombat despite a damaging mount"
        );
        assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
    }

    #[test]
    fn observation_gaps_and_duplicate_ticks_never_manufacture_continuous_quiet() {
        let (mut ops, mut team, mut s) = fixture();
        step(&mut ops, &mut team, &mut s, 30);
        assert_eq!(
            choice(&ops, 2).effective_new_allocation_priority,
            200,
            "quiet endpoints are not30 consecutive observations"
        );
        for _ in 0..40 {
            ops.refresh_commitment(&team, &s).unwrap();
        }
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 200);
        for tick in 31..=59 {
            step(&mut ops, &mut team, &mut s, tick);
        }
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 200);
        step(&mut ops, &mut team, &mut s, 60);
        assert_eq!(choice(&ops, 2).effective_new_allocation_priority, 99);
        step(&mut ops, &mut team, &mut s, 62);
        assert_eq!(
            choice(&ops, 2).effective_new_allocation_priority,
            200,
            "gap resets quiet clock"
        );
    }

    #[test]
    fn active_220_guard_tail_uses_same_new_force_ranking_and_preserves_legacy_guard_credit() {
        let (map, catalog) = sources();
        let mut defs = catalog.definitions().to_vec();
        let mut aa = catalog.get_by_name("armpw").unwrap().1.clone();
        aa.name = "source_aa_only".into();
        for w in &mut aa.weapons {
            w.only_target_categories = vec!["AIR".into()];
        }
        defs.push(aa);
        let catalog = Arc::new(WorldCatalog::new(defs).unwrap());
        let (mut ops, mut team, mut s) = fixture_with_initial_sources(
            map,
            catalog,
            &[
                "armpw",
                "armpw",
                "armpw",
                "armpw",
                "armpw",
                "source_aa_only",
            ],
        );
        s.units
            .iter_mut()
            .find(|u| u.id == UnitId(50))
            .unwrap()
            .position = Point2::new(1000., 1000.);
        let request = ProtectedSiteRequest {
            job: JobId(77),
            builder: UnitId(50),
            definition: "armmex".into(),
            position: Point2::new(1000., 1000.),
            frame: None,
            finished: false,
            completed: false,
        };
        let security = ConstructionSecurityConfig {
            home_center: Point2::new(400., 400.),
            home_radius: 0.,
            escort_radius: 200.,
            min_escort_value: 69.,
            deadline_ticks: 900,
        };
        ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security)
            .unwrap();
        let guard = ops.specs.values().find(|p| p.priority == 220).unwrap().id;
        let raid = ops
            .specs
            .values()
            .find(|p| p.settings.mission == MissionKind::Raid)
            .unwrap()
            .id;
        s.tick = Tick(1);
        let reset = team.step(&s, &Default::default()).unwrap();
        let acks = reset
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect();
        ops.update(&mut team, &s).unwrap();
        ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security)
            .unwrap();
        s.tick = Tick(2);
        team.step(
            &s,
            &AdapterFeedback {
                commands: acks,
                ..Default::default()
            },
        )
        .unwrap();
        ops.update(&mut team, &s).unwrap();
        ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security)
            .unwrap();
        let guard_members = team.assignments().members(Some(guard));
        assert_eq!(guard_members.len(), 1);
        assert_eq!(
            s.own(*guard_members.iter().next().unwrap())
                .unwrap()
                .definition,
            "source_aa_only",
            "ordinary-only filter must leave existing guard valuation unchanged"
        );
        let mut intent = ops.strategic_intent.clone().unwrap();
        intent.epoch += 1;
        intent.revision += 1;
        intent.raid_demand_multiplier = 1.5;
        ops.set_strategic_intent(&mut team, &s, &intent).unwrap();
        let guard_order = team
            .missions()
            .into_iter()
            .find(|(id, ..)| *id == guard)
            .unwrap()
            .1;
        let guard_goal = (
            ops.specs[&guard].priority,
            ops.specs[&guard].desired_combat_value,
        );
        let tokens = guard_members
            .iter()
            .map(|id| (*id, team.roster().token(*id).unwrap()))
            .collect::<BTreeMap<_, _>>();
        actor(&mut s, 60, "armmex", 1800., 1200.);
        for tick in 3..=33 {
            step(&mut ops, &mut team, &mut s, tick);
            ops.update_construction_security(
                &mut team,
                &s,
                std::slice::from_ref(&request),
                &security,
            )
            .unwrap();
        }
        actor(&mut s, 99, "armpw", 650., 400.);
        step(&mut ops, &mut team, &mut s, 34);
        assert_eq!(
            team.assignments().assignment(UnitId(99)),
            Some(None),
            "active guard skips the first ordinary-fill path"
        );
        let events = ops
            .update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security)
            .unwrap();
        assert_eq!(
            team.assignments().assignment(UnitId(99)),
            Some(Some(raid)),
            "security tail must prefer Raid over new quiet asset"
        );
        assert!(
            !events
                .iter()
                .any(|e| e.event == "construction_security_raid_retasked"
                    || e.event == "construction_security_defense_retasked")
        );
        assert_eq!(team.assignments().members(Some(guard)), guard_members);
        for (id, token) in tokens {
            assert_eq!(team.roster().token(id), Some(token));
        }
        assert_eq!(
            team.missions()
                .into_iter()
                .find(|(id, ..)| *id == guard)
                .unwrap()
                .1,
            guard_order
        );
        assert_eq!(
            (
                ops.specs[&guard].priority,
                ops.specs[&guard].desired_combat_value
            ),
            guard_goal
        );
        let views = ops.supply_demand_views(&team, &s).unwrap();
        assert_eq!(
            views.iter().find(|v| v.platoon == raid).unwrap().priority,
            100
        );
        let quiet = ops
            .specs
            .values()
            .find(|p| p.settings.target == Some(UnitId(60)))
            .unwrap()
            .id;
        assert_eq!(
            views.iter().find(|v| v.platoon == quiet).unwrap().priority,
            99
        );
    }
}
