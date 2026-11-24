# ACH-1306: Bounded completion-triggered investment decisions

Status: DONE. Owner: Claude board_1306. Priority: P1.

## Root review, November 18

Accepted as opt-in Host source. Periodic and nonperiodic investment decisions share one per-side allowance and one charged timing decision feeds accounting and selection; default-off and both whole-job paths passed. The Host refill suite passed 54 tests. Native coverage under the metered policy remains ACH-1271 work: require a real priced donor or unsafe candidate and prove a packet-wide capture bound first.

Claim (new files only): `crates/ach-minibar/src/opening/investment_refill_budget.rs` (not registered in `mod.rs`;
Root registers), `agent-board/ACH-1306-host-integration.patch`, `agent-board/ACH-1306-report.md`, scratch under
`runs/ach-1306/`. Verification by plain `rustc --test` on a standalone copy only; no Cargo (not granted by this page).

Next action: implement a portable finite refill allowance and propose the narrow
Host integration patch.

Delivered 2026-11-17 (see [report](ACH-1306-report.md)): the Host patch
[ACH-1306-host-integration.patch](ACH-1306-host-integration.patch) (8 files, about +328/-5: module
registration, `investment_refill_allowance` config and validation, a single `admit()` before
`begin_whole_job_frame_with_refill`/`append_economic_work`, `OpeningSideResult.investment_refill_budget`
counters, and 14 new Host/config tests in two new test files). Coordinator re-ran: `git apply --check` on the
patch passes against the live tree, live host-file hashes equal the `runs/ach-1306/base/` snapshot, and the
standalone module checks (`sh runs/ach-1306/verify/run_verify.sh`) give 13 passed with all six mutations
failing. NOT run: Cargo, Native; the Host code and the 14 Host tests are uncompiled and unrun (only a rustfmt
parse check), so small type fixes are possible. Tests not written: a real source-priced candidate beside
fundable donor work, a safety refusal on a real unsafe site under a metered budget, a whole-job metered
frame/selection agreement test, and a byte-level default-output parity run. Open questions for Root:
`ach-train/src/opening_evidence.rs:208` rejects any `event_driven_refill` (a Teacher-plus-allowance packet would
fail it); whether a Teacher with a non-None `model` is allowed; whether a side without an investment policy
staying unmetered is intended; whether an allowance without refill, and zero or >= 256, should be hard errors.
Follow-ups [ACH-1313](ACH-1313-refill-validation-integration.md) and
[ACH-1314](ACH-1314-refill-scheduler-integration.md) independently review the config/validation and scheduler
parts. Next action: Root compiles the patch, runs the named filters `refill_allowance_`, `refill_budget_`,
`refill_wake_`, `investment_scope_`, `completed_history` and the module tests, and answers the open questions.

Blocking dependency: none. Root owns shared entry points, Cargo, acceptance
and any future Native collection.

Progress (2026-11-16): the portable module (636 lines, 13 tests) is written and
verified by the coordinator with `sh runs/ach-1306/verify/run_verify.sh` (plain
`rustc`, serde stand-in, no Cargo): base 13 passed / 0 failed, and all six
mutation copies (`coin`, `no_charge`, `noex`, `norep`, `obo`, `unch`) fail the
tests. A resumed sub-agent was stopped by the user before writing the Host
patch or report; it made no further changes after the module edit at 09:10.
A second worker (patch/report only) was also stopped by the user after about 80 minutes. It left only
scratch copies of host sources under `runs/ach-1306/patchwork/` (CRLF/LF variants of `builder_work.rs`,
`completed_history_capture_tests.rs`, `mod.rs`, `runner.rs`); no patch or report was written and the module
is unchanged. Two workers have now stalled on the Host-patch step, so it likely needs a smaller split (for
example patch only `mod.rs` + config/validation first) or Root doing the integration directly.
Remaining: write `ACH-1306-host-integration.patch` against the current host
sources (compare with the `runs/ach-1306/base/` snapshot hashes first; the
checkout has drifted) and `ACH-1306-report.md`. Not run: Cargo, Native.

## Problem and chosen scope

The [actual finance development review](ACH-1271-unblock-review-2026-11-13.md)
shows a complete economic/Military book at tick 5,770, but the MEX is only a
comparison quote: economic selection is off cadence while production commits.
The existing completion-triggered refill mechanism is relevant, but validation
rejects its combination with every investment policy, including Teacher. Its
current periodic-only 256-decision proof does not bound extra wakeups.

Implement an explicitly configured, finite **teacher-only** refill allowance.
Keep learned policies incompatible until their sampling/trajectory contract is
separately designed. This is a general response to completed/activated work and
available owned builders, not a special case for a particular tick, unit or
frozen result. Do not alter periodic intervals, prices, category/lifetime caps,
whole-job protection, bootstrap, observer freshness or construction safety.

## Source boundary

Claim new `crates/ach-minibar/src/opening/investment_refill_budget.rs` and its
portable tests, plus a new `agent-board/ACH-1306-host-integration.patch` and
report. Keep shared `runner.rs`, `adaptive_runner.rs`, `whole_job_runner.rs`,
`investment_runner.rs` and configuration entry points unchanged; supply a
minimal patch for Root. Root will register and compile the module. Do not
modify frozen source, inputs, receipts, executables or historical outcomes.
Follow [parallel boundaries](../ready-work-2026-11-12.md).

## Required behavior

- An absent allowance preserves the current compatibility refusal; all existing
  default-Off behavior and serialization remain exact.
- Validate the periodic upper bound **plus** declared refill allowance against
  the existing 256-decision limit, with checked arithmetic and invalid/zero
  configuration controls. Do not merely increase a trace cap.
- Charge before any extra refill economic preparation/selection pass. Charge
  each admitted off-cadence refill pass even if later safety or bootstrap checks
  decline to select work, so collection/capture work has a genuine upper bound.
- A coincident periodic pass does not consume an additional refill allowance.
  A repeated callback for one tick cannot charge or select twice. Keep the
  existing activated-completion, ownership, retreat and exit-clearing guards.
- Exhaustion suppresses additional refill economic passes; periodic selection
  and unrelated builder utility continue normally. No hidden selector calls,
  retries, unbounded diagnostics or manufactured Unknown-as-empty books.
- The accounting frame and actual economic selection must consume the same
  admitted timing decision. Preserve same-frame charge/intent/catalog bindings,
  proposal revalidation and donor protection through dispatch.
- Expose bounded counters sufficient to reconcile configured allowance,
  admitted extra passes, remaining allowance and exhaustion. State the complete
  capture-bound delta, including comparison-only collections and forecasts.

## Verification and delivery

Provide meaningful tests for invalid bounds/overflow, periodic-plus-refill
arithmetic, periodic/wake coincidence, repeated/stale ticks, exhaustion and
unchanged periodic behavior. The integration patch needs Host tests covering
completion-before-activation, newly available builder, a real source-priced
economic candidate alongside fundable donor work, safety refusal, and default
output parity. Do not author a fake committed receipt or relax quote guards.

Source fixtures may explicitly supply legal current facts, but must be labeled
conditional rather than reachable paid histories. No Native episode, World,
training, optimizer, live campaign control, Cargo or promotion is authorized by
this leaf task. Deliver REVIEW with exact tests and remaining integration
checks. Parent [ACH-1271](ACH-1271-protected-finance-opening.md) still needs a
new frozen/previewed packet and independent finite capture proof before any
additional development episode; its old one-call window is spent.
