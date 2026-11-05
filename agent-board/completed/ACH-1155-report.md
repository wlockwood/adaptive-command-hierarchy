# ACH-1155 independent investment/PPO review

Reviewed 2026-10-29 by delegated reviewer `/root/investment_review`. Source snapshot hashes below. Scope: core investment head, opening PPO kernel and generic math it calls, host investment adapter and economic selection fragment. No product edits, Cargo, native execution, optimizer execution, campaign reads or frozen mutations. This report is the only file written by this reviewer.

Disposition: useful pure kernel and baseline instrumentation, with three concrete boundary findings before claiming production training readiness. No opening PPO training or promotion occurred. Node knowledge and feedback semantics are separate reviews.

## Findings

### R1 — Medium: rollout and learner compute different behavior distributions

`crates/ach-core/src/policy.rs:73-98` accumulates dense activations/logits in f32. `crates/ach-train/src/gradient.rs:302-325` recomputes them in f64. Opening episode acceptance uses the latter at `opening_ppo.rs:672-680`, despite the host recording the former through `opening_investment.rs:597-599`. Thus an actual core-produced row can fail the claimed current-policy check, or the PPO numerator can describe a different distribution from deployment.

Minimal counterexample: a zero-hidden, officially named 51-input model; make two unit-valued features (e.g. `wind_allowed` and the baseline one-hot) contribute in source order. Set the defer output bias to 100000000, the earlier feature weight to +1 and later feature weight to -100000000; mex output remains zero. With defer/mex legal, the host defer logit is 0 while learner logit is 1. A sampled defer row records -0.69314718; the learner recomputes -0.31326169, exceeding default tolerance 0.0001. All parameters/features remain valid. This arithmetic was independently checked with Python f32 packing, without calling optimizer/native/Cargo.

The related f32-probability boundary also remains at `gradient.rs:137-138`, `opening_ppo.rs:604-605` and `672-674`: core records finite log-softmax directly, whereas learner takes `ln` after narrowing probabilities to f32. A logit gap of 104 has a finite core tail log probability near -104 and a learner probability of zero. This extreme tail is a bounds/correctness case, not evidence of a frequent rollout failure. Diagnostics can become infinite after an update without an explicit report-finiteness check.

Requested bounded resolution: establish one rollout/learner forward-distribution contract and use stable log probabilities for validation, ratios and diagnostics. Verify a core-generated decision through the trainer, including cancellation and tail cases. The existing `action_log_probability` helper addresses log-space arithmetic but still uses the learner's f64 forward, so by itself it does not resolve forward parity.

### R2 — Medium: production feature schema is only a string in the trainer

`opening_ppo.rs:408-417` verifies the schema string and output names but accepts arbitrary actor input names; `657-660` checks only input length and finiteness. The stricter head contract in `opening_investment.rs:324-334` requires all 51 ordered official names, and core stored rows enforce [-1,1] at `530`. A trainer actor labeled `ach-opening-investment-v1` with a single input `enemy_stock` and matching critic therefore validates, and a finite input 100 can train, while that exported actor cannot be installed in the host. This does not show that the current host leaks hidden information: its context construction uses own snapshot/forecast and disclosed contacts. It shows the trainer does not enforce the production contract it names.

The current PPO fixtures deliberately use two names `ctx_a/ctx_b` (`tests/opening_ppo.rs:19-23`), so this permissiveness may be intentional for toy testing. Preserve the toy kernel if desired, but make the production boundary explicitly validate the full official head and feature bounds before accepting native records/export. Do not interpret these toy fixtures as native feature-contract coverage.

### R3 — Medium for update overflow; low for invalid Adam moments: checkpoint validation admits impossible continuation state

`opening_ppo.rs:435-439` constrains optimizer steps only by a saturating product with the update count. It never relates updates to completed episodes. Starting with an otherwise valid reserved fresh checkpoint, change `updates` to 18446744073709551615 and keep optimizer steps zero: `from_json` validates. A valid forced/Teacher critic-only update reaches unchecked `self.updates += 1` at `610`, which panics with overflow checking or wraps to zero otherwise. Every successful update consumes at least one episode, so `updates <= budget.completed` is an available invariant, in addition to a checked increment. Cloning makes ordinary returned errors atomic; it does not turn a panic into the promised returned refusal.

Separately, `423-428` checks moment dimensions and finite values but accepts negative `second_moment` entries. Setting one to -1 in a fresh checkpoint passes validation; Adam subsequently takes the square root of a negative corrected second moment (`gradient.rs:257-259`) and refuses the update. Original learner state remains unchanged on that returned error, but the checkpoint should have been refused at load time. Require nonnegative second moments. No malformed checkpoint was written or loaded into a running learner during this review; these are direct source counterexamples.

## Checked behavior and limits

- Actual offer set: `adaptive_runner.rs:590-641` iterates ranked offers, checks expansion eligibility, excludes exhausted mex/defense/combined-power quotas and checks factory egress before exposing offers. Enabled mode retains every survivor; disabled mode stops at the first survivor. `investment_runner.rs:205-226` maps a selected class to its first surviving offer. Teacher uses the first actual survivor, preserving baseline class/site/builder/facing selection. Later construction admission remains downstream; offer legality does not promise eventual dispatch or completion.
- Core masks always include defer and include each other class exactly when supplied offers contain it. Feature extraction is bounded and validated. Host inputs are constructed from own active units, current disclosed contacts and economic forecasts. Core cannot itself prove a caller supplied genuinely legal offers; the reviewed host fragment supplies that boundary.
- Actor sampling owns an `InvestmentRng::for_side` stream in `investment_runner.rs:28,47`; it never takes an engine RNG. Core forced rows and Teacher/Greedy do not advance it. Shuffle RNG is independent learner state. Per-side separation and serializable state are visible in source; no native sampled-run resume was exercised here.
- PPO objective branches have the expected clipping signs: positive advantage clips ratios above the upper bound, negative advantage clips ratios below the lower bound. Masked output derivatives are zero because masked probabilities are zero and a masked action is refused. Shared hidden parameters may still change a masked action's future logit; prior Adam momentum can move a previously trained output row even with a current zero gradient. Neither is proof of a masking bug.
- Forced, Teacher and Greedy rows do not enter actor samples; critic sees every row. Paired reward difference divided by a fixed scale and clipped is the episode-wide actor advantage. Critic regresses scaled absolute episode reward and is not used as an actor advantage baseline. This is a paired-reference episodic estimator, not GAE or a learned-critic actor baseline. Longer eligible episodes receive more actor samples/weight. These are algorithm choices rather than established learning-quality defects.
- Update cloning covers model, Adam moments/steps, shuffle state and budget, committing only after `apply` returns success. Adam computes next state before assignment. Budget reservations are monotonic, capped, and completed/failed episodes consume outstanding reservations. Reference episode budgeting is explicitly caller-owned. Failure of learner validation does not itself mark a native episode failed; the caller must account for that run.
- Actor version evidence is an update counter plus selected-action log-probability recomputation, not an actor hash or run identity. This rejects ordinary stale batches from the same state but does not authenticate cross-run provenance; independent states can share update numbers. The host trace has no actor-update index, so the eventual adapter must bind a frozen actor to the episode index. Pair keys/reward-contract names are caller assertions, not independently verified scenario/catalog identities inside this pure kernel.

## Evidence and practical gaps

Parent reports actual-Cargo core18, PPO13 and host5 passing, and two E1 native Teacher episodes with exact physical/economy parity: 77 rows per side, 10/12 eligible rows (median 11), all three offered classes seen. I did not rerun or independently inspect those native artifacts. Those results support source behavior and bounded Teacher parity, not sampled learning, promotion or broad scenario qualification.

Direct test inspection shows why R1/R2 escaped: PPO sampling helper at `tests/opening_ppo.rs:94-120` uses the trainer distribution and explicitly logs an f32 probability; it does not call core `decide` or use the production 51-feature head. Existing tests cover bandit learning direction, frozen masks, critic-only rows, unchanged fresh zero-advantage actor, scale clipping, deterministic JSON continuation and many malformed rows. They do not establish the core-to-trainer numerical contract. The zero-advantage no-op assertion starts with zero Adam moments; existing momentum can legitimately move weights on a subsequent zero-gradient batch.

Highest-value next checks after bounded fixes: (1) production 51-feature core decision -> episode adapter -> trainer acceptance and identical behavior log probability; (2) malformed checkpoint update count/negative second moment refusal; (3) a small sampled native dry run with frozen actor identity, unchanged engine RNG contract, receipt/job links and complete reference/budget accounting. A training campaign is unnecessary to resolve these review findings.

## Source snapshot SHA256

Hashes were read after inspection; shared source may subsequently change. Line references describe this snapshot.

| File | SHA256 |
|---|---|
| crates/ach-core/src/opening_investment.rs | 290DAAECFC70BCB3D8630058B2E2E6FD54857634FC3453098B81A836DEA49131 |
| crates/ach-core/src/policy.rs | 1AB7EDDD3374F0DD9BE6483E22667242F83A01C7B96D395C66EFF70C1D0314E1 |
| crates/ach-train/src/opening_ppo.rs | 00AE6EF29AE988BF9E3485D78BA548742E8151D63C2968294F8CE2719D311A3D |
| crates/ach-train/src/gradient.rs | AFC5F9DAC2335FDBA85503AD84D29B942F3A6A8C422D2473E3BDAB56D30AF265 |
| crates/ach-train/tests/opening_ppo.rs | 33A0D8D0DF56CC5D4609D514FC0195F11DCCB1387147E9184CEE47F57905E447 |
| crates/ach-core/tests/opening_investment.rs | F1D6445778CEC6B84E2BC5A750A326FDAD7376C9C36CCF5ED5B133C4470ADD2C |
| crates/ach-minibar/src/opening/investment_runner.rs | 57848E110B8966087D3BBD93F42EFC53BFCDF18582C892D8774F9DCB2C3EC3D1 |
| crates/ach-minibar/src/opening/adaptive_runner.rs | 0E47B7F4954BC4B2DB2279B3FE294F46435B834224F704436958045D1C54CEA3 |

## Scoped fix recheck

The same reviewer performed a second source-only pass over R1-R3 on 2026-10-29. No Cargo, native, optimizer or training execution was performed by this reviewer. Parent reports actual-Cargo opening PPO13, boundaries5 and numerics3 passing; those results remain parent-provided evidence.

R1 forward/distribution and optimization: resolved in the reviewed source. Opening `decide` now uses a dedicated f64 forward matching learner accumulation, hidden tanh and output ordering, and records f64 logits. Existing public f32 wrappers and generic DensePolicy behavior remain available. Opening PPO calls the additive precise helper, whose ratios/entropy/derivatives use f64 masked log-softmax and explicitly skip masked logits. The new numeric fixtures inspect cancellation, hidden-output precision and a -120 tail. This reviewer inspected the implementation and fixtures; did not rerun them or independently establish the reported legacy-function hash identity.

R1 diagnostic residual identified promptly: the post-update `approx_kl` loop still used `ln(action_distribution(...)[action])` in the initial fix snapshot. The new -120 episode boundary test accepts and trains the row but did not assert finite diagnostics; the loop can therefore return infinity even though precise training succeeds. Root was notified to use `action_log_probability` in this loop and assert `report.approx_kl.is_finite()` in that existing fixture. Final diagnostic disposition is recorded below when rechecked.

R2: resolved in source. State validation calls the strict core investment model validator, and episode inputs enforce finite [-1,1] values. The main PPO fixtures now use official names with their two context signals embedded in the full production input vector. New boundary tests cover wrong official-name substitution and input 1.01 with atomic refusal.

R3: resolved in source. Checkpoint validation rejects negative Adam second moments and update counts exceeding completed episode count. Apply uses checked increment of the update index. The ledger bounds completed episodes by reservations/max budget, so successful-update completed-count increments remain bounded. New boundary fixtures cover the original malformed checkpoint examples. Ordinary error-path clone/commit atomicity remains intact.

Recheck snapshot SHA256 (before the requested diagnostic follow-up):

| File | SHA256 |
|---|---|
| crates/ach-core/src/opening_investment.rs | 1B8C41328F3C96DE031C22A61E8A15766A89EB32C6ADDE87960F1549CFF3497B |
| crates/ach-train/src/opening_ppo.rs | C89719B8D8947E02CBC0481048EA33D96F2D342C5F3E143C6B6B336FE40BAB76 |
| crates/ach-train/src/gradient.rs | 1EDEEF7967F342C085DD6ED2992CF7CBE9517DA2F7411369597C97DE1D107A7B |
| crates/ach-train/tests/opening_ppo_boundaries.rs | 0AE90E3EA772CB152D49BB340239A5FBDD81E58DFA45F4A21A097BC37AD91B38 |
| crates/ach-train/tests/opening_numerics.rs | B048A501959A592C1AF2851771428173F89AE691947F23B46D51E1C0831361EC |


Root final diagnostic disposition: the additional finite approx_kl assertion failed on the -120-tail fixture before the fix (runs/ach-1136/diagnostic-red.log). The KL loop now uses stable action_log_probability directly. The complete learning-final-tests.log records24 passing tests, including the boundary regression and three optimizer CLI integration tests. Source recheck confirms the remaining diagnostic path no longer takes log of an underflowed f32 probability. Original findings above remain as review history.
