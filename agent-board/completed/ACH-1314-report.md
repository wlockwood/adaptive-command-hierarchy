# ACH-1314 report: independent review of the ACH-1306 scheduler integration

Status: REVIEW for Root. Worker: Claude board_1314. No Cargo, no Native/World, no training, no stage/commit/push.
Nothing was applied to the live tree; no shared Host file was edited.

## Verdict

The scheduler hunks of `ACH-1306-host-integration.patch` (Set B in `runner.rs`) are CORRECT against the live Host flow.
No defect was found in them, so no corrected replacement patch is delivered. `ACH-1314-host.patch` is a TEST-ONLY patch
stacked on the ACH-1306 patch that adds the Host coverage the page lists and ACH-1306 did not write (below).

## Where `admit()` sits in the live flow (traced)

`OpeningHost::update_inner` (`runner.rs` ~1103-1218, live line numbers):

1. snapshot, team step, safety, overdue cancels (none of it depends on refill);
2. `wake = event_driven_refill && refill_wake.observe(...)` (runner.rs:1209-1212);
3. ACH-1306 adds `refill = refill_budget.admit(tick, wake, periodic_due).refill()` here: the unit is charged INSIDE `admit`;
4. `begin_whole_job_frame_with_refill(&s, refill)` (whole_job_runner.rs:73): runs `prepare_economic_prefix`, sets
   `whole_job.economic_due = prefix.work_due(s, refill)`, and only if `economic_due || military_due` calls
   `prepare_capability_frame` (the military quote collection);
5. `append_economic_work(&s, refill)` (adaptive_runner.rs:187): `economic_due = prefix.work_due(s, refill)`; the only call
   to `choose_investment_offer` is at adaptive_runner.rs:685, after the due gate, the 64-plan bound, the bootstrap gate and the
   unsubmitted-work gate;
6. `assign_builder_work` / `append_incremental_extractor` use the RAW `wake`.

Findings:

- Charge precedes every off-cadence collection (frame quote preparation, offer scan, forecast, egress checks, decision).
- ONE bool feeds both consumers: frame `economic_due` (whole_job_runner.rs:91-95) and selection `economic_due`
  (adaptive_runner.rs:202) both evaluate `refill || tick.is_multiple_of(cfg.interval_ticks)` through
  `PreparedEconomicPrefix::work_due`. `periodic_due` in the patch is the same expression over `self.economic`, and the prefix's
  `cfg` is `self.economic.clone()` (adaptive_runner.rs:126), so they cannot disagree.
- Raw `wake` still drives builder utility and the non-economic extractor, so exhaustion cannot starve utility. The extractor
  call changed from `refill` to `wake`, which is value-identical to the old code.
- Coincident periodic wake: `CoincidentPeriodic`, not charged, `refill=false`, periodic pass runs via the cadence.
- A charged pass that later declines (plan_bound, bootstrap, unsubmitted work, zero authorization) stays charged, as the page asks.
- Every `choose_investment_offer` call pushes exactly one decision (also a defer on empty offers) and hard-errors at 256, so
  decisions <= periodic passes + admitted passes; the validated bound `periodic + allowance <= 256` is sound. The only other
  caller of `begin_whole_job_frame_with_refill` is the `#[cfg(test)]` wrapper with `refill=false`.

## Repeated-periodic-callback question (resolved from the actual Host)

- Is `work_due(true)` true for `Repeated`? Yes, in the module: `RefillAdmission::work_due` is `periodic_due || refill()`. But the Host
  never calls it (it is `#[allow(dead_code)]`); the patch passes `.refill()` (false for `Repeated`) into the existing
  `PreparedEconomicPrefix::work_due`, which adds the cadence itself. So no Host path is affected.
- Does the Host guarantee one callback per side per tick? YES, structurally. The only production caller of `Strategy::update`
  is `StrategyController::poll` (`d:/code/BAR/minibar/src/strategy.rs:935-949`, called once per side per world tick at
  `runner.rs:2577`): it returns early when `observation.tick < next_update_tick`, and after an update sets
  `next_update_tick = phase + (elapsed / interval + 1) * interval`, strictly greater than the polled tick. Duplicate and stale
  (earlier-tick) callbacks therefore never reach `update_inner`, hence never `admit`. `OpeningHost::new` is `#[cfg(test)]`;
  `from_prepared` has only the run loop and one `strategic_runner` test as callers.
- Second, independent guard: `RefillWake::observe` returns false for `tick <= last_tick` (refill_wake.rs:28), so even a direct
  double `update` yields `wake=false` and `admit` sees `NoWake`. `RefillTiming::Repeated` is unreachable through the Host; it is
  defense in depth for direct callers.
- Caveat (pre-existing, not introduced by ACH-1306): the periodic rule has no per-tick memory, so a caller that bypassed `poll`
  and called `update` twice on a periodic tick would run the periodic pass twice. The controller is the guard. The budget neither
  adds nor removes this (modelled in `characterization_a_poll_bypass...`). No correction is needed; an optional hardening is to
  make `RefillAdmission::work_due` return false for `Repeated`, or delete it, so a future caller cannot misuse it (module
  change, not delivered).
- No-wake calls record no tick: confirmed harmless, because `observe` itself de-duplicates ticks.

## Capture-bound implications (refines the ACH-1306 report)

- Census rows and site-witness status are per Host UPDATE, not per admitted pass: `prepare_economic_prefix` calls
  `begin_census` and every exit calls `finish_census` (an off-cadence tick already records an "off_cadence" row). So the
  allowance adds NO census rows (16384 cap unchanged); it changes an off-cadence row into a full evaluated row. The ACH-1306 text
  "one comparison-only census row per admitted pass" overstates; the row already exists.
- Per admitted pass the added work is: the full offer scan, forecast and egress checks in `append_economic_work` (non-whole-job);
  in whole-job mode the economic quote pool already runs on every update ("quote_only_pass_evaluated"), so the added work is
  one `prepare_capability_frame` (military collection) plus selection; and at most one `InvestmentDecision` plus one site-witness
  decision. Total added = `allowance x (per-pass bound)`. Per-pass bounds were not re-derived; witness-record caps were not inspected.
- `decision_interval_ticks > 1`: wakes are level-compared at each update, so skipped ticks coalesce into one charge; periodic
  passes only occur at update ticks that are cadence multiples, so the periodic bound is conservative.

## Configuration assumptions (nothing in shared config changed)

Allowance requires `event_driven_refill`, a Teacher policy, and `max_ticks/interval + 1 + allowance <= 256` (example: 9000 ticks,
interval 90 = 101 periodic, allowance <= 155). Default `AdaptiveEconomyConfig.interval_ticks` is 90. Open questions for Root remain
those in the ACH-1306 report (`opening_evidence.rs:208`, Teacher with a model, side without investment staying unmetered); ACH-1313 owns
config and validation.

## Delivered: `agent-board/ACH-1314-host.patch` (test-only, stacked on ACH-1306)

Apply AFTER `ACH-1306-host-integration.patch`. 4 files, +228/-0 (CRLF, matching sibling test files):

- `refill_budget_host_tests.rs` (new in ACH-1306): +1 `include!("refill_budget_scheduler_tests.rs");`
- `refill_budget_scheduler_tests.rs` (new, adaptive_runner::tests) - 6 tests, filter `refill_budget_sched_`:
  duplicate/stale polls on an off-cadence wake tick (one charge, one selection, no second step, `repeated_or_stale == 0`);
  duplicate/stale polls on a periodic tick (run once, no charge); skipped cadence ticks (cadence 4) coalesce one charge; completion
  is not a wake and activation charges one pass on a REAL economic host (ACH-1306's version used `economic = None`, which production
  cannot meter); blocked candidate (bootstrap gate) is charged and later quiet ticks do not recharge; exhausted budget leaves the
  periodic pass byte-equal to an unmetered host (plans, steps, decision strings).
- `refill_budget_whole_job_tests.rs` (new, strategic_runner::tests) - 2 tests, filter `refill_budget_whole_job_`: admitted charge =>
  frame `whole_job.economic_due == true`; exhausted => `economic_due == false`, no job, no charge.
- `strategic_runner.rs`: +1 `include!("refill_budget_whole_job_tests.rs");` after line 796. This is a shared Host file; Root may
  instead move the include elsewhere (reconcile with ACH-1313 as needed).

Not covered (still needs reachable-history fixtures): a real source-priced candidate beside fundable donor work; a safety refusal on a
real unsafe site under a metered budget. Only the bootstrap-gate decline and zero authorization are exercised.

## Exact base hashes (sha256)

- `runner.rs` 4475103ac5f07db1f57bbe71a8404d337b909042008a4aaaef24f1123ef28454
- `adaptive_runner.rs` 723d7757c4909b07e293a97ceee1bc02adf5f3c9ae5442f2d9b0fe3c73fe1715
- `investment_runner.rs` 1f37859d869842caa3ffb5af83b9693d900899e526f060ddc097b289e27bc5de
- `builder_work.rs` d626b2ae547e848129738452dfb96190cd59d57b697068d43c7b7c13cd64401f
- `mod.rs` 7c490c1964f0a40b108aaba434952432ae278a8a48fdd215cc3b14cc18134555
- `completed_history_capture_tests.rs` f08ca17af7ac3ae5e7379a326ecb4ab962202cbb5bf72db5610665bddaa55dba
- `strategic_runner.rs` 504ddde7800368093e8ddab3b571e82b155b9ecc560891de1f908dddb8eacd96 (the only live file my patch touches)
- `refill_wake.rs` f31a1211dff56c1bcdaada439517462c1e5a9078712a703cd19d0575743c95db; `whole_job_runner.rs` ca66743573f3305795e264dffb968ac39df398f7ec2650ca9fd5a97fd0302e5f (read only)
- `investment_refill_budget.rs` c7d5c85c5637e13de068562317a32f75b31c87e4a29e8ae584dc808358172391
- `ACH-1306-host-integration.patch` e3d7da53e6403b9c134c9342a367f2c5f063702497f67e5120c217411cb81eea
- `ACH-1314-host.patch` fc1e6b291e2eb22c05fd08f350b89a81c98bcf646adf368b45a9565cf48dba8e

All of the ACH-1306 host-file hashes equal `runs/ach-1306/patchwork/live-sha256-at-final-patch.txt`.

## Commands and results

| Command | Result |
| --- | --- |
| `git apply --check --whitespace=nowarn agent-board/ACH-1306-host-integration.patch` (live tree) | rc=0 |
| scratch `runs/ach-1314/patchwork/a` = live copies + ACH-1306 patch (`git apply` in the scratch dir) | applied |
| `git apply --check` then `git apply` of `ACH-1314-host.patch` in a copy of that scratch | both OK; result identical to `patchwork/b` (`diff -rq`) |
| `git apply --check --include=.../strategic_runner.rs agent-board/ACH-1314-host.patch` (live tree) | OK (the other three files need ACH-1306 first, so a whole-patch live check correctly fails with "No such file") |
| `git apply --numstat agent-board/ACH-1314-host.patch` | +1, +177, +49, +1 |
| `rustfmt --edition 2024 --check` on both new test files | rc=1, 0 `error` lines (formatting diffs only; parse OK; syntax check only) |
| `sh runs/ach-1314/harness/run_model.sh` (plain `rustc --test`, rustc 1.100.0, real module copied byte-identical, serde stand-in) | 24 passed, 0 failed: the 13 module tests plus 11 scheduler-model tests |

The model (`runs/ach-1314/harness/sched_model.rs`) restates `StrategyController::poll`, `RefillWake::observe` tick dedup and the patched
`update_inner` decision (wake, periodic_due, admit, economic_due) and checks: update at most once per tick and never for stale ticks;
duplicate/stale polls charge and select once on wake and periodic ticks; charge precedes the collection event of the same tick;
`Repeated` unreachable via the wake path; `work_due(true)` true for `Repeated` (characterization); periodic passes unchanged and extra
passes exactly the allowance over a 9000-tick horizon with duplicate and stale polling; unmetered equals the old rule; cadence-4
coalescing. It is a model of pure logic, not the Host.

## NOT run / uncompiled

- Cargo (build, clippy, any test), Native, training: not run. The 8 new Host tests and the ACH-1306 Host code/tests are UNCOMPILED and
  UNRUN; names like `E::Completed`, `OwnUnit`, `StrategyCadence::new(4, 0)`, `h.whole_job.economic_due` and the paths
  `crate::opening::investment_refill_budget::RefillBudget` are taken from neighbouring tests and may need small type fixes.
- The whole-job tests assume the first poll at tick 181 observes a wake (an unproven fixture assumption) and that 181 is off the
  periodic cadence; if the fixture's builders are busy, the admitted-case test will fail on the counter and needs a wake source.
- Root should run only named filters: `refill_budget_sched_`, `refill_budget_whole_job_`, `refill_budget_`, `refill_wake_`.

## Files

- `agent-board/ACH-1314-host.patch`, `agent-board/ACH-1314-report.md`
- Scratch: `runs/ach-1314/{harness,build,patchwork,rustfmt-*.log}`
