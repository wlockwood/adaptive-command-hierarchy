# ACH-1141 report: opening learning boundary

Written for: root. Design/research only. New files: this report and [design-docs/ACH-Opening-Learning-Boundary.md](../../design-docs/ACH-Opening-Learning-Boundary.md) (normative interface and pilot protocol). No product edit, Cargo, native call, optimizer or training run, git commit, or access to the live campaign. I read source plus retained outputs `runs/ach-1131/{open,ridge}-control/result.json` and manifest mtimes, read-only, for schema, decision counts and wall time (not to tune thresholds).

## Recommendation

1. **First trainable decision: the class of the next rolling-economy commitment, including deferral.** Actions `{defer, mex, power, llt}`, chosen at the existing 90-tick decision point; site, builder and facing stay the deterministic choice inside the class. This is the smallest decision that is (a) already a discrete choice among legal alternatives in the code, (b) credited by existing pure scoring, and (c) cannot weaken construction safety because every downstream gate is untouched.
2. **Reversible by construction.** Optional default-off config field; an identity model that reproduces the baseline class on every state (tested, not assumed); incumbent stays the frozen deterministic baseline.
3. **Compare against a finite deterministic parameter sweep, do not substitute it.** The sweep (scalars in `AdaptiveEconomyConfig`) is a tuned scripted baseline. PPO is only a learning claim if it beats the best sweep arm on held-out whole layouts.
4. **Do not start by training.** The first native step is a 2-episode instrumentation check that measures how many mask-diverse decisions exist at all. The evidence below says that number may be small (see Risks), and a stop rule is pre-declared.

## What exists, with source grounding

**The decision site is one function.** `append_economic_work` (`crates/ach-minibar/src/opening/adaptive_runner.rs:413-634`) runs when `tick % interval_ticks == 0` (default 90, `economy.rs:253`), `plans.len() < 64`, an active `armck` exists and no earlier offer is still unsubmitted (`adaptive_runner.rs:459-471`). It builds an `EconomicForecast` (stocks, capacity, income, upkeep, committed streamed demand, remaining authorization, wind; `:527-538`, struct `economy.rs:287-297`), calls `rank_economic_construction` (`:540-552`), then takes the first offer that is within class quota (`:563-579`) and passes `factory_egress_check` (`:585-592`). No legal offer returns with nothing committed (`:594-596`). A chosen offer becomes a plan step with job id `1 + index + side*1_000_000` (`:597-633`); it then flows through site admission, the 8-second cash gate, ledger reservation and bridge registration unchanged (`runner.rs:760-1066`, cash gate `:933-968`).

**Offers are already ranked, legal and actor-legal.** `rank_economic_construction` (`economy.rs:339-626`) uses only the `ActorSnapshot`, public map/catalog and the forecast. Candidate classes are the hard-coded `armmex, armwin, armsolar, armllt` (`:383`), at most 8 positions each (`:506`), filtered by authorization cover (`:411`), site status (`:533-541`), escort availability (`:542-551`), travel and productive-time bounds (`:567-572`) and a real supply source (`:575-583`). Order is urgency tier power 5 > llt 4 > mex 3, then expected return, travel, builder id (`:584-588, 617-623`). LLT is offered only with disclosed contact within 1000 of an owned mex or factory (`:469-485`), so that class is legal only under legal pressure evidence.

**Forecast and scheduler are pure and reusable.** `CashFlow::can_start` (`ach-core/src/opening_policy.rs:93-135`) gates start by an 8-second streamed forecast; `bounded_demand` (`:20-42`) caps short-job demand; `predecessor_resolved` (`:8-16`) orders scripted steps. `TemporaryBuildPriority` leases (`build_priority.rs:58-202`) and the core `Scheduler` (`scheduler.rs`, command dedupe and authorization) are downstream of the decision and are not learning targets.

**Scripted pieces that are not decisions yet.** Bootstrap and production are static plans. Follow-on production is a fixed 24-step chain cycling `armwar, armrock, armpw, armpw`, built once at host construction (`runner.rs:570-607`). Making production type or timing learnable needs dynamic offers first; that is the second slice, not the first.

**Scoring.** `TemporalOpening` (`ach-core/src/opening_temporal.rs`) records per-tick right-end resource integrals (`:225-234`) and left-end combat DPS/HP integrals using the previous observation (`:233-234`). `score(&TemporalScoreConfig)` is four declared channels with no defaults (`:81-113`). Result fields reach `OpeningSideResult.temporal / temporal_score` (`runner.rs:273-274`); scoring is optional and validated at config time (`:132-141`). Per-job outcomes with `spent`, `first_income_tick`, `productive_ticks`, terminal state are in `OpeningJobResult` (`:233-252`); referee casualties with source cost and role in `OpeningCasualty` (`:386-396`); builder idle/stall in `BuilderUtilization` (`:303-320`) and `EconomyOutcome.idle_builder_seconds/stalled_build_power_seconds` (`ach-minibar/src/runner.rs:157-158`). The scorecard (`tools/opening_scorecard.py`) is an offline reader only.

**The platoon learner is a template, not a trainer for this.**
- Generic and reusable unchanged: `DensePolicy` with up to 96 inputs, 16 actions, 32 hidden, 4096 parameters (`policy.rs:8-11`), greedy `choose` (`:107-119`); masked softmax, `ppo_loss_and_gradient`, `value_loss_and_gradient`, `Adam` (`gradient.rs:7-38, 113-192, 196-281`).
- Platoon-specific and not reusable: `PolicyDecision` holds a `MissionKey` and `mask: [bool; 4]` (`platoon_policy.rs:37-48`); `validate_model` requires the four platoon action names (`:217-236`, check at `:232`); `sample_action` is `pub(crate)` (`:78`); `PpoSample`, `train_ppo`, rollouts, rewards and checkpoints are built on `ScenarioCase/PreparedEpisode/EpisodeConfig/SideOutcome` (`gradient_training.rs:2147-2153, 2632-2698, 3062-3192`; `ach-train/src/lib.rs:318`; `ach-minibar/src/runner.rs:54, 316-337`). `ach-train` has zero references to `opening` (grep of the crate) and its CLI has no opening flag (`main.rs:4-17`), although `Cargo.toml` already depends on `ach-minibar`.
- Where each quantity enters in the template: features, mask, teacher, logits, sampled action and `probabilities[action].ln()` all inside the actor at decision time (`ach-core/src/runtime.rs:1405-1471`); value only in the trainer from stored inputs (`gradient_training.rs:2832`); reward only in the trainer after the episode, with the terminal reward on the last decision (`:2838-2839`) and the initial-reference mode giving `(sampled - reference)/1000` as actor advantage (`:2155-2169`, requires gamma = lambda = 1, `:493-504`).

The opening version of this is specified in the design page: same insertion points, new types.

## Why not claim the existing learner trains construction

Four separate facts, all in source: the action head is platoon plans; the model validator would reject an opening head; the trainer reads `PolicyEpisode` produced by platoon episodes, not `OpeningResult`; and the spec states the opening milestone "does not claim that existing PPO can train every brain" (`ACH-Five-Minute-Opening-Spec.md:9`). Likewise a sweep over `AdaptiveEconomyConfig` is configuration search, not learning (no policy, log-prob, value or state dependence).

## Blockers actually evidenced by source

| # | Blocker | Evidence | Needed change | Owner |
| --- | --- | --- | --- | --- |
| B1 | No policy injection point; both sides get the same `OpeningConfig`, one `adaptive_economy`, one controller type | `runner.rs:1738-1745`, `:661` | Optional per-side `investment_policy` (model, mode, sampling seed), omitted from serialization when absent (pattern `runner.rs:111`) | root (runner.rs) |
| B2 | Selection is first-fit over a sorted list inside a host method; legal set, class grouping and trace do not exist as values | `adaptive_runner.rs:553-593` | Factor the filter into a legal-offer list, group by class, compute mask, record decision, then choose; byte-identical when policy absent | root (adaptive_runner.rs, maybe economy.rs) |
| B3 | No opening decision/feature/mask/sampling types in `ach-core` | `platoon_policy.rs:37-48, 78, 232` | New pure module | Claude (new file) |
| B4 | No opening trainer; platoon PPO glue is not reusable | `gradient_training.rs:2147-2153, 2632-2698, 3062`; `lib.rs:318` | New `opening_ppo.rs`; duplicate the ~80-line minibatch loop, reuse `gradient.rs` pure functions | Claude (new file) + root (module line, flag) |
| B5 | Training calls would bypass every budget ledger; qualification ledgers are capped and live only in the `ach-opening` binary | `qualification.rs:58-62, 274`; `ach-opening.rs:147-171`; `run_opening` registers nothing | Separate pilot manifest and write-before-execution ledger enforced inside the trainer; explicit root ruling on a new, clearly distinct budget | root (ruling) + Claude (ledger code) |
| B6 | Temporal score exists only at episode end inside the run loop; host cannot read intermediate integrals | `runner.rs:1788-1799, 1909-1936` | Not required for the first slice (terminal return with paired reference). Needed only for per-decision shaped returns; defer | n/a |
| B7 | Result and replay size: a captured episode writes about 70 MB of replay; training must not capture | `runs/ach-1131/open-control/replay.json` 72 MB; `runner.rs:634, 1078` (decisions retained only when capturing) | Trainer sets `capture_replay=false`, keeps compact row plus decision trace; byte cap in ledger | Claude (trainer) |
| B8 | Too few distinct whole layouts for a train/selection/held-out split | `examples/bar-opening`: flat (6 nodes), open and ridge (13), layout0 and layout1 (8); wind variants reuse flat | Procedural layout generator with fixed split labels | Claude (Python, new file) |
| B9 | Pressure may not exist, so the `llt` class may get no signal | Results line 72 ("Enemy pressure does not exercise local defenses consistently"); ACH-1136 says the pressure curriculum is unproven | Report per-class eligible-decision counts in E1; if `llt` never legal or never exercised, fix it to baseline for the pilot | root (E1) |
| B10 | Reward needs a pre-registered scalar; the spec only allows a vector for publication | Spec line 109; `opening_temporal.rs:77-80` ("callers must freeze normalizers and weights before outcomes") | Freeze coefficients in a manifest before pilot; evaluate on the vector with the ACH-1140 comparison tool and a feasibility gate | root (ruling) |

Not blockers: Cargo dependency (already present), `DensePolicy` capacity (about 34 inputs against 96), determinism (a fixed config reproduces its physical results, Results line 55).

## Key risk: decision sparsity

From retained baseline runs (`runs/ach-1131/open-control`, `ridge-control`, both sides): only **4 to 6 rolling-economy commitments per side per episode**, the first not before tick 2070 (the gate waits for an active `armck`, `adaptive_runner.rs:461`). Declined or unchosen offers are not recorded, so the number of actor-eligible (mask count above one) decision points is not known; it is bounded above by the 100 decision slots per episode and below by those 4-6. Temporal totals in those runs sit between 13.0 and 13.7 across sides and layouts, so signal per decision is a few percent and shared terminally by every decision in the episode. That is why the design uses paired baselines (same layout, orientation, seed) and judges on held-out paired deltas, and why E1 has a declared stop rule rather than assuming PPO is feasible.

Wall time: a captured 9,000-tick episode measured 27.6 s and 24.1 s (mtime of `manifest.json`, written before the run, to `result.json`; `ach-opening.rs:143-146, 172, 198`), including both sides and replay serialization. Compact episodes are unmeasured but expected cheaper. Episode cost is therefore not the binding constraint; signal and layout diversity are.

## Contrast: finite parameter search versus PPO

Full table in the design page. In short: the sweep varies a few global scalars (`economy.rs:235-248`) identically in every state, needs no trace, critic or sampling, and is the control arm; PPO is state-conditional and needs the whole trace/critic/advantage stack. Neither is evidence about defense value without real pressure. ES over the same `DensePolicy` is a third option sharing the host hook; keep it as a fallback if PPO variance is unworkable.

## Credit, losses, evaluation (summary)

- Early useful economy and army: already credited by the temporal integrals; no separate income reward, no horizon-release bonus.
- Losses and idle: declared penalty terms from existing records (casualty source cost, abandoned Canceled/Lost spend, builder idle/stalled seconds), constants frozen before the pilot; plus a feasibility gate on rejected/unresolved/casualties, not a bigger reward.
- Deferral cost: nothing starts until the next 90-tick decision, so `defer` is penalized only through lost integral time; there is no explicit idle reward for banking.
- Layout split: whole layouts for training, selection and held-out; both orientations; seeds never count as a split. Held-out used once per arm.
- Finite budget/storage: episode count, wall time and bytes are hard stops in the ledger; no full capture in training.

## Tasks root can post now

IDs ACH-1143 and ACH-1144 are already used on the board; assign fresh IDs when posting these proposals A-F.

All are source-disjoint from root-owned files except where marked. Claude helpers must not run Cargo; verification windows are root's.

1. **Proposal A: Opening investment policy core (Claude, new files).** `crates/ach-core/src/opening_investment.rs` and `crates/ach-core/tests/opening_investment.rs`. API: schema/action/input name constants; `investment_features(&InvestmentContext) -> [f32; N]`; `investment_mask(&..) -> [bool; 4]`; `baseline_action(..) -> usize`; `identity_model() -> DensePolicy`; `choose_action(model, inputs, mask, mode, rng) -> (action, log_prob)`; `InvestmentDecision`. Tests: identity equals baseline over generated offer lists; defer always legal and mask never empty; classes absent when no legal offer; features finite and use only legal context fields; log-prob equals `ln` of masked softmax; sampling deterministic per seed; no dependence on enemy/referee fields. Root adds the `pub mod` line.
2. **Proposal B: Opening PPO trainer module (Claude, new files).** `crates/ach-train/src/opening_ppo.rs` plus unit tests. Pure and synthetic: paired-reference advantage, masked PPO step on a toy contextual bandit moves toward the better class, forced steps excluded from actor loss but kept for critic, budget ledger refuses at count/bytes/wall limits and writes before execution, rejected/unresolved episode aborts, compact row schema. No `run_opening` call in tests. Root adds module line and CLI flag.
3. **Proposal C: Whole-layout generator and split manifest (Claude, Python, new files).** `tools/opening_layouts.py` + test, building on the patterns in `tools/prepare-opening-expansion.py` without editing it. Emits N maps with fixed train/selection/held-out labels and side-reversal pairs; refuses overwrite; no native.
4. **Proposal D: Sweep arm plan and analyzer (Claude, Python, new files).** `tools/opening_sweep_plan.py` + test: finite grid manifest over `AdaptiveEconomyConfig` fields with the same protected contract as the PPO arm, consuming the ACH-1140 comparison output. No native.
5. **Proposal E: Host hook (root).** Implement B1/B2 in `runner.rs`, `adaptive_runner.rs` (and `economy.rs` only if needed), after proposal A lands. Regression: `investment_policy` absent reproduces a retained result byte-for-byte on a pure-config comparison; focused tests with a stub model.
6. **Proposal F: E1 instrumentation qualification (root, native).** 2 episodes, identity-instrumented versus the frozen baseline, one config and seed, compact. Requires the explicit root ruling that ACH-1136 demands for any new budget with a distinct objective. Reports per-class eligible-decision counts and applies the declared stop rule.
7. **Root ruling needed before any pilot:** the scalar coefficients, the feasibility tolerances, the layout split, and the pilot budget (design page proposes about 300 compact episodes, at most 4 in parallel, 15-minute timeout, hard stops on count, wall time and bytes). I have not decided these; they are listed as proposals.

## Limits of this report

No native timing beyond file-mtime inference; no measurement of eligible-decision counts; no claim that class selection improves play; wall-time and budget numbers are proposals. Pressure sufficiency for the `llt` class is unestablished. All line numbers are the on-disk lines at 2026-10-29 in a dirty shared tree and may move as root edits `runner.rs` and `adaptive_runner.rs`.
