# ACH-1314: Integrate bounded teacher refill scheduling

Status: DONE. Owner: Claude board_1314. Priority: P1.

## Root review, November 18

Accepted in live Host scheduling. Off cadence avoids a full scan; the periodic baseline, physical wake sources and a shared charged decision are tested, including both whole-job paths. All 54 refill tests passed. The separate comparison capture keeps its own cadence/limits; a real metered donor/unsafe-site case remains for ACH-1271.

Blocking dependency: none for review; the patch needs ACH-1306's patch applied first.

Delivered 2026-11-17 (see [report](ACH-1314-report.md)): independent review of the ACH-1306 scheduler hunks, which
found no defect, plus a test-only patch [ACH-1314-host.patch](ACH-1314-host.patch) (4 files, +228/-0: 8 new Host
tests in `refill_budget_scheduler_tests.rs` and `refill_budget_whole_job_tests.rs`, `include!` lines, and one
shared-file hunk in `strategic_runner.rs` that Root may move). Coordinator re-ran
`sh runs/ach-1314/harness/run_model.sh` (plain `rustc --test`: 24 passed, 0 failed; a model of the pure
poll/wake/admit/economic_due logic, not the Host) and `git apply --check --include='*strategic_runner.rs'` on
the patch (OK; the whole patch only checks after ACH-1306's patch is applied, which the worker verified on
scratch copies). NOT run: Cargo, Native; the 8 new Host tests and ACH-1306's Host code are uncompiled.
Findings: `admit()` runs right after `refill_wake.observe`, before `begin_whole_job_frame_with_refill` and
`append_economic_work`; one bool feeds both frame and selection. The repeated-periodic question is resolved:
`RefillAdmission::work_due(true)` is true for `Repeated`, but the Host never calls it (it passes `.refill()`,
false for `Repeated`), and the Host guarantees at most one update per side per tick via
`StrategyController::poll` (`minibar/src/strategy.rs` 935-949) plus `RefillWake::observe` (tick <= last_tick),
so `Repeated` is unreachable through the Host (defense in depth; optional hardening is to make `work_due` false
for `Repeated`). Capture-bound correction to the ACH-1306 report: census rows and site-witness status are per
Host update, not per admitted pass, so the allowance adds no census rows; each admitted pass adds the offer
scan, forecast and egress checks, one `prepare_capability_frame` call in whole-job mode, and at most one
decision and one site-witness decision. Not covered: a real source-priced candidate beside donor work, a safety
refusal on a real unsafe site; the whole-job tests assume the first poll at tick 181 observes a wake and is off
cadence (unproven for that fixture). Next action: Root applies ACH-1306 then this patch, runs named filters
`refill_budget_sched_`, `refill_budget_whole_job_`, `refill_budget_`, `refill_wake_`, and reconciles with
ACH-1313.

Next action: claim this ticket and prepare the scheduler portion of
[ACH-1306](ACH-1306-budgeted-investment-refill.md), independently of ACH-1313.
The standalone budget module and `agent-board/ACH-1306-host-integration.patch`
already exist; inspect both and the live Host flow before preparing corrections.

Claim only new files `agent-board/ACH-1314-host.patch`,
`agent-board/ACH-1314-report.md`, and independent scratch paths. Do not edit
shared Host files. A single admitted timing decision must feed both accounting
and the real economic selection; charge before any off-cadence collection,
avoid duplicate selection per tick, avoid charging coincident periodic work,
and preserve periodic work, utility, ownership and safety gates at exhaustion.
Report capture-bound implications and add meaningful Host-level tests for
completion versus activation, blocked candidates, coincident/repeated ticks and
exhaustion. State configuration assumptions rather than modifying shared config;
Root reconciles this patch with ACH-1313. Record exact base hashes and commands.
Specifically check repeated periodic callbacks: `RefillAdmission::work_due(true)`
returns true even when timing is `Repeated`, and no-wake calls do not record a
tick. Establish whether the actual Host guarantees one callback per side/tick;
otherwise correct the integration and test duplicate and stale periodic calls.

No native episodes, training, Cargo, frozen artifact edits or promotion. A
conditional fixture cannot demonstrate a reachable paid opportunity.
