//! One-second economy tabletop for the existing opening investment head.
//! The scenario tape depends only on the fixture and seed, never on actor choices.

use crate::opening_ppo::{DecisionBehavior, OpeningEpisode, OpeningStep, PairedReference};
use ach_core::{
    ResourceAmount, Tick,
    opening_investment::{
        self as investment, InvestmentClass, InvestmentContext, InvestmentDecision, InvestmentRng,
        InvestmentSiteStatus, LegalInvestmentOffer,
    },
    opening_policy::CashFlow,
    opening_temporal::{
        CombatAvailability, TemporalChannels, TemporalOpening, TemporalOpeningResult,
        TemporalScoreConfig,
    },
    platoon_policy::PolicyBehavior,
    policy::DensePolicy,
};
use minibar::learn::content_hash::sha256;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt::Display,
    fs,
    path::Path,
};

pub const REWARD_CONTRACT: &str = "ach-quartermaster-tabletop-temporal-v1";
pub const HORIZON_SECONDS: u64 = 300;
pub const DEFAULT_DECISION_SECONDS: u64 = 5;
const POLICY_TICKS_PER_SECOND: u64 = 30;
const FORECAST_SECONDS: f64 = 12.0;
const ENERGY_STALL_WEIGHT: f64 = 2.0;
const SCORE: TemporalScoreConfig = TemporalScoreConfig {
    normalizers: TemporalChannels {
        usable_metal: 300_000.0,
        usable_energy: 3_000_000.0,
        combat_dps: 30_000.0,
        combat_hp: 1.0,
    },
    weights: TemporalChannels {
        usable_metal: 1.0,
        usable_energy: 1.0,
        combat_dps: 1.0,
        combat_hp: 0.0,
    },
};
const ARMADA_CATALOG: &[u8] =
    include_bytes!("../../../examples/bar-opening/strategic-v1/inputs/catalog.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PressureOnsets {
    schema: String,
    source_sha256: String,
    first_asset_pressure_ticks: Vec<u64>,
    #[serde(skip)]
    raw_sha256: String,
}

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    fixture_count: usize,
    fixtures: Vec<ManifestEntry>,
}

#[derive(Deserialize)]
struct ManifestEntry {
    id: String,
    path: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Fixture {
    schema_version: u32,
    id: String,
    seed: u64,
    max_ticks: u64,
    initial_resources: ResourceAmount,
    unit_catalog: BTreeMap<String, FixtureUnit>,
    initial_units: Vec<InitialUnit>,
    wind_schedule: Vec<Wind>,
    observation_events: Vec<Observation>,
    steps: Vec<FixtureStep>,
}

#[derive(Deserialize)]
struct FixtureUnit {
    role: String,
    metal_cost: f64,
    energy_cost: f64,
    build_time: f64,
    build_power: f64,
    health: f64,
    build_options: Vec<String>,
}

#[derive(Deserialize)]
struct InitialUnit {
    id: u64,
    definition: String,
}

#[derive(Deserialize)]
struct Wind {
    tick: u64,
    wind_min: f64,
    wind_max: f64,
    wind_speed: f64,
}

#[derive(Deserialize)]
struct Observation {
    kind: String,
    observed_tick: u64,
    unit_id: Option<u64>,
    metal: Option<f64>,
    energy: Option<f64>,
}

#[derive(Deserialize)]
struct FixtureStep {
    tick: u64,
    request: Option<RequestTemplate>,
}

#[derive(Deserialize)]
struct RequestTemplate {
    id: u64,
    revision: u32,
    product: String,
    deadline: u64,
}

#[derive(Deserialize)]
struct ArmadaCatalog {
    unit_catalog: BTreeMap<String, ArmadaUnit>,
}

#[derive(Deserialize)]
struct ArmadaUnit {
    metal_cost: f64,
    energy_cost: f64,
    build_time: f64,
    build_speed: f64,
    energy_upkeep: f64,
    wind_generator: f64,
    energy_storage: f64,
    metal_storage: f64,
}

#[derive(Clone, Copy, Debug)]
struct Product {
    cost: ResourceAmount,
    seconds: f64,
    dps: f64,
    hp: f64,
}

#[derive(Clone, Copy)]
struct Project {
    product: Product,
    storage: ResourceAmount,
    power: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OfferCalibration {
    Legacy,
    NativeLlt,
    NativeEconomy,
}

impl OfferCalibration {
    fn uses_asset_pressure(self) -> bool {
        self != Self::Legacy
    }

    fn uses_productive_return(self, class: InvestmentClass) -> bool {
        self == Self::NativeEconomy || (self == Self::NativeLlt && class == InvestmentClass::Llt)
    }
}

pub struct SandboxScenarios {
    fixtures: Vec<Fixture>,
    projects: [Project; 4],
    constructor_product: Product,
    constructor_work_scale: f64,
    constructor_start_seconds: Option<u64>,
    manifest_sha256: String,
    assembly_seconds: u64,
    decision_seconds: u64,
    offer_calibration: OfferCalibration,
    power_buffer_seconds: Option<f64>,
    pressure_onsets: Option<PressureOnsets>,
    reward_contract: String,
}

impl SandboxScenarios {
    pub fn load(root: &Path) -> Result<Self, String> {
        let bytes = fs::read(root.join("manifest.json")).map_err(err)?;
        let manifest: Manifest = serde_json::from_slice(&bytes).map_err(err)?;
        if manifest.schema_version != 1
            || manifest.fixtures.is_empty()
            || manifest.fixture_count != manifest.fixtures.len()
        {
            return Err("invalid quartermaster stress manifest".into());
        }
        let mut fixtures = Vec::with_capacity(manifest.fixture_count);
        for entry in manifest.fixtures {
            let path = Path::new(&entry.path);
            if path.is_absolute()
                || !path
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)))
            {
                return Err(format!("invalid fixture path {}", entry.path));
            }
            let source = fs::read(root.join(path)).map_err(err)?;
            if sha256(&source) != entry.sha256 {
                return Err(format!("fixture receipt mismatch for {}", entry.path));
            }
            let fixture: Fixture = serde_json::from_slice(&source).map_err(err)?;
            if fixture.schema_version != 1
                || fixture.id != entry.id
                || fixture.max_ticks == 0
                || !fixture.initial_resources.valid()
                || fixture
                    .wind_schedule
                    .first()
                    .is_none_or(|wind| wind.tick != 0)
                || fixture
                    .wind_schedule
                    .windows(2)
                    .any(|pair| pair[0].tick >= pair[1].tick)
                || fixture.wind_schedule.iter().any(|wind| {
                    !(wind.wind_min >= 0.0
                        && wind.wind_speed >= wind.wind_min
                        && wind.wind_speed <= wind.wind_max
                        && wind.wind_max.is_finite())
                })
                || fixtures
                    .iter()
                    .any(|previous: &Fixture| previous.id == fixture.id)
            {
                return Err(format!("invalid fixture {}", entry.path));
            }
            fixtures.push(fixture);
        }
        let catalog: ArmadaCatalog = serde_json::from_slice(ARMADA_CATALOG).map_err(err)?;
        let builder = &catalog.unit_catalog["armcom"];
        let projects = ["armmex", "armsolar", "armwin", "armllt"].map(|name| {
            let unit = &catalog.unit_catalog[name];
            Project {
                product: Product {
                    cost: ResourceAmount::new(unit.metal_cost, unit.energy_cost),
                    seconds: unit.build_time / builder.build_speed,
                    dps: 0.0,
                    hp: 0.0,
                },
                storage: ResourceAmount::new(unit.metal_storage, unit.energy_storage),
                power: unit.wind_generator - unit.energy_upkeep,
            }
        });
        let constructor = &catalog.unit_catalog["armck"];
        let factory = &catalog.unit_catalog["armlab"];
        let constructor_product = Product {
            cost: ResourceAmount::new(constructor.metal_cost, constructor.energy_cost),
            seconds: constructor.build_time / factory.build_speed,
            dps: 0.0,
            hp: 0.0,
        };
        Ok(Self {
            fixtures,
            projects,
            constructor_product,
            constructor_work_scale: builder.build_speed / constructor.build_speed,
            constructor_start_seconds: None,
            manifest_sha256: sha256(&bytes),
            assembly_seconds: 0,
            decision_seconds: DEFAULT_DECISION_SECONDS,
            offer_calibration: OfferCalibration::Legacy,
            power_buffer_seconds: None,
            pressure_onsets: None,
            reward_contract: REWARD_CONTRACT.into(),
        })
    }

    pub fn with_assembly_seconds(mut self, seconds: u64) -> Result<Self, String> {
        if !(1..=120).contains(&seconds) {
            return Err("assembly delay must be in 1..=120 seconds".into());
        }
        self.assembly_seconds = seconds;
        self.update_reward_contract();
        Ok(self)
    }

    pub fn with_decision_seconds(mut self, seconds: u64) -> Result<Self, String> {
        if !(1..=30).contains(&seconds) {
            return Err("decision interval must be in 1..=30 seconds".into());
        }
        self.decision_seconds = seconds;
        self.update_reward_contract();
        Ok(self)
    }

    pub fn with_native_llt_offers(mut self) -> Self {
        self.offer_calibration = OfferCalibration::NativeLlt;
        self.update_reward_contract();
        self
    }

    pub fn with_native_economy_offers(mut self) -> Self {
        self.offer_calibration = OfferCalibration::NativeEconomy;
        self.update_reward_contract();
        self
    }

    pub fn with_power_buffer_seconds(mut self, seconds: f64) -> Result<Self, String> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err("power buffer must be finite and nonnegative".into());
        }
        self.power_buffer_seconds = Some(seconds.max(0.0));
        self.update_reward_contract();
        Ok(self)
    }

    pub fn with_constructor_start_seconds(mut self, seconds: u64) -> Result<Self, String> {
        if seconds >= HORIZON_SECONDS {
            return Err("constructor start must be inside the sandbox horizon".into());
        }
        self.constructor_start_seconds = Some(seconds);
        self.update_reward_contract();
        Ok(self)
    }

    pub fn with_pressure_onsets(mut self, bytes: &[u8]) -> Result<Self, String> {
        let mut profile: PressureOnsets = serde_json::from_slice(bytes).map_err(err)?;
        if profile.schema != "ach-quartermaster-pressure-onset-v1"
            || profile.source_sha256.len() != 64
            || !profile
                .source_sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || profile.first_asset_pressure_ticks.is_empty()
            || profile
                .first_asset_pressure_ticks
                .iter()
                .any(|&tick| tick >= HORIZON_SECONDS * POLICY_TICKS_PER_SECOND)
        {
            return Err("invalid Quartermaster pressure onset profile".into());
        }
        profile.raw_sha256 = sha256(bytes);
        self.pressure_onsets = Some(profile);
        self.update_reward_contract();
        Ok(self)
    }

    fn update_reward_contract(&mut self) {
        self.reward_contract = if self.assembly_seconds == 0 {
            REWARD_CONTRACT.into()
        } else {
            format!(
                "ach-quartermaster-tabletop-assembly-v1-{}s",
                self.assembly_seconds
            )
        };
        if self.decision_seconds != DEFAULT_DECISION_SECONDS {
            self.reward_contract
                .push_str(&format!("-decision-{}s", self.decision_seconds));
        }
        self.reward_contract.push_str(match self.offer_calibration {
            OfferCalibration::Legacy => "",
            OfferCalibration::NativeLlt => "-native-llt",
            OfferCalibration::NativeEconomy => "-native-economy",
        });
        if let Some(seconds) = self.power_buffer_seconds {
            self.reward_contract
                .push_str(&format!("-power-buffer-{seconds}s"));
        }
        if let Some(seconds) = self.constructor_start_seconds {
            self.reward_contract
                .push_str(&format!("-constructor-start-{seconds}s"));
        }
        if let Some(profile) = &self.pressure_onsets {
            self.reward_contract.push_str("-pressure-onsets-v1-");
            self.reward_contract.push_str(&profile.raw_sha256);
        }
    }

    pub fn reward_contract(&self) -> &str {
        &self.reward_contract
    }

    pub fn power_buffer_seconds(&self) -> Option<f64> {
        self.power_buffer_seconds
    }

    pub fn constructor_start_seconds(&self) -> Option<u64> {
        self.constructor_start_seconds
    }

    pub fn pressure_onsets_sha256(&self) -> Option<&str> {
        self.pressure_onsets
            .as_ref()
            .map(|profile| profile.raw_sha256.as_str())
    }

    pub fn pressure_onsets_source_sha256(&self) -> Option<&str> {
        self.pressure_onsets
            .as_ref()
            .map(|profile| profile.source_sha256.as_str())
    }

    pub fn manifest_sha256(&self) -> &str {
        &self.manifest_sha256
    }

    pub fn catalog_sha256(&self) -> String {
        sha256(ARMADA_CATALOG)
    }

    pub fn sample(&self, index: u64, seed: u64) -> Result<SandboxScenario, String> {
        let fixture = &self.fixtures[(index % self.fixtures.len() as u64) as usize];
        let scenario_seed = seed ^ fixture.seed.rotate_left(17) ^ index.rotate_left(37);
        let mut rng = InvestmentRng::new(scenario_seed);
        let initial = fixture
            .initial_units
            .iter()
            .find(|unit| {
                fixture
                    .unit_catalog
                    .get(&unit.definition)
                    .is_some_and(|unit| unit.role == "factory")
            })
            .ok_or_else(|| format!("{}: missing fixture factory", fixture.id))?;
        let factory = &fixture.unit_catalog[&initial.definition];
        let make_product = |name: &str| {
            let unit = fixture.unit_catalog.get(name)?;
            let cost = ResourceAmount::new(unit.metal_cost, unit.energy_cost);
            let seconds = unit.build_time / factory.build_power;
            (factory.build_options.iter().any(|option| option == name)
                && unit.role == "combat"
                && cost.valid()
                && seconds.is_finite()
                && seconds > 0.0
                && unit.health.is_finite()
                && unit.health > 0.0)
                .then_some(Product {
                    cost,
                    seconds,
                    // HP-based proxy for this abstract encounter. Fixture catalogs carry no weapons.
                    dps: (unit.health / 20.0).clamp(8.0, 90.0),
                    hp: unit.health,
                })
        };
        let fallback = factory
            .build_options
            .iter()
            .find_map(|name| make_product(name))
            .ok_or_else(|| format!("{}: missing buildable fixture combat product", fixture.id))?;
        let stretch = |tick: u64| {
            ((tick as f64 / fixture.max_ticks as f64) * HORIZON_SECONDS as f64).round() as u64
        };
        let mut seen = BTreeSet::new();
        let mut requests = Vec::new();
        for step in &fixture.steps {
            if let Some(request) = &step.request
                && seen.insert((request.id, request.revision))
            {
                let due = (stretch(step.tick) / 2 + rng.next_u64() % 13).min(90);
                let window = ((request.deadline.saturating_sub(step.tick) as f64) / 18.0)
                    .clamp(8.0, 65.0) as u64;
                requests.push(Demand {
                    due,
                    deadline: due + window,
                    product: make_product(&request.product),
                });
            }
        }
        let preferred = requests
            .iter()
            .find_map(|request| request.product)
            .unwrap_or(fallback);
        let mut due = 32 + rng.next_u64() % 20;
        while due < HORIZON_SECONDS - 20 {
            let product = if rng.next_u64() % 3 == 0 {
                preferred
            } else {
                fallback
            };
            requests.push(Demand {
                due,
                deadline: (due + 25 + rng.next_u64() % 32).min(HORIZON_SECONDS),
                product: Some(product),
            });
            due += 21 + rng.next_u64() % 32;
        }
        requests.sort_by_key(|request| request.due);

        // Consume the ordinary draw even when calibrated so unrelated
        // requests, stress incidents, and resources retain their exact tapes.
        let ordinary_onset = 32 + rng.next_u64() % 120;
        let sighted = self
            .pressure_onsets
            .as_ref()
            .map_or(ordinary_onset, |profile| {
                let mut timing_rng = InvestmentRng::new(scenario_seed ^ 0x5052_4553_4F4E_5345);
                let samples = &profile.first_asset_pressure_ticks;
                let sample = samples[(timing_rng.next_u64() % samples.len() as u64) as usize];
                sample.div_ceil(POLICY_TICKS_PER_SECOND)
            });
        let mut raids = vec![Raid {
            sighted,
            strength: 10.0 + rng.next_unit() * 28.0,
            factory_target: false,
        }];
        let mut reclaim = Vec::new();
        let mut blocked_exit = None;
        for event in &fixture.observation_events {
            let observed = stretch(event.observed_tick).min(HORIZON_SECONDS - 30);
            match event.kind.as_str() {
                "unit_lost" if event.unit_id == Some(initial.id) => raids.push(Raid {
                    sighted: observed,
                    strength: 35.0 + rng.next_unit() * 12.0,
                    factory_target: true,
                }),
                "threat_escalation" | "priority_shift" => raids.push(Raid {
                    sighted: observed,
                    strength: 16.0 + rng.next_unit() * 20.0,
                    factory_target: false,
                }),
                "reclaim_windfall" => {
                    let receipt = ResourceAmount::new(
                        event.metal.unwrap_or(0.0),
                        event.energy.unwrap_or(0.0),
                    );
                    if !receipt.valid() {
                        return Err(format!("{}: invalid reclaim receipt", fixture.id));
                    }
                    reclaim.push((observed, receipt));
                }
                "exit_blocked" if event.unit_id == Some(initial.id) => {
                    blocked_exit = Some(observed..observed + 10 + rng.next_u64() % 15);
                }
                _ => {}
            }
        }

        let wind = fixture
            .wind_schedule
            .iter()
            .map(|wind| {
                let speed = (wind.wind_speed * (0.85 + rng.next_unit() * 0.3))
                    .clamp(wind.wind_min, wind.wind_max);
                (stretch(wind.tick), speed)
            })
            .collect();
        let nodes = std::array::from_fn(|i| Node {
            yield_per_second: 1.5 + rng.next_unit() * 2.5,
            travel: 1 + 2 * i as u64 + rng.next_u64() % 4,
            exposed: i >= 2 && rng.next_unit() < 0.8,
        });
        let stocks = fixture
            .initial_resources
            .scale(0.65 + rng.next_unit() * 0.45);
        Ok(SandboxScenario {
            key: format!("{}-{}-{seed}-{index}", self.reward_contract, fixture.id),
            fixture_id: fixture.id.clone(),
            reward_contract: self.reward_contract.clone(),
            assembly_seconds: self.assembly_seconds,
            decision_seconds: self.decision_seconds,
            offer_calibration: self.offer_calibration,
            power_buffer_seconds: self.power_buffer_seconds,
            constructor_start_seconds: self.constructor_start_seconds,
            constructor_product: self.constructor_product,
            constructor_work_scale: self.constructor_work_scale,
            policy_seed: rng.next_u64(),
            stocks,
            capacity: ResourceAmount::new(stocks.metal.max(525.0), stocks.energy.max(1800.0)),
            base_income: ResourceAmount::new(
                2.0 + rng.next_unit() * 2.0,
                9.0 + rng.next_unit() * 24.0,
            ),
            authorization: ResourceAmount::new(3200.0, 32_000.0),
            projects: self.projects,
            requests,
            raids,
            wind,
            nodes,
            reclaim,
            blocked_exit,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Demand {
    due: u64,
    deadline: u64,
    product: Option<Product>,
}

#[derive(Clone, Copy)]
struct Raid {
    sighted: u64,
    strength: f64,
    factory_target: bool,
}

#[derive(Clone, Copy)]
struct Node {
    yield_per_second: f64,
    travel: u64,
    exposed: bool,
}

pub struct SandboxScenario {
    key: String,
    fixture_id: String,
    reward_contract: String,
    assembly_seconds: u64,
    decision_seconds: u64,
    offer_calibration: OfferCalibration,
    power_buffer_seconds: Option<f64>,
    constructor_start_seconds: Option<u64>,
    constructor_product: Product,
    constructor_work_scale: f64,
    policy_seed: u64,
    stocks: ResourceAmount,
    capacity: ResourceAmount,
    base_income: ResourceAmount,
    authorization: ResourceAmount,
    projects: [Project; 4],
    requests: Vec<Demand>,
    raids: Vec<Raid>,
    wind: Vec<(u64, f64)>,
    nodes: [Node; 6],
    reclaim: Vec<(u64, ResourceAmount)>,
    blocked_exit: Option<std::ops::Range<u64>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SandboxOutcome {
    pub temporal: TemporalOpeningResult,
    pub score: f64,
    pub energy_stall_seconds: u64,
    pub requests: usize,
    pub deliveries: usize,
    pub canceled_jobs: u32,
    pub refused_requests: u32,
    pub actions: [u32; investment::ACTION_COUNT],
    pub final_stocks: ResourceAmount,
    pub spend: ResourceAmount,
    pub reclaim: ResourceAmount,
    /// Signed residuals of starting stock + generation + reclaim - stock - spend - overflow.
    pub conservation_error: ResourceAmount,
}

impl SandboxScenario {
    pub fn fixture_id(&self) -> &str {
        &self.fixture_id
    }

    pub fn episode(
        &self,
        actor: &DensePolicy,
        behavior: PolicyBehavior,
        update: u64,
    ) -> Result<(OpeningEpisode, SandboxOutcome), String> {
        investment::validate_model(actor).map_err(err)?;
        let (outcome, steps) = self.rollout(Some(actor), behavior, None)?;
        let episode = OpeningEpisode {
            episode_id: format!("{}-actor-{update}", self.key),
            pair_key: self.key.clone(),
            side: 0,
            horizon_ticks: HORIZON_SECONDS * POLICY_TICKS_PER_SECOND,
            decision_interval_ticks: self.decision_seconds * POLICY_TICKS_PER_SECOND,
            actor_update_index: update,
            feature_schema: investment::INVESTMENT_SCHEMA.into(),
            action_names: investment::ACTION_NAMES.map(str::to_owned).into(),
            reward_contract: self.reward_contract.clone(),
            reward: Some(outcome.score),
            rejected_orders: 0,
            unresolved_jobs: 0,
            steps,
        };
        Ok((episode, outcome))
    }

    pub fn reference(&self) -> Result<(PairedReference, SandboxOutcome), String> {
        let (outcome, _) = self.rollout(None, PolicyBehavior::Teacher, None)?;
        let reference = PairedReference {
            pair_key: self.key.clone(),
            side: 0,
            horizon_ticks: HORIZON_SECONDS * POLICY_TICKS_PER_SECOND,
            decision_interval_ticks: self.decision_seconds * POLICY_TICKS_PER_SECOND,
            reward_contract: self.reward_contract.clone(),
            reward: Some(outcome.score),
            rejected_orders: 0,
            unresolved_jobs: 0,
        };
        Ok((reference, outcome))
    }

    /// Native-shaped observations from the same sampled scenario and greedy actor.
    pub fn trace_observations(
        &self,
        actor: &DensePolicy,
    ) -> Result<(Vec<InvestmentDecision>, SandboxOutcome), String> {
        investment::validate_model(actor).map_err(err)?;
        let mut observations = Vec::new();
        let (outcome, _) =
            self.rollout(Some(actor), PolicyBehavior::Greedy, Some(&mut observations))?;
        Ok((observations, outcome))
    }

    fn rollout(
        &self,
        actor: Option<&DensePolicy>,
        behavior: PolicyBehavior,
        mut observations: Option<&mut Vec<InvestmentDecision>>,
    ) -> Result<(SandboxOutcome, Vec<OpeningStep>), String> {
        let mut state = Economy::new(self);
        let mut temporal = TemporalOpening::new(1).map_err(err)?;
        let mut steps = Vec::with_capacity(actor.map_or(0, |_| {
            HORIZON_SECONDS.div_ceil(self.decision_seconds) as usize
        }));
        let mut rng = InvestmentRng::new(self.policy_seed);
        for second in 0..HORIZON_SECONDS {
            state.observe(self, second);
            temporal
                .observe(
                    Tick(second),
                    state.generated,
                    state.overflow,
                    state.combat(),
                )
                .map_err(err)?;
            let income = state.income(self);
            state.schedule_factory(self, second, income)?;
            if second.is_multiple_of(self.decision_seconds) {
                let poll = state.investment_poll(self, second, income)?;
                let action = if let Some(actor) = actor {
                    let decision = investment::decide(actor, &poll.context, behavior, &mut rng)
                        .map_err(err)?;
                    let action = decision.action;
                    if let Some(observations) = observations.as_deref_mut() {
                        observations.push(decision);
                    } else {
                        let behavior = match decision.behavior {
                            PolicyBehavior::Sampled => DecisionBehavior::Sampled,
                            PolicyBehavior::Greedy => DecisionBehavior::Greedy,
                            PolicyBehavior::Teacher => DecisionBehavior::Teacher,
                        };
                        steps.push(OpeningStep {
                            side: decision.side,
                            tick: decision.tick.0,
                            inputs: decision.inputs,
                            mask: decision.mask,
                            action,
                            log_probability: decision.log_probability,
                            behavior,
                        });
                    }
                    action
                } else {
                    investment::baseline_action(&poll.context).map_err(err)?
                };
                state.invest(self, second, action, &poll)?;
            }
            state.advance(self, second, income);
        }
        temporal
            .observe(
                Tick(HORIZON_SECONDS),
                state.generated,
                state.overflow,
                state.combat(),
            )
            .map_err(err)?;
        let outcome = state.finish(self, temporal.result())?;
        Ok((outcome, steps))
    }
}

#[derive(Clone, Copy)]
struct Job {
    product: Product,
    remaining: f64,
}

impl Job {
    fn new(product: Product) -> Self {
        Self {
            product,
            remaining: 1.0,
        }
    }

    fn desired(&self) -> f64 {
        (1.0 / self.product.seconds).min(self.remaining)
    }

    fn demand(&self) -> ResourceAmount {
        self.product.cost.scale(self.desired())
    }
}

#[derive(Clone, Copy)]
enum Build {
    Mex(usize),
    Solar,
    Wind,
    Llt,
}

impl Build {
    fn project(self, scenario: &SandboxScenario) -> Project {
        scenario.projects[match self {
            Self::Mex(_) => 0,
            Self::Solar => 1,
            Self::Wind => 2,
            Self::Llt => 3,
        }]
    }

    fn product(self, scenario: &SandboxScenario, builder: usize) -> Product {
        let mut product = self.project(scenario).product;
        if builder == 1 {
            product.seconds *= scenario.constructor_work_scale;
        }
        product
    }
}

struct Construction {
    build: Build,
    arrive: u64,
    job: Job,
}

struct FactoryJob {
    deadline: u64,
    job: Job,
    constructor: bool,
}

struct FactoryAssembly {
    ready_at: u64,
    request_deadline: u64,
    product: Product,
}

struct InvestmentPoll {
    context: InvestmentContext,
    mex_index: Option<usize>,
    builder: Option<usize>,
}

struct Economy {
    stocks: ResourceAmount,
    capacity: ResourceAmount,
    generated: ResourceAmount,
    overflow: ResourceAmount,
    reclaimed: ResourceAmount,
    upkeep_spent: ResourceAmount,
    construction_spent: ResourceAmount,
    working: [Option<Construction>; 2],
    active_builders: usize,
    constructor_ordered: bool,
    producing: Option<FactoryJob>,
    assembling: VecDeque<FactoryAssembly>,
    pending: VecDeque<Demand>,
    next_request: usize,
    wind_index: usize,
    mex: [bool; 6],
    solar: u32,
    wind: u32,
    llt: u32,
    factory: bool,
    mobile: Vec<Product>,
    pressure: u32,
    pressure_near_assets: u32,
    commander_health: f64,
    stalls: u64,
    deliveries: usize,
    canceled: u32,
    refused: u32,
    actions: [u32; investment::ACTION_COUNT],
}

impl Economy {
    fn new(scenario: &SandboxScenario) -> Self {
        Self {
            stocks: scenario.stocks,
            capacity: scenario.capacity,
            generated: ResourceAmount::default(),
            overflow: ResourceAmount::default(),
            reclaimed: ResourceAmount::default(),
            upkeep_spent: ResourceAmount::default(),
            construction_spent: ResourceAmount::default(),
            working: [None, None],
            active_builders: 1,
            constructor_ordered: false,
            producing: None,
            assembling: VecDeque::new(),
            pending: VecDeque::new(),
            next_request: 0,
            wind_index: 0,
            mex: [false; 6],
            solar: 0,
            wind: 0,
            llt: 0,
            factory: true,
            mobile: Vec::new(),
            pressure: 0,
            pressure_near_assets: 0,
            commander_health: 1.0,
            stalls: 0,
            deliveries: 0,
            canceled: 0,
            refused: 0,
            actions: [0; investment::ACTION_COUNT],
        }
    }

    fn observe(&mut self, scenario: &SandboxScenario, second: u64) {
        while scenario
            .wind
            .get(self.wind_index + 1)
            .is_some_and(|wind| wind.0 <= second)
        {
            self.wind_index += 1;
        }
        for (time, reclaim) in &scenario.reclaim {
            if *time == second {
                self.reclaimed = self.reclaimed.plus(*reclaim);
                self.stocks = self.stocks.plus(*reclaim);
            }
        }
        self.pressure = 0;
        self.pressure_near_assets = 0;
        for raid in &scenario.raids {
            let strike = raid.sighted + 14;
            if (raid.sighted..strike).contains(&second) {
                self.pressure += 1;
                if scenario.offer_calibration.uses_asset_pressure() {
                    let near_asset = if raid.factory_target {
                        self.factory
                    } else {
                        self.mex
                            .iter()
                            .zip(&scenario.nodes)
                            .any(|(&built, node)| built && node.exposed)
                    };
                    self.pressure_near_assets += u32::from(near_asset);
                }
            }
            if strike != second {
                continue;
            }
            let defense = f64::from(self.llt) * 26.0 + self.combat().nominal_dps * 0.65;
            if defense < raid.strength {
                self.commander_health = (self.commander_health - 0.18).max(0.2);
                if raid.factory_target && self.factory {
                    self.factory = false;
                    self.canceled += u32::from(self.producing.take().is_some());
                } else {
                    self.mobile.pop();
                    if let Some(index) = (0..self.mex.len())
                        .rev()
                        .find(|&i| self.mex[i] && scenario.nodes[i].exposed)
                    {
                        self.mex[index] = false;
                        self.capacity = self
                            .capacity
                            .minus(Build::Mex(index).project(scenario).storage);
                    }
                }
            }
        }
    }

    fn combat(&self) -> CombatAvailability {
        self.mobile
            .iter()
            .fold(CombatAvailability::default(), |mut total, unit| {
                total.nominal_dps += unit.dps;
                total.remaining_hp += unit.hp;
                total
            })
    }

    fn income(&self, scenario: &SandboxScenario) -> ResourceAmount {
        let extract = self
            .mex
            .iter()
            .zip(&scenario.nodes)
            .filter_map(|(built, node)| built.then_some(node.yield_per_second))
            .sum::<f64>();
        scenario.base_income.plus(ResourceAmount::new(
            extract,
            f64::from(self.solar) * scenario.projects[1].power
                + f64::from(self.wind)
                    * scenario.projects[2].power
                    * scenario.wind[self.wind_index].1,
        ))
    }

    fn upkeep(&self) -> ResourceAmount {
        ResourceAmount::new(
            0.0,
            self.mex.iter().filter(|built| **built).count() as f64 * 3.0,
        )
    }

    fn cash_flow(&self, second: u64, income: ResourceAmount) -> CashFlow {
        let construction = self
            .working
            .iter()
            .flatten()
            .filter(|work| work.arrive <= second)
            .fold(ResourceAmount::default(), |sum, work| {
                sum.plus(work.job.demand())
            });
        let factory = self
            .producing
            .as_ref()
            .map_or(ResourceAmount::default(), |work| work.job.demand());
        CashFlow {
            stocks: self.stocks,
            income_per_second: income,
            upkeep_per_second: self.upkeep(),
            committed_per_second: construction.plus(factory),
        }
    }

    fn authorization(&self, scenario: &SandboxScenario) -> ResourceAmount {
        let reserved = |job: Job| job.product.cost.scale(job.remaining);
        let construction = self
            .working
            .iter()
            .flatten()
            .fold(ResourceAmount::default(), |sum, work| {
                sum.plus(reserved(work.job))
            });
        let factory = self
            .producing
            .as_ref()
            .map_or(ResourceAmount::default(), |work| reserved(work.job));
        scenario
            .authorization
            .minus(self.construction_spent.plus(construction).plus(factory))
    }

    fn schedule_factory(
        &mut self,
        scenario: &SandboxScenario,
        second: u64,
        income: ResourceAmount,
    ) -> Result<(), String> {
        while let Some(request) = scenario
            .requests
            .get(self.next_request)
            .filter(|request| request.due <= second)
        {
            self.next_request += 1;
            if request.product.is_some() && self.factory {
                self.pending.push_back(*request);
            } else {
                self.refused += 1;
            }
        }
        if self
            .producing
            .as_ref()
            .is_some_and(|work| work.deadline <= second)
        {
            self.producing = None;
            self.canceled += 1;
        }
        if !self.factory {
            self.refused += self.pending.len() as u32;
            self.pending.clear();
            return Ok(());
        }
        let old_len = self.pending.len();
        self.pending.retain(|request| {
            request.product.is_some_and(|product| {
                let release = second + product.seconds.ceil() as u64;
                if scenario.assembly_seconds == 0 {
                    release <= request.deadline
                } else {
                    release + scenario.assembly_seconds < request.deadline
                }
            })
        });
        self.refused += (old_len - self.pending.len()) as u32;
        if self.producing.is_none() {
            let cash = self.cash_flow(second, income);
            let authorization = self.authorization(scenario);
            let constructor = scenario.constructor_product;
            if !self.constructor_ordered
                && scenario
                    .constructor_start_seconds
                    .is_some_and(|due| due <= second)
                && second + constructor.seconds.ceil() as u64 <= HORIZON_SECONDS
            {
                let rate = constructor
                    .cost
                    .scale(1.0 / constructor.seconds.max(FORECAST_SECONDS));
                if authorization.covers(constructor.cost)
                    && cash.can_start(rate, FORECAST_SECONDS).map_err(err)?
                {
                    self.producing = Some(FactoryJob {
                        deadline: HORIZON_SECONDS,
                        job: Job::new(constructor),
                        constructor: true,
                    });
                    self.constructor_ordered = true;
                    return Ok(());
                }
            }
            let mut ready = None;
            for (index, request) in self.pending.iter().enumerate() {
                let product = request
                    .product
                    .expect("pending demand has a buildable product");
                let rate = product
                    .cost
                    .scale(1.0 / product.seconds.max(FORECAST_SECONDS));
                if authorization.covers(product.cost)
                    && cash.can_start(rate, FORECAST_SECONDS).map_err(err)?
                    && ready.is_none_or(|(_, deadline)| request.deadline < deadline)
                {
                    ready = Some((index, request.deadline));
                }
            }
            if let Some((index, _)) = ready {
                let request = self.pending.remove(index).expect("valid pending index");
                self.producing = request.product.map(|product| FactoryJob {
                    deadline: request.deadline,
                    job: Job::new(product),
                    constructor: false,
                });
            }
        }
        Ok(())
    }

    fn investment_poll(
        &self,
        scenario: &SandboxScenario,
        second: u64,
        income: ResourceAmount,
    ) -> Result<InvestmentPoll, String> {
        let cash = self.cash_flow(second, income);
        let wind = scenario.wind[self.wind_index].1;
        let builders = &self.working[..self.active_builders];
        let builder = builders.iter().position(Option::is_none);
        let mut ctx = InvestmentContext {
            side: 0,
            tick: Tick(second * POLICY_TICKS_PER_SECOND),
            horizon_ticks: HORIZON_SECONDS * POLICY_TICKS_PER_SECOND,
            stocks: cash.stocks,
            capacity: self.capacity,
            income,
            upkeep: cash.upkeep_per_second,
            committed: cash.committed_per_second,
            remaining_authorization: self.authorization(scenario),
            expected_wind: wind,
            wind_allowed: wind >= 6.0,
            active_builders: self.active_builders as u32,
            idle_builders: builders.iter().filter(|slot| slot.is_none()).count() as u32,
            mex_count: self.mex.iter().filter(|built| **built).count() as u32,
            power_count: self.solar + self.wind,
            llt_count: self.llt,
            factory_count: u32::from(self.factory),
            combat_units: self.mobile.len() as u32,
            current_contacts: self.pressure,
            contacts_near_assets: if scenario.offer_calibration.uses_asset_pressure() {
                self.pressure_near_assets
            } else {
                self.pressure
            },
            commander_health_fraction: self.commander_health,
            offers: Vec::new(),
        };
        let Some(builder) = builder else {
            return Ok(InvestmentPoll {
                context: ctx,
                mex_index: None,
                builder: None,
            });
        };
        let power = if ctx.wind_allowed {
            Build::Wind
        } else {
            Build::Solar
        };
        let escort = f64::from(self.llt) * 26.0 + self.combat().nominal_dps;
        let mut offers = Vec::with_capacity(8);
        let mut add = |class, build: Build, output: f64, travel: u64, site_status| {
            let product = build.product(scenario, builder);
            if !ctx.remaining_authorization.covers(product.cost)
                || second + travel + product.seconds.ceil() as u64 + 15 > HORIZON_SECONDS
            {
                return Ok::<_, String>(false);
            }
            let rate = product
                .cost
                .scale(1.0 / product.seconds.max(FORECAST_SECONDS));
            if !cash.can_start(rate, FORECAST_SECONDS).map_err(err)? {
                return Ok(false);
            }
            let expected_return = if scenario.offer_calibration.uses_productive_return(class) {
                let productive_seconds =
                    (HORIZON_SECONDS - second - travel) as f64 - product.seconds;
                output * productive_seconds / product.cost.metal.max(1.0)
            } else {
                output
            };
            offers.push(LegalInvestmentOffer {
                class,
                source_cost: product.cost,
                expected_return,
                travel_seconds: travel as f64,
                escort_value: escort,
                site_status,
            });
            Ok(true)
        };
        let power_return =
            power.project(scenario).power * if ctx.wind_allowed { wind } else { 1.0 };
        let power_needed = scenario.power_buffer_seconds.is_none_or(|seconds| {
            let net =
                income.energy - cash.upkeep_per_second.energy - cash.committed_per_second.energy;
            net < 0.0 && cash.stocks.energy < -net * seconds
        });
        let construction = || self.working.iter().flatten().map(|work| work.build);
        let pending_power = construction()
            .filter(|build| matches!(build, Build::Solar | Build::Wind))
            .count() as u32;
        let pending_turrets = construction()
            .filter(|build| matches!(build, Build::Llt))
            .count() as u32;
        let quote_power = power_needed && ctx.power_count + pending_power < 6;
        let urgent_power = scenario.power_buffer_seconds.is_some()
            || cash.stocks.energy < 120.0
            || income.energy < 17.0;
        if quote_power && urgent_power {
            add(
                InvestmentClass::Power,
                power,
                power_return,
                2,
                InvestmentSiteStatus::HomeClear,
            )?;
        }
        if ctx.contacts_near_assets > 0 && self.llt + pending_turrets < 3 {
            let output = if scenario.offer_calibration.uses_asset_pressure() {
                1.0
            } else {
                26.0
            };
            add(
                InvestmentClass::Llt,
                Build::Llt,
                output,
                1,
                InvestmentSiteStatus::HomeClear,
            )?;
        }
        let mut mex_index = None;
        for (index, node) in scenario.nodes.iter().enumerate() {
            let reserved =
                construction().any(|build| matches!(build, Build::Mex(site) if site == index));
            if !self.mex[index]
                && !reserved
                && (!node.exposed || self.pressure == 0 || escort >= 20.0)
            {
                let status = if node.exposed && escort >= 20.0 {
                    InvestmentSiteStatus::EscortedClear
                } else {
                    InvestmentSiteStatus::HomeClear
                };
                if add(
                    InvestmentClass::Mex,
                    Build::Mex(index),
                    node.yield_per_second,
                    node.travel,
                    status,
                )? {
                    mex_index.get_or_insert(index);
                }
            }
        }
        if quote_power && !urgent_power {
            add(
                InvestmentClass::Power,
                power,
                power_return,
                2,
                InvestmentSiteStatus::HomeClear,
            )?;
        }
        if !scenario.offer_calibration.uses_asset_pressure()
            && self.pressure == 0
            && self.llt + pending_turrets == 0
        {
            add(
                InvestmentClass::Llt,
                Build::Llt,
                26.0,
                1,
                InvestmentSiteStatus::HomeClear,
            )?;
        }
        ctx.offers = offers;
        Ok(InvestmentPoll {
            context: ctx,
            mex_index,
            builder: Some(builder),
        })
    }

    fn invest(
        &mut self,
        scenario: &SandboxScenario,
        second: u64,
        action: usize,
        poll: &InvestmentPoll,
    ) -> Result<(), String> {
        self.actions[action] += 1;
        let Some(class) = InvestmentClass::from_action(action) else {
            return Ok(());
        };
        let offer = poll.context.best_offer(class).ok_or("masked investment")?;
        let builder = poll.builder.ok_or("no available builder for investment")?;
        let build = match class {
            InvestmentClass::Mex => Build::Mex(poll.mex_index.ok_or("missing legal mex site")?),
            InvestmentClass::Power if poll.context.wind_allowed => Build::Wind,
            InvestmentClass::Power => Build::Solar,
            InvestmentClass::Llt => Build::Llt,
        };
        self.working[builder] = Some(Construction {
            build,
            arrive: second + offer.travel_seconds as u64,
            job: Job::new(build.product(scenario, builder)),
        });
        Ok(())
    }

    fn advance(&mut self, scenario: &SandboxScenario, second: u64, income: ResourceAmount) {
        self.generated = self.generated.plus(income);
        let bank = self.stocks.plus(income);
        let upkeep = self.upkeep();
        let upkeep_paid =
            ResourceAmount::new(bank.metal.min(upkeep.metal), bank.energy.min(upkeep.energy));
        self.upkeep_spent = self.upkeep_spent.plus(upkeep_paid);
        let available = bank.minus(upkeep_paid);
        let cash = self.cash_flow(second, income);
        let wanted = cash.committed_per_second;
        let fraction = |stock: f64, demand: f64| {
            if demand > 0.0 {
                (stock / demand).min(1.0)
            } else {
                1.0
            }
        };
        let metal_fraction = fraction(available.metal, wanted.metal);
        let energy_fraction = fraction(available.energy, wanted.energy);
        self.stalls +=
            u64::from(energy_fraction < 1.0 - 1e-9 || upkeep_paid.energy < upkeep.energy);
        let allocation = metal_fraction.min(energy_fraction);
        let spend = wanted.scale(allocation);
        self.construction_spent = self.construction_spent.plus(spend);
        let unbounded = available.minus(spend);
        self.overflow = self.overflow.plus(unbounded.minus(self.capacity));
        self.stocks = ResourceAmount::new(
            unbounded.metal.min(self.capacity.metal),
            unbounded.energy.min(self.capacity.energy),
        );
        for slot in &mut self.working {
            if let Some(work) = slot.as_mut().filter(|work| work.arrive <= second) {
                work.job.remaining -= work.job.desired() * allocation;
                if work.job.remaining > 1e-9 {
                    continue;
                }
                let build = work.build;
                self.capacity = self.capacity.plus(build.project(scenario).storage);
                match build {
                    Build::Mex(index) => self.mex[index] = true,
                    Build::Solar => self.solar += 1,
                    Build::Wind => self.wind += 1,
                    Build::Llt => self.llt += 1,
                }
                *slot = None;
            }
        }
        if let Some(work) = &mut self.producing {
            work.job.remaining -= work.job.desired() * allocation;
            let can_release = scenario
                .blocked_exit
                .as_ref()
                .is_none_or(|interval| !interval.contains(&(second + 1)));
            if work.job.remaining <= 1e-9 && can_release {
                if work.constructor {
                    self.active_builders = 2;
                } else if scenario.assembly_seconds == 0 {
                    self.mobile.push(work.job.product);
                    self.deliveries += 1;
                } else {
                    self.assembling.push_back(FactoryAssembly {
                        ready_at: second + 1 + scenario.assembly_seconds,
                        request_deadline: work.deadline,
                        product: work.job.product,
                    });
                }
                self.producing = None;
            }
        }
        while self
            .assembling
            .front()
            .is_some_and(|unit| unit.ready_at <= second + 1)
        {
            let unit = self.assembling.pop_front().expect("assembly was due");
            self.mobile.push(unit.product);
            self.deliveries += usize::from(unit.ready_at < unit.request_deadline);
        }
    }

    fn finish(
        mut self,
        scenario: &SandboxScenario,
        temporal: TemporalOpeningResult,
    ) -> Result<SandboxOutcome, String> {
        // The horizon closes all live jobs. Sunk spend remains charged and the
        // unspent remainder leaves the authorization ledger.
        self.canceled += self.working.iter().flatten().count() as u32
            + u32::from(self.producing.take().is_some());
        self.refused += self.pending.len() as u32;
        let spend = self.construction_spent.plus(self.upkeep_spent);
        let input = scenario.stocks.plus(self.generated).plus(self.reclaimed);
        let output = self.stocks.plus(spend).plus(self.overflow);
        let conservation_error =
            ResourceAmount::new(input.metal - output.metal, input.energy - output.energy);
        if !self.stocks.valid()
            || !scenario.authorization.covers(self.construction_spent)
            || conservation_error.metal.abs() > 1e-7
            || conservation_error.energy.abs() > 1e-7
        {
            return Err("sandbox resource or authorization conservation failure".into());
        }
        let score = temporal.score(&SCORE).map_err(err)?.total
            - ENERGY_STALL_WEIGHT * self.stalls as f64 / HORIZON_SECONDS as f64;
        Ok(SandboxOutcome {
            temporal,
            score,
            energy_stall_seconds: self.stalls,
            requests: scenario.requests.len(),
            deliveries: self.deliveries,
            canceled_jobs: self.canceled,
            refused_requests: self.refused,
            actions: self.actions,
            final_stocks: self.stocks,
            spend,
            reclaim: self.reclaimed,
            conservation_error,
        })
    }
}

fn err(error: impl Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paid_constructor_release_enables_overlapping_investments() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
        let mut scenario = SandboxScenarios::load(&root)
            .unwrap()
            .with_constructor_start_seconds(5)
            .unwrap()
            .sample(0, 17)
            .unwrap();
        scenario.requests.clear();
        scenario.blocked_exit = None;
        scenario.stocks = ResourceAmount::new(1000.0, 3000.0);
        scenario.capacity = scenario.stocks;
        let mut state = Economy::new(&scenario);
        let mut temporal = TemporalOpening::new(1).unwrap();
        let mut reserved_site = None;
        for second in 0..80 {
            temporal
                .observe(
                    Tick(second),
                    state.generated,
                    state.overflow,
                    state.combat(),
                )
                .unwrap();
            let income = state.income(&scenario);
            state.schedule_factory(&scenario, second, income).unwrap();
            let poll = state.investment_poll(&scenario, second, income).unwrap();
            match second {
                5 => assert_eq!(poll.context.active_builders, 1),
                23 => state
                    .invest(&scenario, second, investment::ACTION_LLT, &poll)
                    .unwrap(),
                27 => assert_eq!(poll.context.idle_builders, 0),
                28 => {
                    assert_eq!(
                        (poll.context.active_builders, poll.context.idle_builders),
                        (2, 1)
                    );
                    assert!(state.construction_spent.metal >= 110.0);
                    assert!(state.construction_spent.energy >= 1600.0);
                    reserved_site = poll.mex_index;
                    assert!(reserved_site.is_some());
                    state
                        .invest(&scenario, second, investment::ACTION_MEX, &poll)
                        .unwrap();
                }
                29 => assert_eq!(poll.context.idle_builders, 0),
                33 => {
                    assert_eq!(poll.context.idle_builders, 1);
                    assert_ne!(poll.mex_index, reserved_site);
                }
                _ => {}
            }
            state.advance(&scenario, second, income);
        }
        assert_eq!(state.llt, 1);
        assert_eq!(state.mex.iter().filter(|&&built| built).count(), 1);
        assert_eq!(state.deliveries, 0);
        let outcome = state.finish(&scenario, temporal.result()).unwrap();
        assert_eq!(outcome.canceled_jobs, 0);
    }

    #[test]
    fn native_power_buffer_counts_existing_spend_and_requires_a_shortfall() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
        let mut scenario = SandboxScenarios::load(&root)
            .unwrap()
            .with_power_buffer_seconds(15.0)
            .unwrap()
            .sample(0, 17)
            .unwrap();
        scenario.wind = vec![(0, 10.0)];
        let mut state = Economy::new(&scenario);
        state.stocks = ResourceAmount::new(1000.0, 1400.0);
        let income = ResourceAmount::new(20.0, 100.0);
        let has_power = |state: &Economy| {
            state
                .investment_poll(&scenario, 30, income)
                .unwrap()
                .context
                .best_offer(InvestmentClass::Power)
                .is_some()
        };
        assert!(!has_power(&state));
        state.producing = Some(FactoryJob {
            deadline: 300,
            constructor: false,
            job: Job::new(Product {
                cost: ResourceAmount::new(60.0, 2400.0),
                seconds: 12.0,
                dps: 0.0,
                hp: 0.0,
            }),
        });
        assert!(has_power(&state));
        state.stocks.energy = 1500.0;
        assert!(!has_power(&state));
    }
}
