use ach_core::team::operations::{ReserveAllocation, ReserveCandidate, ReserveRequest, allocate_reserves};
use ach_core::team::{AllocationPolicy, PlatoonSpec, TeamConfig};
use ach_core::{
    ActorSnapshot, BotConfig, Contact, CoreError, FormationExecutor, FormationMode, MissionId,
    MissionKey, MissionKind, OwnUnit, PlatoonId, Point2, Region, ResourceAmount, SquadAssignment,
    SquadId, Tick, UnitId, UnitProfile, UnitRole, Visibility,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn gen_range_usize(&mut self, lo: usize, hi: usize) -> usize {
        debug_assert!(lo <= hi);
        lo + (self.next_u64() as usize) % (hi - lo + 1)
    }

    fn gen_f64(&mut self, lo: f64, hi: f64) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        lo + u * (hi - lo)
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

fn generate_reserve_problem(
    seed: u64,
    platoon_count: usize,
    unit_count: usize,
) -> (Vec<ReserveRequest>, Vec<ReserveCandidate>) {
    let mut rng = SplitMix64(seed);
    let mut requests = Vec::with_capacity(platoon_count);
    for idx in 0..platoon_count {
        let platoon = PlatoonId((idx + 1) as u64 * 17);
        let mission = MissionKey {
            id: MissionId(100 + idx as u64 * 13),
            revision: 1 + (rng.next_u64() % 3) as u32,
        };
        requests.push(ReserveRequest {
            platoon,
            mission,
            priority: (rng.next_u64() % 4) as u8,
            issued: Tick(10 + (rng.next_u64() % 5) * 30),
            shortfall: rng.gen_f64(25.0, 4000.0),
        });
    }

    let unit_values: Vec<f64> = (0..unit_count)
        .map(|i| {
            // Mix cheap scouts, medium raiders, and heavy units deterministically.
            match i % 5 {
                0 => rng.gen_f64(35.0, 85.0),
                1 => rng.gen_f64(110.0, 240.0),
                2 => rng.gen_f64(300.0, 750.0),
                3 => rng.gen_f64(45.0, 130.0),
                _ => rng.gen_f64(900.0, 1600.0),
            }
        })
        .collect();

    let mut candidates = Vec::new();
    for (u_idx, &val) in unit_values.iter().enumerate() {
        let unit = UnitId(1000 + u_idx as u64);
        let offers = rng.gen_range_usize(1, platoon_count.min(4));
        let mut chosen_platoons = BTreeSet::new();
        while chosen_platoons.len() < offers {
            let p_idx = rng.gen_range_usize(0, platoon_count - 1);
            if chosen_platoons.insert(p_idx) {
                // Intentionally introduce occasional ETA ties across units/platoons.
                let quantized_eta = ((rng.next_u64() % 18) as f64) * 1.5;
                candidates.push(ReserveCandidate {
                    unit,
                    platoon: requests[p_idx].platoon,
                    value: val,
                    eta_seconds: quantized_eta,
                });
            }
        }
    }
    (requests, candidates)
}

#[test]
fn reserve_allocation_permutation_scale_and_no_double_allocation_properties() {
    // Exercise 1..=320 units across parity, heavy disadvantage, and varied platoon counts
    // (avoiding fixed 20v20 / 10v40 shapes).
    let scales = [
        (101u64, 1usize, 1usize),
        (202, 2, 7),
        (303, 5, 37),
        (404, 11, 143),
        (505, 19, 320),
    ];

    for &(seed, platoons, units) in &scales {
        let (base_req, base_cand) = generate_reserve_problem(seed, platoons, units);
        let t0 = Instant::now();
        let baseline = allocate_reserves(&base_req, &base_cand).expect("valid baseline");
        let elapsed = t0.elapsed();
        assert!(
            elapsed.as_secs_f64() < 0.25,
            "seed={seed} ({platoons}p, {units}u) exceeded bounded source runtime: {elapsed:?}"
        );

        // Invariant 1: No unit allocated twice.
        let mut seen_units = BTreeSet::new();
        let mut credited_by_platoon: BTreeMap<PlatoonId, f64> = BTreeMap::new();
        for alloc in &baseline {
            assert!(
                seen_units.insert(alloc.unit),
                "seed={seed}: double allocation on {:?}",
                alloc.unit
            );
            *credited_by_platoon.entry(alloc.platoon).or_default() += alloc.credited_value;
        }

        // Invariant 2: Every under-fulfilled platoon exhausted all unallocated eligible candidates.
        let allocated_map: BTreeMap<UnitId, PlatoonId> =
            baseline.iter().map(|a| (a.unit, a.platoon)).collect();
        for req in &base_req {
            let total = credited_by_platoon.get(&req.platoon).copied().unwrap_or(0.0);
            if total + 1e-9 < req.shortfall {
                for c in base_cand.iter().filter(|c| c.platoon == req.platoon) {
                    assert!(
                        allocated_map.contains_key(&c.unit),
                        "seed={seed}: platoon {:?} had shortfall {:.2}>{:.2} while candidate {:?} stayed unallocated",
                        req.platoon,
                        req.shortfall,
                        total,
                        c.unit
                    );
                }
            }
        }

        // Invariant 3: Permutation invariance across shuffled request and candidate orders.
        let mut shuf_rng = SplitMix64(seed ^ 0x5555_aaaa);
        for perm in 0..4 {
            let mut reqs = base_req.clone();
            let mut cands = base_cand.clone();
            shuf_rng.shuffle(&mut reqs);
            shuf_rng.shuffle(&mut cands);
            let permuted = allocate_reserves(&reqs, &cands).expect("permuted");
            assert_eq!(
                baseline, permuted,
                "seed={seed} perm={perm}: output depended on input slice ordering"
            );
        }

        // Invariant 4: Uniform positive scaling invariance (shortfall & value scaled by 3.5x).
        let scaled_req: Vec<ReserveRequest> = base_req
            .iter()
            .map(|r| ReserveRequest {
                shortfall: r.shortfall * 3.5,
                ..r.clone()
            })
            .collect();
        let scaled_cand: Vec<ReserveCandidate> = base_cand
            .iter()
            .map(|c| ReserveCandidate {
                value: c.value * 3.5,
                ..c.clone()
            })
            .collect();
        let scaled_out = allocate_reserves(&scaled_req, &scaled_cand).expect("scaled");
        let base_pairs: Vec<(PlatoonId, UnitId)> =
            baseline.iter().map(|a| (a.platoon, a.unit)).collect();
        let scaled_pairs: Vec<(PlatoonId, UnitId)> =
            scaled_out.iter().map(|a| (a.platoon, a.unit)).collect();
        assert_eq!(
            base_pairs, scaled_pairs,
            "seed={seed}: allocation order violated linear value scaling invariance"
        );
    }
}

#[test]
fn reserve_allocation_stable_id_ties_and_error_refusals() {
    // Identical priority + issued tick -> lower PlatoonId served first;
    // identical ETA -> lower UnitId taken first regardless of input order.
    let reqs = vec![
        ReserveRequest {
            platoon: PlatoonId(9),
            mission: MissionKey { id: MissionId(9), revision: 1 },
            priority: 2,
            issued: Tick(60),
            shortfall: 100.0,
        },
        ReserveRequest {
            platoon: PlatoonId(3),
            mission: MissionKey { id: MissionId(3), revision: 1 },
            priority: 2,
            issued: Tick(60),
            shortfall: 100.0,
        },
    ];
    let cands = vec![
        ReserveCandidate { unit: UnitId(50), platoon: PlatoonId(9), value: 120.0, eta_seconds: 5.0 },
        ReserveCandidate { unit: UnitId(50), platoon: PlatoonId(3), value: 120.0, eta_seconds: 5.0 },
        ReserveCandidate { unit: UnitId(12), platoon: PlatoonId(3), value: 120.0, eta_seconds: 5.0 },
        ReserveCandidate { unit: UnitId(12), platoon: PlatoonId(9), value: 120.0, eta_seconds: 5.0 },
    ];
    let out = allocate_reserves(&reqs, &cands).expect("tie resolution");
    assert_eq!(
        out,
        vec![
            ReserveAllocation {
                platoon: PlatoonId(3),
                mission: MissionKey { id: MissionId(3), revision: 1 },
                unit: UnitId(12),
                credited_value: 120.0,
            },
            ReserveAllocation {
                platoon: PlatoonId(9),
                mission: MissionKey { id: MissionId(9), revision: 1 },
                unit: UnitId(50),
                credited_value: 120.0,
            },
        ]
    );

    // Conflicting unit value across candidate offers must fail atomically with ConflictingRevision.
    let bad_cands = vec![
        ReserveCandidate { unit: UnitId(12), platoon: PlatoonId(3), value: 120.0, eta_seconds: 5.0 },
        ReserveCandidate { unit: UnitId(12), platoon: PlatoonId(9), value: 150.0, eta_seconds: 5.0 },
    ];
    assert_eq!(allocate_reserves(&reqs, &bad_cands), Err(CoreError::ConflictingRevision));
}

fn transform_point_rot90(p: Point2, size: f32, dx: f32, dz: f32) -> Point2 {
    // 90-degree rotation around map center plus translation inside enlarged map.
    Point2::new((size - p.z) + dx, p.x + dz)
}

#[test]
fn formation_executor_scale_translation_rotation_and_roster_order_invariance() {
    // Test across force scales (1, 13, 89, 210 units) with nonuniform unit speeds/ranges
    // and imbalanced opposing contacts (e.g. 5 vs 45 enemies).
    let counts = [(701u64, 1usize, 9usize), (702, 13, 3), (703, 89, 45), (704, 210, 5)];
    let base_map_span = 4096.0_f32;

    for &(seed, own_n, enemy_n) in &counts {
        let mut rng = SplitMix64(seed);
        let region_center = Point2::new(2048.0, 2048.0);
        let region_radius = 1600.0;
        let anchor = Point2::new(1900.0, 1950.0);

        let mut base_snap = ActorSnapshot::empty(0, Tick(300), Point2::new(base_map_span, base_map_span));
        base_snap.profiles.insert(
            "raider".into(),
            UnitProfile {
                name: "raider".into(),
                health: 220.0,
                cost: ResourceAmount { metal: 65.0, energy: 700.0 },
                build_time: 1400.0,
                build_power: 0.0,
                speed: 75.0,
                range: 240.0,
                damage: 32.0,
                role: UnitRole::Combat,
                build_options: Vec::new(),
                combat: Default::default(),
            },
        );
        base_snap.profiles.insert(
            "arty".into(),
            UnitProfile {
                name: "arty".into(),
                health: 390.0,
                cost: ResourceAmount { metal: 210.0, energy: 2400.0 },
                build_time: 3100.0,
                build_power: 0.0,
                speed: 42.0,
                range: 520.0,
                damage: 140.0,
                role: UnitRole::Combat,
                build_options: Vec::new(),
                combat: Default::default(),
            },
        );

        let mut roster = Vec::with_capacity(own_n);
        for i in 0..own_n {
            let id = UnitId(500 + (i as u64 * 3) % (own_n as u64 * 3 + 7) + i as u64 * 10);
            roster.push(id);
            let is_arty = i % 3 == 0;
            base_snap.units.push(OwnUnit {
                id,
                definition: if is_arty { "arty".into() } else { "raider".into() },
                position: Point2::new(
                    rng.gen_f64(1100.0, 2200.0) as f32,
                    rng.gen_f64(1100.0, 2200.0) as f32,
                ),
                health: 220.0,
                max_health: 220.0,
                active: true,
                role: UnitRole::Combat,
                range: if is_arty { 520.0 } else { 240.0 },
                speed: if is_arty { 42.0 } else { 75.0 },
            });
        }
        for j in 0..enemy_n {
            base_snap.contacts.push(Contact {
                id: UnitId(90_000 + j as u64),
                position: Point2::new(
                    rng.gen_f64(2300.0, 2900.0) as f32,
                    rng.gen_f64(2100.0, 2800.0) as f32,
                ),
                identity: Some("raider".into()),
                health_fraction: Some(1.0),
                visibility: Visibility::LineOfSight,
                age_seconds: 0.0,
                position_error: 0.0,
            });
        }

        let target_id = Some(base_snap.contacts[0].id);
        let assign = SquadAssignment {
            units: roster.clone(),
            key: MissionKey { id: MissionId(1), revision: 1 },
            squad: SquadId(1),
            revision: 1,
            kind: MissionKind::Hold,
            anchor,
            region: Region { center: region_center, radius: region_radius },
            rally: region_center,
            target: target_id,
            deadline: Tick(2400),
            expires: Tick(2400),
            may_retreat: false,
            preset_revision: 1,
        };

        for mode in [FormationMode::Charge, FormationMode::Kite, FormationMode::Encircle] {
            let mut exec_a = FormationExecutor::default();
            exec_a.select(mode, &assign, &roster, Tick(300));
            let out_a = exec_a.execute(&base_snap);
            assert_eq!(out_a.intents.len(), own_n);

            // Roster & snapshot unit permutation invariance
            let mut shuf_roster = roster.clone();
            rng.shuffle(&mut shuf_roster);
            let mut shuf_snap = base_snap.clone();
            rng.shuffle(&mut shuf_snap.units);
            rng.shuffle(&mut shuf_snap.contacts);
            let mut shuf_assign = assign.clone();
            shuf_assign.units = shuf_roster.clone();

            let mut exec_b = FormationExecutor::default();
            exec_b.select(mode, &shuf_assign, &shuf_roster, Tick(300));
            let out_b = exec_b.execute(&shuf_snap);
            assert_eq!(
                out_a.intents, out_b.intents,
                "seed={seed} mode={mode:?}: formation output depended on roster/snapshot ordering"
            );

            // Covariant transformation check under 90-deg rotation + translation for Charge & Kite
            if matches!(mode, FormationMode::Charge | FormationMode::Kite) {
                let dx = 512.0_f32;
                let dz = 384.0_f32;
                let tx = |p: Point2| transform_point_rot90(p, base_map_span, dx, dz);

                let mut rot_snap = base_snap.clone();
                rot_snap.map_size = Point2::new(base_map_span + dx + 512.0, base_map_span + dz + 512.0);
                for u in &mut rot_snap.units {
                    u.position = tx(u.position);
                }
                for c in &mut rot_snap.contacts {
                    c.position = tx(c.position);
                }
                let mut rot_assign = assign.clone();
                rot_assign.anchor = tx(assign.anchor);
                rot_assign.region.center = tx(assign.region.center);
                rot_assign.rally = tx(assign.rally);

                let mut exec_rot = FormationExecutor::default();
                exec_rot.select(mode, &rot_assign, &roster, Tick(300));
                let out_rot = exec_rot.execute(&rot_snap);
                assert_eq!(out_rot.intents.len(), out_a.intents.len());
                for (ia, ir) in out_a.intents.iter().zip(out_rot.intents.iter()) {
                    assert_eq!(ia.unit, ir.unit);
                    let expected = tx(ia.destination);
                    assert!(
                        ir.destination.distance(expected) < 0.05,
                        "seed={seed} mode={mode:?} unit={:?}: rotated destination {:?} differed from transformed {:?}",
                        ia.unit,
                        ir.destination,
                        expected
                    );
                }
            }
        }
    }
}

#[test]
fn explicit_production_limits_refuse_rather_than_silently_truncate() {
    let make_platoon = |id: u64, unit_start: u64, unit_len: usize, tx: f32| -> PlatoonSpec {
        let mut settings = BotConfig::default();
        settings.mission = MissionKind::Raid;
        settings.region = Region {
            center: Point2::new(tx, 1000.0),
            radius: 600.0,
        };
        settings.target = Some(UnitId(800_000 + id));
        settings.budget = ResourceAmount::default();
        settings.rally = settings.region.center;
        settings.arrival_radius = 200.0;

        PlatoonSpec {
            id: PlatoonId(id),
            settings,
            members: (0..unit_len).map(|i| UnitId(unit_start + i as u64)).collect(),
            priority: 1,
            objective_region: Region {
                center: Point2::new(tx, 1000.0),
                radius: 200.0,
            },
            assembly_region: Region {
                center: Point2::new(tx, 1000.0),
                radius: 200.0,
            },
            desired_combat_value: 200.0,
        }
    };

    // Exceeding the 32-platoon limit must fail explicitly with InvalidInput.
    let mut cfg = TeamConfig {
        schema_version: 1,
        platoons: (0..33)
            .map(|i| make_platoon(i as u64 + 1, (i as u64 + 1) * 100, 2, 1000.0 + i as f32 * 50.0))
            .collect(),
        reserve: Vec::new(),
        reserve_region: Region {
            center: Point2::new(500.0, 500.0),
            radius: 300.0,
        },
        allocation: AllocationPolicy::ReserveByShortfall,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    assert_eq!(cfg.validate(), Err(CoreError::InvalidInput));

    // Up to MAX_SPATIAL_MEMBERS (512) validates under ReserveByDeliverySpatialV2; 513 refuses explicitly.
    cfg.allocation = AllocationPolicy::ReserveByDeliverySpatialV2;
    cfg.platoons = vec![
        make_platoon(1, 1000, 512, 1000.0),
        make_platoon(2, 5000, 2, 1200.0),
    ];
    assert_eq!(cfg.validate(), Ok(()));

    cfg.platoons[0] = make_platoon(1, 1000, 513, 1000.0);
    assert_eq!(cfg.validate(), Err(CoreError::InvalidInput));
}
