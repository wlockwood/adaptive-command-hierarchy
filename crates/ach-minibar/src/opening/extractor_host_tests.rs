use super::*;

/// Ordinary small unit-test World, not a paid commander-start episode.
/// The declared home is a hypothetical legal home (896,768), not the separate
/// protected-family input's actual home (640,768). No input JSON is modified.
fn observed_extractor_fixture() -> (OpeningHost, World, ActorSnapshot) {
    extractor_fixture(false, Point2::new(896., 768.))
}
fn extractor_fixture(
    empty_program: bool,
    commander_position: Point2,
) -> (OpeningHost, World, ActorSnapshot) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extractor_node_sites");
    let path = root.join("opening.json");
    let mut cfg: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    cfg.resolve_paths(path.parent().unwrap());
    cfg.starts[0].position = Point2::new(896., 768.);
    cfg.adaptive_economy_per_side.as_mut().unwrap()[0]
        .as_mut()
        .unwrap()
        .node_bound_extractor_sites = true;
    if empty_program {
        cfg.plans = [vec![], vec![]];
        cfg.adaptive_energy = None;
    }
    let prepared = crate::opening::prepare_opening(&cfg).unwrap();
    let siting = Arc::new(crate::opening::DefenseSiting::new(
        prepared.map.clone(),
        prepared.catalog.clone(),
    ));
    let capabilities = Arc::new(
        prepared
            .catalog
            .definitions()
            .iter()
            .map(|d| {
                (
                    d.name.clone(),
                    ach_core::opening::ConstructionCapability {
                        build_distance: d.strategic.build_distance,
                        footprint: [
                            d.strategic.footprint[0] as u32,
                            d.strategic.footprint[1] as u32,
                        ],
                        extracts_metal: d.strategic.extracts_metal,
                        extract_range: d.strategic.extract_range,
                        upkeep: ResourceAmount::new(
                            d.strategic.metal_upkeep as f64,
                            d.strategic.energy_upkeep as f64,
                        ),
                    },
                )
            })
            .collect(),
    );
    let mut host = OpeningHost::from_prepared(
        0,
        &prepared.effective,
        capabilities,
        siting,
        &prepared.preview().sides[0],
        prepared.host_wind(),
    )
    .unwrap();
    let mut world = World::new_with_static_features(
        prepared.map.clone(),
        prepared.catalog.clone(),
        WorldConfig {
            starting_resources: minibar::economy::Resources::new(1000., 1000.),
            observation_policy: ObservationPolicy::Filtered {
                line_of_sight_range: 0.,
                radar_range: 0.,
                radar_position_resolution: 32.,
                remember_last_seen: true,
            },
            ..Default::default()
        },
    )
    .unwrap();
    eprintln!("EXTRACTOR_WORLD_CREATED world_constructors=1");
    for (name, point) in [
        ("armcom", commander_position),
        ("armmex", Point2::new(768., 768.)),
        ("armflea", Point2::new(1700., 768.)),
    ] {
        world
            .spawn_active(
                0,
                prepared.catalog.get_by_name(name).unwrap().0,
                Vec2::new(point.x, point.z),
                minibar::BuildFacing::East,
            )
            .unwrap();
    }
    world.set_generation_evidence_enabled(true);
    for _ in 0..90 {
        world.step();
    }
    eprintln!("EXTRACTOR_WORLD_TICKS ticks=90 setup_spawned_units=3 mobile_constructor_units=0");
    host.capture(&world).unwrap();
    let observation = world.observation(0).unwrap();
    let snapshot = crate::from_observation_with_terrain(
        &world,
        &observation,
        crate::terrain_knowledge::from_compiled_map(&host.siting.map).unwrap(),
    )
    .unwrap();
    host.observe_expansion_sites(&snapshot).unwrap();
    eprintln!(
        "EXTRACTOR_NODE_SITE_UNIT_WORLD world_constructors=1 setup_spawned_units=3 mobile_constructor_units=0 native_ticks=90 qualification_episodes=0"
    );
    (host, world, snapshot)
}

#[test]
fn actual_host_observation_produces_node_eligibility_and_independent_site_coverage() {
    let (host, _world, snapshot) = observed_extractor_fixture();
    let node = Point2::new(1920., 768.);
    assert!(
        host.expansion_offer_allowed(&snapshot, node),
        "actual Host observer must produce its eligibility"
    );
    assert!(
        crate::opening::footprint_ground_los_witness(
            &snapshot,
            &host.siting.map,
            &host.siting.catalog,
            Point2::new(1440., 768.),
            64.
        )
        .unwrap()
        .is_some()
    );
    let builder = snapshot
        .units
        .iter()
        .find(|u| u.definition == "armcom")
        .unwrap()
        .id;
    let site = crate::opening::assess_construction_site(
        &snapshot,
        &host.siting.map,
        &host.siting.catalog,
        builder,
        "armmex",
        Point2::new(1440., 768.),
        BuildFacing::East,
        host.home,
        &host.economic.as_ref().unwrap().safety,
        &[],
        &host.reservations_for(None),
    )
    .unwrap();
    assert_eq!(
        site.status,
        crate::opening::ConstructionSiteStatus::HomeClear
    );
}

#[test]
fn desired_actual_host_node_offer_is_red_on_center_only_source() {
    let (mut host, _world, snapshot) = observed_extractor_fixture();
    let eligible = host
        .siting
        .map
        .metal_nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| host.expansion_offer_allowed(&snapshot, Point2::new(n.x, n.z)))
        .map(|(index, _)| index)
        .collect::<BTreeSet<_>>();
    assert!(
        eligible.contains(&2),
        "no manually supplied vacancy or known flag"
    );
    let forecast = crate::opening::EconomicForecast {
        stocks: snapshot.resources,
        capacity: ResourceAmount::new(1000., 1000.),
        income: host.income,
        upkeep: host.upkeep,
        committed: ResourceAmount::default(),
        remaining_authorization: ResourceAmount::new(1000., 1000.),
        expected_wind: 0.,
        wind_allowed: false,
    };
    let facts = host.extractor_node_facts(&snapshot, None);
    let mut sites = vec![];
    let offers = crate::opening::economy::economic_construction_for_host(
        &snapshot,
        &host.siting.map,
        &host.siting.catalog,
        host.economic.as_ref().unwrap(),
        &forecast,
        host.home,
        9000,
        &BTreeSet::new(),
        &[Point2::new(768., 768.)],
        &[],
        &host.reservations_for(None),
        Some(&eligible),
        None,
        false,
        &facts,
        &mut sites,
    )
    .unwrap();
    host.install_extractor_sites(sites);
    for offer in &offers {
        assert!(
            host.bound_extractor_offer_allowed(&snapshot, offer)
                .unwrap()
        );
    }
    assert!(
        offers.iter().any(|o| o.definition == "armmex"),
        "actual node eligibility and separate site witness must not be lost to center-only nomination"
    );
}

fn current_snapshot(host: &OpeningHost, world: &World) -> ActorSnapshot {
    crate::from_observation_with_terrain(
        world,
        &world.observation(0).unwrap(),
        crate::terrain_knowledge::from_compiled_map(&host.siting.map).unwrap(),
    )
    .unwrap()
}

fn current_node_offers(
    host: &mut OpeningHost,
    snapshot: &ActorSnapshot,
    census: Option<&mut crate::opening::EconomicOfferCensusRow>,
) -> Vec<crate::opening::EconomicConstructionOffer> {
    let eligible = host
        .siting
        .map
        .metal_nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| host.expansion_offer_allowed(snapshot, Point2::new(n.x, n.z)))
        .map(|(index, _)| index)
        .collect::<BTreeSet<_>>();
    let forecast = crate::opening::EconomicForecast {
        stocks: snapshot.resources,
        capacity: ResourceAmount::new(1000., 1000.),
        income: host.income,
        upkeep: host.upkeep,
        committed: ResourceAmount::default(),
        remaining_authorization: ResourceAmount::new(1000., 1000.),
        expected_wind: 0.,
        wind_allowed: false,
    };
    let facts = host.extractor_node_facts(snapshot, None);
    let mut sites = vec![];
    let offers = crate::opening::economy::economic_construction_for_host(
        snapshot,
        &host.siting.map,
        &host.siting.catalog,
        host.economic.as_ref().unwrap(),
        &forecast,
        host.home,
        9000,
        &BTreeSet::new(),
        &[Point2::new(768., 768.)],
        &[],
        &host.reservations_for(None),
        Some(&eligible),
        census,
        false,
        &facts,
        &mut sites,
    )
    .unwrap();
    host.install_extractor_sites(sites);
    offers
}

#[test]
fn far_observed_own_extractor_uses_actual_native_node_identity() {
    let (mut host, mut world, _) = observed_extractor_fixture();
    world
        .spawn_active(
            0,
            host.siting.catalog.get_by_name("armmex").unwrap().0,
            Vec2::new(1440., 768.),
            minibar::BuildFacing::East,
        )
        .unwrap();
    eprintln!("EXTRACTOR_EXTRA_SETUP_SPAWN units=1 mobile_constructor_units=0 native_ticks=0");
    host.capture(&world).unwrap();
    let snapshot = current_snapshot(&host, &world);
    host.observe_expansion_sites(&snapshot).unwrap();
    assert!(
        host.extractor_node_facts(&snapshot, None)
            .owned
            .contains(&2)
    );
    assert!(!host.expansion_offer_allowed(&snapshot, Point2::new(1920., 768.)));
    assert!(matches!(
        host.expansion
            .knowledge_for_test(crate::opening::NodeKey(2), snapshot.tick),
        Some(crate::opening::SiteKnowledge::OwnedBySelf { .. })
    ));
}

#[test]
fn pending_plan_uses_exact_source_snap_and_excludes_its_own_claim_at_admission() {
    let (mut host, _world, snapshot) = observed_extractor_fixture();
    let index = host.plans.len();
    host.plans.push(OpeningBuildStep {
        kind: OpeningStepKind::Build,
        definition: "armmex".into(),
        position: Point2::new(1448., 776.),
        facing: BuildFacing::West,
        deadline_ticks: 900,
        producer_definition: Some("armcom".into()),
        require_previous_productive: false,
        after: Some(vec![]),
        siting: None,
        not_before_tick: None,
    });
    assert!(
        host.extractor_node_facts(&snapshot, None)
            .claimed
            .contains(&2)
    );
    assert!(
        !host
            .extractor_node_facts(&snapshot, Some(index))
            .claimed
            .contains(&2)
    );
    assert!(
        current_node_offers(&mut host, &snapshot, None)
            .iter()
            .all(|o| o.definition != "armmex")
    );
}

#[test]
fn new_same_tick_observation_cannot_reuse_old_site_coverage() {
    let (mut host, _world, snapshot) = observed_extractor_fixture();
    let offers = current_node_offers(&mut host, &snapshot, None);
    let offer = offers
        .iter()
        .find(|o| o.definition == "armmex")
        .unwrap()
        .clone();
    assert!(
        host.bound_extractor_offer_allowed(&snapshot, &offer)
            .unwrap()
    );
    // Hypothetical missing-observation fault, NOT a claimed native sensor state.
    let mut missing = snapshot.clone();
    missing.own_sight_ranges.clear();
    host.observe_expansion_sites(&missing).unwrap();
    assert!(
        !host
            .bound_extractor_offer_allowed(&missing, &offer)
            .unwrap()
    );
    let mut row = crate::opening::EconomicOfferCensusRow::new(missing.tick);
    assert!(
        current_node_offers(&mut host, &missing, Some(&mut row))
            .iter()
            .all(|o| o.definition != "armmex")
    );
    assert_eq!(row.stages["armmex/offset_site_unobserved"], 1);
}

#[test]
fn diagnostic_node_or_position_cannot_create_permission_for_another_job() {
    let (mut host, _world, snapshot) = observed_extractor_fixture();
    let offers = current_node_offers(&mut host, &snapshot, None);
    let offer = offers
        .iter()
        .find(|o| o.definition == "armmex")
        .unwrap()
        .clone();
    let mut wrong = offer.clone();
    wrong.node_binding.as_mut().unwrap().node = 0;
    assert!(
        !host
            .bound_extractor_offer_allowed(&snapshot, &wrong)
            .unwrap()
    );
    let mut wrong = offer.clone();
    wrong.position.x += 16.;
    assert!(
        !host
            .bound_extractor_offer_allowed(&snapshot, &wrong)
            .unwrap()
    );
    let mut other_side = snapshot.clone();
    other_side.side = 1;
    assert!(
        !host
            .bound_extractor_offer_allowed(&other_side, &offer)
            .unwrap(),
        "cached source facts belong to the exact observing side"
    );
    let mut wrong = offer;
    wrong.builder = snapshot
        .units
        .iter()
        .find(|u| u.definition == "armflea")
        .unwrap()
        .id;
    assert!(
        !host
            .bound_extractor_offer_allowed(&snapshot, &wrong)
            .unwrap(),
        "new builder identity cannot borrow another candidate's source permission"
    );
}

fn unsupported_continuous_map() -> minibar::CompiledMap {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extractor_node_sites");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("map.json")).unwrap()).unwrap();
    value["continuous_metal"] = serde_json::json!({"density":{"cols":2,"rows":2,
        "origin_x":0.,"origin_z":0.,"step_x":4096.,"step_z":4096.,"values":[1.,1.,1.,1.]},
        "extractor_radius":500.,"extraction_scale":0.001});
    minibar::CompiledMap::compile(
        minibar::MapSource::from_json(&value.to_string(), Default::default())
            .unwrap()
            .0,
    )
    .unwrap()
}

#[test]
fn cached_discrete_candidate_cannot_enter_unsupported_continuous_context() {
    let (mut host, _world, snapshot) = observed_extractor_fixture();
    let offer = current_node_offers(&mut host, &snapshot, None)
        .into_iter()
        .find(|o| o.definition == "armmex")
        .unwrap();
    assert!(
        host.bound_extractor_offer_allowed(&snapshot, &offer)
            .unwrap()
    );
    // Context-corruption fault, not a claimed in-game mutable map transition.
    host.siting = Arc::new(crate::opening::DefenseSiting::new(
        Arc::new(unsupported_continuous_map()),
        host.siting.catalog.clone(),
    ));
    assert!(
        !host
            .bound_extractor_offer_allowed(&snapshot, &offer)
            .unwrap(),
        "a cached discrete-site witness cannot grant unsupported geometry"
    );
}

#[test]
fn unsupported_continuous_mode_does_not_publish_known_empty_when_no_builder_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extractor_node_sites");
    let catalog = WorldCatalog::new(
        minibar::catalog::load_catalog(&root.join("catalog.json"))
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let map = unsupported_continuous_map();
    let snapshot = ActorSnapshot::empty(0, Tick(90), Point2::new(map.width, map.depth));
    let config = crate::opening::AdaptiveEconomyConfig {
        observed_expansion_sites: true,
        node_bound_extractor_sites: true,
        ..Default::default()
    };
    let forecast = crate::opening::EconomicForecast {
        stocks: ResourceAmount::default(),
        capacity: ResourceAmount::new(1000., 1000.),
        income: ResourceAmount::new(12., 30.),
        upkeep: ResourceAmount::default(),
        committed: ResourceAmount::default(),
        remaining_authorization: ResourceAmount::new(1000., 1000.),
        expected_wind: 0.,
        wind_allowed: false,
    };
    let mut row = crate::opening::EconomicOfferCensusRow::new(snapshot.tick);
    let offers = crate::opening::rank_economic_construction_with_census(
        &snapshot,
        &map,
        &catalog,
        &config,
        &forecast,
        Point2::new(896., 768.),
        9000,
        &BTreeSet::new(),
        &[],
        &[],
        &[],
        Some(&BTreeSet::new()),
        Some(&mut row),
    )
    .unwrap();
    assert!(offers.is_empty());
    let categories = BTreeMap::from([("armmex".to_string(), macro_core::MacroCategory::Economy)]);
    assert!(
        row.quote_scan_unknowns_for(macro_core::MacroCategory::Economy, &categories)
            .contains(&crate::opening::EconomicScanUnknown::UnsupportedGeometry)
    );
}

#[test]
fn real_radar_only_resource_contact_remains_unknown_not_a_donating_empty_pool() {
    let (mut host, mut world, _) = observed_extractor_fixture();
    world
        .spawn_active(
            0,
            host.siting.catalog.get_by_name("armrad").unwrap().0,
            Vec2::new(896., 896.),
            minibar::BuildFacing::East,
        )
        .unwrap();
    let hidden = world
        .spawn_active(
            1,
            host.siting.catalog.get_by_name("armmex").unwrap().0,
            Vec2::new(2400., 768.),
            minibar::BuildFacing::East,
        )
        .unwrap();
    eprintln!("EXTRACTOR_EXTRA_SETUP_SPAWN units=2 mobile_constructor_units=0 native_ticks=0");
    world.step();
    eprintln!("EXTRACTOR_NODE_SITE_EXTRA_TICKS ticks=1");
    host.capture(&world).unwrap();
    let snapshot = current_snapshot(&host, &world);
    assert!(
        snapshot
            .contacts
            .iter()
            .any(|c| c.id.0 == hidden.to_raw() && c.identity.is_none()),
        "the real native radar observation, not a manually erased identity, is required"
    );
    host.observe_expansion_sites(&snapshot).unwrap();
    let facts = host.extractor_node_facts(&snapshot, None);
    assert!(facts.incomplete && facts.unknown.contains(&2));
    let mut row = crate::opening::EconomicOfferCensusRow::new(snapshot.tick);
    assert!(
        current_node_offers(&mut host, &snapshot, Some(&mut row))
            .iter()
            .all(|o| o.definition != "armmex")
    );
    let categories = BTreeMap::from([("armmex".to_string(), macro_core::MacroCategory::Economy)]);
    assert!(!row.quote_scan_complete_for(macro_core::MacroCategory::Economy, &categories));
}

fn poll_extractor_world(
    host: OpeningHost,
    world: &World,
) -> (StrategyController<OpeningHost>, Vec<minibar::QueuedAction>) {
    let mut controller = StrategyController::new(0, StrategyCadence::EVERY_TICK, host);
    let snapshot = current_snapshot(controller.strategy(), world);
    controller.strategy_mut().snapshot = Some(snapshot);
    let observation = world.observation(0).unwrap();
    controller.strategy_mut().capacity =
        ResourceAmount::new(observation.metal.capacity, observation.energy.capacity);
    let actions = controller.poll(&observation);
    assert!(
        controller.strategy().error.is_none(),
        "{:?}",
        controller.strategy().error
    );
    (controller, actions)
}

#[test]
fn actual_offset_offer_dispatch_preserves_native_node_and_source_price() {
    let (host, mut world, _) = extractor_fixture(true, Point2::new(1450., 768.));
    let (mut controller, actions) = poll_extractor_world(host, &world);
    let host = controller.strategy();
    let job = host
        .bridge
        .jobs()
        .find(|j| j.definition() == "armmex")
        .expect("actual adaptive MEX dispatch");
    let (_, profile) = host.siting.catalog.get_by_name("armmex").unwrap();
    let expected = ResourceAmount::new(profile.metal_cost as f64, profile.energy_cost as f64);
    assert_eq!(
        host.ledger
            .reservation_charge(ach_core::ReservationId(job.job().0)),
        Some(expected)
    );
    let offer = host
        .economic_steps
        .values()
        .find(|o| o.definition == "armmex")
        .unwrap();
    assert_eq!(offer.source_cost, expected);
    assert_eq!(offer.node_binding.as_ref().unwrap().node, 2);
    assert!(offer.position.distance(Point2::new(1920., 768.)) > 32.);
    assert_eq!(
        crate::opening::extractor_siting::bind_planned(
            &host.siting.map,
            profile,
            offer.position,
            offer.facing
        )
        .unwrap(),
        *offer.node_binding.as_ref().unwrap()
    );
    assert!(
        controller
            .strategy()
            .bridge
            .jobs()
            .any(|j| j.definition() == "armmex" && j.state() == S::Dispatched)
    );
    world.enqueue_actions(actions);
    world.step();
    eprintln!("EXTRACTOR_NODE_SITE_EXTRA_TICKS ticks=1");
    controller.strategy_mut().capture(&world).unwrap();
    let result = controller
        .strategy()
        .job_results()
        .into_iter()
        .find(|job| job.definition == "armmex")
        .unwrap();
    assert!(
        result.project.is_some(),
        "actual native project must be ordered: {result:?}"
    );
    let frame = result.frame.expect("actual native frame must be placed");
    assert!(!matches!(result.state, S::Rejected | S::Canceled | S::Lost));
    let entity = world
        .entities
        .get(minibar::EntityId::from_raw(frame.0))
        .unwrap();
    assert_eq!(
        world
            .map
            .nearest_metal_node(entity.position.x, entity.position.z, 500.),
        Some(2)
    );
    assert_eq!(
        result.requested_position,
        Some(Point2::new(entity.position.x, entity.position.z))
    );
    assert!(
        !world
            .events
            .iter()
            .any(|event| matches!(event, minibar::WorldEvent::PlacementRejected { .. }))
    );
}

#[test]
fn real_late_placement_rejection_cools_bound_node_once_not_nearby_site_lookup() {
    let (host, mut world, _) = extractor_fixture(true, Point2::new(1450., 768.));
    let (mut controller, actions) = poll_extractor_world(host, &world);
    let job = controller
        .strategy()
        .bridge
        .jobs()
        .find(|j| j.definition() == "armmex")
        .unwrap()
        .job();
    let offer = controller
        .strategy()
        .economic_steps
        .values()
        .find(|o| o.definition == "armmex")
        .unwrap()
        .clone();
    assert!(offer.position.distance(Point2::new(1920., 768.)) > 32.);
    // Explicit late physical interference AFTER the real offer and command.
    // This setup spawn is not paid work and does not change the catalog.
    world
        .spawn_active(
            0,
            controller
                .strategy()
                .siting
                .catalog
                .get_by_name("armsolar")
                .unwrap()
                .0,
            Vec2::new(offer.position.x, offer.position.z),
            minibar::BuildFacing::East,
        )
        .unwrap();
    eprintln!("EXTRACTOR_EXTRA_SETUP_SPAWN units=1 mobile_constructor_units=0 native_ticks=0");
    world.enqueue_actions(actions);
    world.step();
    eprintln!("EXTRACTOR_NODE_SITE_EXTRA_TICKS ticks=1");
    controller.strategy_mut().capture(&world).unwrap();
    eprintln!(
        "EXTRACTOR_LATE_REJECTION events={:?} jobs={:?}",
        world.events,
        controller.strategy().job_results()
    );
    let snapshot = current_snapshot(controller.strategy(), &world);
    let host = controller.strategy_mut();
    assert_eq!(host.bridge.job(job).unwrap().state(), S::Rejected);
    assert_eq!(
        host.bridge.placement_rejection_tick(job),
        Some(snapshot.tick)
    );
    host.observe_expansion_sites(&snapshot).unwrap();
    let knowledge = host
        .expansion
        .knowledge_for_test(crate::opening::NodeKey(2), snapshot.tick);
    assert!(
        matches!(knowledge,Some(crate::opening::SiteKnowledge::AttemptRejected{rejected,count:1,..}) if rejected==snapshot.tick),
        "{knowledge:?}"
    );
    host.observe_expansion_sites(&snapshot).unwrap();
    assert_eq!(
        host.expansion
            .knowledge_for_test(crate::opening::NodeKey(2), snapshot.tick),
        knowledge
    );
    assert!(
        !host
            .bound_extractor_offer_allowed(&snapshot, &offer)
            .unwrap()
    );
}

#[test]
fn observed_owner_loss_does_not_manufacture_vacancy_before_original_cadence() {
    let (mut host, mut world, _) = observed_extractor_fixture();
    let owner = world
        .spawn_active(
            0,
            host.siting.catalog.get_by_name("armmex").unwrap().0,
            Vec2::new(1440., 768.),
            minibar::BuildFacing::East,
        )
        .unwrap();
    eprintln!("EXTRACTOR_EXTRA_SETUP_SPAWN units=1 mobile_constructor_units=0 native_ticks=0");
    host.capture(&world).unwrap();
    let owned = current_snapshot(&host, &world);
    host.observe_expansion_sites(&owned).unwrap();
    assert!(matches!(
        host.expansion
            .knowledge_for_test(crate::opening::NodeKey(2), owned.tick),
        Some(crate::opening::SiteKnowledge::OwnedBySelf { .. })
    ));
    assert!(world.destroy_entity(owner));
    world.step();
    eprintln!("EXTRACTOR_NODE_SITE_EXTRA_TICKS ticks=1");
    host.capture(&world).unwrap();
    let lost = current_snapshot(&host, &world);
    assert!(
        !lost
            .tick
            .0
            .is_multiple_of(host.economic.as_ref().unwrap().interval_ticks)
    );
    host.observe_expansion_sites(&lost).unwrap();
    assert_eq!(
        host.expansion
            .knowledge_for_test(crate::opening::NodeKey(2), lost.tick),
        Some(crate::opening::SiteKnowledge::Unknown)
    );
    assert!(
        current_node_offers(&mut host, &lost, None)
            .iter()
            .all(|o| o.definition != "armmex")
    );
}

#[test]
fn node_geometry_remains_inside_original_eight_candidate_scan() {
    let (host, _world, mut snapshot) = observed_extractor_fixture();
    // Conditional pure ranker premise: all nine public nodes are eligible and
    // unclaimed in this hypothetical snapshot. This is NOT native vacancy.
    snapshot.units.retain(|unit| unit.definition != "armmex");
    let retained = snapshot
        .units
        .iter()
        .map(|unit| unit.id)
        .collect::<BTreeSet<_>>();
    snapshot
        .own_sight_ranges
        .retain(|id, _| retained.contains(id));
    snapshot
        .own_movement_classes
        .retain(|id, _| retained.contains(id));
    snapshot
        .own_ground_updates
        .retain(|id, _| retained.contains(id));
    snapshot
        .own_static_occupancy
        .retain(|id, _| retained.contains(id));
    snapshot
        .own_kinematics
        .retain(|id, _| retained.contains(id));
    snapshot
        .own_ground_motion
        .retain(|id, _| retained.contains(id));
    snapshot.validate().unwrap();
    let eligible = (0..host.siting.map.metal_nodes.len()).collect::<BTreeSet<_>>();
    assert_eq!(eligible.len(), 9);
    let forecast = crate::opening::EconomicForecast {
        stocks: snapshot.resources,
        capacity: ResourceAmount::new(1000., 1000.),
        income: host.income,
        upkeep: host.upkeep,
        committed: ResourceAmount::default(),
        remaining_authorization: ResourceAmount::new(1000., 1000.),
        expected_wind: 0.,
        wind_allowed: false,
    };
    let mut row = crate::opening::EconomicOfferCensusRow::new(snapshot.tick);
    let mut sites = vec![];
    let _ = crate::opening::economy::economic_construction_for_host(
        &snapshot,
        &host.siting.map,
        &host.siting.catalog,
        host.economic.as_ref().unwrap(),
        &forecast,
        host.home,
        9000,
        &BTreeSet::new(),
        &[],
        &[],
        &[],
        Some(&eligible),
        Some(&mut row),
        true,
        &crate::opening::economy::ExtractorNodeFacts::default(),
        &mut sites,
    )
    .unwrap();
    assert_eq!(row.stages.get("armmex/positions_generated"), Some(&9));
    assert_eq!(row.quote_positions_omitted(), 1);
    let examined: u32 = row
        .stages
        .iter()
        .filter(|(stage, _)| {
            stage.starts_with("armmex/site_")
                || stage.as_str() == "armmex/node_home_disjoint"
                || stage.as_str() == "armmex/node_geometry_unresolved"
                || stage.as_str() == "armmex/offset_site_unobserved"
        })
        .map(|(_, count)| *count)
        .sum();
    assert_eq!(examined, 8, "no ninth geometry/coverage/site assessment");
    assert!(
        row.stages
            .get("armmex/node_geometry_checks")
            .copied()
            .unwrap_or(0)
            <= 72
    );
    let categories = BTreeMap::from([("armmex".to_string(), macro_core::MacroCategory::Economy)]);
    assert!(
        row.quote_scan_unknowns_for(macro_core::MacroCategory::Economy, &categories)
            .contains(&crate::opening::EconomicScanUnknown::BoundedCandidates)
    );
}
