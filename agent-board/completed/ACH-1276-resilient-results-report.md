# ACH-1276: Produce trustworthy resilient-campaign results reports

Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1276. Priority: P1.

## Root closure, November 13

The repaired analyzer is accepted after current-producer fixtures, safe output
publication and actual read-only campaign verification. Both real lanes remain
separate; no checkpoint is reselected and no launch authority is granted.

Root combined verification: **218 tests passed in 19.073 seconds**. The current
analyzer and auditor each ran with child creation/networking blocked into new
review outputs; before/after SHA256 inventories match all 7,502 campaign files
and 317,517,347 bytes. Scope is source/tool qualification, not Native training,
policy improvement, promotion or reuse of a spent allowance.

Next action: none for this accepted delivery. Later experiments remain separate.
Blocking dependency: none at the delivered scope.

## Earlier delivery and review history

## Root real-run review, November 13

The [overnight review](../../docs/OVERNIGHT-TRAINING-2026-11-13.md) now verifies
this tool against a complete real campaign. Root reproduced and repaired the
incorrect top-level manifest filename and ignored status/authority conflicts;
11 tests pass. Both real lanes have 32 complete pairs, with no lineage refusal.
Root independently checked all 128 raw outcomes and unchanged campaign bytes.
Source edits are released after these repairs. Remaining report-output safety
and producer-interface hardening is READY in
[ACH-1305](ACH-1305-offline-report-boundaries.md); keep this delivery in REVIEW
until that boundary is accepted. No promotion or new evaluation followed.

Claimed paths (new files only): `tools/analyze_resilient_training.py`, `tools/test_analyze_resilient_training.py`. Read-only over authored fixtures/packages; no scheduler, Rust source, or real-run edits.

Next action: Root review and acceptance of `tools/analyze_resilient_training.py` (`ach-resilient-campaign-report-v1`) and `tools/test_analyze_resilient_training.py`.

Delivery notes (2026-11-13, Gemini worker_1276):
- Implemented read-only analyzer `tools/analyze_resilient_training.py` (`SCHEMA = "ach-resilient-campaign-report-v1"`) emitting JSON (`--format json`, `--json-out`) and Markdown (`--format markdown`, `--markdown-out`, `--format both`), returning exit code `0` when trustworthy and `1` on authority/lineage/final refusals.
- Verifies hash-chained `journal.jsonl` and monotonic counters (`torn`/`empty`/`missing` -> refusal), cross-checks `status.json`, verifies per-lane `initial-actor.json`, `initial-state.json`, `checkpoint.json` (build identity, dev-selected `best_actor`, latest actor), and `final/winner.json`.
- Separates lanes into `completed`, `retired_or_failed`, `unused_reserves`, and `interrupted_or_in_progress`, reconciles charged vs committed attempts/episodes and `attempts/*/receipt.json`, records input SHA-256 hashes and disk usage (`measured_tree_bytes`, `measured_file_count`), and sets `pooling_allowed = False`, `promotion = False`.
- Summarizes paired finals strictly on verified complete pairs (with mean/median/min/max delta, SD, SE, Student-t 95% CI, gain/regression/tie and success-flip counts), matching raw `*-request.json` + `*-result/result.json` even when `result.json` omits `key`, and refusing duplicate keys, nonfinite scores, mismatched seeds/policy/scenario hashes, or altered lineage while keeping incomplete/censored finals unimputed (`incomplete_censored`).
- Validation: `python -B -m unittest discover -s tools -p test_analyze_resilient_training.py` (using synthetic temporary fixtures only) -> Ran 8 tests in 1.276s, `OK` (exit 0). No real campaigns modified or launches executed.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new `tools/analyze_resilient_training.py` and tests. Read
[final comparisons](../../tools/overnight_fixed_training.py),
[recovery authority](../../tools/resilient_training_state.py), and
[training workflow](../../design-docs/AI-Training-Workflow-v2.md).

Report per-lane initial, development-selected and latest checkpoints without
reselecting on held-out outcomes. Reconcile charged versus committed work,
separate retired studies/reserves, describe interrupted work, and summarize
complete paired finals with explicit gains/regressions and uncertainty. Do not
pool independent lanes as optimizer continuations or treat missing pairs as
ties, losses, or zero scores. Include resource caps and disk usage where known.

Acceptance: altered lineage, mismatched seeds/policy/scenario hashes, duplicate
pairs, nonfinite scores, censored finals and torn journals produce explicit
refusal/unknown states. Stable input hashes and separate output are recorded.
Emit machine-readable JSON and readable Markdown. No evaluation launch, model
selection change, promotion or real-run modification is part of delivery.

## Independent portable review receipt (Codex review_queue_20261113, November 13)

Independently reran `python -B -m unittest discover -s tools -p test_analyze_resilient_training.py`: **11 passed**, and checked canonical manifest/authority handling in the delivered analyzer. Root's real-campaign review remains separate evidence and was not repeated here. **Keep REVIEW for ACH-1305 producer/output boundary hardening**; this receipt does not authorize rewriting input evidence, starting training or reusing spent allowances.
