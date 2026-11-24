# ACH-1280: Support compact retention for terminal resilient campaigns

Root accepted November 13 after independent per-ticket review and focused
validation. This closes the stated source/tool/report scope only; actual
training, tactical usefulness and separate integration gates are not promoted.


Status: DONE / ROOT REVIEWED. Owner: Claude board_1280. Priority: P1.

## Real terminal example available, November 13

The overnight campaign is terminal with a clean guardian receipt and complete
paired finals; the active-writer prerequisite no longer prevents reviewing a
read-only retention plan for it. See the
[verified review](../../docs/OVERNIGHT-TRAINING-2026-11-13.md). Keep REVIEW: source
acceptance and preservation of all three negative/regression cases still need
review. No real apply/restore/compaction occurred or is required by this note.

Claim (new files only): `tools/resilient_retention.py`, `tools/test_resilient_retention.py`, `agent-board/ACH-1280-report.md`, `agent-board/ACH-1280-integration.patch` (patch only, for any existing-file or scheduler change).

Next action: map terminal resilient artifacts to the existing retention model;
implement a reviewed dry-run plan and synthetic roundtrip tests first.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [retention](../../tools/training_retention.py),
[history](../../tools/training_history.py),
[storage](../../tools/training_storage.py), and
[resilient scheduler](../../tools/resilient_training_scheduler.py). Own retention
format support and focused new tests. Coordinate existing-file edits; supply
scheduler integration as a patch to its owner.

Retain journal/accounting, contracts/pins, build identity, initial/selected/full
resume checkpoints as required, per-lane selection history, complete or failed
final receipts, and nominated review replays. Compact only terminal, unpinned,
ownership-confirmed packages. Preserve negative studies and incomplete outcomes;
do not turn a compacted campaign into a resumable one unless all required bytes
and canonical path identities still support that assertion.

Acceptance: pin/unpin, active/unknown ownership refusal, changed-source refusal,
E:-style data routing, verified archive restore, independent reserves and
idempotent retry are tested in temporary folders. Explain retained versus
discardable artifacts and measured fixture savings. Do not clean a real run.

## Delivery (Nov 13)

Delivered `tools/resilient_retention.py` (plan/apply/restore/assess/pin/unpin + CLI),
`tools/test_resilient_retention.py` and [report](ACH-1280-report.md). No integration
patch was needed; no tracked file edited (`git diff --stat` on `training_retention.py`,
`training_history.py`, `training_storage.py` is empty). Coordinator reran
`python -B -m unittest test_resilient_retention test_training_retention` from `tools/`:
39 tests OK. Synthetic fixtures only (real `Scheduler`/`Journal` with fake native
boundary); no `plan`/`apply`/`restore` against any real run or E: path. Source test,
not training health. Fixture savings (synthetic, guessed sizes): 440,073 of 924,808
bytes reclaimed, 129,018 archived.

Limits for Root to decide: "negative" is defined as `paired_mean_delta <= 0` (retention
rule only; confirm or tighten); lane `frozen/` tree incl. trainer kept whole; archive is
stdlib deflate zip, not 7z; ownership relies on `exit.json` + PID probing; Windows-only
locking exercised; module imports private `training_history` helpers and
`resilient_training`/`overnight_fixed_training` (modified/untracked in shared checkout).

**Next action:** Root review; confirm the negative-study rule; decide when (if ever) to
dry-run `plan` on a real terminal campaign.
**Blocking dependency:** Root review.

## Independent review and preservation repairs (Codex review_queue_20261113, November 13)

Accepted the synthetic/source retention delivery after fixing reproduced data-loss races. Three failing regressions proved (1) an edit after the path hash was silently unlinked, (2) the archive could be overwritten during source deletion, and (3) non-Windows deletion lacked mandatory exclusion. Compaction now uses `board_archives.remove_verified` to hash and mark deletion on the same write/rename-protected Windows handle, and holds `locked_file(payload.zip)` through verification, all source deletions and receipt publication. Unsupported platforms refuse destructive compaction before writes. A fourth failing regression proved restore could overwrite a concurrently-created destination; restore now publishes via atomic create-only hardlink and holds its archive read lock. Imports reuse helpers without editing `board_archives.py`.

Independent final validation: `python -B -m unittest discover -s tools -p test_resilient_retention.py`: **24 passed** (previously 20); `test_training_retention.py`: **19 passed**. Positive mandatory-lock tests are Windows-specific, with portable refusal checks retained. Every apply/restore used disposable fixture campaigns produced by the real Scheduler/Journal with fake native boundaries. No real retention plan/apply/restore or compaction occurred. Negative/flat, failed, unused and blocked lanes retain all bytes; this does not certify meaningful positive learning or authorize terminal relaunch. Root can archive this delivery.
