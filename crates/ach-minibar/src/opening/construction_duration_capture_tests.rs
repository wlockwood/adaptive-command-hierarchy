// Actual native catalog -> bounded unit-test World -> capture/current actor -> chosen append.
// No forecast validity, rate or tick field is assigned by this fixture.
fn duration_capture_fixture(enabled: bool) -> (OpeningHost, World) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = base.join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut cfg: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    cfg.resolve_paths(path.parent().unwrap());
    cfg.catalog_path = base.join("tests/fixtures/duration-native-capture-catalog.json");
    let extractor = cfg.plans[0][0].position;
    let solar = cfg.plans[0][1].position;
    cfg.adaptive_economy
        .as_mut()
        .unwrap()
        .streaming_construction_deadlines = enabled;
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
    let host = OpeningHost::from_prepared(
        0,
        &prepared.effective,
        capabilities,
        siting,
        &prepared.preview().sides[0],
        prepared.host_wind(),
    )
    .unwrap();
    assert_eq!(
        prepared
            .catalog
            .get_by_name("armsolar")
            .unwrap()
            .1
            .strategic
            .energy_upkeep,
        -20.
    );
    let mut world = World::new(
        prepared.map.clone(),
        prepared.catalog.clone(),
        WorldConfig {
            starting_resources: minibar::economy::Resources::new(1000., 1000.),
            ..Default::default()
        },
    )
    .unwrap();
    for (name, point) in [
        ("armcom", cfg.starts[0].position),
        (
            "armck",
            Point2::new(
                cfg.starts[0].position.x + 64.,
                cfg.starts[0].position.z + 128.,
            ),
        ),
        ("armsolar", solar),
        ("armmex", extractor),
    ] {
        world
            .spawn_active(
                0,
                prepared.catalog.get_by_name(name).unwrap().0,
                Vec2::new(point.x, point.z),
                minibar::placement::BuildFacing::East,
            )
            .unwrap();
    }
    for _ in 0..90 {
        world.step();
    }
    eprintln!(
        "DURATION_CAPTURE_UNIT_WORLD constructors=1 native_ticks=90 qualification_episodes=0"
    );
    (host, world)
}
fn duration_capture_snapshot(host: &OpeningHost, world: &World) -> ActorSnapshot {
    let observation = world.observation(0).unwrap();
    crate::from_observation_with_terrain(
        world,
        &observation,
        crate::terrain_knowledge::from_compiled_map(&host.siting.map).unwrap(),
    )
    .unwrap()
}
#[test]
fn duration_capture_native_signed_rates_reach_real_current_append() {
    let (mut host, world) = duration_capture_fixture(true);
    host.capture(&world).unwrap();
    let snapshot = duration_capture_snapshot(&host, &world);
    host.team.step(&snapshot, &Default::default()).unwrap();
    let before = host.plans.len();
    host.append_economic_work(&snapshot, false).unwrap();
    assert_eq!(
        host.plans.len(),
        before + 1,
        "real current source actor must choose an actual offer before the new duration assertion"
    );
    let row = host
        .construction_duration_estimates
        .last()
        .expect("real selected offer receipt");
    assert_eq!(host.physical_tick, snapshot.tick.0);
    assert_eq!(
        host.income,
        ResourceAmount::new(
            world.teams[0].economy.metal.income_per_second,
            world.teams[0].economy.energy.income_per_second
        )
    );
    assert_eq!(
        host.upkeep,
        ResourceAmount::new(0., 3.),
        "only the real extractor positive upkeep is expense; native Solar production is already in observed income"
    );
    assert!(
        host.duration_rates_known,
        "legitimate signed native upkeep cannot make actual capture unknown"
    );
    assert_eq!(
        row.basis,
        DurationBasis::ConstantObservedRates,
        "the actual append must consume current capture provenance, without a manual known=true fixture"
    );
    let inputs = row.inputs.as_ref().unwrap();
    assert_eq!(inputs.observed_at, snapshot.tick);
    assert_eq!(inputs.income, host.income);
    assert_eq!(inputs.upkeep, host.upkeep);
    let proof = row.forecast_provenance.as_ref().unwrap();
    assert!(
        proof.native_rates_known
            && proof.committed_demand_known
            && proof.capture_tick_matches_snapshot
    );
    assert_eq!(proof.physical_tick, snapshot.tick);
    assert_eq!(proof.snapshot_tick, snapshot.tick);
    let mut legacy = serde_json::to_value(row).unwrap();
    legacy
        .as_object_mut()
        .unwrap()
        .remove("forecast_provenance");
    let old: ConstructionDurationRecord = serde_json::from_value(legacy).unwrap();
    assert!(
        old.forecast_provenance.is_none(),
        "old record deserialization stays compatible"
    );
    // Pure typed-width witness, not a valid forecast or native observation.
    let mut widest = serde_json::to_value(row).unwrap();
    fn widen(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Number(_) => *v = serde_json::json!(1.7976931348623157e308),
            serde_json::Value::Object(o) => {
                for v in o.values_mut() {
                    widen(v)
                }
            }
            _ => {}
        }
    }
    widen(&mut widest);
    for key in [
        "tick",
        "job",
        "nominal_deadline_ticks",
        "revised_deadline_ticks",
        "applied_deadline_ticks",
    ] {
        widest[key] = serde_json::json!(u64::MAX);
    }
    widest["basis"] = serde_json::json!("unavailable_energy_throughput");
    assert!(
        serde_json::to_string_pretty(&widest).unwrap().len() + 1024 < 4096,
        "added bounded provenance fits the declared future row allowance"
    );
}

#[test]
fn duration_capture_native_default_off_preserves_actor_source_and_plan_wire() {
    let mut completed = vec![];
    for enabled in [false, true] {
        let (mut h, w) = duration_capture_fixture(enabled);
        h.capture(&w).unwrap();
        let s = duration_capture_snapshot(&h, &w);
        h.team.step(&s, &Default::default()).unwrap();
        let before = h.plans.len();
        h.append_economic_work(&s, false).unwrap();
        assert_eq!(h.plans.len(), before + 1);
        if !enabled {
            assert!(h.construction_duration_estimates.is_empty());
        }
        completed.push((
            serde_json::to_value(&h.plans).unwrap(),
            serde_json::to_value(&h.economic_decisions).unwrap(),
            serde_json::to_value(&h.investment.decisions).unwrap(),
            serde_json::to_value(&h.investment.census).unwrap(),
            h.income,
            h.upkeep,
        ));
    }
    assert_eq!(
        completed[0], completed[1],
        "same actual source actor, original pass and ample-stock duration; default-Off gets no extra estimate wire"
    );
}
#[test]
fn duration_capture_native_stale_tick_is_still_missing_provenance() {
    let (mut h, mut w) = duration_capture_fixture(true);
    h.capture(&w).unwrap();
    assert!(h.duration_rates_known);
    for _ in 0..90 {
        w.step();
    }
    eprintln!(
        "DURATION_CAPTURE_UNIT_WORLD constructors=0 native_ticks=90 qualification_episodes=0"
    );
    let s = duration_capture_snapshot(&h, &w);
    assert_eq!(s.tick, Tick(180));
    h.team.step(&s, &Default::default()).unwrap();
    let before = h.plans.len();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), before + 1);
    let row = h.construction_duration_estimates.last().unwrap();
    assert_eq!(row.basis, DurationBasis::MissingForecastFacts);
    let p = row.forecast_provenance.as_ref().unwrap();
    assert!(p.native_rates_known && p.committed_demand_known);
    assert!(!p.capture_tick_matches_snapshot);
    assert_eq!(p.physical_tick, Tick(90));
    assert_eq!(p.snapshot_tick, Tick(180));
    assert!(row.inputs.is_none());
}
#[test]
fn duration_capture_native_missing_definition_stays_unknown() {
    let (mut h, mut w) = duration_capture_fixture(true);
    let solar = w
        .entities
        .iter()
        .find(|(_, u)| w.catalog.get(u.definition).unwrap().name == "armsolar")
        .unwrap()
        .0;
    // Explicit malformed native-catalog identity fault; do not step this World
    // or forge an actor profile after injecting an unknown definition.
    w.entities.get_mut(solar).unwrap().definition = minibar::UnitDefId(u32::MAX);
    h.capture(&w).unwrap();
    assert!(!h.duration_rates_known);
}
#[test]
fn duration_capture_native_nonfinite_rate_stays_unknown() {
    let (mut h, mut w) = duration_capture_fixture(true);
    let solar = w.catalog.get_by_name("armsolar").unwrap().0;
    // Explicit nonfinite-source fault, separate from the untouched real Solar
    // positive fixture. No native update or actor projection follows the fault.
    let mut definitions = w.catalog.definitions().to_vec();
    definitions[solar.0 as usize].strategic.energy_upkeep = f32::NAN;
    w.catalog = Arc::new(WorldCatalog::new(definitions).unwrap());
    h.capture(&w).unwrap();
    assert!(!h.duration_rates_known);
}
#[test]
fn duration_capture_native_known_rates_do_not_waive_unpriced_utility() {
    let (mut h, w) = duration_capture_fixture(true);
    h.capture(&w).unwrap();
    let s = duration_capture_snapshot(&h, &w);
    h.team.step(&s, &Default::default()).unwrap();
    let helper = s.units.iter().find(|u| u.definition == "armck").unwrap().id;
    let target = s
        .units
        .iter()
        .find(|u| u.definition == "armcom")
        .unwrap()
        .id;
    // Deliberately unresolved current Host utility context; this is not a claim
    // that a native Repair was ordered/accepted or that full-health work is useful.
    h.utility.insert(
        helper,
        (
            crate::opening::BuilderWorkChoice {
                work: BuilderWorkKind::Repair { target },
                destination: None,
                reason: "unpriced source-context negative".into(),
            },
            s.tick,
        ),
    );
    let before = h.plans.len();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), before + 1);
    let row = h.construction_duration_estimates.last().unwrap();
    assert_eq!(row.basis, DurationBasis::MissingForecastFacts);
    let p = row.forecast_provenance.as_ref().unwrap();
    assert!(p.native_rates_known && p.capture_tick_matches_snapshot);
    assert!(!p.committed_demand_known);
    assert!(row.inputs.is_none());
}
