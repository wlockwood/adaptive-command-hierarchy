//! Opening investment-class policy core, schema `ach-opening-investment-v1`.
//!
//! The head chooses the class of the next rolling-economy commitment:
//! `{defer, mex, power, llt}`. Everything here is pure, simulator independent
//! and actor legal: the caller supplies only offers that already survived the
//! baseline ranking, per-class quota and factory-egress checks, in baseline
//! order. Site, builder and facing within a class stay the host's choice, and
//! every downstream safety gate is untouched. Reuses the generic [`DensePolicy`]
//! and [`PolicyBehavior`]; it does not change the platoon model or schema.
use crate::{
    CoreError, JobId, ResourceAmount, Tick, platoon_policy::PolicyBehavior, policy::DensePolicy,
};
use serde::{Deserialize, Serialize};

pub const INVESTMENT_SCHEMA: &str = "ach-opening-investment-v1";
pub const ACTION_DEFER: usize = 0;
pub const ACTION_MEX: usize = 1;
pub const ACTION_POWER: usize = 2;
pub const ACTION_LLT: usize = 3;
pub const ACTION_COUNT: usize = 4;
pub const ACTION_NAMES: [&str; ACTION_COUNT] = ["defer", "mex", "power", "llt"];
/// Default identity logit margin: a greedy winner, a negligible sampled tail.
pub const IDENTITY_MARGIN: f32 = 16.0;
/// Upper bound accepted for caller-supplied margins.
pub const MAX_MARGIN: f32 = 64.0;
pub const FEATURE_COUNT: usize = 51;
/// Stable, ordered input names. Globals, baseline one-hot, then per class
/// (mex, power, llt) the best legal offer of that class in baseline order.
pub const INPUT_NAMES: [&str; FEATURE_COUNT] = [
    "tick_fraction",
    "metal_stock_fraction",
    "energy_stock_fraction",
    "metal_income_scale",
    "energy_income_scale",
    "metal_net_income_signed",
    "energy_net_income_signed",
    "metal_committed_scale",
    "energy_committed_scale",
    "metal_authorization_scale",
    "energy_authorization_scale",
    "expected_wind_scale",
    "wind_allowed",
    "active_builders_scale",
    "idle_builders_scale",
    "mex_count_scale",
    "power_count_scale",
    "llt_count_scale",
    "factory_count_scale",
    "combat_units_scale",
    "current_contacts_scale",
    "contacts_near_assets_scale",
    "commander_health_fraction",
    "baseline_defer",
    "baseline_mex",
    "baseline_power",
    "baseline_llt",
    "mex_available",
    "mex_expected_return_scale",
    "mex_source_metal_scale",
    "mex_source_energy_scale",
    "mex_travel_scale",
    "mex_escort_value_scale",
    "mex_site_risk",
    "mex_offer_count_scale",
    "power_available",
    "power_expected_return_scale",
    "power_source_metal_scale",
    "power_source_energy_scale",
    "power_travel_scale",
    "power_escort_value_scale",
    "power_site_risk",
    "power_offer_count_scale",
    "llt_available",
    "llt_expected_return_scale",
    "llt_source_metal_scale",
    "llt_source_energy_scale",
    "llt_travel_scale",
    "llt_escort_value_scale",
    "llt_site_risk",
    "llt_offer_count_scale",
];
const GLOBAL_COUNT: usize = 23;
const BASELINE_OFFSET: usize = GLOBAL_COUNT;
const CLASS_OFFSET: usize = BASELINE_OFFSET + ACTION_COUNT;
const CLASS_WIDTH: usize = 8;

/// Investment class of a legal offer (`armmex`; `armwin`/`armsolar`; `armllt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvestmentClass {
    Mex,
    Power,
    Llt,
}
impl InvestmentClass {
    pub const ALL: [Self; 3] = [Self::Mex, Self::Power, Self::Llt];
    pub const fn action(self) -> usize {
        match self {
            Self::Mex => ACTION_MEX,
            Self::Power => ACTION_POWER,
            Self::Llt => ACTION_LLT,
        }
    }
    pub const fn from_action(action: usize) -> Option<Self> {
        match action {
            ACTION_MEX => Some(Self::Mex),
            ACTION_POWER => Some(Self::Power),
            ACTION_LLT => Some(Self::Llt),
            _ => None,
        }
    }
    pub fn from_definition(definition: &str) -> Option<Self> {
        match definition {
            "armmex" => Some(Self::Mex),
            "armwin" | "armsolar" => Some(Self::Power),
            "armllt" => Some(Self::Llt),
            _ => None,
        }
    }
}

/// The only site statuses the baseline ranking can emit as offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvestmentSiteStatus {
    HomeClear,
    EscortedClear,
    NeedsEscort,
    NeedsReposition,
}
impl InvestmentSiteStatus {
    pub const fn risk_ordinal(self) -> u8 {
        match self {
            Self::HomeClear => 0,
            Self::EscortedClear => 1,
            Self::NeedsEscort => 2,
            Self::NeedsReposition => 3,
        }
    }
}

/// One offer that is already legal for the baseline scheduler. `escort_value`
/// and `travel_seconds` come from the public site assessment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegalInvestmentOffer {
    pub class: InvestmentClass,
    pub source_cost: ResourceAmount,
    pub expected_return: f64,
    pub travel_seconds: f64,
    pub escort_value: f64,
    pub site_status: InvestmentSiteStatus,
}
impl LegalInvestmentOffer {
    fn validate(&self) -> Result<(), CoreError> {
        let ok = self.source_cost.valid()
            && [self.expected_return, self.travel_seconds, self.escort_value]
                .iter()
                .all(|x| x.is_finite() && *x >= 0.0);
        ok.then_some(()).ok_or(CoreError::InvalidInput)
    }
}

/// Actor-legal decision context. No referee, enemy stock or hidden occupancy
/// field exists; `deny_unknown_fields` keeps it that way over serde.
/// `offers` are in baseline attempt order (first entry is what the baseline
/// scheduler would start). Counts are own units; contacts are disclosed ones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvestmentContext {
    pub side: u8,
    pub tick: Tick,
    pub horizon_ticks: u64,
    pub stocks: ResourceAmount,
    pub capacity: ResourceAmount,
    pub income: ResourceAmount,
    pub upkeep: ResourceAmount,
    pub committed: ResourceAmount,
    pub remaining_authorization: ResourceAmount,
    pub expected_wind: f64,
    pub wind_allowed: bool,
    pub active_builders: u32,
    pub idle_builders: u32,
    pub mex_count: u32,
    pub power_count: u32,
    pub llt_count: u32,
    pub factory_count: u32,
    pub combat_units: u32,
    pub current_contacts: u32,
    pub contacts_near_assets: u32,
    pub commander_health_fraction: f64,
    pub offers: Vec<LegalInvestmentOffer>,
}
impl InvestmentContext {
    pub fn validate(&self) -> Result<(), CoreError> {
        let resources = [
            self.stocks,
            self.capacity,
            self.income,
            self.upkeep,
            self.committed,
            self.remaining_authorization,
        ];
        let ok = self.horizon_ticks > 0
            && resources.iter().all(|r| r.valid())
            && self.expected_wind.is_finite()
            && self.expected_wind >= 0.0
            && self.commander_health_fraction.is_finite()
            && (0.0..=1.0).contains(&self.commander_health_fraction)
            && self.idle_builders <= self.active_builders
            && self.contacts_near_assets <= self.current_contacts;
        if !ok {
            return Err(CoreError::InvalidInput);
        }
        self.offers
            .iter()
            .try_for_each(LegalInvestmentOffer::validate)
    }
    /// First offer of `class` in baseline order, or `None`.
    pub fn best_offer(&self, class: InvestmentClass) -> Option<&LegalInvestmentOffer> {
        self.offers.iter().find(|o| o.class == class)
    }
    pub fn offer_count(&self, class: InvestmentClass) -> usize {
        self.offers.iter().filter(|o| o.class == class).count()
    }
}

fn sat(x: f64, scale: f64) -> f32 {
    (x / (x + scale)) as f32
}
fn fraction(x: f64, whole: f64) -> f32 {
    if whole > 0.0 {
        (x / whole).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}
fn count(x: u32, scale: f64) -> f32 {
    sat(f64::from(x), scale)
}

/// Finite features in `[-1, 1]` for a validated context, ordered as
/// [`INPUT_NAMES`]. Fixed saturating scales are conventions, not tuned values.
pub fn investment_features(ctx: &InvestmentContext) -> Result<[f32; FEATURE_COUNT], CoreError> {
    ctx.validate()?;
    let mut f = Vec::with_capacity(FEATURE_COUNT);
    f.push(fraction(ctx.tick.0 as f64, ctx.horizon_ticks as f64));
    f.push(fraction(ctx.stocks.metal, ctx.capacity.metal));
    f.push(fraction(ctx.stocks.energy, ctx.capacity.energy));
    f.push(sat(ctx.income.metal, 20.0));
    f.push(sat(ctx.income.energy, 200.0));
    f.push(((ctx.income.metal - ctx.upkeep.metal) / 20.0).tanh() as f32);
    f.push(((ctx.income.energy - ctx.upkeep.energy) / 200.0).tanh() as f32);
    f.push(sat(ctx.committed.metal, 200.0));
    f.push(sat(ctx.committed.energy, 2000.0));
    f.push(sat(ctx.remaining_authorization.metal, 1000.0));
    f.push(sat(ctx.remaining_authorization.energy, 10000.0));
    f.push(sat(ctx.expected_wind, 10.0));
    f.push(f32::from(u8::from(ctx.wind_allowed)));
    f.push(count(ctx.active_builders, 4.0));
    f.push(count(ctx.idle_builders, 4.0));
    f.push(count(ctx.mex_count, 8.0));
    f.push(count(ctx.power_count, 8.0));
    f.push(count(ctx.llt_count, 8.0));
    f.push(count(ctx.factory_count, 2.0));
    f.push(count(ctx.combat_units, 8.0));
    f.push(count(ctx.current_contacts, 8.0));
    f.push(count(ctx.contacts_near_assets, 8.0));
    f.push(ctx.commander_health_fraction as f32);
    debug_assert_eq!(f.len(), GLOBAL_COUNT);
    let baseline = baseline_action(ctx)?;
    f.extend((0..ACTION_COUNT).map(|a| f32::from(u8::from(a == baseline))));
    for class in InvestmentClass::ALL {
        match ctx.best_offer(class) {
            Some(o) => f.extend([
                1.0,
                sat(o.expected_return, 1.0),
                sat(o.source_cost.metal, 200.0),
                sat(o.source_cost.energy, 2000.0),
                sat(o.travel_seconds, 30.0),
                sat(o.escort_value, 100.0),
                f32::from(o.site_status.risk_ordinal()) / 3.0,
                count(ctx.offer_count(class) as u32, 4.0),
            ]),
            None => f.extend([0.0; CLASS_WIDTH]),
        }
    }
    debug_assert_eq!(f.len(), CLASS_OFFSET + 3 * CLASS_WIDTH);
    let out: [f32; FEATURE_COUNT] = f.try_into().map_err(|_| CoreError::InvalidInput)?;
    if out.iter().any(|x| !x.is_finite() || x.abs() > 1.0) {
        return Err(CoreError::InvalidInput);
    }
    Ok(out)
}

/// `defer` is always legal; a class is legal exactly when the root supplied at
/// least one legal offer of that class.
pub fn investment_mask(ctx: &InvestmentContext) -> Result<[bool; ACTION_COUNT], CoreError> {
    ctx.validate()?;
    let mut mask = [true, false, false, false];
    for offer in &ctx.offers {
        mask[offer.class.action()] = true;
    }
    Ok(mask)
}

/// Teacher action: the class of the actual first baseline legal offer (no
/// assumption about priority ordering), or `defer` when there is none.
pub fn baseline_action(ctx: &InvestmentContext) -> Result<usize, CoreError> {
    ctx.validate()?;
    Ok(ctx
        .offers
        .first()
        .map_or(ACTION_DEFER, |o| o.class.action()))
}

fn names_match(actual: &[String], expected: &[&str]) -> bool {
    actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, e)| a == e)
}

/// Refuses any model whose schema, input names or action names differ from
/// this head (including every platoon model) or whose parameters are invalid.
pub fn validate_model(model: &DensePolicy) -> Result<(), CoreError> {
    if model.feature_schema != INVESTMENT_SCHEMA
        || !names_match(&model.input_names, &INPUT_NAMES)
        || !names_match(&model.action_names, &ACTION_NAMES)
    {
        return Err(CoreError::UnsupportedSchema);
    }
    model.validate()
}

/// Opening forward pass in f64, matching the learner's accumulation order,
/// hidden tanh and output arithmetic. Parameters and input features remain f32.
/// The generic DensePolicy forward pass retains its existing f32 behavior.
pub fn model_logits_f64(model: &DensePolicy, inputs: &[f32]) -> Result<Vec<f64>, CoreError> {
    validate_model(model)?;
    if inputs.len() != model.input_names.len() || inputs.iter().any(|x| !x.is_finite()) {
        return Err(CoreError::InvalidInput);
    }
    let mut offset = 0;
    let mut hidden_values = Vec::with_capacity(model.hidden);
    for _ in 0..model.hidden {
        let mut activation = f64::from(model.parameters[offset]);
        offset += 1;
        for input in inputs {
            activation += f64::from(model.parameters[offset]) * f64::from(*input);
            offset += 1;
        }
        let value = activation.tanh();
        if !value.is_finite() {
            return Err(CoreError::InvalidInput);
        }
        hidden_values.push(value);
    }
    let sources: Vec<f64> = if model.hidden == 0 {
        inputs.iter().map(|x| f64::from(*x)).collect()
    } else {
        hidden_values
    };
    let mut logits = Vec::with_capacity(model.action_names.len());
    for _ in &model.action_names {
        let mut value = f64::from(model.parameters[offset]);
        offset += 1;
        for source in &sources {
            value += f64::from(model.parameters[offset]) * source;
            offset += 1;
        }
        if !value.is_finite() {
            return Err(CoreError::InvalidInput);
        }
        logits.push(value);
    }
    Ok(logits)
}

/// All-zero model with the investment schema (uniform over legal classes).
pub fn zeroed_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        INVESTMENT_SCHEMA,
        INPUT_NAMES.iter().map(|n| (*n).to_owned()).collect(),
        ACTION_NAMES.iter().map(|n| (*n).to_owned()).collect(),
        hidden,
    )
}

/// Identity model: logit(a) = margin * baseline_a input. Reproduces the
/// baseline class greedily on arbitrary offer ordering because the baseline
/// choice is an explicit input. A fixed-bias model cannot do this.
pub fn identity_model_with_margin(margin: f32) -> Result<DensePolicy, CoreError> {
    if !margin.is_finite() || !(0.0..=MAX_MARGIN).contains(&margin) {
        return Err(CoreError::InvalidInput);
    }
    let mut model = zeroed_model(0)?;
    let row = FEATURE_COUNT + 1;
    for action in 0..ACTION_COUNT {
        model.parameters[action * row + 1 + BASELINE_OFFSET + action] = margin;
    }
    model.validate()?;
    Ok(model)
}
pub fn identity_model() -> Result<DensePolicy, CoreError> {
    identity_model_with_margin(IDENTITY_MARGIN)
}

/// Separate artifact, not an identity claim: greedy fixed class priority
/// power > llt > mex > defer through output biases only. It matches the
/// baseline only when the baseline order agrees with that priority.
pub fn fixed_priority_model() -> Result<DensePolicy, CoreError> {
    let mut model = zeroed_model(0)?;
    let row = FEATURE_COUNT + 1;
    for (action, bias) in [(ACTION_MEX, 1.0), (ACTION_LLT, 2.0), (ACTION_POWER, 3.0)] {
        model.parameters[action * row] = bias;
    }
    model.validate()?;
    Ok(model)
}

/// Actor-side sampling stream (SplitMix64, same step as the platoon sampler).
/// Never the engine RNG. Serializable so a rollout can resume exactly.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvestmentRng {
    state: u64,
}
impl InvestmentRng {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }
    /// Independent per-side stream from one run seed.
    pub const fn for_side(seed: u64, side: u8) -> Self {
        Self {
            state: seed.wrapping_add((side as u64 + 1).wrapping_mul(0xd1b5_4a32_d192_ed03)),
        }
    }
    pub const fn state(&self) -> u64 {
        self.state
    }
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Uniform in `[0, 1)` with 53 bits.
    pub fn next_unit(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
    }
}

fn check_mask(mask: &[bool; ACTION_COUNT]) -> Result<(), CoreError> {
    mask[ACTION_DEFER]
        .then_some(())
        .ok_or(CoreError::InvalidInput)
}

/// Exact masked log-softmax in f64; masked entries are `-inf`. The logits must
/// be four finite values and `defer` must be legal.
pub fn masked_log_probabilities(
    logits: &[f32],
    mask: &[bool; ACTION_COUNT],
) -> Result<[f64; ACTION_COUNT], CoreError> {
    masked_log_probabilities_f64(
        &logits.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(),
        mask,
    )
}

/// Precision-preserving masked log-softmax for opening model decisions.
pub fn masked_log_probabilities_f64(
    logits: &[f64],
    mask: &[bool; ACTION_COUNT],
) -> Result<[f64; ACTION_COUNT], CoreError> {
    check_mask(mask)?;
    if logits.len() != ACTION_COUNT || logits.iter().any(|x| !x.is_finite()) {
        return Err(CoreError::InvalidInput);
    }
    let max = (0..ACTION_COUNT)
        .filter(|&i| mask[i])
        .map(|i| logits[i])
        .fold(f64::NEG_INFINITY, f64::max);
    let total: f64 = (0..ACTION_COUNT)
        .filter(|&i| mask[i])
        .map(|i| (logits[i] - max).exp())
        .sum();
    let log_total = total.ln();
    let mut out = [f64::NEG_INFINITY; ACTION_COUNT];
    for i in (0..ACTION_COUNT).filter(|&i| mask[i]) {
        out[i] = logits[i] - max - log_total;
    }
    Ok(out)
}

/// Chooses an action and returns `(action, log_probability)` where the log
/// probability is always the exact masked log-softmax of the chosen action
/// under `logits`, whatever the behavior. Forced steps (only `defer` legal)
/// return `(defer, 0.0)` without consuming the RNG. `Teacher` plays
/// `teacher_action`, which must be legal. `Greedy` keeps the first maximum
/// like `DensePolicy::choose`. `Sampled` draws one uniform from `rng`.
pub fn choose_action(
    logits: &[f32],
    mask: &[bool; ACTION_COUNT],
    teacher_action: usize,
    behavior: PolicyBehavior,
    rng: &mut InvestmentRng,
) -> Result<(usize, f32), CoreError> {
    choose_action_f64(
        &logits.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(),
        mask,
        teacher_action,
        behavior,
        rng,
    )
}

fn choose_action_f64(
    logits: &[f64],
    mask: &[bool; ACTION_COUNT],
    teacher_action: usize,
    behavior: PolicyBehavior,
    rng: &mut InvestmentRng,
) -> Result<(usize, f32), CoreError> {
    let logp = masked_log_probabilities_f64(logits, mask)?;
    if teacher_action >= ACTION_COUNT || !mask[teacher_action] {
        return Err(CoreError::InvalidInput);
    }
    let legal = mask.iter().filter(|m| **m).count();
    let action = if legal == 1 {
        ACTION_DEFER
    } else {
        match behavior {
            PolicyBehavior::Teacher => teacher_action,
            PolicyBehavior::Greedy => greedy_action(logits, mask),
            PolicyBehavior::Sampled => {
                let draw = rng.next_unit();
                let mut sum = 0.0;
                let mut last = ACTION_DEFER;
                let mut picked = None;
                for i in (0..ACTION_COUNT).filter(|&i| mask[i]) {
                    last = i;
                    sum += logp[i].exp();
                    if draw < sum {
                        picked = Some(i);
                        break;
                    }
                }
                picked.unwrap_or(last)
            }
        }
    };
    Ok((action, logp[action] as f32))
}

fn greedy_action(logits: &[f64], mask: &[bool; ACTION_COUNT]) -> usize {
    let mut best = ACTION_DEFER;
    for i in 1..ACTION_COUNT {
        if mask[i] && logits[i] > logits[best] {
            best = i;
        }
    }
    best
}

/// Actor decision record. `log_probability` is the exact masked log-probability
/// of `action` under `logits`; it is the PPO old-log-prob only when `behavior`
/// is `Sampled`. `job` is attached by the host after the commitment starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvestmentDecision {
    pub side: u8,
    pub tick: Tick,
    pub inputs: Vec<f32>,
    pub logits: Vec<f64>,
    pub mask: [bool; ACTION_COUNT],
    pub action: usize,
    pub log_probability: f32,
    pub teacher_action: usize,
    pub behavior: PolicyBehavior,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<JobId>,
}
impl InvestmentDecision {
    /// Only `defer` was legal: kept for critic/returns, never an actor sample.
    pub fn forced(&self) -> bool {
        self.mask.iter().filter(|m| **m).count() == 1
    }
    /// Row may contribute to actor gradients (not a forced step).
    pub fn actor_eligible(&self) -> bool {
        !self.forced()
    }
    /// Row is a valid on-policy PPO sample (sampled and not forced).
    pub fn ppo_eligible(&self) -> bool {
        self.behavior == PolicyBehavior::Sampled && self.actor_eligible()
    }
    /// Structural and consistency check for stored/trainer-supplied rows.
    pub fn validate(&self) -> Result<(), CoreError> {
        let bad = Err(CoreError::InvalidInput);
        if self.inputs.len() != FEATURE_COUNT
            || self.inputs.iter().any(|x| !x.is_finite() || x.abs() > 1.0)
            || self.logits.len() != ACTION_COUNT
            || !self.log_probability.is_finite()
            || self.log_probability > 1e-6
        {
            return bad;
        }
        if !self.mask[ACTION_DEFER]
            || self.action >= ACTION_COUNT
            || !self.mask[self.action]
            || self.teacher_action >= ACTION_COUNT
            || !self.mask[self.teacher_action]
        {
            return bad;
        }
        let logp = masked_log_probabilities_f64(&self.logits, &self.mask)?;
        if (f64::from(self.log_probability) - logp[self.action]).abs() > 1e-4 {
            return bad;
        }
        if self.forced() && (self.action != ACTION_DEFER || self.log_probability != 0.0) {
            return bad;
        }
        let consistent = match self.behavior {
            PolicyBehavior::Teacher => self.action == self.teacher_action,
            PolicyBehavior::Greedy => self.action == greedy_action(&self.logits, &self.mask),
            PolicyBehavior::Sampled => true,
        };
        consistent.then_some(()).ok_or(CoreError::InvalidInput)
    }
}

fn record(
    ctx: &InvestmentContext,
    inputs: [f32; FEATURE_COUNT],
    logits: Vec<f64>,
    behavior: PolicyBehavior,
    rng: &mut InvestmentRng,
) -> Result<InvestmentDecision, CoreError> {
    let mask = investment_mask(ctx)?;
    let teacher_action = baseline_action(ctx)?;
    let (action, log_probability) =
        choose_action_f64(&logits, &mask, teacher_action, behavior, rng)?;
    Ok(InvestmentDecision {
        side: ctx.side,
        tick: ctx.tick,
        inputs: inputs.to_vec(),
        logits,
        mask,
        action,
        log_probability,
        teacher_action,
        behavior,
        job: None,
    })
}

/// Full actor step with a model: validate model and context, features, logits,
/// mask, teacher, choice and trace.
pub fn decide(
    model: &DensePolicy,
    ctx: &InvestmentContext,
    behavior: PolicyBehavior,
    rng: &mut InvestmentRng,
) -> Result<InvestmentDecision, CoreError> {
    validate_model(model)?;
    let inputs = investment_features(ctx)?;
    let logits = model_logits_f64(model, &inputs)?;
    record(ctx, inputs, logits, behavior, rng)
}

/// Same as [`decide`] with externally supplied logits (four finite values).
pub fn decide_with_logits(
    ctx: &InvestmentContext,
    logits: &[f32],
    behavior: PolicyBehavior,
    rng: &mut InvestmentRng,
) -> Result<InvestmentDecision, CoreError> {
    let inputs = investment_features(ctx)?;
    record(
        ctx,
        inputs,
        logits.iter().map(|x| f64::from(*x)).collect(),
        behavior,
        rng,
    )
}

/// Model-free exact baseline: `Teacher` behavior over zero logits, so the
/// recorded log-probability is uniform-over-legal and not a model sample.
pub fn baseline_decision(ctx: &InvestmentContext) -> Result<InvestmentDecision, CoreError> {
    decide_with_logits(
        ctx,
        &[0.0; ACTION_COUNT],
        PolicyBehavior::Teacher,
        &mut InvestmentRng::new(0),
    )
}
