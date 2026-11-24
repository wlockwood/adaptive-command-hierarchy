# Opening learning boundary: investment-class selection

Status: proposal from [ACH-1141](../agent-board/completed/2026-10.md#ach-1141), updated 2026-10-29 after bounded implementation. The model interface, Teacher host hook, pure PPO kernel and offline optimizer command are implemented and tested. The instrumentation gate passed; real-run reward conversion and a bounded rollout driver remain outstanding. No opening PPO pilot or promotion has run. Proposed pilot budgets below remain proposals and do not extend an exhausted qualification contract. See [current results](ACH-Contested-Opening-Results.md).

Scope: the existing platoon PPO does not train construction. Its action head is the four platoon plans, and its model validator rejects other heads. The new opening modules in ach-train are separate; their presence does not change the frozen overnight platoon campaign. A scripted parameter sweep is a tuned deterministic baseline, not neural learning, and remains a separate control arm below.

## The decision

At each rolling-economy decision point the deterministic scheduler ranks legal offers and takes the first one that passes quota and factory-egress checks (`adaptive_runner.rs:540-596`). The smallest genuine learnable choice is the class of that commitment, including deferring.

Actions, schema `ach-opening-investment-v1`, fixed order:

| Index | Name | Meaning |
| --- | --- | --- |
| 0 | `defer` | Commit nothing at this decision point. Always legal. |
| 1 | `mex` | Start the first legal `armmex` offer in the existing sorted order. |
| 2 | `power` | Start the first legal `armwin`/`armsolar` offer in the existing sorted order. |
| 3 | `llt` | Start the first legal `armllt` offer in the existing sorted order. |

Site, builder and facing within a class remain the existing deterministic choice. Class legality is exactly "the baseline filter would have been able to select an offer of that class": the offer survives `rank_economic_construction` (authorization cover, site status in `HomeClear|EscortedClear|NeedsEscort|NeedsReposition`, travel and productive-time bounds, cash source, escort availability, `economy.rs:520-583`), the per-class quota (`adaptive_runner.rs:563-579`) and `factory_egress_check` (`adaptive_runner.rs:585-589`). `llt` is additionally gated by disclosed contact within 1000 units of an owned mex or factory (`economy.rs:469-485`), so it is legal only under legal pressure evidence.

Mask: `defer` always true. Decisions where only `defer` is legal are forced steps: kept for the critic and return computation, excluded from actor updates (matches `actor_eligible`, `gradient_training.rs:2815-2818`).

Not in the first slice: site choice among candidates, unit production type/timing (a static 24-step chain, `runner.rs:570-607`), builder assistance, cancellation, reclaim, Operations objectives. These are later slices that reuse the same hook.

## Where each quantity enters

| Quantity | Location |
| --- | --- |
| Features | New pure core function over a legal context: `ActorSnapshot` (tick, resources, own units, current contacts, profiles), the `EconomicForecast` already built at `adaptive_runner.rs:527-538`, and the per-class best legal offer (expected return, travel seconds, escort value, site status, cost). No referee, enemy stock or hidden occupancy. About 34 inputs, inside `MAX_INPUTS = 96` (`policy.rs:8`). |
| Mask | Same function, from the legal set above. |
| Logits, sampling, log-prob | Inside the host at the selection point, mirroring the platoon block `runtime.rs:1445-1471`: `model.logits`, masked `probabilities`, `sample_action` with a separate splitmix stream (never the engine RNG), `ln(probability)` as the stored old log-prob. |
| Teacher/baseline action | Class of the first legal offer in baseline order (urgency tiers power 5, llt 4, mex 3, `economy.rs:584-588`). |
| Value | Not in the host. The trainer evaluates a critic on stored inputs after the episode, as the platoon trainer does (`gradient_training.rs:2832`); a critic has one output named `value` (`gradient_training.rs:1037`). |
| Time | Decision tick is stored. Time is credited through the temporal integrals below plus the cost of deferring: nothing starts until the next 90-tick decision (`adaptive_runner.rs:459-471`). |
| Reward | Trainer-side, after the episode, from `OpeningSideResult` and the referee block. Never an actor input. |

Decision record, new type in `ach-core`: `side, tick, inputs, logits, mask [bool;4], action, log_probability, teacher_action, behavior (greedy|sampled|teacher), job (Option<JobId>)`. The job link is `JobId(1 + index + side * 1_000_000)` (`adaptive_runner.rs:598`) and lets the trainer attach `OpeningJobResult` outcomes (`runner.rs:233-252`) to the decision for diagnostics. A deferred decision has no job.

## Reversibility

1. `investment_policy` is an optional `OpeningConfig` field, omitted from serialization when absent, as `builder_scheduling` is (`runner.rs:111`). Absent means byte-identical current behavior.
2. Implemented identity model: hidden 0 with a residual on the one-hot teacher-action inputs. This follows the first actual legal baseline offer, including arbitrary class ordering; a fixed power > llt > mex bias alone cannot guarantee that. Unit tests cover the distinction. Greedy identity and sampled exploration are separate modes.
3. The policy reorders and times commitments only. Site safety, risk fences, builder leases, cash gate, authorization ledger and cancellation all stay downstream and unchanged (`runner.rs:760-1066`), so a bad policy cannot weaken construction safety.
4. The incumbent is the frozen deterministic baseline. Promotion needs the vector gate below on held-out whole layouts.

## Objective, credit, losses

Evaluation stays a score vector with paired deltas (spec line 109; the ACH-1140 comparison tool). Training needs one scalar, declared before the first pilot episode and then frozen:

`R = temporal_score.total - a * (casualty source cost, normalized) - b * (abandoned spend of Canceled/Lost jobs, normalized) - c * (idle builder + stalled build-power seconds, normalized)`

- `temporal_score.total` is the existing four-channel score with the repo's declared baseline scales and unit weights (`opening_temporal.rs:81-113`, `Adaptive-Opening-Results` line 40). Right-end resource integrals credit an extractor or generator for every earlier second it produces; left-end combat integrals credit a unit from the interval after release and nothing at the horizon (`opening_temporal.rs:225-234`). That is the credit for earlier useful economy and army, without a separate income reward.
- Loss and idle terms use existing records: casualties with source cost and role (`runner.rs:386-396`), per-job `spent` and terminal state (`runner.rs:233-252`), `idle_builder_seconds` and `stalled_build_power_seconds` (`ach-minibar/src/runner.rs:157-158`), builder utilization (`runner.rs:303-320`). Coefficients a, b, c are pre-registered constants, not fitted.
- Advantage: paired reference. The simulator reproduces a fixed config (Results line 55), so one baseline episode per (layout, orientation, seed) is run once and cached. Actor advantage is `(R_sampled - R_baseline) / scale`, with gamma = lambda = 1, exactly the shape of the existing initial-reference mode (`gradient_training.rs:2155-2169`, constraint `:493-504`). All eligible decisions in an episode share that advantage; this is high variance by construction, which is why the pilot is judged on held-out paired deltas, not training reward.
- Feasibility gate (not a reward term): a candidate may not exceed the baseline on rejected actions, unresolved jobs or total casualty cost beyond a pre-declared tolerance, in the manner of the safe-tempo feasible-incumbent search (`feasible_search.rs`). Missing or invalid evidence is unknown, never zero.

## Parameter search versus PPO

| | Finite deterministic parameter search | PPO over the class head |
| --- | --- | --- |
| What varies | A few scalars in `AdaptiveEconomyConfig` (`economy.rs:235-248`: `target_metal_income`, `energy_buffer_seconds`, `min_productive_seconds`, `max_one_way_seconds`, `interval_ticks`, quotas) applied identically in every state | A state-conditional distribution over `{defer, mex, power, llt}` |
| Machinery | Grid manifest, existing runner, comparison tool. No log-prob, value, critic or sampling | Decision trace, masked softmax, critic, GAE/paired advantage, Adam |
| Can express | "Expand when income is below X", monotone knob effects | "Defer power to bank for a factory release when contacts are absent and energy is flush" |
| Cannot express | Any state-dependent deferral | Anything outside the four classes |
| Failure mode | Overfits the grid to the training layouts | High-variance credit with only a handful of commitments per episode |
| Label | Tuned scripted baseline | Learning, once it beats the sweep arm on held-out layouts |

Both arms run on the same layouts, seeds, horizon, scoring contract and gate. PPO is only claimed useful if it beats the best sweep arm, not merely the untuned baseline. Evolution strategies over the same `DensePolicy` is a third option sharing the same host hook (terminal reward only, no critic); it is a fallback if PPO variance is unworkable, and is not part of the first slice.

## Pilot protocol (proposal; needs a root budget ruling)

Pre-registered before any outcome; counts are proposals sized from measured 24-28 s per captured 9,000-tick episode (file mtimes of `manifest.json` and `result.json` in `runs/ach-1131/open-control` and `open-risk`; compact, non-captured episodes are expected cheaper but unmeasured).

1. E0 (no native): all pure tests, identity-versus-baseline property test, PPO bandit test, budget-ledger test.
2. E1 (native, 2 episodes): identity-instrumented run versus frozen baseline on one config and seed. Expect identical jobs and temporal results. Record mask-diverse decisions per class. Stop rule, declared now: if the median number of actor-eligible decisions per side-episode is below 3, or `llt` is never legal, the signal is too sparse to justify PPO; keep the sweep arm and widen the decision set instead.
3. E2 (sweep arm): 3 x 3 grid over two knobs on the training layouts, selection layouts for choice, held-out only once.
4. E3 (PPO arm): about 10 iterations of 12 sampled episodes (3 training layouts x 2 orientations x 2 seeds), baseline references cached, a selection evaluation every 2 iterations.
5. Held-out: at least 2 whole layouts never used in training or selection, both orientations, each arm evaluated once. Seeds alone are not a layout split.
6. Total about 300 compact episodes, at most 4 in parallel, 15-minute per-episode timeout. Hard stops: episode count, wall time, bytes. Any rejected engine order or unresolved job aborts that episode as an error (as `gradient_training.rs:2668-2674` does) and counts against the budget.

Storage: run with `capture_replay = false`. A captured run writes about 70 MB of replay per episode (`runs/ach-1131/open-control/replay.json`) and result.json is about 0.4 MB; a training loop keeps only a compact per-episode row plus the decision trace (kilobytes). No full capture inside training.

Budget bookkeeping: the existing ledgers are qualification contracts. `register_manifest_call` caps manifests at 12 or 24 calls (`qualification.rs:58-62`) and `register_native_call` at 48 (`qualification.rs:274`); both live in the `ach-opening` binary path. The library `run_opening` registers nothing, so a trainer that calls it directly would bypass every ledger. The pilot therefore needs its own finite manifest and a ledger written before execution, enforced inside the new trainer module, with the budget explicitly separate from qualification.

## Layout and opponent coverage

Existing synthetic geometries: flat (6 nodes), expansion open and ridge (13), placement layout0 and layout1 (8); wind variants share a flat map. That is about five distinct geometries, too few for 3 train + 1 selection + 2 held-out. A procedural whole-layout generator, with split labels fixed before outcomes, is a prerequisite. Opponents: the deterministic baseline plus the spec's greed and fortress controls (spec line 109; `examples/bar-opening/placement/layout*-{greed,fortress}.json`), held fixed during a pilot so the target is stationary.

## Required changes

Pure additions, new files:

- `crates/ach-core/src/opening_investment.rs`: schema constants, input names, features, mask, baseline/teacher action, identity model, sampling, decision record.
- `crates/ach-train/src/opening_ppo.rs`: rollout driver over `run_opening`, reward, paired reference cache, PPO loop reusing `gradient.rs` pure functions, checkpoint, budget ledger.

Root-owned edits (small, default-off): `adaptive_runner.rs` selection point, `runner.rs` config/host/result fields, `economy.rs` only if the per-class offer grouping is factored there, `ach-core/src/lib.rs` and `ach-train/src/lib.rs` module lines, `ach-train/src/main.rs` flag.

Not edited: `gradient.rs` and `gradient_training.rs` (reused or duplicated, since the live campaign trains from the frozen trainer), platoon schemas, defaults, legacy result shapes.
