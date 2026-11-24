# ACH-1282: Audit checkpoint and continuation lineage offline

Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1282. Priority: P1.

## Root closure, November 13

The lineage auditor is accepted after producer-shaped positive/negative fixtures,
safe output publication and actual read-only campaign verification. Complete
checkpoint bytes remain separate from authority to relaunch a terminal campaign.

Root combined verification: **218 tests passed in 19.073 seconds**. The current
analyzer and auditor each ran with child creation/networking blocked into new
review outputs; before/after SHA256 inventories match all 7,502 campaign files
and 317,517,347 bytes. Scope is source/tool qualification, not Native training,
policy improvement, promotion or reuse of a spent allowance.

Next action: none for this accepted delivery. Later experiments remain separate.
Blocking dependency: none at the delivered scope.

## Earlier delivery and review history

## Root real-run verification, November 13

The auditor passes on the actual completed overnight campaign, with zero
failures/warnings or moved canonical paths. Seven source tests pass. See
[review and hashed evidence](../../docs/OVERNIGHT-TRAINING-2026-11-13.md).
This verifies retained state; it does not permit restarting a terminal campaign
or reusing spent allowance. Remaining output/interface hardening is tracked by
[ACH-1305](ACH-1305-offline-report-boundaries.md). Keep REVIEW pending acceptance.

Claimed paths (new files only): `tools/audit_training_lineage.py`, `tools/test_audit_training_lineage.py`. Read-only over authored/temporary fixtures.

Next action: Root review and acceptance of `tools/audit_training_lineage.py` (`ach-training-lineage-audit-v1`) and `tools/test_audit_training_lineage.py`.

Delivery notes (2026-11-13, Gemini worker_1282):
- Implemented offline, strictly read-only lineage auditor `tools/audit_training_lineage.py` (`SCHEMA = "ach-training-lineage-audit-v1"`) supporting fixed, fixed-continuation, resilient multi-lane, and bare run packages, with JSON/Markdown stdout and `--json-out` / `--markdown-out` outputs.
- Audits frozen pins, `initial-state.json` (executable/config hashes, `input_fingerprint`, fresh zero Adam moments & step=0), `checkpoint.json` (build identity, DensePolicy dimensions and finite parameters, actor/critic Adam completeness, RNG presence, iteration/episode monotonicity), `actor-archive/` models & metadata, `selection.json` / `final/winner.json` stale receipt or actor substitution checks, `training.jsonl`/`ledger.jsonl`/hash-chained `journal.jsonl` append chains, and continuation ancestry (`frozen/source`, `frozen/resume`, non-refunded source charges).
- Explicitly reports moved canonical paths vs hash alterations, distinguishes `analyzable=True, resumable=False` on valid compact packages lacking full optimizer/checkpoint resume state, lists verifiable vs unknown relationships, and states `learning_proven=False` (changed parameters or lower critic loss never prove useful learning).
- Validation: `python -B -m unittest discover -s tools -p test_audit_training_lineage.py` (temporary fixtures only) -> Ran 7 tests in 0.371s, `OK` (exit 0). No existing source packages repaired, rewritten, or launched.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new `tools/audit_training_lineage.py` and tests. Read
[continuation preparation](../../tools/overnight_fixed_training.py),
[journal](../../tools/resilient_training_state.py), and
[initial snapshot](../../crates/ach-train/src/gradient_training/initial_snapshot.rs).

Check configuration/build identity, initial actor, actor/critic dimensions,
optimizer moments and step counts, RNG presence, iteration/episode counters,
selected/latest checkpoint identity, append chains and declared continuation
charges. Detect torn histories and selection/archive mismatch. State which
relationships are verifiable from the recorded schema and which are unknown;
never infer useful learning merely from changed parameters or lower critic loss.

Acceptance: corrupt dimensions, substituted actors, altered ancestry, missing
full optimizer state, moved canonical paths and stale selection receipts are
tested. Outputs contain input hashes and specific failures, without repairing,
rewriting or launching the source package. A valid compact package can be
reported as analyzable but not resumable when required bytes are absent.

## Independent portable review receipt (Codex review_queue_20261113, November 13)

Independently read policy/optimizer shape, chain, archive and continuation checks and reran `python -B -m unittest discover -s tools -p test_audit_training_lineage.py`: **7 passed**. Root's actual overnight read-only audit was not repeated. **Keep REVIEW for ACH-1305 producer/output boundary hardening.** Retained checkpoint-byte completeness is separate from launch permission; terminal campaigns and spent allowances remain closed. No source package was repaired, rewritten or launched.
