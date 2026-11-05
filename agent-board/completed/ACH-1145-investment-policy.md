# ACH-1145 Opening investment policy core

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Four-class core and host binding are delivered. Legal input-only51-feature context, always-legal defer, baseline-order Teacher, separate RNG, official schema validation and stored exact f64 logits are implemented.1155/1157 numerical findings are resolved rather than remaining blockers.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Claude / delegated helper.

Implement NEW crates/ach-core/src/opening_investment.rs and NEW crates/ach-core/tests/opening_investment.rs. Root adds lib.rs export. Build the ach-opening-investment-v1 four-action head {defer,mex,power,llt} over explicit actor-legal context scalars and per-class best legal offers. Reuse generic DensePolicy; do NOT change platoon model/schema. Public API early: schema/action/input constants; InvestmentContext, LegalInvestmentOffer, investment_features, investment_mask, baseline_action, identity_model, choose_action returning action/log_prob, InvestmentDecision trace. Teacher action must be the actual first baseline legal offer, not blindly assume priority ordering; identity/Teacher behavior preserves baseline for arbitrary safe offer ordering. If one fixed-bias identity model cannot reproduce arbitrary ordering, use explicit Teacher mode for exact parity and do not claim impossible equivalence; greedy fixed-priority model is a separate artifact. Mask defer always legal, class available only for legal offers supplied by root. No-action-only rows excluded from actor gradients. Features finite/bounded, stable names, no hidden enemy data; best offer costs/travel/source-return/escort are legal inputs. Deterministic independent sampling RNG, exact masked log_prob, optional supplied logits/model. Tests: teacher parity across generated offer permutations; masks, unavailable classes, schema/model mismatches/nonfinite values, forced steps, deterministic seed, log_probability normalization, no-op. Keep API serde-friendly and usable by1146. Send names/signatures and context field list promptly.


## Coordination

Parent ACH-1136, continuing the already approved Five-Minute-Opening specification and user instruction to delegate aggressively until at least02:00PDT October29. Read design-docs/ACH-Opening-Learning-Boundary.md and ACH-1141-report.md as a proposal; root rules below are authoritative. IDs1143/1144 are already assigned to review/health audit; do not reuse the report's suggested IDs. Source-only/pure tests; NO native Worlds/episodes/optimizer campaign, no pilot training, no git commits. Current overnight training and frozen prepared profile remain untouched. Root owns all module exports, Cargo/shared cache (-j2 existing ach-809 target), host/CLI binding, native finite contract. Python tests can run independently; Rust tests root will run or coordinate an explicit window. Do not edit root/shared/other agent files. Post exact API EARLY so downstream helpers/root can consume it, then independent meaningful tests and handoff. New files must stay small and focused. No weakening legal observations, masks, builder leases, admission/egress, risk fences or resource accounting.


## API (posted early by Claude; module `ach_core::opening_investment`, root adds `pub mod opening_investment;` to ach-core lib.rs)

Source: crates/ach-core/src/opening_investment.rs (implemented; tests being written). All fallible functions return `Result<_, CoreError>` (`InvalidInput` for bad data, `UnsupportedSchema` for model schema/name mismatch). Reuses `DensePolicy` and `platoon_policy::PolicyBehavior {Greedy, Sampled, Teacher}`; no platoon change.

Constants: `INVESTMENT_SCHEMA = "ach-opening-investment-v1"`, `ACTION_DEFER=0, ACTION_MEX=1, ACTION_POWER=2, ACTION_LLT=3, ACTION_COUNT=4`, `ACTION_NAMES = ["defer","mex","power","llt"]`, `FEATURE_COUNT = 51`, `INPUT_NAMES: [&str; 51]` (23 globals, 4 `baseline_{defer,mex,power,llt}` one-hot, then 8 per class mex/power/llt: `*_available, *_expected_return_scale, *_source_metal_scale, *_source_energy_scale, *_travel_scale, *_escort_value_scale, *_site_risk, *_offer_count_scale`), `IDENTITY_MARGIN = 16.0`, `MAX_MARGIN = 64.0`.

Types (all serde, `deny_unknown_fields` on structs):
- `InvestmentClass {Mex, Power, Llt}`: `ALL`, `action()`, `from_action(usize)`, `from_definition("armmex"|"armwin"|"armsolar"|"armllt")`.
- `InvestmentSiteStatus {HomeClear, EscortedClear, NeedsEscort, NeedsReposition}`.
- `LegalInvestmentOffer { class, source_cost: ResourceAmount, expected_return: f64, travel_seconds: f64, escort_value: f64, site_status }` (finite, nonnegative).
- `InvestmentContext { side: u8, tick: Tick, horizon_ticks: u64 (>0), stocks, capacity, income, upkeep, committed, remaining_authorization: ResourceAmount (valid: finite, >=0), expected_wind: f64 (>=0), wind_allowed: bool, active_builders, idle_builders (<= active), mex_count, power_count, llt_count, factory_count, combat_units, current_contacts, contacts_near_assets (<= current_contacts): u32, commander_health_fraction: f64 in [0,1], offers: Vec<LegalInvestmentOffer> }`. `offers` are ONLY offers that passed the baseline ranking, per-class quota and factory-egress check, in baseline attempt order (first entry = what the baseline starts). Methods: `validate()`, `best_offer(class)` (first of class), `offer_count(class)`. No enemy/referee field exists.
- `InvestmentRng` (SplitMix64, serde): `new(seed)`, `for_side(seed, side)`, `state()`, `next_u64()`, `next_unit()`.
- `InvestmentDecision { side, tick, inputs: Vec<f32>, logits: Vec<f32>, mask: [bool;4], action, log_probability: f32, teacher_action, behavior: PolicyBehavior, job: Option<JobId> (omitted when None) }`; `forced()` (only defer legal), `actor_eligible()` (= !forced), `ppo_eligible()` (= Sampled && !forced), `validate()` (shape, finite, mask, legality, log-prob recomputed from logits, forced => defer & 0.0, Teacher==teacher_action, Greedy==first argmax).

Functions:
- `investment_features(&InvestmentContext) -> Result<[f32; 51]>` (finite, within [-1,1]).
- `investment_mask(&InvestmentContext) -> Result<[bool; 4]>` (defer always true; class true iff an offer of that class was supplied).
- `baseline_action(&InvestmentContext) -> Result<usize>` (class of the ACTUAL first offer, else defer = teacher action).
- `validate_model(&DensePolicy) -> Result<()>` (schema, all 51 input names in order, 4 action names, params finite).
- `zeroed_model(hidden)`, `identity_model()`, `identity_model_with_margin(f32)`, `fixed_priority_model()`.
- `masked_log_probabilities(&[f32], &[bool;4]) -> Result<[f64;4]>` (exact f64 masked log-softmax, `-inf` when masked).
- `choose_action(logits: &[f32], mask: &[bool;4], teacher_action: usize, behavior: PolicyBehavior, rng: &mut InvestmentRng) -> Result<(usize, f32)>`: log_prob is ALWAYS the exact masked log-softmax of the chosen action under `logits` (any behavior, f64 then cast to f32); forced step returns `(0, 0.0)` and does NOT consume the RNG; Sampled consumes exactly one `next_unit()` per non-forced step.
- `decide(&DensePolicy, &InvestmentContext, PolicyBehavior, &mut InvestmentRng) -> Result<InvestmentDecision>`; `decide_with_logits(&ctx, &[f32], behavior, &mut rng)`; `baseline_decision(&ctx)` (model-free Teacher over zero logits).

Identity semantics (honest claim): `identity_model()` has hidden 0 and logit(a) = margin * baseline_a input, so greedy exactly reproduces the baseline class for ARBITRARY offer ordering because the baseline choice is an explicit input (the 4 `baseline_*` features). A fixed-bias model cannot do that; `fixed_priority_model()` (bias power>llt>mex>defer) is a SEPARATE artifact that matches baseline only if baseline order agrees. `PolicyBehavior::Teacher` is the exact-parity mode. For PPO exploration use `identity_model_with_margin(m)` with small m. Note `baseline_*` inputs give the actor the teacher choice as an input (residual-on-baseline design); 1146 should treat that as intentional.
For 1146: PPO old log-prob = `InvestmentDecision.log_probability` only when `ppo_eligible()`; it is exact f64 log-softmax cast to f32 (trainer's `gradient::ppo_loss_and_gradient` recomputes ln(f32 prob), difference ~1e-7).

## Root critical-path note

This policy interface is the critical path for root host instrumentation and1146PPOhelper; please prioritize claiming/delivering the API before other optional work. Root can run Rust tests/exports immediately after your handoff. Current plan is two native instrumentation episodes within the existing8-call ledger, not a training pilot.


## Handoff (Claude)

Files (new only): crates/ach-core/src/opening_investment.rs, crates/ach-core/tests/opening_investment.rs. API above is final as implemented (rustfmt applied). No other file edited besides this page and my index row.

Verification (no Cargo, no private target): copied crates/ach-core to my scratchpad, appended `pub mod opening_investment;` to the COPY of lib.rs, compiled with plain `rustc --edition 2024` against read-only ach-809 target dep rlibs (serde-075b8084..., serde_json-8d6ffe29...), no cargo/rustc was running. Library compiled with no warnings in the new module; integration test binary: 18 passed, 0 failed (teacher parity over all 120 permutations of a 5-offer set and 2000 random contexts; fixed-priority non-equivalence shown as 2 agree / 4 differ over the 6 orderings; masks; unavailable classes; model schema/name/param mismatch; 19 nonfinite/inconsistent context mutations; bad logits/masks/teachers; forced steps incl. RNG not consumed; seed determinism, per-side streams, pinned SplitMix64 values, RNG serde resume; exact log-softmax normalization to 1e-12 and masked = -inf; sampling frequencies within 0.01; identity margin exploration; no-offer no-op rows; decision serde roundtrip and tamper detection; unknown-field refusal for enemy/referee fields).

Requests for root: (1) add `pub mod opening_investment;` to crates/ach-core/src/lib.rs; (2) when a Cargo window exists run `cargo test -p ach-core --test opening_investment` (and `cargo clippy -p ach-core --tests` if desired).

Limitations: root must build `InvestmentContext.offers` from ONLY legal (post ranking/quota/egress) offers in baseline attempt order; the module does not re-check llt contact gating or quotas. The `baseline_*` one-hot inputs expose the teacher choice to the actor by design (that is what makes identity exact for arbitrary ordering); a fixed-bias model cannot, hence the separate `fixed_priority_model`. Feature scales are fixed conventions, not tuned. log_probability is f64 log-softmax cast to f32 (trainer recomputes ln of f32 probability; ~1e-7 apart). Teacher/Greedy rows carry exact log-probs but only `ppo_eligible()` rows (Sampled and not forced) are on-policy PPO samples. No host/runner wiring, no native, no training.
