# ACH-1280 report: compact retention for terminal resilient campaigns

Owner: Claude board_1280. Status: delivered for REVIEW (offline tool plus synthetic
tests). No scheduler wiring is needed, so no `ACH-1280-integration.patch` exists.
These are source tests, not training health, qualification or promotion evidence.

## Files written (all new)

- `tools/resilient_retention.py` - plan/apply/restore/assess/pin module and CLI.
- `tools/test_resilient_retention.py` - 20 synthetic tests.
- `agent-board/ACH-1280-report.md` - this report.

No tracked file was edited (`training_retention.py`, `training_history.py`,
`training_storage.py` and every `resilient_training*.py` are untouched; `git diff
--stat` on the first three is empty). The task page and board index were not touched.

## How it composes the existing model

`resilient_retention.py` imports and reuses: `training_history` (`set_pin`, pin
registry layout, `_files` inventory with link/Cargo-target protection,
`_output_scope`, `_safe`/`_canonical`, atomic `_write`, `_pid_exited`, `_digest`,
`_hash`), `training_retention` (`_pinned_for_root`, so legacy and structured
`pins.json` both work), `hybrid_registry._replace_with_retry`,
`resilient_training_state.Journal` (the real hash-chain validator),
`resilient_training.FORMAT`, and `ach_data_paths` (routing). The hybrid-run
archive layout (`history/sessions/...`) is deliberately not reused: those readers
expect hybrid `registry.json` candidates, so resilient archives live in
`history/resilient-campaigns/<root-id>/<plan-id>/` and cannot confuse them.

## Workflow

1. `preview_campaign(root, history_root)` is a pure dry run (reads/hashes, writes
   nothing, takes no lock) and returns a digest-bound plan; `render_review(plan)`
   prints it. CLI: `python -B tools/resilient_retention.py plan --root R --out plan.json`.
2. A reviewer reads the plan. `apply_plan(plan, history, acknowledged_sha256)`
   refuses unless the caller passes the plan's own `preview_sha256`.
3. Apply holds `scheduler/guardian/launcher.lock` (when present) plus its own
   `retention.lock`, re-plans and requires equality with the reviewed plan, writes a
   deflate zip of the discardable bytes, re-reads and re-hashes every member, writes
   `plan.json`/`index.json` in the archive, writes the root marker
   `retention-compaction.json` (`resumable: false`) BEFORE any deletion, then
   deletes each file after re-checking pin, size, mtime and sha256. A failed delete
   records `pending_error`; re-running the same apply resumes. A second call on a
   finished plan returns `already_applied` and changes nothing.
4. `restore_campaign(root, history)` verifies the archive, refuses to overwrite a
   differing file, restores via temp+replace with hash checks, then runs
   `assess_resumable`. Only that function may report `resumable_supported: true`.
5. `pin_campaign(root, history, True/False)` delegates to `set_pin`.

## Mapping of terminal resilient artifacts to the retention model

Retained always (category in the plan): journal, status, heartbeat, health reviews,
guardian files and `scheduler-attempts/`/`launcher-attempt/` (`journal_accounting`);
`resilient-manifest.json`, `contract.json`, root `frozen/`, lane `manifest.json`,
`headroom-gate.json` (`contracts_pins`); lane `frozen/` incl. trainer and build
receipt (`build_identity_frozen_inputs`); `initial-state.json`
(`initial_checkpoint`); `checkpoint.json` (`full_resume_checkpoint`);
`best-policy.json` (`selected_policy`); `training.jsonl` (`selection_history`,
per lane); `report.json`; every `actor-archive/*.metadata.json`; the initial,
final and best-iteration actor snapshots; all of `lanes/*/final/` (winner, requests,
results, summary: complete or failed); per-attempt `command/owned/native/exit/
receipt` json; nominated review replays; anything unrecognised (fail-closed).

Discardable, archived first, only inside a lane that is `completed` with a positive
held-out `paired_mean_delta`: unselected `actor-archive/iteration-N.json` whose
sha256 equals its retained metadata `policy_sha256`; `stdout.log`, `stderr.log`,
`activity.json` of attempts the journal records as validated (`reason == exited`,
no `validation_error`, train `action == committed` or final `validated`); orphan
`*.tmp`. Optionally `checkpoint.json` with `--release-full-resume`
(off by default; restorable).

Preserved entirely (every byte, per lane): non-positive/flat final comparison
(negative study), failed or incomplete lanes, unused lanes, and any blocked
campaign; logs of failed/interrupted/unvalidated attempts. A fully preserved
campaign yields an empty discard list and apply reports `nothing_to_compact`.
Reserves are classified from their own artifacts only: tests show lane 1's discard
set is identical whether lane 0 won or was flat.

Refusals (fail closed): not terminal in the validated journal or `pending` not
empty; `status.json` not terminal, `active_workers != 0`, or ownership not
`owned tree confirmed empty`; `guardian-state.json` not a clean stop; any owner lock
held; a `native.json`/`owned.json` process without an `exit.json` returncode or an
exited PID; pinned; already compacted; contract/manifest/pin hash mismatch; lane
roots in the manifest not equal to the canonical `root/lanes/lane-NN` (e.g. a moved
copy); history inside the campaign or campaign inside history; with a configured
data root, history outside it unless `allow_external_history`; source bytes, sizes,
mtimes, authority files or the file set changed since the plan.

## Resumability rule

A compacted campaign is never asserted resumable. `assess_resumable` recomputes
from disk (ignoring the marker's claim): marker not pending/compacted; contract and
all pins (external ones too) verify; every lane root equals its canonical path; for
each lane run `initial-state.json`, `checkpoint.json`, `best-policy.json` exist,
actor-archive models and metadata sets match, models match metadata hashes, and
interval iterations required by the checkpoint config exist (mirrors the native
`expected_actor_archive_iterations`); a restored campaign must also have every
archived byte present with the recorded hash. "Resumable" means byte and
path-identity support only; `resilient_training.check` still refuses terminal
campaigns, so this is not a launch permission.

## Validation (exact)

All run from `d:\code\BAR\adaptive-command-hierarchy\tools`, Python 3.10.11, no
Cargo/native/training:

- `python -B -m unittest test_resilient_retention` -> `Ran 20 tests ... OK`
  (about 41 s; the fixture runs the real `Scheduler` with fake workers).
- `python -B -m unittest test_training_retention` -> `Ran 19 tests ... OK`
  (confirms nothing existing broke).
- Mutation checks (scratch copies in the session scratchpad, not in the repo): 12
  deliberate breakages, each caught by the tests: skipped source check, pin check
  off, lock probe off, PID check off, flat-delta-as-positive, archive verification
  off, lane path identity off, acknowledgement off, plan-equality off, terminal
  status check off, restore overwrite, failed-attempt log preservation. The last
  one initially SURVIVED (vacuous assertion); the test was strengthened to use the
  journal's failed attempt ids and the re-run was killed.

Tests (temp folders only): pin/unpin (before plan, after plan, CLI), active lock,
unknown ownership (status, guardian, journal not terminal, missing journal, live
disposable Python worker PID then exited), changed source (discard bytes, retained
receipt, new file, status authority, frozen pin, journal tamper, post-interruption),
E:-style routing (`.ach-storage.json` with temp code/data roots, env override,
external history refused/allowed, unconfigured checkout, no drive-letter literal in
the module source), verified archive restore (corrupt archive, conflicting file,
moved copy, deleted restored file), independent reserves (flat/unused/failed),
idempotent retry plus resumption after an injected delete failure, nominated
replays, negative/blocked/failed preservation, and measured savings.

## Measured fixture savings (synthetic, not a forecast)

Scratch run (`scratchpad/measure.py`, 2 lanes, 3 updates, fake workers, 4 actor
snapshots of 3000 floats per lane and 400-line fake logs per attempt): 143 files,
924,808 bytes before; 36 files discarded; 440,073 bytes reclaimed (47.6 %) from
the campaign volume; archive 129,018 bytes (deflate); net 311,055 bytes if the
archive shares the volume (it normally lands on the data root); 485,396 bytes
remain (includes the 1-byte `retention.lock` and the marker); restore returned
36 files and `resumable_supported: true`. Real ratios depend on log volume and
snapshot size, which the fixture only guesses.

## What was NOT run

No `plan`/`apply`/`restore` against any real campaign or `runs/`/E: path; no
Cargo; no native or World run; no training, optimizer, calibration or replay
capture; no repo-wide test discovery; no commit, stage, push or branch change; the
real-run dry run requested for later was deliberately not performed.

## Limits and unverified assumptions

- Layout comes from reading `resilient_training*.py`, `overnight_fixed_training.py`
  and `crates/ach-train/src/gradient_training.rs` (`actor-archive/iteration-NNNNNN`
  and `.metadata.json`, `checkpoint.json`, `best-policy.json`, `report.json`,
  `training.jsonl`, `initial-state.json`). No real run directory was inspected;
  unknown real files are retained (`unclassified`), so surprises cost savings, not
  evidence.
- The lane `frozen/` tree (including the trainer executable) is retained wholesale
  because it is pinned build identity; that is likely the largest un-reclaimed item.
  Dropping it would need a build-store-by-hash design.
- `checkpoint.json` is large in practice; it is kept by default, so real savings
  are mostly snapshots and logs.
- "Negative/flat" is `paired_mean_delta <= 0` on the lane's own final summary. This
  is a retention rule only; root should confirm it or choose a stricter one.
- `ownership` evidence relies on `exit.json`/PID probing (same fail-closed
  `_pid_exited` as the hybrid tool); PID reuse is the known weak point.
- Locking and `fsync` were exercised on Windows only; POSIX branches are reused
  from existing code but not run here.
- The module imports private helpers from `training_history`; a rename there would
  break it. It also imports `resilient_training` and `overnight_fixed_training`,
  which are currently modified/untracked in the shared checkout.
- Archive is a deflate zip, not the board's 7z; chosen for stdlib-only verification.
- `status.json` and `guardian-state.json` fields were taken from the writers'
  source; a campaign terminated by an older writer may lack them and would be
  refused (safe direction).
