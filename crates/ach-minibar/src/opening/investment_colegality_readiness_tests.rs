//! Supplied legal observation/history premises through the actual Host producer.
//! No World or native rollout: completion and cash below are explicit fixture facts.
use super::*;
use ach_core::{opening::ConstructionId, opening_investment as policy};

fn fixture(node_bound: bool, teacher: bool) -> (OpeningHost, ActorSnapshot) {
    fixture_options(node_bound, teacher, false, false, true)
}

fn fixture_options(
    node_bound: bool,
    teacher: bool,
    whole_job: bool,
    second_pressure: bool,
    released: bool,
) -> (OpeningHost, ActorSnapshot) {
    fixture_prefix(
        node_bound,
        teacher,
        whole_job,
        second_pressure,
        released,
        false,
    )
}

pub(super) fn fixture_prefix(
    node_bound: bool,
    teacher: bool,
    whole_job: bool,
    second_pressure: bool,
    released: bool,
    single_solar: bool,
) -> (OpeningHost, ActorSnapshot) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extractor_node_sites");
    let mut cfg: OpeningConfig =
        serde_json::from_slice(&std::fs::read(root.join("opening.json")).unwrap()).unwrap();
    cfg.resolve_paths(&root);
    // Use the explicit four-Solar prefix through ordinary static preparation.
    // The separate optional compact-power preparation refusal is retained in evidence.
    cfg.adaptive_energy = None;
    // A separate source-only family; the archived native inputs are untouched.
    cfg.starts[0].position = Point2::new(1400., 768.);
    cfg.plans[0][3].position = Point2::new(1920., 384.);
    cfg.plans[0][4].position = cfg.plans[0][3].position;
    for (index, position) in [
        (1, Point2::new(1100., 600.)),
        (2, Point2::new(1400., 600.)),
        (5, Point2::new(1100., 900.)),
        (6, Point2::new(1400., 1400.)),
    ] {
        cfg.plans[0][index].position = position;
    }
    let mut radar = cfg.plans[0][0].clone();
    radar.definition = "armrad".into();
    radar.position = Point2::new(1648., 768.);
    radar.after = Some(vec![7]);
    cfg.plans[0].push(radar);
    if single_solar {
        cfg.plans[0] = cfg.plans[0]
            .iter()
            .enumerate()
            .filter(|(index, _)| ![2, 5, 6].contains(index))
            .map(|(_, step)| step.clone())
            .collect();
        for (index, step) in cfg.plans[0].iter_mut().enumerate() {
            step.after = Some(if index == 0 { vec![] } else { vec![index - 1] });
        }
        cfg.adaptive_economy_per_side.as_mut().unwrap()[0]
            .as_mut()
            .unwrap()
            .resource_coupled_power = true;
    }
    cfg.adaptive_economy_per_side.as_mut().unwrap()[0]
        .as_mut()
        .unwrap()
        .node_bound_extractor_sites = node_bound;
    cfg.macro_strategy_per_side.as_mut().unwrap()[0]
        .as_mut()
        .unwrap()
        .whole_job_allocation = whole_job;
    if !teacher {
        cfg.investment_policy_per_side = None;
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
                            d.strategic.metal_upkeep.max(0.) as f64,
                            d.strategic.energy_upkeep.max(0.) as f64,
                        ),
                    },
                )
            })
            .collect(),
    );
    let mut h = OpeningHost::from_prepared(
        0,
        &prepared.effective,
        capabilities,
        siting,
        &prepared.preview().sides[0],
        prepared.host_wind(),
    )
    .unwrap();
    let mut s = ActorSnapshot::empty(
        0,
        Tick(if single_solar { 4499 } else { 4500 }),
        Point2::new(prepared.map.width, prepared.map.depth),
    );
    s.resources = ResourceAmount::new(1000., 1000.);
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&prepared.map).unwrap());
    for d in prepared.catalog.definitions() {
        s.profiles
            .insert(d.name.clone(), crate::observation::profile(d));
    }
    add_unit(&h, &mut s, UnitId(1), "armcom", cfg.starts[0].position);
    let mut paid = ResourceAmount::default();
    for index in 0..h.initial_plan_len {
        let step = h.plans[index].clone();
        let id = JobId(1 + index as u64);
        let frame = UnitId(10 + index as u64);
        let cost = s.profiles[&step.definition].cost;
        paid = paid.plus(cost);
        h.ledger
            .reserve(
                ReservationRequest {
                    id: ReservationId(id.0),
                    authorization: AuthorizationId(1),
                    owner: ControllerId(3),
                    amount: cost,
                },
                Tick(0),
            )
            .unwrap();
        h.ledger.commit(ReservationId(id.0), Tick(0)).unwrap();
        h.ledger.record_spend(ReservationId(id.0), cost).unwrap();
        h.reservations.insert(id, ReservationId(id.0));
        h.submitted.insert(index);
        let builder = if step.kind == OpeningStepKind::Produce {
            let producer = h.plans[..index]
                .iter()
                .position(|p| Some(&p.definition) == step.producer_definition.as_ref())
                .expect("paid prefix producer");
            UnitId(10 + producer as u64)
        } else {
            UnitId(1)
        };
        let submission = ConstructionSubmission {
            job: id,
            builder,
            definition: step.definition.clone(),
            deadline: h.limit,
            proposal: ProposalId(id.0),
            sequence: id.0,
            tick: Tick(index as u64 * 10),
        };
        if step.kind == OpeningStepKind::Produce {
            h.bridge.register_production(submission).unwrap();
        } else {
            h.bridge.register(submission).unwrap();
        }
        let project = ConstructionId(id.0);
        for (tick, kind) in [
            (1, E::Accepted),
            (2, E::Ordered { project }),
            (3, E::Placed { project, frame }),
            (
                4,
                E::Progress {
                    project,
                    progress: 1.,
                    spent: cost,
                },
            ),
        ] {
            h.bridge
                .record(id, Tick(index as u64 * 10 + tick), kind)
                .unwrap();
        }
        if step.kind == OpeningStepKind::Produce && released {
            h.bridge
                .ingest(
                    Tick(index as u64 * 10 + 5),
                    &[minibar::WorldEvent::FactoryReleased {
                        factory: minibar::EntityId::from_raw(builder.0),
                        entity: minibar::EntityId::from_raw(frame.0),
                    }],
                )
                .unwrap();
        } else if step.kind != OpeningStepKind::Produce {
            h.bridge
                .record(
                    id,
                    Tick(index as u64 * 10 + 5),
                    E::Completed { project, frame },
                )
                .unwrap();
        }
        if step.kind != OpeningStepKind::Produce || released {
            h.bridge
                .record(id, Tick(index as u64 * 10 + 6), E::Activated { frame })
                .unwrap();
        }
        let position = if step.definition == "armck" {
            Point2::new(1400., 832.)
        } else {
            step.position
        };
        add_unit(&h, &mut s, frame, &step.definition, position);
        if step.kind == OpeningStepKind::Produce && !released {
            s.units.last_mut().unwrap().active = false;
        }
    }
    assert_eq!(
        paid,
        ResourceAmount::new(if single_solar { 1375. } else { 1840. }, 4630.)
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), paid);
    assert_eq!(h.initial_plan_len, if single_solar { 6 } else { 9 });
    h.income = ResourceAmount::new(2., 80.);
    h.upkeep = ResourceAmount::new(0., 2.);
    s.contacts.push(Contact {
        id: UnitId(1000),
        position: Point2::new(2100., 384.),
        identity: Some("armpw".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    if second_pressure {
        // This discloses current pressure within the original 1000-unit trigger;
        // only the first factory has the stronger actual weapon-range premise.
        s.contacts.push(Contact {
            id: UnitId(2001),
            position: Point2::new(1300., 1650.),
            identity: Some("armpw".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
    }
    for contact in &s.contacts {
        let witness = crate::opening::footprint_ground_los_witness(
            &s,
            &h.siting.map,
            &h.siting.catalog,
            contact.position,
            0.,
        )
        .unwrap();
        assert!(
            witness.is_some(),
            "current LOS contact requires an actual paid own ground-sight witness"
        );
        if contact.id == UnitId(2001) {
            assert_eq!(witness, Some(UnitId(16)));
        }
    }
    if single_solar {
        // These are supplied nominal current rates of exactly the paid active
        // prefix, not a native observed history. Storage excludes the initial
        // commander's definition storage, already in total_starting_storage.
        h.income = ResourceAmount::default();
        h.upkeep = ResourceAmount::default();
        h.capacity = cfg.total_starting_storage;
        for unit in &s.units {
            let d = h.siting.catalog.get_by_name(&unit.definition).unwrap().1;
            h.income = h.income.plus(ResourceAmount::new(
                d.strategic.metal_make as f64,
                d.strategic.energy_make as f64 + (-d.strategic.energy_upkeep as f64).max(0.),
            ));
            h.upkeep = h.upkeep.plus(ResourceAmount::new(
                d.strategic.metal_upkeep.max(0.) as f64,
                d.strategic.energy_upkeep.max(0.) as f64,
            ));
            if unit.id != UnitId(1) {
                h.capacity = h.capacity.plus(ResourceAmount::new(
                    d.strategic.metal_storage as f64,
                    d.strategic.energy_storage as f64,
                ));
            }
            if d.strategic.extracts_metal > 0. {
                let node = h
                    .siting
                    .map
                    .metal_nodes
                    .iter()
                    .find(|n| unit.position == Point2::new(n.x, n.z))
                    .unwrap();
                h.income.metal +=
                    f64::from(d.strategic.extracts_metal) * f64::from(node.yield_value);
            }
        }
        assert!((h.income.metal - 4.).abs() < 1e-6);
        assert_eq!(h.income.energy - h.upkeep.energy, 54.);
        assert_eq!(h.capacity.energy, 1300.);
        // The original Host poll below establishes roster, Operations and
        // parent authority before issuing actual source production commands.
        return (h, s);
    }
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.refresh_strategic(&s).unwrap();
    assert_eq!(
        h.macro_planner.as_ref().unwrap().report().bootstrap_ready,
        released
    );
    (h, s)
}

pub(super) fn add_unit(h: &OpeningHost, s: &mut ActorSnapshot, id: UnitId, name: &str, position: Point2) {
    let d = h.siting.catalog.get_by_name(name).unwrap().1;
    s.units.push(OwnUnit {
        id,
        definition: name.into(),
        position,
        health: d.health,
        max_health: d.health,
        active: true,
        role: crate::observation::role(d),
        range: s.profiles[name].range,
        speed: d.movement.max_speed,
    });
    if let Some(class) = &d.strategic.movement_class {
        s.own_movement_classes.insert(id, class.clone());
    }
    s.own_sight_ranges
        .insert(id, d.strategic.sight_distance.unwrap_or(0.));
    s.own_kinematics.insert(
        id,
        OwnKinematics {
            heading: minibar::BuildFacing::East.heading(),
            realized_velocity: None,
        },
    );
}

#[test]
fn investment_colegality_actual_host_teacher_has_mex_and_llt() {
    for node_bound in [false, true] {
        let (mut h, s) = fixture(node_bound, true);
        assert_eq!(
            crate::opening::footprint_ground_los_witness(
                &s,
                &h.siting.map,
                &h.siting.catalog,
                Point2::new(1920., 768.),
                64.
            )
            .unwrap(),
            Some(UnitId(18))
        );
        h.append_economic_work(&s, false).unwrap();
        let row = h
            .investment
            .decisions
            .last()
            .expect("original Teacher decision");
        assert!(
            row.mask[policy::ACTION_MEX] && row.mask[policy::ACTION_LLT],
            "{:?}",
            row.mask
        );
        assert_eq!(row.action, policy::ACTION_LLT);
        let offer = h.economic_steps.values().next().unwrap();
        assert_eq!(offer.source_cost, s.profiles["armllt"].cost);
        assert!(offer.site.dispatchable());
        assert!(h.team.roster().token(offer.builder).is_some());
        assert_eq!(row.mask, [true, true, false, true]);
        assert!(
            s.contacts[0]
                .position
                .distance(s.own(UnitId(13)).unwrap().position)
                <= s.profiles["armpw"].range
        );
        assert!(offer.position.distance(s.contacts[0].position) <= s.profiles["armllt"].range);
        let builder = s.own(offer.builder).unwrap();
        let nominal_seconds = offer.travel_seconds
            + s.profiles["armllt"].build_time / s.profiles[&builder.definition].build_power;
        assert!(
            nominal_seconds
                < f64::from(
                    s.own(UnitId(13)).unwrap().health / s.profiles["armpw"].combat.nominal_dps
                )
        );
        eprintln!(
            "paid_prefix=1840M/4630E node_bound={node_bound} actual_teacher_mask={:?} selected={} source_cost={:?}",
            row.mask, offer.definition, offer.source_cost
        );
    }
}

fn decision_mask(h: &mut OpeningHost, s: &ActorSnapshot) -> [bool; policy::ACTION_COUNT] {
    h.append_economic_work(s, false).unwrap();
    h.investment
        .decisions
        .last()
        .expect("actual producer decision")
        .mask
}

#[test]
fn investment_colegality_radar_contact_never_supplies_ground_vacancy() {
    for node_bound in [false, true] {
        let (mut h, mut s) = fixture(node_bound, true);
        s.own_sight_ranges.clear();
        // The paid radar still exists and a radar echo is current. Neither is LOS.
        s.contacts[0].visibility = Visibility::Radar;
        let mask = decision_mask(&mut h, &s);
        assert!(!mask[policy::ACTION_MEX]);
        assert!(matches!(
            h.expansion
                .knowledge_for_test(crate::opening::NodeKey(2), s.tick),
            Some(crate::opening::SiteKnowledge::Unknown)
        ));
        let census = h.investment.census.as_ref().unwrap().rows.last().unwrap();
        assert!(census.stages.contains_key("armmex/observation_unknown"));
        assert!(!census.stages.contains_key("armmex/observation_occupied"));
    }
}

#[test]
fn investment_colegality_paid_radar_outside_ground_sight_withholds_vacancy() {
    let (mut h, mut s) = fixture(true, true);
    // Keep the catalog sight/radar facts; the node remains inside radar radius
    // but its complete observation plot is beyond actual ground sight.
    s.units
        .iter_mut()
        .find(|u| u.definition == "armrad")
        .unwrap()
        .position = Point2::new(1200., 768.);
    assert!(!decision_mask(&mut h, &s)[policy::ACTION_MEX]);
    assert!(matches!(
        h.expansion
            .knowledge_for_test(crate::opening::NodeKey(2), s.tick),
        Some(crate::opening::SiteKnowledge::Unknown)
    ));
}

#[test]
fn investment_colegality_anonymous_contact_preserves_node_bound_unknown() {
    let (mut h, mut s) = fixture(true, true);
    s.contacts[0].identity = None;
    assert!(!decision_mask(&mut h, &s)[policy::ACTION_MEX]);
    let facts = h.extractor_node_facts(&s, None);
    assert!(facts.incomplete);
    assert!(
        facts
            .reasons
            .contains(&crate::opening::EconomicScanUnknown::Observation)
    );
    assert_eq!(facts.unknown.len(), h.siting.map.metal_nodes.len());
}

#[test]
fn investment_colegality_observed_extractor_occupancy_withholds_mex() {
    for node_bound in [false, true] {
        let (mut h, mut s) = fixture(node_bound, true);
        s.contacts.push(Contact {
            id: UnitId(2000),
            position: Point2::new(1920., 768.),
            identity: Some("armmex".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        assert!(!decision_mask(&mut h, &s)[policy::ACTION_MEX]);
        assert!(matches!(
            h.expansion
                .knowledge_for_test(crate::opening::NodeKey(2), s.tick),
            Some(crate::opening::SiteKnowledge::ObservedOccupied { .. })
        ));
    }
}

#[test]
fn investment_colegality_cash_and_lifetime_gates_are_actual_producer_refusals() {
    for gate in ["cash", "lifetime"] {
        let (mut h, mut s) = fixture(true, true);
        if gate == "cash" {
            s.resources = ResourceAmount::default();
            h.income = ResourceAmount::default();
            h.upkeep = ResourceAmount::default();
        } else {
            let remaining = h.ledger_limit.minus(h.ledger.used(AuthorizationId(1)));
            h.ledger
                .reserve(
                    ReservationRequest {
                        id: ReservationId(100),
                        authorization: AuthorizationId(1),
                        owner: ControllerId(3),
                        amount: ResourceAmount::new(remaining.metal - 49., 0.),
                    },
                    s.tick,
                )
                .unwrap();
        }
        let mask = decision_mask(&mut h, &s);
        assert!(
            !mask[policy::ACTION_MEX] && !mask[policy::ACTION_LLT],
            "{gate}: {mask:?}"
        );
        let census = h.investment.census.as_ref().unwrap().rows.last().unwrap();
        let stage = if gate == "cash" {
            "no_resource_supply"
        } else {
            "lifetime_authorization"
        };
        assert!(
            census.stages.contains_key(&format!("armmex/{stage}")),
            "{census:?}"
        );
    }
}

#[test]
fn investment_colegality_current_parent_category_cap_refuses_military() {
    let (mut h, mut s) = fixture(true, true);
    s.tick = Tick(4680);
    s.resources.energy = 1.;
    h.income.energy = 0.;
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    assert!(!decision_mask(&mut h, &s)[policy::ACTION_LLT]);
    let row = h.investment.census.as_ref().unwrap().rows.last().unwrap();
    assert!(
        row.stages
            .keys()
            .any(|key| key.starts_with("armllt/parent_Deferred") && key.contains("CategoryCap")),
        "{row:?}"
    );
}

#[test]
fn investment_colegality_expired_vacancy_and_authority_grant_nothing() {
    let (mut h, mut s) = fixture(true, true);
    h.observe_expansion_sites(&s).unwrap();
    s.tick = Tick(s.tick.0 + 630);
    s.own_sight_ranges.clear();
    assert!(matches!(
        h.expansion
            .knowledge_for_test(crate::opening::NodeKey(2), s.tick),
        Some(crate::opening::SiteKnowledge::Unknown)
    ));
    assert!(!decision_mask(&mut h, &s)[policy::ACTION_MEX]);
}

#[test]
fn investment_colegality_unavailable_builders_and_original_cadence_do_not_invent_work() {
    for off_cadence in [false, true] {
        let (mut h, mut s) = fixture(true, true);
        if off_cadence {
            s.tick = Tick(s.tick.0 + 1);
        } else {
            for unit in s.units.iter().filter(|u| u.role == UnitRole::Builder) {
                h.retreating.insert(unit.id);
            }
        }
        h.append_economic_work(&s, false).unwrap();
        assert!(h.economic_steps.is_empty());
        let census = h.investment.census.as_ref().unwrap().rows.last().unwrap();
        if off_cadence {
            assert!(h.investment.decisions.is_empty());
            assert_eq!(census.host_status, "off_cadence");
            assert!(!census.stages.contains_key("armmex/builder_considered"));
        } else {
            assert_eq!(
                h.investment.decisions.last().unwrap().mask,
                [true, false, false, false]
            );
        }
    }
}

#[test]
fn investment_colegality_two_pressured_assets_keep_military_bank_incomplete() {
    for second_pressure in [false, true] {
        let (mut h, s) = fixture_options(true, true, true, second_pressure, true);
        h.begin_whole_job_frame(&s).unwrap();
        h.append_economic_work(&s, false).unwrap();
        let input = h.whole_job.input.as_ref().expect("actual bank input");
        let book = ach_core::whole_job_allocation::prepare_quote_book(input).unwrap();
        let fundable = [
            ach_core::strategic_opening::MacroCategory::Economy,
            ach_core::strategic_opening::MacroCategory::Military,
        ]
        .map(|category| {
            let index =
                usize::from(category == ach_core::strategic_opening::MacroCategory::Military);
            let head = if index == 0 {
                input.caps.economy.minus(input.charges.economy)
            } else {
                input.caps.military.minus(input.charges.military)
            };
            input.feedback[index]
                .quotes
                .iter()
                .filter(|quote| head.covers(quote.cost))
                .count()
        });
        eprintln!(
            "second_pressure={second_pressure} complete={:?} quote_counts={:?} valid_feedback={:?} caps={:?} charges={:?} currently_fundable={fundable:?} recommendation={:?}",
            input.feedback.each_ref().map(|f| f.complete),
            input.feedback.each_ref().map(|f| f.quotes.len()),
            book.feedback_reports(),
            input.caps,
            input.charges,
            book.recommend().unwrap()
        );
        let mut definitions = BTreeMap::<String, usize>::new();
        for quote in &input.feedback[1].quotes {
            *definitions.entry(quote.key.definition.clone()).or_default() += 1;
        }
        eprintln!(
            "economic_unknown={:?} quote_omissions={} military_definitions={definitions:?} factory_complete={:?} factory_decision_reasons={:?}",
            h.whole_job.economic_unknown,
            h.whole_job.omitted,
            h.whole_job.capability.as_ref().map(|p| p.complete),
            h.whole_job.capability.as_ref().map(|p| p
                .report
                .decisions
                .iter()
                .map(|d| &d.reasons)
                .collect::<Vec<_>>())
        );
        let unknowns = &h.whole_job.economic_unknown.as_ref().unwrap()[1];
        assert_eq!(
            unknowns.contains(&crate::opening::EconomicScanUnknown::BoundedCandidates),
            second_pressure
        );
        assert_eq!(
            h.whole_job.positions_omitted,
            if second_pressure { 16 } else { 0 }
        );
        if second_pressure {
            assert!(
                !h.whole_job
                    .input
                    .as_ref()
                    .expect("actual bank input")
                    .feedback[1]
                    .complete
            );
        }
    }
}

#[test]
fn investment_colegality_unreleased_paid_constructor_does_not_finish_bootstrap() {
    let (mut h, s) = fixture_options(true, true, false, false, false);
    assert!(h.bridge.job(JobId(5)).unwrap().completed_tick().is_none());
    h.append_economic_work(&s, false).unwrap();
    assert!(
        h.investment
            .decisions
            .iter()
            .all(|row| !row.mask[policy::ACTION_LLT])
    );
    assert!(
        h.economic_steps
            .values()
            .all(|offer| offer.builder != UnitId(14))
    );
}

#[test]
fn investment_colegality_default_off_retains_original_first_legal_offer() {
    let (mut off, s) = fixture(false, false);
    let (mut on, on_s) = fixture(false, true);
    off.append_economic_work(&s, false).unwrap();
    on.append_economic_work(&on_s, false).unwrap();
    assert!(off.investment.decisions.is_empty());
    assert_eq!(
        serde_json::to_value(off.economic_steps.values().next().unwrap()).unwrap(),
        serde_json::to_value(on.economic_steps.values().next().unwrap()).unwrap()
    );
    assert_eq!(
        off.ledger.used(AuthorizationId(1)),
        on.ledger.used(AuthorizationId(1))
    );
    assert_eq!(off.plans.len(), on.plans.len());
    assert_eq!(
        off.investment
            .census
            .as_ref()
            .unwrap()
            .rows
            .last()
            .unwrap()
            .stages["armllt/host_egress_allowed"],
        1
    );
}

struct PaidPrefixIdentityReplay {
    host: OpeningHost,
    snapshot: ActorSnapshot,
    replayed: bool,
}
impl Strategy for PaidPrefixIdentityReplay {
    fn update(&mut self, observation: &StrategyObservation, emitter: &mut ActionEmitter) {
        if self.replayed {
            self.host.update(observation, emitter);
            return;
        }
        // Reconstruct the exact historical source command identities for the
        // already supplied paid-prefix callbacks. Core/PendingActions/emitter
        // clocks must advance together; assigning high IDs would hide a broken
        // history. These historical commands are never sent to a World.
        for index in 0..self.host.initial_plan_len {
            let mut old = self.snapshot.clone();
            old.tick = Tick(index as u64 * 10);
            old.contacts.clear();
            old.units
                .retain(|u| u.id == UnitId(1) || u.id.0 < 10 + index as u64);
            let owned = old.units.iter().map(|u| u.id).collect::<BTreeSet<_>>();
            old.own_sight_ranges.retain(|id, _| owned.contains(id));
            old.own_kinematics.retain(|id, _| owned.contains(id));
            old.own_movement_classes.retain(|id, _| owned.contains(id));
            old.validate()
                .expect("historical prefix actor facts must match only its then-owned units");
            self.host
                .team
                .step(&old, &AdapterFeedback::default())
                .unwrap();
            let step = &self.host.plans[index];
            let job = JobId(1 + index as u64);
            let builder = self.host.bridge.job(job).unwrap().builder();
            let epoch = self.host.team.roster().token(builder).unwrap().epoch;
            let command = if step.kind == OpeningStepKind::Build {
                CoreCommand::Build {
                    builder,
                    definition: step.definition.clone(),
                    position: step.position,
                    facing: step.facing,
                    job,
                }
            } else {
                CoreCommand::QueueProduction {
                    factory: builder,
                    definition: step.definition.clone(),
                    job,
                }
            };
            let proposal = self
                .host
                .team
                .quartermaster_proposal(command, epoch, self.host.limit)
                .unwrap();
            assert_eq!(proposal.id, ProposalId(job.0));
            self.host.pending.emit(&proposal, &old, emitter).unwrap();
            assert_eq!(
                self.host.pending.sequence_for_proposal(proposal.id),
                Some(job.0)
            );
        }
        self.replayed = true;
    }
}

#[test]
fn investment_colegality_single_solar_actual_host_has_mex_and_power_with_paid_recipes() {
    // Conditional current owned history, not a native opening: all six initial
    // products are source-paid and activated. Production is then dispatched by
    // the original Host at its original off-cadence tick, not inserted as demand.
    let (mut h, mut s) = fixture_prefix(false, true, true, false, true, true);
    h.investment = h.investment.with_site_witnesses(true);
    s.resources = ResourceAmount::new(200., 1100.);
    assert!(h.capacity.covers(s.resources));
    assert_eq!(h.initial_plan_len, 6);
    let prefix_paid = h.ledger.used(AuthorizationId(1));
    let factories = s
        .units
        .iter()
        .filter(|u| u.role == UnitRole::Factory)
        .map(|u| u.id)
        .collect::<Vec<_>>();
    assert_eq!(factories, vec![UnitId(12), UnitId(14)]);
    assert_eq!(
        s.units.iter().find(|u| u.definition == "armck").unwrap().id,
        UnitId(13)
    );
    for factory in &factories {
        let unit = s.own(*factory).unwrap();
        h.plans.push(OpeningBuildStep {
            kind: OpeningStepKind::Produce,
            definition: "armpw".into(),
            position: unit.position,
            facing: BuildFacing::East,
            deadline_ticks: 3000,
            producer_definition: Some("armlab".into()),
            require_previous_productive: false,
            after: Some(vec![]),
            siting: None,
            not_before_tick: None,
        });
    }
    h.snapshot = Some(s.clone());
    let mut controller = StrategyController::new(
        0,
        StrategyCadence::EVERY_TICK,
        PaidPrefixIdentityReplay {
            host: h,
            snapshot: s.clone(),
            replayed: false,
        },
    );
    let mut observation = StrategyObservation {
        tick: s.tick.0,
        side: 0,
        map_size: Vec2::new(s.map_size.x, s.map_size.z),
        metal: Default::default(),
        energy: Default::default(),
        entities: vec![],
        fire_intents: vec![],
        resource_sites: vec![],
    };
    observation.tick = s.tick.0 - 1;
    let historical = controller.poll(&observation);
    assert_eq!(historical.len(), 6);
    assert_eq!(
        controller.strategy().host.ledger.used(AuthorizationId(1)),
        prefix_paid,
        "identity replay cannot charge the paid prefix again"
    );
    observation.tick = s.tick.0;
    let actions = controller.poll(&observation);
    let h = &mut controller.strategy_mut().host;
    assert!(h.error.is_none(), "{:?}", h.error);
    assert_eq!(
        actions
            .iter()
            .filter(|a| matches!(a.action, minibar::StrategyAction::FactoryQueue { .. }))
            .count(),
        2,
        "both current recipes must come from original Host emission"
    );
    assert!(
        h.investment.decisions.is_empty(),
        "setup off-cadence cannot consume a Teacher decision"
    );
    let pawn = s.profiles["armpw"].cost;
    assert_eq!(
        h.ledger.used(AuthorizationId(1)),
        prefix_paid.plus(pawn.scale(2.))
    );
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .current_charges()
            .military,
        pawn.scale(2.)
    );
    let jobs = h
        .bridge
        .jobs()
        .filter(|j| j.definition() == "armpw")
        .map(|j| (j.job(), j.builder()))
        .collect::<Vec<_>>();
    assert_eq!(jobs.len(), 2);
    // Explicit current feedback for the exact emitted projects: no fabricated
    // completion, free combat unit or recipe fraction. Both source recipes have
    // just been placed and their full original work remains outstanding.
    s.tick = Tick(4500);
    for (job, factory) in &jobs {
        let project = ConstructionId(100 + job.0);
        let frame = UnitId(500 + job.0);
        h.bridge.record(*job, s.tick, E::Accepted).unwrap();
        h.bridge
            .record(*job, s.tick, E::Ordered { project })
            .unwrap();
        h.bridge
            .record(*job, s.tick, E::Placed { project, frame })
            .unwrap();
        h.bridge
            .record(
                *job,
                s.tick,
                E::Progress {
                    project,
                    progress: 0.,
                    spent: ResourceAmount::default(),
                },
            )
            .unwrap();
        let producer = s.own(*factory).unwrap();
        let definition = h
            .siting
            .catalog
            .get_by_name(&producer.definition)
            .unwrap()
            .1;
        let product = h.siting.catalog.get_by_name("armpw").unwrap().1;
        let pad = minibar::construction::factory_exit_geometry(
            Vec2::new(producer.position.x, producer.position.z),
            definition.strategic.footprint,
            minibar::BuildFacing::East,
            definition.strategic.build_constraints.yardmap.as_deref(),
            product.movement.radius,
        )
        .pad;
        add_unit(h, &mut s, frame, "armpw", Point2::new(pad.x, pad.z));
        let unit = s.units.last_mut().unwrap();
        unit.active = false;
        unit.health = 1.;
    }
    h.physical_tick = s.tick.0;
    h.duration_rates_known = true;
    // Source-only fixture: exact emitted projects were explicitly acknowledged
    // above in the synthetic bridge. No actual World/Native acknowledgment is
    // claimed. Install that fixture's settled own-action premise as well.
    h.pending=crate::commands::PendingActions::default();
    h.current_own_power_consumers = Some(resource_coupled_power::CurrentOwnPowerConsumers {
        tick: s.tick.0,
        known: true,
        units: s
            .units
            .iter()
            .map(|u| {
                (
                    u.id.0,
                    resource_coupled_power::OwnPowerConsumer {
                        unit: u.id.0,
                        definition: h.siting.catalog.get_by_name(&u.definition).unwrap().0.0,
                        paid_cloak_active: false,
                        work:Some(resource_coupled_power::OwnWorkExpenseFacts {
                            tick:s.tick.0,side:h.side,unit:u.id.0,
                            definition:h.siting.catalog.get_by_name(&u.definition).unwrap().0.0,
                            construction_project:None,repair_target:None,reclaim_target:None,unsupported_reclaim:false,
                        }),
                    },
                )
            })
            .collect(),
    });
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.refresh_strategic(&s).unwrap();
    let (cash, known) = h.factory_dispatch_cash_known(&s, &h.bridge);
    assert!(known);
    let mex_demand = ach_core::opening_policy::bounded_demand(
        s.profiles["armmex"].cost,
        s.profiles["armmex"].build_time / s.profiles["armck"].build_power,
        8.,
    )
    .unwrap();
    let solar_demand = ach_core::opening_policy::bounded_demand(
        s.profiles["armsolar"].cost,
        s.profiles["armsolar"].build_time / s.profiles["armcom"].build_power,
        8.,
    )
    .unwrap();
    assert!(
        cash.can_start(mex_demand, 8.).unwrap(),
        "MEX must pass ordinary eight-second cash without critical exception"
    );
    assert!(
        cash.can_start(solar_demand, 8.).unwrap(),
        "Solar must pass ordinary eight-second cash without essential exception"
    );
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    super::investment_site_witness_tests::export_source_fixture("mex_power", h, &s);
    eprintln!(
        "SINGLE_SOLAR actual_census={:?} power={:?} bank_unknown={:?}",
        h.investment.census, h.resource_coupled_power_forecasts, h.whole_job.economic_unknown
    );
    let row = h
        .investment
        .decisions
        .last()
        .expect("original due Teacher decision");
    assert!(
        row.mask[policy::ACTION_MEX] && row.mask[policy::ACTION_POWER],
        "{:?}",
        row.mask
    );
    assert_eq!(row.action, policy::ACTION_POWER);
    let selected = h.economic_steps.values().next().unwrap();
    assert_eq!(selected.definition, "armsolar");
    assert_eq!(selected.builder, UnitId(1));
    assert_eq!(selected.source_cost, s.profiles["armsolar"].cost);
    let forecast = h.resource_coupled_power_forecasts.last().unwrap();
    assert!(
        forecast.current_recipe_facts_known
            && forecast.current_rate_facts_known
            && forecast.current_consumer_facts_known
    );
    assert!(forecast.legacy_power_needed);
    assert_eq!(forecast.recipes.len(), 2);
    assert_eq!(
        forecast.outcome,
        resource_coupled_power::PowerForecastOutcome::NotEstablished
    );
    assert!(forecast.minimum_margin.is_some_and(|margin| margin < 0.));
    assert_eq!(
        crate::opening::footprint_ground_los_witness(
            &s,
            &h.siting.map,
            &h.siting.catalog,
            Point2::new(1920., 768.),
            64.
        )
        .unwrap(),
        Some(UnitId(15))
    );
    eprintln!("SINGLE_SOLAR_RESULT={}",serde_json::to_string(&serde_json::json!({
        "tick":s.tick,"mask":row.mask,"action":row.action,"selected_builder":selected.builder,
        "source_prefix_paid":prefix_paid,"ledger_paid_and_held":h.ledger.used(AuthorizationId(1)),
        "current_category_charges":h.macro_planner.as_ref().unwrap().controller.current_charges(),
        "actual_current_caps":h.macro_planner.as_ref().unwrap().controller.intent().unwrap().caps,
        "stocks":cash.stocks,"income":cash.income_per_second,"upkeep":cash.upkeep_per_second,
        "current_recipe_demand":cash.committed_per_second,"mex_8second_demand":mex_demand,"solar_8second_demand":solar_demand,
        "mex_ordinary_cash":cash.can_start(mex_demand,8.).unwrap(),"solar_ordinary_cash":cash.can_start(solar_demand,8.).unwrap(),
        "forecast_outcome":forecast.outcome,"forecast_minimum_margin":forecast.minimum_margin,"forecast_minimum_at_seconds":forecast.minimum_at_seconds,
        "current_facts_known":[forecast.current_recipe_facts_known,forecast.current_rate_facts_known,forecast.current_consumer_facts_known],
        "actual_source_recipes":forecast.recipes,"paid_radar_plot_witness":15,"supplied_current_observations":true,"native_reachability_qualified":false
    })).unwrap());
}
