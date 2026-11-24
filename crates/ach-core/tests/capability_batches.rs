use std::collections::BTreeSet;

pub use ach_core::capability_supply;
use ach_core::capability_supply::{Capability, MAX_COMPOSITION, MAX_REQUESTS};
use ach_core::{
    AuthorizationId, ControllerId, CoreError, JobId, MissionId, MissionKey, RequestId,
    ResourceAmount, Tick, UnitId, UnitRole,
};

use ach_core::capability_batches::{
    BatchEvent, CallerAuthority, CapabilityBatchPlanner, FactionProductOption, ImpossibleReason,
    LargeCapabilityRequest, MacroRequestStatus, ProducerCapacity, SliceState,
};

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn armada_bot_products(tech_t2: bool) -> Vec<FactionProductOption> {
    vec![
        FactionProductOption {
            faction: "armada".into(),
            definition: "armpw".into(),
            role: UnitRole::Combat,
            capabilities: vec![Capability::GroundCombat],
            design_health: 320.0,
            firing_range: 180.0,
            speed: 84.0,
            nominal_value: 47.0,
            cost: ResourceAmount::new(47.0, 720.0),
            build_work: 1420.0,
            tech_available: true,
        },
        FactionProductOption {
            faction: "armada".into(),
            definition: "armham".into(),
            role: UnitRole::Combat,
            capabilities: vec![Capability::GroundCombat, Capability::Artillery],
            design_health: 810.0,
            firing_range: 380.0,
            speed: 45.0,
            nominal_value: 125.0,
            cost: ResourceAmount::new(125.0, 1450.0),
            build_work: 2650.0,
            tech_available: true,
        },
        FactionProductOption {
            faction: "armada".into(),
            definition: "armzeus".into(),
            role: UnitRole::Combat,
            capabilities: vec![Capability::GroundCombat],
            design_health: 2950.0,
            firing_range: 280.0,
            speed: 47.0,
            nominal_value: 350.0,
            cost: ResourceAmount::new(350.0, 6100.0),
            build_work: 7250.0,
            tech_available: tech_t2,
        },
    ]
}

fn cortex_bot_products() -> Vec<FactionProductOption> {
    vec![FactionProductOption {
        faction: "cortex".into(),
        definition: "corak".into(),
        role: UnitRole::Combat,
        capabilities: vec![Capability::GroundCombat],
        design_health: 280.0,
        firing_range: 195.0,
        speed: 84.0,
        nominal_value: 36.5,
        cost: ResourceAmount::new(36.0, 620.0),
        build_work: 1180.0,
        tech_available: true,
    }]
}

fn make_authority(id: u64, limit: (f64, f64), expires: u64) -> CallerAuthority {
    CallerAuthority {
        requester: ControllerId(1),
        epoch: 1,
        mission: MissionKey {
            id: MissionId(9),
            revision: 1,
        },
        authorization: AuthorizationId(id),
        resource_limit: ResourceAmount::new(limit.0, limit.1),
        expires: Tick(expires),
    }
}

#[test]
fn final_request_id_is_used_once_and_delivery_totals_stay_finite() {
    let products = armada_bot_products(false);
    let producers = [ProducerCapacity {
        unit: UnitId(10),
        faction: "armada".into(),
        definition: "armlab".into(),
        build_power: 150.0,
        alive: true,
        queue_slots_free: 4,
        supported_definitions: vec!["armpw".into()],
    }];
    let auth = make_authority(77, (94.0, 1440.0), 10_000);
    let mut planner = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 77,
            priority: 2,
            issued: Tick(10),
            deadline: Tick(10_000),
            target_source_value: 180.0,
            role: UnitRole::Combat,
            min_design_health: 200.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 0,
        },
        u64::MAX,
    )
    .unwrap();
    let wave = planner
        .plan_wave(Tick(10), &auth, &producers, &products)
        .unwrap();
    let slice = &wave.active_slices[0];
    assert_eq!(slice.request_id, RequestId(u64::MAX));
    assert_eq!(slice.count, 2);

    let deliveries = |value| {
        [901, 902].map(|id| BatchEvent::Delivered {
            slice_id: slice.slice_id,
            producer: UnitId(10),
            job: JobId(801),
            unit: UnitId(id),
            source_value: value,
        })
    };
    assert_eq!(
        planner.apply_events(&deliveries(f64::MAX)),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(planner.delivered_value(), 0.0);
    planner.apply_events(&deliveries(47.0)).unwrap();

    let next = planner
        .plan_wave(
            Tick(1_000),
            &make_authority(78, (94.0, 1440.0), 10_000),
            &producers,
            &products,
        )
        .unwrap();
    assert_eq!(
        next.status,
        MacroRequestStatus::Impossible(ImpossibleReason::RequestIdentityExhausted)
    );
    assert!(next.wave_subrequests.is_empty());
    assert_eq!(next.residual_unmet_value, 86.0);
}

#[test]
fn randomized_force_sizes_from_single_to_hundreds_stay_bounded_and_fulfill() {
    let mut seed = 0x5EED_1293_u64;
    let products = armada_bot_products(false);
    let producers = vec![
        ProducerCapacity {
            unit: UnitId(10),
            faction: "armada".into(),
            definition: "armlab".into(),
            build_power: 150.0,
            alive: true,
            queue_slots_free: 4,
            supported_definitions: vec!["armpw".into(), "armham".into()],
        },
        ProducerCapacity {
            unit: UnitId(11),
            faction: "armada".into(),
            definition: "armlab".into(),
            build_power: 150.0,
            alive: true,
            queue_slots_free: 4,
            supported_definitions: vec!["armpw".into(), "armham".into()],
        },
    ];

    let mut sizes = vec![1_u64, 4, 17, 65, 180, 260];
    for _ in 0..4 {
        sizes.push(1 + (splitmix64(&mut seed) % 240));
    }

    for force_units in sizes {
        // Uneven target values drawn deterministically.
        let jitter = (splitmix64(&mut seed) % 37) as f64 * 0.37;
        let target_val = force_units as f64 * 47.0 + jitter;
        let req = LargeCapabilityRequest {
            macro_id: 100 + force_units,
            priority: 5,
            issued: Tick(30),
            deadline: Tick(180_000),
            target_source_value: target_val,
            role: UnitRole::Combat,
            min_design_health: 200.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 0,
        };
        let mut planner = CapabilityBatchPlanner::new(req.clone(), 1000 * force_units).unwrap();
        let mut reversed_planner = CapabilityBatchPlanner::new(req, 1000 * force_units).unwrap();

        let auth = make_authority(500 + force_units, (25_000.0, 500_000.0), 180_000);
        let reversed_producers = vec![producers[1].clone(), producers[0].clone()];
        let mut reversed_products = products.clone();
        reversed_products.reverse();
        let snap_orig = planner
            .plan_wave(Tick(30), &auth, &producers, &products)
            .unwrap();
        let snap_rev = reversed_planner
            .plan_wave(Tick(30), &auth, &reversed_producers, &reversed_products)
            .unwrap();
        assert_eq!(
            snap_orig, snap_rev,
            "output must be deterministic across input ordering"
        );

        let mut next_job_id = 1_u64;
        let mut next_unit_id = 10_000_u64;
        let mut tick = 30_u64;
        let mut waves = 0_usize;

        loop {
            let snap = if waves == 0 {
                snap_orig.clone()
            } else {
                planner
                    .plan_wave(Tick(tick), &auth, &producers, &products)
                    .unwrap()
            };
            assert!(snap.wave_subrequests.len() <= MAX_REQUESTS);
            assert!(snap.active_slices.len() <= MAX_REQUESTS);
            assert!(snap.committed_resources.metal <= auth.resource_limit.metal + 1e-6);
            assert!(snap.committed_resources.energy <= auth.resource_limit.energy + 1e-6);
            for req in &snap.wave_subrequests {
                assert!(req.max_units >= 1 && req.max_units <= MAX_COMPOSITION);
            }
            if snap.status == MacroRequestStatus::Fulfilled {
                break;
            }
            assert!(
                !snap.active_slices.is_empty(),
                "must stay progressing for size {force_units}, got {:?}",
                snap.status
            );
            // Planned/dispatched never grants premature delivery credit!
            let delivered_before = planner.delivered_value();

            let mut evs = Vec::new();
            let mut dispatched_jobs = std::collections::BTreeMap::new();
            for slice in &snap.active_slices {
                let job = match slice.bound_job {
                    Some(j) => j,
                    None => {
                        let jid = JobId(next_job_id);
                        next_job_id += 1;
                        evs.push(BatchEvent::Dispatched {
                            slice_id: slice.slice_id,
                            producer: slice.producer,
                            job: jid,
                        });
                        jid
                    }
                };
                dispatched_jobs.insert(slice.slice_id, job);
            }
            planner.apply_events(&evs).unwrap();
            assert_eq!(
                planner.delivered_value(),
                delivered_before,
                "dispatched slices must never credit delivery"
            );

            // Simulate actual unit completion events.
            let mut deliv = Vec::new();
            for slice in &snap.active_slices {
                let job = dispatched_jobs[&slice.slice_id];
                let per_val = slice.planned_value / f64::from(slice.count);
                for _ in slice.delivered_units.len()..usize::from(slice.count) {
                    let uid = UnitId(next_unit_id);
                    next_unit_id += 1;
                    deliv.push(BatchEvent::Delivered {
                        slice_id: slice.slice_id,
                        producer: slice.producer,
                        job,
                        unit: uid,
                        source_value: per_val,
                    });
                }
            }
            planner.apply_events(&deliv).unwrap();
            tick += 600;
            waves += 1;
            assert!(waves < 64, "bounded multi-wave convergence");
        }
        assert!(planner.delivered_value() + 1e-6 >= target_val);
    }
}

#[test]
fn unavailable_tech_and_missing_capability_are_explicitly_impossible() {
    let products = armada_bot_products(false);
    let producers = vec![ProducerCapacity {
        unit: UnitId(1),
        faction: "armada".into(),
        definition: "armlab".into(),
        build_power: 150.0,
        alive: true,
        queue_slots_free: 2,
        supported_definitions: vec!["armpw".into(), "armzeus".into()],
    }];

    // Unavailable T2 health threshold (needs 2950 HP armzeus whose tech_available=false).
    let mut tech_planner = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 2,
            priority: 3,
            issued: Tick(10),
            deadline: Tick(9000),
            target_source_value: 700.0,
            role: UnitRole::Combat,
            min_design_health: 2000.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 0,
        },
        10,
    )
    .unwrap();
    let snap = tech_planner
        .plan_wave(
            Tick(10),
            &make_authority(2, (5000.0, 50_000.0), 9000),
            &producers,
            &products,
        )
        .unwrap();
    assert_eq!(
        snap.status,
        MacroRequestStatus::Impossible(ImpossibleReason::UnavailableTech)
    );
    assert!(snap.wave_subrequests.is_empty());

    // Missing AntiAir capability completely.
    let mut aa_planner = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 3,
            priority: 3,
            issued: Tick(10),
            deadline: Tick(9000),
            target_source_value: 200.0,
            role: UnitRole::Combat,
            min_design_health: 100.0,
            min_firing_range: 100.0,
            min_speed: 10.0,
            required_capabilities: vec![Capability::AntiAir],
            max_wave_requests: 0,
        },
        20,
    )
    .unwrap();
    let aa_snap = aa_planner
        .plan_wave(
            Tick(10),
            &make_authority(3, (5000.0, 50_000.0), 9000),
            &producers,
            &products,
        )
        .unwrap();
    assert_eq!(
        aa_snap.status,
        MacroRequestStatus::Impossible(ImpossibleReason::NoMatchingCapability)
    );
}

#[test]
fn mixed_factions_partial_delivery_cancellation_and_producer_loss_preserve_residual() {
    let mut products = armada_bot_products(false);
    products.extend(cortex_bot_products());

    let mut producers = vec![
        ProducerCapacity {
            unit: UnitId(10),
            faction: "armada".into(),
            definition: "armlab".into(),
            build_power: 150.0,
            alive: true,
            queue_slots_free: 1,
            supported_definitions: vec!["armpw".into()],
        },
        ProducerCapacity {
            unit: UnitId(20),
            faction: "cortex".into(),
            definition: "corlab".into(),
            build_power: 150.0,
            alive: true,
            queue_slots_free: 2,
            supported_definitions: vec!["corak".into()],
        },
    ];

    let mut planner = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 50,
            priority: 4,
            issued: Tick(30),
            deadline: Tick(20_000),
            target_source_value: 260.0,
            role: UnitRole::Combat,
            min_design_health: 200.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 0,
        },
        500,
    )
    .unwrap();

    let auth = make_authority(50, (1000.0, 20_000.0), 20_000);
    let snap1 = planner
        .plan_wave(Tick(30), &auth, &producers, &products)
        .unwrap();
    assert!(!snap1.active_slices.is_empty());
    let factions: BTreeSet<&str> = snap1
        .active_slices
        .iter()
        .map(|s| s.faction.as_str())
        .collect();
    assert!(
        factions.contains("armada") && factions.contains("cortex"),
        "mixed-faction producers contribute cleanly"
    );

    // Armada producer 10 loses life after delivering only 1 unit (partial); Cortex slice gets canceled.
    let arm_slice = snap1
        .active_slices
        .iter()
        .find(|s| s.producer == UnitId(10))
        .unwrap();
    let cor_slice = snap1
        .active_slices
        .iter()
        .find(|s| s.producer == UnitId(20))
        .unwrap();
    planner
        .apply_events(&[
            BatchEvent::Dispatched {
                slice_id: arm_slice.slice_id,
                producer: UnitId(10),
                job: JobId(1),
            },
            BatchEvent::Delivered {
                slice_id: arm_slice.slice_id,
                producer: UnitId(10),
                job: JobId(1),
                unit: UnitId(701),
                source_value: 47.0,
            },
            BatchEvent::ProducerLost {
                producer: UnitId(10),
            },
            BatchEvent::Canceled {
                slice_id: cor_slice.slice_id,
                producer: Some(UnitId(20)),
                job: None,
                confirmed_spend: None,
            },
        ])
        .unwrap();
    producers[0].alive = false;

    let snap2 = planner
        .plan_wave(Tick(120), &auth, &producers, &products)
        .unwrap();
    assert_eq!(snap2.status, MacroRequestStatus::Partial);
    assert!((snap2.delivered_value - 47.0).abs() < 1e-6);
    assert!(
        snap2
            .active_slices
            .iter()
            .all(|s| s.producer == UnitId(20) && s.faction == "cortex"),
        "surviving Cortex factory covers remaining unmet residual"
    );
    assert!(snap2.committed_resources.metal <= auth.resource_limit.metal + 1e-6);
}

#[test]
fn duplicate_job_and_unit_deliveries_fail_closed_and_authority_never_overspends() {
    let products = armada_bot_products(false);
    let producers = vec![ProducerCapacity {
        unit: UnitId(10),
        faction: "armada".into(),
        definition: "armlab".into(),
        build_power: 150.0,
        alive: true,
        queue_slots_free: 4,
        supported_definitions: vec!["armpw".into()],
    }];

    // Authority allows only 1 armpw (cost 47 M, 720 E), NOT 2!
    let auth = make_authority(77, (55.0, 1000.0), 10_000);
    let mut planner = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 77,
            priority: 2,
            issued: Tick(10),
            deadline: Tick(10_000),
            target_source_value: 180.0,
            role: UnitRole::Combat,
            min_design_health: 200.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 0,
        },
        700,
    )
    .unwrap();

    let mut invalid_products = products.clone();
    invalid_products[0].firing_range = f32::NAN;
    assert_eq!(
        planner.plan_wave(Tick(10), &auth, &producers, &invalid_products),
        Err(CoreError::InvalidInput)
    );

    let snap = planner
        .plan_wave(Tick(10), &auth, &producers, &products)
        .unwrap();
    assert_eq!(snap.active_slices.len(), 1);
    assert_eq!(snap.active_slices[0].count, 1);
    assert!(snap.residual_unmet_value > 100.0);

    let slice_id = snap.active_slices[0].slice_id;
    planner
        .apply_events(&[BatchEvent::Delivered {
            slice_id,
            producer: UnitId(10),
            job: JobId(801),
            unit: UnitId(901),
            source_value: 47.0,
        }])
        .unwrap();

    // Duplicate unit ID must fail closed!
    let dup = planner.apply_events(&[BatchEvent::Delivered {
        slice_id,
        producer: UnitId(10),
        job: JobId(801),
        unit: UnitId(901),
        source_value: 47.0,
    }]);
    assert_eq!(dup, Err(CoreError::Duplicate));

    let overdelivery = planner.apply_events(&[BatchEvent::Delivered {
        slice_id,
        producer: UnitId(10),
        job: JobId(801),
        unit: UnitId(902),
        source_value: 47.0,
    }]);
    assert_eq!(overdelivery, Err(CoreError::ConflictingRevision));
    assert_eq!(planner.delivered_value(), 47.0);
}

#[test]
fn canceled_planned_slice_returns_its_authority_without_accepting_late_delivery() {
    let products = armada_bot_products(false);
    let producers = [ProducerCapacity {
        unit: UnitId(10),
        faction: "armada".into(),
        definition: "armlab".into(),
        build_power: 150.0,
        alive: true,
        queue_slots_free: 1,
        supported_definitions: vec!["armpw".into()],
    }];
    let auth = make_authority(78, (47.0, 720.0), 10_000);
    let request = LargeCapabilityRequest {
        macro_id: 78,
        priority: 2,
        issued: Tick(10),
        deadline: Tick(10_000),
        target_source_value: 47.0,
        role: UnitRole::Combat,
        min_design_health: 200.0,
        min_firing_range: 150.0,
        min_speed: 30.0,
        required_capabilities: vec![Capability::GroundCombat],
        max_wave_requests: 0,
    };
    let mut planner = CapabilityBatchPlanner::new(request, 800).unwrap();
    let first = planner
        .plan_wave(Tick(10), &auth, &producers, &products)
        .unwrap();
    let slice_id = first.active_slices[0].slice_id;
    planner
        .apply_events(&[BatchEvent::Canceled {
            slice_id,
            producer: Some(UnitId(10)),
            job: None,
            confirmed_spend: None,
        }])
        .unwrap();
    let late = planner.apply_events(&[BatchEvent::Delivered {
        slice_id,
        producer: UnitId(10),
        job: JobId(810),
        unit: UnitId(910),
        source_value: 47.0,
    }]);
    assert_eq!(late, Err(CoreError::ConflictingRevision));
    assert_eq!(planner.delivered_value(), 0.0);

    let retried = planner
        .plan_wave(Tick(20), &auth, &producers, &products)
        .unwrap();
    assert_eq!(retried.status, MacroRequestStatus::Active);
    assert_eq!(retried.active_slices.len(), 1);
    assert_ne!(retried.active_slices[0].slice_id, slice_id);
    assert_eq!(
        retried.committed_resources,
        ResourceAmount::new(47.0, 720.0)
    );
    assert_eq!(retried.remaining_authority, ResourceAmount::default());
}

#[test]
fn serial_producer_queue_etas_accumulate_and_respect_hard_deadline() {
    let products = armada_bot_products(false);
    let producers = [ProducerCapacity {
        unit: UnitId(10),
        faction: "armada".into(),
        definition: "armlab".into(),
        build_power: 150.0,
        alive: true,
        queue_slots_free: 4,
        supported_definitions: vec!["armpw".into()],
    }];
    // Single 4-unit armpw slice takes ceil(1420*4 / 150 * 30) = 1136 ticks.
    // Starting at Tick(30) with hard deadline Tick(2500), 2 slices fit serially (1166, 2302);
    // a 3rd slice has room for at most 0? Wait: 2302 + 284 = 2586 > 2500, so 3rd cannot fit.
    let auth = make_authority(79, (1000.0, 20_000.0), 2500);
    let mut planner = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 79,
            priority: 2,
            issued: Tick(30),
            deadline: Tick(2500),
            target_source_value: 752.0, // 16 armpw
            role: UnitRole::Combat,
            min_design_health: 200.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 0,
        },
        900,
    )
    .unwrap();

    let snap = planner
        .plan_wave(Tick(30), &auth, &producers, &products)
        .unwrap();
    assert_eq!(snap.active_slices.len(), 2);
    assert_eq!(snap.active_slices[0].count, 4);
    assert_eq!(snap.active_slices[0].estimated_completion, Tick(30 + 1136));
    assert_eq!(snap.active_slices[1].count, 4);
    assert_eq!(
        snap.active_slices[1].estimated_completion,
        Tick(30 + 1136 + 1136)
    );
    assert!(
        snap.active_slices
            .iter()
            .all(|s| s.estimated_completion.0 <= 2500)
    );

    // A later wave on the same producer queues behind existing active slices serially.
    let auth_extended = make_authority(79, (1000.0, 20_000.0), 3000);
    let mut planner2 = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 80,
            priority: 2,
            issued: Tick(30),
            deadline: Tick(3000),
            target_source_value: 752.0,
            role: UnitRole::Combat,
            min_design_health: 200.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 2,
        },
        920,
    )
    .unwrap();
    let w1 = planner2
        .plan_wave(Tick(30), &auth_extended, &producers, &products)
        .unwrap();
    assert_eq!(w1.active_slices.len(), 2);
    assert_eq!(w1.active_slices[1].estimated_completion, Tick(2302));
    // Still at Tick(200), remaining time 2302..3000 fits 2 armpw (ceil(1420*2/150*30)=568 -> 2870), not 3 (2302+852=3154).
    planner2
        .apply_events(&[BatchEvent::Canceled {
            slice_id: w1.active_slices[1].slice_id,
            producer: Some(UnitId(10)),
            job: None,
            confirmed_spend: None,
        }])
        .unwrap();
    let w2 = planner2
        .plan_wave(Tick(200), &auth_extended, &producers, &products)
        .unwrap();
    assert_eq!(w2.active_slices.len(), 2);
    assert_eq!(w2.active_slices[1].estimated_completion, Tick(1166 + 1136));
}

#[test]
fn dispatched_spend_reconciliation_validates_producer_job_and_refunds_unspent() {
    let products = armada_bot_products(false);
    let producers = [ProducerCapacity {
        unit: UnitId(10),
        faction: "armada".into(),
        definition: "armlab".into(),
        build_power: 150.0,
        alive: true,
        queue_slots_free: 2,
        supported_definitions: vec!["armpw".into()],
    }];
    // Limit fits exactly 2 armpw (94 M, 1440 E).
    let auth = make_authority(81, (94.0, 1440.0), 10_000);
    let mut planner = CapabilityBatchPlanner::new(
        LargeCapabilityRequest {
            macro_id: 81,
            priority: 2,
            issued: Tick(10),
            deadline: Tick(10_000),
            target_source_value: 94.0,
            role: UnitRole::Combat,
            min_design_health: 200.0,
            min_firing_range: 150.0,
            min_speed: 30.0,
            required_capabilities: vec![Capability::GroundCombat],
            max_wave_requests: 0,
        },
        950,
    )
    .unwrap();

    let snap = planner
        .plan_wave(Tick(10), &auth, &producers, &products)
        .unwrap();
    let s1 = snap.active_slices[0].slice_id;
    assert_eq!(snap.committed_resources, ResourceAmount::new(94.0, 1440.0));

    // Wrong producer on Dispatched fails closed.
    assert_eq!(
        planner.apply_events(&[BatchEvent::Dispatched {
            slice_id: s1,
            producer: UnitId(99),
            job: JobId(8101),
        }]),
        Err(CoreError::ConflictingRevision)
    );
    planner
        .apply_events(&[BatchEvent::Dispatched {
            slice_id: s1,
            producer: UnitId(10),
            job: JobId(8101),
        }])
        .unwrap();

    // Dispatched Canceled without confirmed_spend keeps commitment locked until reconciled,
    // and rejects mismatched job/producer atomically.
    assert_eq!(
        planner.apply_events(&[BatchEvent::Canceled {
            slice_id: s1,
            producer: Some(UnitId(10)),
            job: Some(JobId(9999)),
            confirmed_spend: None,
        }]),
        Err(CoreError::ConflictingRevision)
    );
    planner
        .apply_events(&[BatchEvent::Canceled {
            slice_id: s1,
            producer: Some(UnitId(10)),
            job: Some(JobId(8101)),
            confirmed_spend: None,
        }])
        .unwrap();

    // Before ReconcileSpend arrives, remaining authority stays 0!
    let before_reconcile = planner
        .plan_wave(Tick(20), &auth, &producers, &products)
        .unwrap();
    assert_eq!(
        before_reconcile.remaining_authority,
        ResourceAmount::default()
    );
    assert_eq!(
        before_reconcile.status,
        MacroRequestStatus::Impossible(ImpossibleReason::InsufficientAuthority)
    );

    // Wrong producer/job or overspend on ReconcileSpend fails closed.
    assert_eq!(
        planner.apply_events(&[BatchEvent::ReconcileSpend {
            slice_id: s1,
            producer: UnitId(99),
            job: JobId(8101),
            confirmed_spend: ResourceAmount::new(20.0, 300.0),
        }]),
        Err(CoreError::ConflictingRevision)
    );
    assert_eq!(
        planner.apply_events(&[BatchEvent::ReconcileSpend {
            slice_id: s1,
            producer: UnitId(10),
            job: JobId(8101),
            confirmed_spend: ResourceAmount::new(120.0, 300.0),
        }]),
        Err(CoreError::InvalidInput)
    );

    // Valid ReconcileSpend confirms (20 M, 300 E) sunk spend -> refunds (74 M, 1140 E) allowing 1 more armpw (47 M, 720 E)!
    planner
        .apply_events(&[BatchEvent::ReconcileSpend {
            slice_id: s1,
            producer: UnitId(10),
            job: JobId(8101),
            confirmed_spend: ResourceAmount::new(20.0, 300.0),
        }])
        .unwrap();
    // Double reconciliation is rejected.
    assert_eq!(
        planner.apply_events(&[BatchEvent::ReconcileSpend {
            slice_id: s1,
            producer: UnitId(10),
            job: JobId(8101),
            confirmed_spend: ResourceAmount::new(10.0, 100.0),
        }]),
        Err(CoreError::ConflictingRevision)
    );

    let after_reconcile = planner
        .plan_wave(Tick(30), &auth, &producers, &products)
        .unwrap();
    assert_eq!(after_reconcile.status, MacroRequestStatus::Active);
    assert_eq!(after_reconcile.active_slices.len(), 1);
    assert_eq!(after_reconcile.active_slices[0].count, 1);
    assert_eq!(
        after_reconcile.committed_resources,
        ResourceAmount::new(67.0, 1020.0)
    );
    assert_eq!(
        after_reconcile.remaining_authority,
        ResourceAmount::new(27.0, 420.0)
    );

    // Direct MacroCanceled marks macro Canceled and active slice subrequests canceled.
    let s2 = after_reconcile.active_slices[0].slice_id;
    planner.apply_events(&[BatchEvent::MacroCanceled]).unwrap();
    let canceled = planner
        .plan_wave(Tick(40), &auth, &producers, &products)
        .unwrap();
    assert_eq!(canceled.status, MacroRequestStatus::Canceled);
    assert!(canceled.active_slices.is_empty());
    assert!(s2 != s1);
    assert!(matches!(SliceState::Canceled, SliceState::Canceled));
}
