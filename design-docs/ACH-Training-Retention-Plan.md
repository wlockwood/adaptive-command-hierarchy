# Training retention implementation plan

> Execute the approved scope continuously; use focused helpers for independent modules and a final source review. No existing-run deletion or extended training during implementation.

**Goal:** Make long training sessions discard obsolete raw experience, retain usable models and compact history, and choose learned sources instead of repeating the baseline.
**Architecture:** Separate live-retention journal, stopped-history archive/CLI and source selector from the existing frozen controller. New manifests opt in; old runs remain unchanged until explicit preview/apply.
**Tech:** Python standard library and existing PowerShell launcher/native frozen trainer. No native simulator/model arithmetic changes.
**Spec:** [accepted retention policy](ACH-Training-Retention-Spec.md).

## Constraints and rulings

- Approval: user selected “Automatic compaction, with a way to pin runs to keep in full (recommended)”. Implement that default; don't repeat approval questions for reversible coding/testing.
- Existing stopped runs: preview only. Active/unknown and defense-budget studies, shared Cargo targets, tracked sources and reparse paths remain protected.
- Defaults:4GiB soft working threshold,12GiB per-session hard cap,20GiB managed history cap,10GiB actual free-space floor,3 recent detailed sessions,3 best distinct candidates per branch plus initial/latest/pins.
- Warm start carries actor weights only; both branches reset critic/Adam identically. In-session recovery remains exact and keeps its frozen deadline.
- No commits/branch changes: this shared checkout's training stack is largely untracked and concurrent studies own other files. A HEAD-only worktree omits the actual running stack; scoped in-place edits preserve the user-selected workspace. Record files/tests rather than committing an incomplete dependency tree.
- Frozen old profile and campaign bytes stay intact. Prepare a new profile binding the changed Python tools.
- Native verification: at most2 smoke sessions, <=5min each,4 total native slots, no overnight start. Register commands/deadlines before execution.

## Interfaces and file ownership

Helper A owns NEW `tools/training_retention.py`, `tools/test_training_retention.py` only. Root integrates controller. API:

`safe_path(root,path,must_exist=True)->Path`: enforce root containment and no symlink/reparse ancestor.

`LiveRetention(root,config)`; `note_completed(meta,state)` after durable commit; `sweep(state,force=False)->dict`; `summary()->dict`; `protected_paths(root,state)->set[Path]`. Config: schema1, soft_bytes, hard_bytes, history_root. New per-job terminal receipts plus result metadata are required; active/ready/updating/request references always protect. Journal manifests commit disposal intent/hash before deletion and count once, reconciled on restart. Run pin lives outside frozen run at history root. Do not walk all old jobs on each completion.

Helper B owns NEW `tools/training_history.py`, `tools/manage-training-runs.py`, `tools/test_training_history.py` only. API:

`preview_run(root,history_root,keep_top=3)->dict`; `apply_preview(preview,history_root)->dict`; `set_pin(root,history_root,pinned=True)->dict`; `inventory_runs(runs_root)->list[dict]`; `archive_candidates(history_root)->list[dict]`; `compact_managed_sessions(runs_root,history_root,keep_recent=3,history_limit_bytes=20*2**30)->dict`.

Archive exports top/initial/latest/pinned models to stable paths, preserves original evidence and dependency closure in hashed archive, and declares closed/non-resumable transition before removing disposable sources. Automatic helper only compacts recognized new retention-enabled completed sessions, never arbitrary historical experiments. Pin file is history_root/pins.json with canonical run paths; a full pin skips all cleanup. Source reader gets available candidates with their actor file/hash, branch/version, mean score, panel identity, trainer/catalog/feature/reward identities, run, completed timestamp and checkpoint if available. CLI default is report/preview; apply accepts exact plan file. Safety is self-contained if helper A not delivered yet; don't edit shared/root files.

Root owns NEW `tools/training_sources.py`, `tools/prepare-hybrid-training.py`, their tests, integration changes to `tools/run-hybrid-training.py`, `tools/launch-hybrid-training.py`, `tools/Start-HybridTraining.ps1`, `tools/test_hybrid_training.py`, `tools/test_hybrid_launcher.py`, docs/results/board.

## Task1 Live retention

- [x] Tests first: durable consumed/stale jobs reclaim; staged/ready/active inputs protect; wrong process receipt/missing commit refuses; changed/path/link cases refuse; journal crash replay idempotent; sharing failure retries/deferred; full pin; repeated updates bounded growth.
- [x] Implement helper A; focused `python -B -m unittest discover -s tools -p test_training_retention.py` red then green.
- [x] Root call note/sweep only after state save and authoritative process exit; drain learner before rollouts under pressure; status counters and actionable hard limits. Old manifest without retention keeps legacy behavior.

## Task2 History and pins

- [x] Tests first: selected model/evidence exports/hash validation, pin prevents compaction, active/foreign/reparse excluded, changed preview refuses, interrupted apply resumes safely, registry can describe unavailable retired weights honestly, compact candidates remain selectable.
- [x] Implement helper B and CLI; fixture-only apply tests, no real campaign mutations.
- [x] Automatic archive after owned processes/controller locks close, only completed/expired managed sessions. Interrupted sessions with recoverable future deadlines remain available for recovery.

## Task3 Learned source and launch

- [x] Write source tests: latest compatible completed lineage session, best full-panel available candidate, same-panel tie hash, partial/smoke/incompatible/missing rejects, explicit actor/baseline, compact archive source, known-history no silent baseline fallback.
- [x] Implement selector; freshest compatible session determines panel, score ranks within it; don't compare different panels.
- [x] Add source/budget/history settings to launcher/readiness/PowerShell; new preparation command copies qualified inputs, binds new scripts, and records lineage prepared dirs. Preserve old profiles.
- [x] Test launch arguments/read-only readiness, opt-in/frozen retention manifest and new module copies, no extra native pool or modified PPO.

## Task4 Integration, review and delivery

- [x] Focused hybrid/retention/source/history tests, mocked long-run/storage-pressure/recovery integration and changed-preview safety checks.
- [x] Fresh source review of deletion, authority, crash windows and source selection; resolve material findings with regression tests.
- [x] Register <=2 bounded4-slot native smoke sessions; verify real warm start/reclaimed data and interrupted exact resume. Preserve all evidence and failures.
- [x] Prepare new user-ready profile and command; generate concrete read-only previews for October27/28 stopped hybrid runs; do not apply them.
- [x] Hash-verify old metadata/profile/frozen identities; check active defense study preserved. Record actual bounds, smoke evidence and limitations in results doc. Release board reservations.
