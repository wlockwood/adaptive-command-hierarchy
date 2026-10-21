# ACH-853 report: strict casualty ordering past the initial roster size

Status: DONE. Only `crates/ach-train/src/reward.rs`, `crates/ach-train/tests/reward_profile.rs`, this
report and my ACH-853 index row were edited. Nothing is required of root to make the fix take effect
(all consumers already go through `ScenarioCase::reward` -> `reward::score_components`).

## Verdict

The verified defect was real: with `credit = min(surviving, N - losses)` saturating at 0 for
`losses >= N`, a reinforced Raid with losses N and N+1 (equal survivors) had identical survival (0), so the
faster extra-loss result won from the time bonus (RED log: N=1 alive=1, 1->2 losses, slow 1019.25 vs fast
1023.0; Withdraw lost to the action tie-breaker the same way). Fixed with the explicit excess-loss debt
named in the task.

## Exact formula (`success_time_v1`, survival component only)

```text
N          = max(initial_combat, 1)
credit     = min(surviving_units, initial_combat - losses)     (unchanged ACH-849, saturating)
excess     = max(losses - initial_combat, 0)                   (losses the saturated credit cannot see)
debt       = (12 / N) * excess
survival   = 12 * clamp(credit / N, 0, 1) - debt               (can be negative)
total      = primary + survival + protected_asset + raid_progress + time_bonus - action_penalty
```

Everything else is unchanged (primary, B = 3/N, time bonus, action penalty <= B/4, Withdraw credited gate).
For `losses <= initial_combat` the debt is 0, so the existing normal-roster formula is bit-for-bit what
ACH-849 produced. Past the roster every further loss costs exactly `12/N` (tested to 1e-9 for N in
{1,2,4,12}, losses N-1..N+4). Reason: the largest possible time + action advantage is `B + B/4 = 3.75/N`,
strictly below `12/N`, so the one-casualty ordering now holds at every loss count with reinforcements, not
only while `losses < N`. The ordering claim was not weakened.

Disclosure kept from ACH-849 (training-profile qualification, unchanged by this task): the Withdraw 75
percent gate uses `credit`, not raw `surviving_units`, so under `success_time_v1` a reinforced Withdraw that
lost >= 2 of 4 does not qualify even though Legacy would qualify it. Consequently for Withdraw with
`losses >= N` the outcome is unqualified (primary 0, no time bonus) and ordering comes from the debt plus
the action tie-breaker.

## Where it is exposed (code, contract, diagnostics)

- `reward.rs` module docs and `excess_losses` / `excess_loss_debt` helper docs state the formula and reason.
- `RewardComponents` gained `excess_loss_debt` (positive magnitude, informational, ALREADY inside `survival`;
  not subtracted again) and `excess_losses`; `RewardTotals` gained `excess_loss_debt` (with `#[serde(default)]`
  so older serialized totals still load) and `means()["excess_loss_debt"]`. The sum identity
  `primary + survival + protected_asset + raid_progress + time_bonus - action_penalty == total` is unchanged
  and tested with negative survival. Legacy reports 0 for both and its `total` stays `score_outcome` bit-for-bit.
- `gradient_contract(SuccessTimeV1)` string now says `survival 12*credit/N - (12/N)*max(losses-initial_combat,0)`.
  `es_contract(SuccessTimeV1)` has a new `excess_loss_debt` formula key. The Legacy strings are untouched.

## Tests

RED (before the fix; `runs/ach-853/red-lib.log`):
`cargo test -p ach-train --lib reward` -> 15 passed, 3 FAILED:
`extra_loss_stays_strictly_worse_past_the_initial_roster_size`,
`each_extra_loss_costs_exactly_one_casualty_gap_in_the_saturated_branch`,
`huge_loss_counts_remain_finite_and_ordered`.
GREEN (`runs/ach-853/green-lib.log`, `green-integration.log`, `green-full.log`, `clippy.log`, `fmt.log`):

- `cargo test -p ach-train --lib reward` -> 19 passed.
- `cargo test -p ach-train --test reward_profile` -> 6 passed.
- `cargo test -p ach-train` (after the last rustfmt pass) -> 34 lib + 1 main + 7 + 8 + 6 + 1 passed, 0 failed.
- `cargo clippy -p ach-train --all-targets -- -D warnings` clean; `cargo fmt -p ach-train -- --check` clean.

New tests (reward.rs unit module): fastest/cheapest extra-loss vs slowest/most-expensive fewer-loss, Raid and
Withdraw, N in {1,2,4,12}, alive in {1,2,7}, fewer in N-1..=N+3 (so the N-1/N/N+1 boundaries), reinforcements
alive and all other facts equal; exact 12/N gap per extra loss; huge losses (`usize::MAX`, 1e6) finite and
ordered; exact boundary component values (N=4 losses 3/4/5/6 -> survival 3, 0, -3, -6), sum identity, totals/means,
degenerate `initial_combat = 0`, Legacy unaffected, contract strings. Integration (`reward_profile.rs`): the
same ordering through the public `ach_train::reward` API, and the PPO diagnostics/history rows expose
`excess_loss_debt`. Note: the integration ordering test was not separately run RED (it is the same logic as
the RED unit test, which failed pre-fix).

## Review findings (no defects left in owned files)

1. One helper: `ScenarioCase::reward` (lib.rs:~248) is the only caller of `reward::score_components` and is used
   by greedy train/development evaluation, scripted baselines (lib.rs:~738) and PPO sampled rollouts
   (gradient_training.rs:~794); diagnostics reuse that same `RewardComponents` (and `goal_qualified_for`
   with the component's own profile). ES/PPO equality on the same native episode is covered by the existing test.
2. Clocks cannot buy failure: `assess_time` requires profile-qualified goal, matching mission, actor+referee
   completion, valid window and `tick <= min(deadline, expires)` before any bonus; failures and
   Withdraw-below-gate get 0 (existing tests, still green). Excess-loss debt does not interact with the clock.
3. Duration missions (Hold/Defend/Delay): `MissionIneligible`, bonus 0, early == late total (tested). The debt is
   a survival term and applies to them under the profile too, which is the intended casualty ordering.
4. Default Legacy: `Legacy` branch unchanged; bit-identical test over missions/survivors/actions still passes,
   Legacy config serialization omits the profile key.
5. Diagnostics math: `survival` is the net component, so the visible components still sum to the total.
6. Residual limits (documented, not changed): (a) a corrupt outcome with `surviving_units = 0` and
   `losses = N-1` vs `N` has equal credit and no debt (0 survivors with a partial roster is not reachable when
   reinforcements are non-negative); (b) beyond ~1e15 losses `f64` cannot resolve a unit step (finite and
   monotone non-increasing, strict ordering tested to 1e6); (c) Legacy keeps its clamp-based tie, intentionally.

## What root must do / know

- No wiring required; no lib.rs/gradient_training.rs change is needed.
- Semantic change for `success_time_v1` only when `losses > initial_combat`, which is rare. If any existing
  `success_time_v1` run/checkpoint contains such episodes, resumed scores would differ from the frozen record;
  profile name and config fingerprint are unchanged (new campaigns are unaffected). Root may want to mention the
  amended contract in the next campaign doc; the report `reward_contract` strings already carry the formula.
- Root still owns workspace, native and campaign checks.
