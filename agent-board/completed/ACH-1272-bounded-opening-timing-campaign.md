# ACH-1272: bounded extended opening timing training

Status: DONE. Owner: Codex root / integration.

## Root review, November 18

Accepted the runnable campaign plumbing and no-launch preparation. The fresh 12-call / one-update contract passed deep check with exact auditor helper/sibling pins, declared peak 24,817,696,768 bytes and no process launch. The prior helper drift regression is fixed; all 92 timing tests passed and retained audit/converter compatibility had already matched 83 rows. Fresh collection and optimization remain gated by an exact reviewed execution receipt under ACH-1217; no launch follows from this source closure.

## Root action follow-up, November 18

Next action: build a fresh finite contract using the corrected and fully pinned raw-intake helper closure, then run contract check before any registration. The reviewed v2 auditor actually reprocessed retained call-16 in read-only mode. All 83 original rows matched the real converter, and both digests match result/manifest bytes. The runner now refuses a missing manifest digest or a different result digest before conversion/compaction; these regressions were red before the fix. All 91 opening timing tests pass. Old contracts/budgets were not reopened.

## Root review, November 18

Reviewed actual frozen `call-16/raw-audit.json`: its `structural_valid`, `outcome_gates`, `original_rows`, `coverage` and `forecast_capture` envelopes agree with the expected shape. Replaying the exact v5-pinned `raw_intake.py` against the frozen call in read-only mode refused `consumed value drift`: the nested actor parameter array is serialized as short f32 decimals in the scenario and expanded decimals in the resolved config. That prevents reuse of this exact audit closure even though its retained output envelope matches. Next: prospectively compare declared actor operands by exact f32 bits while preserving strict identity checks elsewhere, exercise actual producer/consumer bytes, and review a fresh finite contract. No frozen bytes or ledgers were changed.

**Delivered (Nov 13):** prepare/check/run/fake-run runner under
`tools/opening_timing/` (code, five `test_*.py`, `test_support.py`,
`fixtures/example-spec-native.json`). [Report](ACH-1272-report.md) has CLI
examples, controls and limits. Coordinator reran
`python -B -m unittest test_contract test_credit test_compaction test_engine test_cli`
from `tools/opening_timing`: 90 tests OK (85 s). `git status` shows only the new
`tools/opening_timing/` and the report as additions; the already-dirty
`tools/overnight_fixed_training.py` was modified before this task and is not in the claim.
Only fake children were used: no Cargo, Native, real converter, learner or
audit was run. Interfaces to the real Rust CLIs, converter binding (five of
eight identity keys must be supplied in the spec) and raw audit are inferred
from source/pilot Python and unverified. The example spec is a placeholder
field list, not a contract.

**Next action:** Root reviews the code and report, then verifies interfaces
against the real Rust converter/learner and the real audit output, and if
satisfied writes a finite contract and `ACCEPTED_ACH1272_CAMPAIGN_CONTRACT`
receipt before any Cargo/Native window.
**Blocking dependency:** Root review; actual execution additionally needs a
Root-reviewed finite contract, Cargo and Native window (Root-owned).

**Claude file claim (new files only):** `tools/opening_timing/**` (modules,
`test_*.py`, `fixtures/` small portable JSON) and
`agent-board/ACH-1272-report.md`. No edits to `tools/overnight_fixed_training.py`,
`tools/opening_config_consumption.py`, Rust source, `runs/` frozen artifacts or
the closed pilot at `runs/ach-opening-timing-minipilot-20261111/`. No Cargo,
Native, training or commit.

The [timing pilot](2026-11.md#ach-1265) demonstrates 30 eligible samples,
one reward-driven update and four neutral held-out pairs. Build the smallest
reusable campaign runner that can collect repeated on-policy opening batches,
update the existing four-action actor and evaluate a locked candidate. This is
the narrow MEX/Power timing slice; broad LLT/finance coverage remains unqualified.

Own new canonical Python modules/tests under `tools/opening_timing/` and portable
small fixtures, plus a concise report. Do not overlap Root's
`overnight_fixed_training.py`, `opening_config_consumption.py` or Rust source.
Read the approved hierarchy/training architecture and the pilot's actual source
before implementing. Announce exact paths. Claude may use subagents aggressively.

Reuse the real Rust evidence converter and opening PPO CLI. Keep separate
physical and action seeds, original source prices and masks, same-source paired
references, immutable actor/checkpoint identity and canonical sample ordering.
Teacher and Greedy rows never become actor data. Keep forced rows for the critic;
only actual Sampled nonforced decisions receive actor credit. Epochs, advantages,
reward profile and budget must be explicit experiment inputs, not hidden defaults.

Preparation/check must launch nothing. Actual execution needs one concrete finite
Root-reviewed contract with future offset-bearing cutoffs, bounded workers,
episodes, updates, disk, free-space and owned process trees. Preserve all spent
attempts, commit state atomically, stop on invalid evidence and publish terminal
accounting. Reuse the reviewed awake-clock/deadline behavior prospectively; never
edit or resume a closed pilot. Test deadline crossings during durable precharge.

Prevent disk growth: validate complete raw evidence before retaining compact
episodes, receipts, scores and hashes; preserve selected diagnostic captures and
explicitly pinned cases. Compaction must occur only after the owned writer exits,
must stay inside the new campaign and must record that discarded raw bytes are
no longer available for replay/re-audit. Keep all qualification evidence intact.
Forecast unknowns and failed benchmark coverage cannot be relabeled to save space.

An optional Teacher reward cache needs a source proof that Teacher physical
actions/reward are independent of actor parameters, appropriate invariance tests,
and later separately authorized Native comparison. Otherwise recollect references.
Do not invent reusable references from old actor JSON or silently reinterpret
source/model receipts. Optimization and model selection must not read final cases.

Deliver a runnable prepare/check/fake-owned-run test path and exact CLI examples.
Meaningful controls include malformed/different float32 weights, stale actors,
wrong seeds/source/reward, omitted rows, failed reservation/update, no credit,
concurrent completion order, partial child outputs, no automatic retries and
compaction/pinning safety. Root owns Cargo, actual Native qualification and launch.

## Independent review and coverage-hold repair (Codex review_queue_20261113, November 13)

**Keep REVIEW for actual audit-producer compatibility.** Independently reviewed contract/schedule, converter and learner argv/binding against their current Rust CLI/schema sources, credit exclusion of Teacher/Greedy rows, precharge/recovery refusal and compaction. The audit CLI, `original_rows`, outcome/forecast coverage shape and proposal closure still need a fixture shaped by the actual producer; the fake toolchain intentionally mirrors inferred interfaces and cannot prove that integration. No converter, learner or native executable was run here.

Reproduced a retention defect: `_scan_hold` silently ignored array items beyond index 63, so an unknown forecast/coverage result at item 65 allowed raw compaction. Added a failing regression and removed the truncation; the already byte-bounded audit summary is now scanned completely. Baseline named full suite: **90 passed**. Updated focused `python -B -m unittest test_compaction`: **12 passed** (previously 11); final complete named-suite rerun is recorded in the reviewer handoff. Source/fake-process proof supplies no finite native contract or launch authority; preserve the existing Root review receipt requirement.

Final independent rerun after the hold-scan repair: `python -B -m unittest test_contract test_credit test_compaction test_engine test_cli` from `tools/opening_timing`: **91 passed in 68.619 s**. Fake children only; actual audit-producer compatibility remains open.
