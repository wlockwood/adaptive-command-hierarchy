# ACH-1306 report: Host integration patch (third attempt)

Status: REVIEW for Root. No Cargo, no Native, no stage/commit/push, patch not applied to the live tree.

## Delivered

- `agent-board/ACH-1306-host-integration.patch` (465 lines, 8 files, +328/-5), line endings preserved per file
  (`runner.rs`, `adaptive_runner.rs`, `investment_runner.rs`, `builder_work.rs`, `completed_history_capture_tests.rs`
  are CRLF in the working tree; `mod.rs` and the two new test files are LF). Generated from the CURRENT live files
  (hashes in `runs/ach-1306/patchwork/live-sha256-at-final-patch.txt`; they equal the `runs/ach-1306/base/` snapshot
  hashes, `mod.rs` equals the earlier patch-time hash, so the checkout had not drifted from the snapshots).
- Rebuild: `sh runs/ach-1306/patchwork/tools/run_all.sh` (step1.py, step2.py, step3.py, mkpatch.sh; scratch trees
  `runs/ach-1306/patchwork/cur/{a,b}`).

### Set A: registration, config, validation
- `mod.rs`: `mod investment_refill_budget;` and `pub use investment_refill_budget::RefillCounters;`.
- `builder_work.rs`: `BuilderScheduling.investment_refill_allowance: Option<u64>`
  (`skip_serializing_if = "Option::is_none"`, so default serialization and `is_default()` are unchanged).
- `runner.rs` `OpeningConfig::validate`:
  - allowance without `event_driven_refill` is refused; allowance with no investment policy on either side is refused;
  - refill + investment is refused (original message, unchanged) unless an allowance is declared AND that side's
    policy behavior is `Teacher`; Greedy/Sampled stay refused with the original message;
  - when refill is on, the old `max_ticks / interval + 1 > 256` check is replaced by the module's
    `validate_decision_bound(max_ticks, interval_ticks, allowance)` (checked arithmetic, zero/overflow/256 refused,
    periodic + allowance <= 256). With refill off the original expression and message are untouched.

### Set B: runner integration
- `OpeningHost.refill_budget: RefillBudget`, built in `OpeningHost::new` as
  `RefillBudget::new(config.investment_for(side).and(builder_scheduling.investment_refill_allowance))`, so it is
  metered only on a side with an investment policy AND a declared allowance; every other host is `unmetered()`
  (exact previous behavior, `counters()` is `None`).
- The single call site (`runner.rs`, just after `refill_wake.observe`): `wake` = the existing validated observation;
  `periodic_due` = `s.tick.0.is_multiple_of(economic.interval_ticks)` (same expression `work_due` uses);
  `refill = self.refill_budget.admit(tick, wake, periodic_due).refill()`. The charge is taken here, before
  `begin_whole_job_frame_with_refill` and before `append_economic_work`. BOTH the accounting frame and the economic
  selection receive this one `refill` value, so they consume the same admitted timing (`work_due` is evaluated from it
  in both places; no second decision exists).
- Raw `wake` (not `refill`) still drives `assign_builder_work` and `append_incremental_extractor`, so unrelated
  builder utility and the non-economic extractor path are unchanged, including after exhaustion.
- Counters: new `OpeningSideResult.investment_refill_budget: Option<RefillCounters>` (skipped when `None`), filled from
  `host.refill_budget.counters()`; fixture literal in `completed_history_capture_tests.rs` gets `: None`.
  `RefillCounters` = configured, admitted, remaining, exhausted, exhausted_at_tick, coincident_periodic,
  repeated_or_stale, suppressed_after_exhaustion; `reconciles()` asserts `configured == admitted + remaining`.

### Set C: Host tests (written, NOT compiled or run)
- `investment_refill_budget_config_tests.rs` (included into `investment_runner::tests`):
  absent allowance keeps refusal; Teacher + allowance accepted and only the investing side is metered; allowance needs
  refill and a Teacher policy; greedy/sampled stay refused; bounds `0/256/257/u64::MAX` refused, `256 - periodic`
  accepted, `257 - periodic` refused with "plus refill allowance"; default serialization omits the field and a
  declared value round-trips.
- `refill_budget_host_tests.rs` (included into `adaptive_runner::tests`, reusing `refill_host`, `refill_economic_host`,
  `refill_bridge_job`, `reposition_wake_poll`): admitted wake offers power off cadence and charges once (3 -> 1/2);
  exhausted allowance yields no economic step and counts suppression; an admitted pass that selects nothing
  (zero authorization) is still charged; a wake on the periodic cadence is not charged; completion before activation
  charges nothing and activation charges once, income does not charge; newly available builder charges once and a
  repeated tick cannot charge again; exhaustion does not stop builder repair utility; unmetered host keeps the old
  economic pass and reports no counters.

## Commands and results

| Command | Result |
| --- | --- |
| `sh runs/ach-1306/patchwork/tools/run_all.sh` | step1/2/3 applied; `git apply --check --whitespace=nowarn agent-board/ACH-1306-host-integration.patch` against the live tree: `APPLY-CHECK OK` |
| `git apply --numstat` | adaptive_runner +1, builder_work +5, completed_history_capture_tests +1, config tests +95 (new), investment_runner +1, mod +2, host tests +173 (new), runner +50/-5 |
| `rustfmt --edition 2024 --check` on the patched `runner.rs`, `adaptive_runner.rs`, `investment_runner.rs`, `builder_work.rs`, `mod.rs` and both new test files | no parse errors (only the expected "couldn't find child module" for the partial scratch tree; the two test files report only formatting diffs, rc=1, zero `error` lines). This is a syntax check only, not type checking. |

The portable module and its verification (`runs/ach-1306/verify/run_verify.sh`) were not touched or re-run.

## Capture-bound delta (when the allowance is declared)

- Extra off-cadence economic passes per side: at most `A` (the allowance), with `periodic_upper_bound + A <= 256`
  enforced at config validation. Absent allowance: delta is zero and refill+investment is still refused.
- Each admitted extra pass can add, within existing per-pass limits only: one `InvestmentDecision` (still hard-capped at
  256 in `choose_investment_offer`), one comparison-only quote/forecast/offer-census row (census cap 16384 unchanged),
  one site-witness record, and the existing whole-job quote collection of one frame. A coincident periodic wake adds
  nothing; repeated/stale and post-exhaustion wakes add nothing. Total extra capture work is therefore
  `A x (per-pass bound)`; the per-pass bounds themselves are the existing ones and were not re-derived here.
- One new bounded result field (`RefillCounters`, 8 scalars) per metered side; absent otherwise.

## NOT run / NOT done

- Cargo (build, clippy, any test), Native, training: not run. Nothing here is compiled; the Host code and the
  tests are unverified beyond a rustfmt parse. Expect possible small type fixes (e.g. field visibility in the
  `investment_runner` tests, the `armck` fixture fields, `OwnUnit`/`Tick` imports resolve via the existing `use super::*`).
- Not written (page test list): a real source-priced economic candidate alongside fundable donor work, and a
  safety-refusal case with a real unsafe site under a metered budget. Both need the reachable-history fixtures and
  must be labeled conditional; only the zero-authorization decline is covered.
- Not written: a whole-job (`whole_job_enabled`) metered test proving the frame's `economic_due` and the selection's
  `work_due` agree; by construction both read the one `refill` value, but no test exercises that path.
- Not written: byte-level default-output parity run on a real unmetered scenario (only serialization omission and
  the unmetered economic-pass equivalence are tested).

## Checks and decisions remaining for Root

1. Apply the patch (`git apply`, CRLF-aware) and compile; run named filters only: `refill_allowance_`,
   `refill_budget_`, `refill_wake_`, `investment_scope_`, `investment_refill_budget::` (module), `completed_history`.
   Whole-package runs are barred by the memory note.
2. `ach-train/src/opening_evidence.rs:208` still rejects any `event_driven_refill` as an "unsupported learned decision
   clock". That is correct for learned evidence, but a Teacher+allowance packet will fail that validator if it is
   expected to pass through it; decide whether Teacher evidence needs a separate path. Not changed.
3. Decide whether Teacher with a non-`None` `model` should be allowed (currently any `behavior == Teacher` is; the model
   does not affect Teacher action selection but is recorded).
4. A metered budget is created only when this side has an investment policy; a side without one running refill stays
   unmetered by design. Confirm that is the intended scope.
5. Strictness choices to confirm: allowance without `event_driven_refill` is a hard validation error; allowance >= 256
   or zero is rejected by the host and the module.
6. Parent ACH-1271 still needs a new frozen/previewed packet and independent finite capture proof before any episode.

## Files

- `agent-board/ACH-1306-host-integration.patch`, `agent-board/ACH-1306-report.md`
- Scratch only: `runs/ach-1306/patchwork/{tools,newfiles,cur,live-sha256-at-final-patch.txt}`
