use ach_core::opening_investment::*;
use ach_core::platoon_policy::PolicyBehavior;
use ach_core::policy::DensePolicy;
use ach_core::{CoreError, JobId, ResourceAmount, Tick};

struct Gen(u64);
impl Gen {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const STATUSES: [InvestmentSiteStatus; 4] = [
    InvestmentSiteStatus::HomeClear,
    InvestmentSiteStatus::EscortedClear,
    InvestmentSiteStatus::NeedsEscort,
    InvestmentSiteStatus::NeedsReposition,
];

fn offer(class: InvestmentClass, g: &mut Gen) -> LegalInvestmentOffer {
    LegalInvestmentOffer {
        class,
        source_cost: ResourceAmount::new(g.unit() * 500.0, g.unit() * 5000.0),
        expected_return: g.unit() * 6.0,
        travel_seconds: g.unit() * 60.0,
        escort_value: g.unit() * 300.0,
        site_status: STATUSES[g.below(4) as usize],
    }
}

fn base() -> InvestmentContext {
    InvestmentContext {
        side: 0,
        tick: Tick(2070),
        horizon_ticks: 9000,
        stocks: ResourceAmount::new(120.0, 800.0),
        capacity: ResourceAmount::new(1000.0, 1000.0),
        income: ResourceAmount::new(6.0, 90.0),
        upkeep: ResourceAmount::new(1.0, 20.0),
        committed: ResourceAmount::new(40.0, 300.0),
        remaining_authorization: ResourceAmount::new(900.0, 9000.0),
        expected_wind: 8.0,
        wind_allowed: true,
        active_builders: 2,
        idle_builders: 1,
        mex_count: 2,
        power_count: 3,
        llt_count: 0,
        factory_count: 1,
        combat_units: 4,
        current_contacts: 2,
        contacts_near_assets: 1,
        commander_health_fraction: 0.9,
        offers: Vec::new(),
    }
}

fn random_context(g: &mut Gen) -> InvestmentContext {
    let mut c = base();
    c.tick = Tick(g.below(12000));
    c.stocks = ResourceAmount::new(g.unit() * 2000.0, g.unit() * 20000.0);
    c.capacity = ResourceAmount::new(g.unit() * 2000.0, g.unit() * 20000.0);
    c.income = ResourceAmount::new(g.unit() * 80.0, g.unit() * 1000.0);
    c.upkeep = ResourceAmount::new(g.unit() * 80.0, g.unit() * 1000.0);
    c.committed = ResourceAmount::new(g.unit() * 800.0, g.unit() * 8000.0);
    c.remaining_authorization = ResourceAmount::new(g.unit() * 5000.0, g.unit() * 50000.0);
    c.expected_wind = g.unit() * 25.0;
    c.wind_allowed = g.below(2) == 0;
    c.active_builders = g.below(6) as u32;
    c.idle_builders = g.below(u64::from(c.active_builders) + 1) as u32;
    c.current_contacts = g.below(40) as u32;
    c.contacts_near_assets = g.below(u64::from(c.current_contacts) + 1) as u32;
    c.commander_health_fraction = g.unit();
    let n = g.below(7);
    c.offers = (0..n)
        .map(|_| offer(InvestmentClass::ALL[g.below(3) as usize], g))
        .collect();
    c
}

fn with_classes(classes: &[InvestmentClass], g: &mut Gen) -> InvestmentContext {
    let mut c = base();
    c.offers = classes.iter().map(|k| offer(*k, g)).collect();
    c
}

fn heap_permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    fn rec<T: Clone>(k: usize, a: &mut Vec<T>, out: &mut Vec<Vec<T>>) {
        if k <= 1 {
            out.push(a.clone());
            return;
        }
        for i in 0..k {
            rec(k - 1, a, out);
            let j = if k.is_multiple_of(2) { i } else { 0 };
            a.swap(j, k - 1);
        }
    }
    let mut out = Vec::new();
    rec(items.len(), &mut items.to_vec(), &mut out);
    out
}

#[test]
fn schema_names_and_counts_are_stable_and_actor_legal() {
    assert_eq!(INVESTMENT_SCHEMA, "ach-opening-investment-v1");
    assert_eq!(ACTION_NAMES, ["defer", "mex", "power", "llt"]);
    assert_eq!(INPUT_NAMES.len(), FEATURE_COUNT);
    const { assert!(FEATURE_COUNT <= 96) };
    let mut unique = INPUT_NAMES.to_vec();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), FEATURE_COUNT);
    assert_eq!(INPUT_NAMES[0], "tick_fraction");
    assert_eq!(INPUT_NAMES[23], "baseline_defer");
    assert_eq!(INPUT_NAMES[27], "mex_available");
    assert_eq!(INPUT_NAMES[35], "power_available");
    assert_eq!(INPUT_NAMES[43], "llt_available");
    for name in INPUT_NAMES {
        for forbidden in [
            "enemy_stock",
            "enemy_metal",
            "referee",
            "hidden",
            "opponent",
        ] {
            assert!(!name.contains(forbidden), "{name}");
        }
    }
    assert_eq!(
        InvestmentClass::from_definition("armsolar"),
        Some(InvestmentClass::Power)
    );
    assert_eq!(
        InvestmentClass::from_definition("armwin"),
        Some(InvestmentClass::Power)
    );
    assert_eq!(
        InvestmentClass::from_definition("armllt"),
        Some(InvestmentClass::Llt)
    );
    assert_eq!(
        InvestmentClass::from_definition("armmex"),
        Some(InvestmentClass::Mex)
    );
    assert_eq!(InvestmentClass::from_definition("armvp"), None);
    assert_eq!(InvestmentClass::from_action(ACTION_DEFER), None);
    assert_eq!(InvestmentClass::from_action(4), None);
}

#[test]
fn context_cannot_carry_hidden_enemy_or_referee_fields() {
    let mut g = Gen(1);
    let c = random_context(&mut g);
    let mut json: serde_json::Value = serde_json::to_value(&c).unwrap();
    assert_eq!(
        serde_json::from_value::<InvestmentContext>(json.clone()).unwrap(),
        c
    );
    json["enemy_metal"] = serde_json::json!(500.0);
    assert!(serde_json::from_value::<InvestmentContext>(json.clone()).is_err());
    json.as_object_mut().unwrap().remove("enemy_metal");
    json["referee_score"] = serde_json::json!(1.0);
    assert!(serde_json::from_value::<InvestmentContext>(json).is_err());
}

#[test]
fn features_are_finite_bounded_deterministic_and_named() {
    let mut g = Gen(7);
    for _ in 0..500 {
        let c = random_context(&mut g);
        let a = investment_features(&c).unwrap();
        assert_eq!(a, investment_features(&c).unwrap());
        assert_eq!(a.len(), INPUT_NAMES.len());
        assert!(a.iter().all(|x| x.is_finite() && (-1.0..=1.0).contains(x)));
        // Baseline one-hot has exactly one hot input.
        assert_eq!(a[23..27].iter().sum::<f32>(), 1.0);
    }
    // Extreme but legal magnitudes stay bounded.
    let mut c = base();
    c.stocks = ResourceAmount::new(1e300, 1e300);
    c.capacity = ResourceAmount::new(1e300, 0.0);
    c.income = ResourceAmount::new(1e300, 1e300);
    c.remaining_authorization = ResourceAmount::new(1e300, 1e300);
    c.tick = Tick(u64::MAX);
    c.expected_wind = 1e300;
    c.offers = vec![LegalInvestmentOffer {
        class: InvestmentClass::Llt,
        source_cost: ResourceAmount::new(1e300, 1e300),
        expected_return: 1e300,
        travel_seconds: 1e300,
        escort_value: 1e300,
        site_status: InvestmentSiteStatus::NeedsReposition,
    }];
    let f = investment_features(&c).unwrap();
    assert!(f.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
}

#[test]
fn each_class_feature_block_uses_first_offer_of_that_class_only() {
    let mut g = Gen(3);
    let mut c = with_classes(&[], &mut g);
    let first = offer(InvestmentClass::Power, &mut g);
    let mut second = offer(InvestmentClass::Power, &mut g);
    second.expected_return = first.expected_return + 3.0;
    c.offers = vec![first.clone(), second];
    let f = investment_features(&c).unwrap();
    assert_eq!(f[35], 1.0);
    let expected = (first.expected_return / (first.expected_return + 1.0)) as f32;
    assert!((f[36] - expected).abs() < 1e-6);
    // Absent classes are exactly zero in every per-class slot.
    assert!(f[27..35].iter().all(|x| *x == 0.0));
    assert!(f[43..51].iter().all(|x| *x == 0.0));
    assert_eq!(f[25], 1.0, "baseline_power");
    assert!((f[42] - 2.0 / 6.0).abs() < 1e-6, "offer count 2 / (2 + 4)");
}

#[test]
fn defer_always_legal_and_classes_follow_supplied_offers_only() {
    let mut g = Gen(11);
    let empty = base();
    assert_eq!(
        investment_mask(&empty).unwrap(),
        [true, false, false, false]
    );
    assert_eq!(baseline_action(&empty).unwrap(), ACTION_DEFER);
    for classes in [
        vec![InvestmentClass::Mex],
        vec![InvestmentClass::Power],
        vec![InvestmentClass::Llt],
        vec![InvestmentClass::Llt, InvestmentClass::Mex],
        vec![InvestmentClass::Power, InvestmentClass::Power],
    ] {
        let c = with_classes(&classes, &mut g);
        let mask = investment_mask(&c).unwrap();
        assert!(mask[ACTION_DEFER]);
        for class in InvestmentClass::ALL {
            assert_eq!(mask[class.action()], classes.contains(&class), "{class:?}");
        }
    }
    for _ in 0..300 {
        let c = random_context(&mut g);
        let mask = investment_mask(&c).unwrap();
        assert!(mask[0]);
        for class in InvestmentClass::ALL {
            assert_eq!(mask[class.action()], c.best_offer(class).is_some());
        }
    }
}

#[test]
fn teacher_is_the_actual_first_offer_across_all_permutations() {
    let mut g = Gen(21);
    let classes = [
        InvestmentClass::Mex,
        InvestmentClass::Power,
        InvestmentClass::Llt,
        InvestmentClass::Power,
        InvestmentClass::Mex,
    ];
    let c = with_classes(&classes, &mut g);
    let identity = identity_model().unwrap();
    let mut seen = [false; 4];
    for perm in heap_permutations(&c.offers) {
        let mut p = c.clone();
        p.offers = perm;
        let expected = p.offers[0].class.action();
        seen[expected] = true;
        assert_eq!(baseline_action(&p).unwrap(), expected);
        let mut rng = InvestmentRng::new(1);
        let t = decide(&identity, &p, PolicyBehavior::Teacher, &mut rng).unwrap();
        assert_eq!((t.action, t.teacher_action), (expected, expected));
        t.validate().unwrap();
        let bd = baseline_decision(&p).unwrap();
        assert_eq!(bd.action, expected);
        assert_eq!(bd.behavior, PolicyBehavior::Teacher);
        bd.validate().unwrap();
        // Greedy identity matches, and so does raw DensePolicy::choose.
        let g1 = decide(&identity, &p, PolicyBehavior::Greedy, &mut rng).unwrap();
        assert_eq!(g1.action, expected);
        g1.validate().unwrap();
        let inputs = investment_features(&p).unwrap();
        assert_eq!(
            identity
                .choose(&inputs, &investment_mask(&p).unwrap())
                .unwrap(),
            expected
        );
    }
    assert!(seen[ACTION_MEX] && seen[ACTION_POWER] && seen[ACTION_LLT]);
}

#[test]
fn identity_parity_holds_on_random_generated_contexts() {
    let mut g = Gen(99);
    let identity = identity_model().unwrap();
    let mut rng = InvestmentRng::new(5);
    for _ in 0..2000 {
        let c = random_context(&mut g);
        let want = c.offers.first().map_or(ACTION_DEFER, |o| o.class.action());
        let d = decide(&identity, &c, PolicyBehavior::Greedy, &mut rng).unwrap();
        assert_eq!(d.action, want);
        assert_eq!(d.teacher_action, want);
        d.validate().unwrap();
    }
}

#[test]
fn fixed_priority_model_is_a_separate_artifact_and_not_baseline_equivalent() {
    let mut g = Gen(5);
    let fixed = fixed_priority_model().unwrap();
    validate_model(&fixed).unwrap();
    let mut rng = InvestmentRng::new(0);
    let classes = [
        InvestmentClass::Mex,
        InvestmentClass::Power,
        InvestmentClass::Llt,
    ];
    let c = with_classes(&classes, &mut g);
    let (mut agree, mut differ) = (0, 0);
    for perm in heap_permutations(&c.offers) {
        let mut p = c.clone();
        p.offers = perm;
        let d = decide(&fixed, &p, PolicyBehavior::Greedy, &mut rng).unwrap();
        assert_eq!(d.action, ACTION_POWER, "priority power > llt > mex");
        if d.action == d.teacher_action {
            agree += 1;
        } else {
            differ += 1;
        }
    }
    // Two of six orderings put power first; the claim of equivalence is false.
    assert_eq!((agree, differ), (2, 4));
    // It does match when only defer vs one class is legal.
    let one = with_classes(&[InvestmentClass::Mex], &mut g);
    assert_eq!(
        decide(&fixed, &one, PolicyBehavior::Greedy, &mut rng)
            .unwrap()
            .action,
        ACTION_MEX
    );
    assert_eq!(
        decide(&fixed, &base(), PolicyBehavior::Greedy, &mut rng)
            .unwrap()
            .action,
        ACTION_DEFER
    );
}

#[test]
fn model_schema_and_name_mismatches_are_refused() {
    let mut g = Gen(2);
    let c = with_classes(&[InvestmentClass::Mex], &mut g);
    let mut rng = InvestmentRng::new(0);
    let good = identity_model().unwrap();
    validate_model(&good).unwrap();
    let hidden = zeroed_model(4).unwrap();
    validate_model(&hidden).unwrap();
    decide(&hidden, &c, PolicyBehavior::Sampled, &mut rng).unwrap();

    let refuse = |m: &DensePolicy| {
        assert_eq!(validate_model(m), Err(CoreError::UnsupportedSchema));
        assert!(decide(m, &c, PolicyBehavior::Greedy, &mut InvestmentRng::new(0)).is_err());
    };
    let mut m = good.clone();
    m.feature_schema = "ach-platoon-features-v3".into();
    refuse(&m);
    let mut m = good.clone();
    m.input_names.swap(0, 1);
    refuse(&m);
    let mut m = good.clone();
    m.input_names.pop();
    refuse(&m);
    let mut m = good.clone();
    m.action_names = vec![
        "direct".into(),
        "screen".into(),
        "pincer".into(),
        "regroup".into(),
    ];
    refuse(&m);
    let mut m = good.clone();
    m.action_names.swap(1, 2);
    refuse(&m);
    let mut m = good.clone();
    m.action_names.pop();
    refuse(&m);
    // A real platoon-shaped model is refused too.
    let platoon = DensePolicy::zeroed(
        "ach-platoon-features-v1",
        vec!["a".into(), "b".into()],
        ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        0,
    )
    .unwrap();
    refuse(&platoon);
    // Unsupported policy schema version and nonfinite parameters.
    let mut m = good.clone();
    m.schema_version += 1;
    assert!(validate_model(&m).is_err());
    let mut m = good.clone();
    m.parameters[3] = f32::NAN;
    assert_eq!(validate_model(&m), Err(CoreError::InvalidInput));
    assert!(decide(&m, &c, PolicyBehavior::Greedy, &mut rng).is_err());
    let mut m = good.clone();
    m.parameters[3] = f32::INFINITY;
    assert!(decide(&m, &c, PolicyBehavior::Greedy, &mut rng).is_err());
    // Margins are bounded.
    for bad in [f32::NAN, f32::INFINITY, -1.0, MAX_MARGIN + 1.0] {
        assert!(identity_model_with_margin(bad).is_err());
    }
    identity_model_with_margin(0.0).unwrap();
    identity_model_with_margin(MAX_MARGIN).unwrap();
}

#[test]
fn nonfinite_or_inconsistent_context_values_are_refused() {
    let mut g = Gen(4);
    let mut good = with_classes(&[InvestmentClass::Mex], &mut g);
    good.validate().unwrap();
    type InvalidContextCase = (&'static str, Box<dyn Fn(&mut InvestmentContext)>);
    let bads: Vec<InvalidContextCase> = vec![
        ("horizon", Box::new(|c| c.horizon_ticks = 0)),
        ("stock nan", Box::new(|c| c.stocks.metal = f64::NAN)),
        ("stock neg", Box::new(|c| c.stocks.energy = -1.0)),
        (
            "capacity inf",
            Box::new(|c| c.capacity.metal = f64::INFINITY),
        ),
        ("income nan", Box::new(|c| c.income.energy = f64::NAN)),
        ("upkeep inf", Box::new(|c| c.upkeep.metal = f64::INFINITY)),
        ("committed neg", Box::new(|c| c.committed.metal = -0.5)),
        (
            "auth inf",
            Box::new(|c| c.remaining_authorization.energy = f64::INFINITY),
        ),
        ("wind nan", Box::new(|c| c.expected_wind = f64::NAN)),
        ("wind neg", Box::new(|c| c.expected_wind = -1.0)),
        ("health >1", Box::new(|c| c.commander_health_fraction = 1.5)),
        (
            "health nan",
            Box::new(|c| c.commander_health_fraction = f64::NAN),
        ),
        (
            "idle > active",
            Box::new(|c| c.idle_builders = c.active_builders + 1),
        ),
        (
            "near > current",
            Box::new(|c| c.contacts_near_assets = c.current_contacts + 1),
        ),
        (
            "offer return nan",
            Box::new(|c| c.offers[0].expected_return = f64::NAN),
        ),
        (
            "offer travel inf",
            Box::new(|c| c.offers[0].travel_seconds = f64::INFINITY),
        ),
        (
            "offer escort neg",
            Box::new(|c| c.offers[0].escort_value = -1.0),
        ),
        (
            "offer cost nan",
            Box::new(|c| c.offers[0].source_cost.metal = f64::NAN),
        ),
        (
            "offer cost neg",
            Box::new(|c| c.offers[0].source_cost.energy = -3.0),
        ),
    ];
    for (name, mutate) in &bads {
        let mut c = good.clone();
        mutate(&mut c);
        assert_eq!(c.validate(), Err(CoreError::InvalidInput), "{name}");
        assert!(investment_features(&c).is_err(), "{name}");
        assert!(investment_mask(&c).is_err(), "{name}");
        assert!(baseline_action(&c).is_err(), "{name}");
        assert!(baseline_decision(&c).is_err(), "{name}");
        assert!(
            decide(
                &identity_model().unwrap(),
                &c,
                PolicyBehavior::Greedy,
                &mut InvestmentRng::new(0)
            )
            .is_err(),
            "{name}"
        );
    }
    good.offers.clear();
    good.validate().unwrap();
}

#[test]
fn choose_action_refuses_bad_logits_masks_and_teachers() {
    let mut rng = InvestmentRng::new(1);
    let all = [true; 4];
    let logits = [0.0, 1.0, 2.0, 3.0];
    for behavior in [
        PolicyBehavior::Greedy,
        PolicyBehavior::Sampled,
        PolicyBehavior::Teacher,
    ] {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut l = logits;
            l[2] = bad;
            assert!(choose_action(&l, &all, 0, behavior, &mut rng).is_err());
        }
        assert!(choose_action(&logits[..3], &all, 0, behavior, &mut rng).is_err());
        assert!(choose_action(&[0.0; 5], &all, 0, behavior, &mut rng).is_err());
        // Defer must stay legal.
        assert!(choose_action(&logits, &[false, true, true, true], 1, behavior, &mut rng).is_err());
        // Teacher must be a legal action.
        assert!(
            choose_action(&logits, &[true, true, false, false], 2, behavior, &mut rng).is_err()
        );
        assert!(choose_action(&logits, &all, 4, behavior, &mut rng).is_err());
    }
    // decide_with_logits shares the validation.
    let c = base();
    assert!(decide_with_logits(&c, &[f32::NAN; 4], PolicyBehavior::Greedy, &mut rng).is_err());
    assert!(decide_with_logits(&c, &[0.0; 3], PolicyBehavior::Greedy, &mut rng).is_err());
}

#[test]
fn forced_steps_are_defer_zero_logprob_ineligible_and_do_not_consume_rng() {
    let c = base();
    let model = zeroed_model(0).unwrap();
    for behavior in [
        PolicyBehavior::Greedy,
        PolicyBehavior::Sampled,
        PolicyBehavior::Teacher,
    ] {
        let mut rng = InvestmentRng::new(77);
        let before = rng.clone();
        let d = decide(&model, &c, behavior, &mut rng).unwrap();
        assert_eq!(rng, before, "forced step must not advance the stream");
        assert_eq!(
            (d.action, d.teacher_action, d.log_probability),
            (ACTION_DEFER, ACTION_DEFER, 0.0)
        );
        assert_eq!(d.mask, [true, false, false, false]);
        assert!(d.forced() && !d.actor_eligible() && !d.ppo_eligible());
        d.validate().unwrap();
    }
    // A step with a real choice advances exactly one draw when sampled.
    let mut g = Gen(1);
    let c2 = with_classes(&[InvestmentClass::Mex, InvestmentClass::Llt], &mut g);
    let mut rng = InvestmentRng::new(77);
    let mut shadow = rng.clone();
    let d = decide(&model, &c2, PolicyBehavior::Sampled, &mut rng).unwrap();
    shadow.next_unit();
    assert_eq!(rng, shadow);
    assert!(d.actor_eligible() && d.ppo_eligible() && !d.forced());
    // Greedy and teacher rows are actor-eligible but not PPO samples.
    let gr = decide(&model, &c2, PolicyBehavior::Greedy, &mut rng).unwrap();
    assert!(gr.actor_eligible() && !gr.ppo_eligible());
}

#[test]
fn sampling_is_deterministic_per_seed_and_streams_are_independent() {
    let mut g = Gen(8);
    let model = zeroed_model(0).unwrap();
    let c = with_classes(
        &[
            InvestmentClass::Mex,
            InvestmentClass::Power,
            InvestmentClass::Llt,
        ],
        &mut g,
    );
    let run = |mut rng: InvestmentRng| -> Vec<usize> {
        (0..64)
            .map(|_| {
                decide(&model, &c, PolicyBehavior::Sampled, &mut rng)
                    .unwrap()
                    .action
            })
            .collect()
    };
    assert_eq!(run(InvestmentRng::new(123)), run(InvestmentRng::new(123)));
    assert_ne!(run(InvestmentRng::new(123)), run(InvestmentRng::new(124)));
    assert_ne!(
        run(InvestmentRng::for_side(5, 0)),
        run(InvestmentRng::for_side(5, 1))
    );
    assert_eq!(
        run(InvestmentRng::for_side(5, 1)),
        run(InvestmentRng::for_side(5, 1))
    );
    // SplitMix64 reference values for seed 0 pin the stream across refactors.
    let mut r = InvestmentRng::new(0);
    assert_eq!(r.next_u64(), 0xe220_a839_7b1d_cdaf);
    assert_eq!(r.next_u64(), 0x6e78_9e6a_a1b9_65f4);
    // State survives serialization and resumes the same draws.
    let mut a = InvestmentRng::new(9);
    a.next_unit();
    let mut b: InvestmentRng = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert_eq!(a.next_u64(), b.next_u64());
    let u = InvestmentRng::new(3).next_unit();
    assert!((0.0..1.0).contains(&u));
}

#[test]
fn log_probabilities_normalize_exactly_and_masked_entries_are_negative_infinity() {
    let mut g = Gen(31);
    for _ in 0..500 {
        let logits: Vec<f32> = (0..4).map(|_| ((g.unit() - 0.5) * 80.0) as f32).collect();
        let mut mask = [true, g.below(2) == 0, g.below(2) == 0, g.below(2) == 0];
        mask[0] = true;
        let lp = masked_log_probabilities(&logits, &mask).unwrap();
        let total: f64 = lp.iter().map(|x| x.exp()).sum();
        assert!((total - 1.0).abs() < 1e-12, "{total}");
        for i in 0..4 {
            assert_eq!(lp[i] == f64::NEG_INFINITY, !mask[i]);
            assert!(lp[i] <= 0.0);
        }
        // Chosen log-prob equals the table entry (f32 rounding only).
        let mut rng = InvestmentRng::new(g.next());
        let (a, p) = choose_action(&logits, &mask, 0, PolicyBehavior::Sampled, &mut rng).unwrap();
        assert!(mask[a]);
        assert_eq!(p, lp[a] as f32);
    }
    // Large equal logits do not overflow, and huge gaps do not underflow to NaN.
    let lp = masked_log_probabilities(&[3.0e38, 3.0e38, -3.0e38, 0.0], &[true, true, true, true])
        .unwrap();
    assert!((lp[0] - (0.5_f64).ln()).abs() < 1e-12 && lp[0] == lp[1]);
    assert!(lp[2].is_finite() && lp[2] < -1e30);
    // Uniform zero model: ln(1/legal).
    let lp = masked_log_probabilities(&[0.0; 4], &[true, true, false, true]).unwrap();
    assert!((lp[1] - (1.0_f64 / 3.0).ln()).abs() < 1e-15);
}

#[test]
fn sampling_frequencies_match_the_masked_distribution() {
    let logits = [0.3_f32, -0.7, 1.4, 5.0];
    let mask = [true, true, true, false];
    let lp = masked_log_probabilities(&logits, &mask).unwrap();
    let mut rng = InvestmentRng::new(2026);
    let n = 40_000;
    let mut hits = [0_u32; 4];
    for _ in 0..n {
        let (a, _) = choose_action(&logits, &mask, 0, PolicyBehavior::Sampled, &mut rng).unwrap();
        hits[a] += 1;
    }
    assert_eq!(hits[3], 0, "masked class is never sampled");
    for i in 0..3 {
        let freq = f64::from(hits[i]) / f64::from(n);
        assert!(
            (freq - lp[i].exp()).abs() < 0.01,
            "{i}: {freq} vs {}",
            lp[i].exp()
        );
    }
}

#[test]
fn identity_model_exploration_margin_controls_deviation() {
    let mut g = Gen(17);
    let c = with_classes(&[InvestmentClass::Power, InvestmentClass::Mex], &mut g);
    let sharp = decide(
        &identity_model().unwrap(),
        &c,
        PolicyBehavior::Sampled,
        &mut InvestmentRng::new(1),
    )
    .unwrap();
    assert_eq!(sharp.action, ACTION_POWER);
    assert!(sharp.log_probability > -1e-6);
    // margin 0 is uniform over {defer, mex, power}.
    let flat = decide(
        &identity_model_with_margin(0.0).unwrap(),
        &c,
        PolicyBehavior::Greedy,
        &mut InvestmentRng::new(1),
    )
    .unwrap();
    assert!((flat.log_probability as f64 - (1.0_f64 / 3.0).ln()).abs() < 1e-6);
    assert_eq!(
        flat.action, ACTION_DEFER,
        "ties keep the first legal action"
    );
    // Small margin explores but favors the baseline class.
    let model = identity_model_with_margin(1.5).unwrap();
    let mut rng = InvestmentRng::new(4);
    let mut hits = [0; 4];
    for _ in 0..3000 {
        hits[decide(&model, &c, PolicyBehavior::Sampled, &mut rng)
            .unwrap()
            .action] += 1;
    }
    assert_eq!(hits[ACTION_LLT], 0);
    assert!(
        hits[ACTION_POWER] > hits[ACTION_MEX] && hits[ACTION_MEX] > 0 && hits[ACTION_DEFER] > 0
    );
}

#[test]
fn no_offer_rows_are_noop_defer_decisions() {
    let c = base();
    let d = baseline_decision(&c).unwrap();
    assert_eq!(d.action, ACTION_DEFER);
    assert_eq!(d.mask, [true, false, false, false]);
    assert_eq!(d.inputs.len(), FEATURE_COUNT);
    assert_eq!(&d.inputs[23..27], &[1.0, 0.0, 0.0, 0.0]);
    assert!(d.inputs[27..].iter().all(|x| *x == 0.0));
    assert!(d.forced() && !d.ppo_eligible());
    d.validate().unwrap();
    let id = identity_model().unwrap();
    for b in [
        PolicyBehavior::Greedy,
        PolicyBehavior::Sampled,
        PolicyBehavior::Teacher,
    ] {
        let x = decide(&id, &c, b, &mut InvestmentRng::new(3)).unwrap();
        assert_eq!(x.action, ACTION_DEFER);
        assert_eq!(x.log_probability, 0.0);
    }
}

#[test]
fn decision_records_round_trip_and_tampering_is_detected() {
    let mut g = Gen(61);
    let c = with_classes(&[InvestmentClass::Llt, InvestmentClass::Mex], &mut g);
    let model = zeroed_model(3).unwrap();
    let mut rng = InvestmentRng::new(10);
    let mut d = decide(&model, &c, PolicyBehavior::Sampled, &mut rng).unwrap();
    d.validate().unwrap();
    assert!(d.job.is_none());
    let json = serde_json::to_string(&d).unwrap();
    assert!(!json.contains("job"), "None job omitted");
    assert_eq!(
        serde_json::from_str::<InvestmentDecision>(&json).unwrap(),
        d
    );
    d.job = Some(JobId(1_000_001));
    let json = serde_json::to_string(&d).unwrap();
    assert_eq!(
        serde_json::from_str::<InvestmentDecision>(&json).unwrap(),
        d
    );

    let tamper = |f: &dyn Fn(&mut InvestmentDecision)| {
        let mut t = d.clone();
        f(&mut t);
        assert_eq!(t.validate(), Err(CoreError::InvalidInput));
    };
    tamper(&|t| t.action = ACTION_POWER); // masked
    tamper(&|t| t.action = 9);
    tamper(&|t| t.teacher_action = ACTION_POWER);
    tamper(&|t| t.mask[ACTION_DEFER] = false);
    tamper(&|t| t.log_probability += 0.5);
    tamper(&|t| t.log_probability = f32::NAN);
    tamper(&|t| t.inputs[0] = f32::NAN);
    tamper(&|t| t.inputs.pop().map(|_| ()).unwrap_or(()));
    tamper(&|t| t.logits[1] = f64::INFINITY);
    tamper(&|t| t.logits.pop().map(|_| ()).unwrap_or(()));
    let mut teacher_lie = d.clone();
    teacher_lie.behavior = PolicyBehavior::Teacher;
    teacher_lie.action = ACTION_MEX;
    teacher_lie.logits = vec![0.0; 4];
    teacher_lie.log_probability = (1.0_f32 / 3.0).ln();
    assert_eq!(teacher_lie.teacher_action, ACTION_LLT);
    assert!(
        teacher_lie.validate().is_err(),
        "teacher row must play the teacher action"
    );
    let mut greedy_lie = decide(&model, &c, PolicyBehavior::Greedy, &mut rng).unwrap();
    greedy_lie.logits = vec![0.0, 9.0, 0.0, 0.0];
    greedy_lie.action = ACTION_LLT;
    greedy_lie.log_probability = masked_log_probabilities_f64(&greedy_lie.logits, &greedy_lie.mask)
        .unwrap()[ACTION_LLT] as f32;
    assert!(greedy_lie.validate().is_err(), "greedy must be the argmax");
}
