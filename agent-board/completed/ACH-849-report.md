# ACH-849 report: successful-completion time reward

Status: DONE (implementation and focused tests). Root still owns the fresh config, campaign and docs.

Verdict: `reward_profile = "success_time_v1"` adds a bounded, strictly decreasing time bonus for
qualified Raid/Withdraw wins, a cheaper action tie-breaker, and a casualty-safe survivor credit.
`legacy` stays the default, is omitted from serialized configs, and is bit-identical to the old
`score_outcome`.

## Owned paths (all edits)

- `crates/ach-train/src/reward.rs` (new): profile enum, clock input, components, totals, contract strings, 13 unit tests.
- `crates/ach-train/src/lib.rs`: `pub mod reward`, `TrainingConfig::reward_profile`, `EvaluationStats::reward_components`, `ScenarioCase::reward`, profile-aware `accumulate`/baselines/`GenerationRecord`/`write_report`.
- `crates/ach-train/src/gradient_training.rs`: `GradientTrainingConfig::reward_profile`, parent config, PPO sampled reward, diagnostics, history rows, report `reward_contract`.
- `crates/ach-train/tests/reward_profile.rs` (new): 5 integration tests.
- `agent-board/ACH-849-report.md` and my ACH-849 row in `agent-board/index.md`.

Nothing else was touched (no ach-core, ach-minibar, runner, examples, `main.rs`, configs, docs, Git).

## Exact formula (`success_time_v1`)

```text
N       = max(initial_combat, 1)
B       = 3 / N                                  time budget (max bonus)
credit  = min(surviving_units, N - losses)       reinforcement-safe survivors
primary = 1000 if success && mission == requested
          && (requested != Withdraw || credit*4 >= N*3)            else 0
survival       = 12 * clamp(credit / N, 0, 1)
protected      =  8 * protected_asset_health            (unchanged)
raid_progress  = 20 * retained_named_raid_damage        (unchanged)
window         = min(deadline, expires) - issue_tick
completion     = objective_success_tick - issue_tick
time_bonus     = B * (1 - completion / window)          only if eligible, else 0
action_penalty = (min(actions / 250, 3) / 12) * B       at most B / 4
total          = primary + survival + protected + raid_progress + time_bonus - action_penalty
```

`issue_tick` is `reward::ISSUE_TICK = 0`: the operations controller issues the single order on the
first actor poll (`OperationsController::order`, `s.tick` at the initial poll), and `deadline`,
`expires` come from the controlled side's `BotConfig` in the scenario `EpisodeConfig`.

Time bonus eligibility (all must hold, first failing check becomes the diagnostic `time_status`):

1. requested mission is Raid or Withdraw (`mission_ineligible` for Hold/Defend/Delay, no early duration bonus);
2. final retained mission equals requested (`mission_mismatch`);
3. final retained goal qualification under the profile (`not_qualified`; a failure, even if early, gets nothing);
4. actor and referee agree: `outcome.actor_completed && actor_status == Completed` (`actor_referee_disagreement`);
5. a first-success tick exists (`clock_missing`);
6. window valid: `deadline != 0`, `expires >= deadline`, `deadline > issue_tick`, `issue_tick <= tick <= episode ticks` (`clock_invalid`);
7. `tick <= min(deadline, expires)` (`out_of_deadline`).

Edges are clamped and tested: tick == issue gives the full `B`; tick == deadline is `awarded` with
fraction 1.0 and bonus 0; deadline+1 is zero; a non-zero issue tick shifts numerator and denominator.
There is no per-step survival or waiting penalty, and no mission, physics or mask change.

## Why these numbers (tradeoffs)

- A casualty costs `12/N`; the whole bonus plus the maximum action credit is `1.25 B = 3.75/N`, so
  the fastest result with one extra loss never beats the slowest lower-loss result at equal remaining facts
  (tested for Raid and Withdraw, with reinforcement too). Example N=4: casualty 3.0, B=0.75.
- The action penalty is capped at `B/4` (N=4: 0.1875). A time saving greater than 25 percent of the window
  beats the maximum action-count difference; a smaller saving does not (both boundaries tested at 74/76 of 100).
  A representative case (500 extra commands, half the elapsed time) wins by `0.45 - 0.125`.
- Strictly earlier success at identical outcomes and commands gives a strictly larger total at every tick
  (tested for ticks 1..=100). The per-tick step is `B / window`.
- **Casualty-ordering edge (documented minimal correction).** Legacy clamps `surviving_units / N` to 1, so a
  run that lost one unit and received a reinforcement scores the same survival as a clean run. Without a
  correction a fast "lost one, refilled" result would tie or beat the slow clean one. The new profile credits
  `min(surviving, N - losses)` (`outcome.losses` is the authoritative combat-loss count) in both the survival
  term and the Withdraw 75 percent gate. Without reinforcement the credit equals `surviving_units`, so the gate is
  unchanged there (tested for 0..=4 survivors). Legacy keeps its behavior and the test records the tie as a
  known legacy limitation. Cost: a reinforcement unit that itself dies also counts as a loss (stricter, by design).
- PPO scale (limitation, not changed): the terminal reward is `score / 1000`, so `B` is 7.5e-4 at N=4 and
  2.5e-4 at N=12. The signal is only usable after per-batch advantage standardization in batches where the
  1000 goal term and casualty terms do not dominate the variance (mostly all-win batches). The contract
  priority (goal > casualty > time) is what makes this small; do not enlarge `B` without revisiting the casualty bound.
- Raid bonus requires `actor_completed`. With `destruction_evidence: off` the actor never completes Destroy or
  Attrition (ACH-603), so Raid wins would silently earn no bonus; use `witnessed` (ACH-817) on Raid scenarios.
- The clock is the referee's first success tick with the existing latch (ACH-850). Withdraw scenarios that already
  stand on the rally score fraction 1/window after the first evaluated tick; that is correct, not a bug.

## Where it applies (one reward function)

`ScenarioCase::reward` is the only call into `reward::score_components`. It is used by:
ES candidate/center train and development evaluation, PPO sampled terminal rewards, PPO greedy
development evaluation, scripted baselines (`evaluate_baselines`), the imitation-run train/dev stats,
and the opt-in training diagnostics. `stats.successes` and `qualified_success` use the same profile-aware gate.
A native test runs one episode through `run_metrics` and `run_policy_episode` and asserts the same components
and the same `evaluate_cases` score.

## Diagnostics and report visibility (non-Legacy only; Legacy output is unchanged)

- `EvaluationStats.reward_components`: sums (`primary`, `survival`, `protected_asset`, `raid_progress`,
  `time_bonus`, `action_penalty`, `total`, awarded count, fraction sum) in baselines, report and checkpoint.
- Gradient history rows: `reward_profile`, `train_reward_components`, `development_reward_components` (means).
- Gradient training-episode diagnostics: `reward_profile` and full `reward_components` including
  `time_budget`, `time_fraction`, `time_status` and `credited_survivors`.
- ES history: `center_development_reward_components`.
- `report.json` `reward_contract`: gradient string beginning `success_time_v1: ...`; ES object with
  `schema: "ach-mission-effect-v2+success-time-v1"`, `profile`, formulas. Legacy strings and object are byte-identical.
- `config.reward_profile` appears in the checkpoint and report only when non-legacy.

## Identity, resume and Legacy parity

- Fields are `#[serde(skip_serializing_if = "RewardProfile::is_legacy")]`, so Legacy configs, fingerprints,
  checkpoints and rows serialize exactly as before. The profile enters `bundle_fingerprint` /
  `gradient_fingerprint` through the serialized config, so resume under a different profile is refused
  ("config changed since checkpoint"); both directions are tested for ES and PPO.
- Optimizer/RNG: reward code consumes no RNG and Legacy totals come straight from `score_outcome`
  (bit-compared over a grid). An explicit `"reward_profile": "legacy"` run produces a checkpoint and history
  identical to the omitted-profile run. Existing suites pass unchanged.

## Tests

RED (before the v1 branch was enabled; stub routed the new profile to Legacy math):

```powershell
$env:CARGO_TARGET_DIR='D:\code\BAR\adaptive-command-hierarchy\runs\ach-809\target'
$env:CARGO_INCREMENTAL='0'; $env:CARGO_PROFILE_TEST_DEBUG='0'; $env:CARGO_PROFILE_DEV_DEBUG='0'
cargo test -p ach-train --lib reward -- --test-threads=2            # 11 failed, 4 passed
cargo test -p ach-train --test reward_profile -- --test-threads=1   # 2 failed, 3 passed
```

GREEN (same environment):

```powershell
cargo test -p ach-train -- --test-threads=2
# lib 30, bin 1, gradient 7, gradient_training 8, reward_profile 5, training_smoke 1: all ok
cargo clippy -p ach-train --all-targets -- -D warnings                # clean
cargo fmt -p ach-train -- --check                                      # clean
```

Logs (small text) are in `runs/ach-849/`: `red-lib.log`, `red-integration.log`, `green-lib.log`,
`green-all.log`, `clippy.log`. Free space was 1.2 GB before, 779 MB after (shared target dir only);
no PPO campaign or training was run. rustfmt of the two new files ran after the last test run;
clippy `--all-targets` (which compiles the formatted code) ran after it and passed, and a final test
re-run was skipped because free space was already below the 800 MB build threshold.

New tests (18): faster Raid/Withdraw wins with nonzero action difference and per-tick monotonicity;
bounded bonus and the 25 percent action boundary; faster failure and a latch not retained get nothing;
Withdraw below the retention gate; Hold/Defend/Delay none; wrong mission, actor/referee disagreement, no clock,
out-of-deadline, reversed window, zero deadline, tick past the episode end; tick0/deadline/shifted-issue edges;
fastest extra casualty never beats slowest lower casualty (including reinforcement/clamped survivors and the Withdraw gate);
Legacy bit-identity; component math/names/totals; contract strings; one native episode through ES-eval and PPO-rollout
paths; config omission/roundtrip/unknown-profile rejection; explicit-legacy equals omitted (checkpoint, rows, report);
PPO v1 exact resume plus component visibility plus mismatch rejection in both directions; ES v1 exact resume plus report
plus mismatch rejection.

## What root must wire

1. **ACH-850 clocks.** `objective_success_ticks: [Option<u64>; 2]` was already present in the working tree on
   `EpisodeMetrics` and `PolicyEpisode` (`runner.rs`), and ach-train reads exactly those two fields
   (`ScenarioCase::reward` callers in `lib.rs` and `gradient_training.rs`). No shim was needed. If ACH-850 renames
   the field, change only those call sites. `tests/success_clocks.rs` (ACH-850) was not run by me.
2. **Issue tick.** `reward::ISSUE_TICK = 0` encodes today's `EpisodeConfig` (first actor poll). If orders are ever issued later,
   thread the real issue tick into `SuccessClock`.
3. **Config.** Add `"reward_profile": "success_time_v1"` to the fresh ES/PPO config; keep `"legacy"`/omitted for controls.
   Raid scenarios need `destruction_evidence: "witnessed"` for the actor/referee agreement (otherwise Raid wins earn no bonus).
   Only Raid and Withdraw scenarios can show a bonus; Hold/Defend/Delay results change only through the survivor credit.
4. **Fresh campaign.** Start new output directories; sources changed, so old checkpoints will not resume anyway
   (build identity), and Legacy and `success_time_v1` scores are not comparable. Do not compare `best_development_score`
   across profiles; baselines are re-scored under the selected profile.
5. **Not done (not owned).** `main.rs` help text and design docs do not mention the new key; add a line to the
   gradient/ES config docs and the training plan if desired. Consider whether `B / 1000` is enough PPO signal
   (see tradeoffs) before the long run.
