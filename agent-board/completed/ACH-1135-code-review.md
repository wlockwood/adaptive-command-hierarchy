# ACH-1135 retention integration review

Read-only source review, October 28, 2026. Reviewed the accepted retention spec/plan, live retention, case-cache, history, source selection, storage, preparation, controller/launcher/PowerShell integration, and focused test sources. No tests, Cargo, native processes, real-run preview/apply, or campaign mutations were performed by this reviewer. This new report is the only file written.

Disposition: material findings below require resolution before qualifying the implementation as complete. Root acknowledged the initial findings and is assigning fixes; this report records the reviewed source, not verification of those fixes. Line numbers refer to that source snapshot.

## Material findings

### R1 — P1: automatic archive interruptions cannot be resumed automatically

`tools/training_history.py:344-365, 435-436, 453-455`.

Automatic maintenance constructs its preview only in memory. Apply publishes the archive index and then removes `plan.json` first. If a process is interrupted or Windows denies a later unlink, the archive has `delete_pending=true`, but the next maintenance call ignores the source because its plan is absent. It never discovers pending indexes. The original exact preview needed by `apply_preview` was not persisted, and a new preview cannot be created from the retired root. Remaining source bytes also drop out of the next call's managed-byte accounting.

Concrete case: deny unlink of `state.json` after `plan.json` was removed during `compact_managed_sessions`; restart maintenance. The existing explicit-apply test preserves the preview in a Python variable, so it does not cover this automatic restart path.

Required: persist the transaction/preview before mutation; discover and resume pending managed archive transactions independently of surviving source manifests; include their remaining source bytes in budget totals. Preserve fail-closed source/hash/pin checks during retries.

### R2 — P1: incremental accounting omits retained artifacts created after startup

`tools/run-hybrid-training.py:228-248, 289-291, 304-311, 338, 496-500` and `tools/training_storage.py:7-30`.

Completion accounts the job directory and, for batch jobs, the native output's parent. Publishing creates separate immutable actor/checkpoint exports under `candidates/` and batch actor files under `batch-actors/`; launch writes `requests/`. None is added to accounting after initialization. Batch state updates are also outside the scanned output parent. As updates accumulate, hard-session and global guards compare against a total missing these retained bytes. Restart suddenly adds them back via the initial inventory.

Required: account each newly published candidate, request, actor and updated controller-owned metadata at its write/publication boundary; reconcile a fixture's actual file bytes against the counter after multiple real publication operations. Include a bounded accounting/reservation strategy for active writers rather than interpreting completed-output accounting as an absolute live cap.

### R3 — P1: archive source selection crosses lineage and trusts weaker evaluation metadata

`tools/training_sources.py:130-166` and `tools/training_history.py:375-404`.

Live source discovery constructs the allowed run roots from the prepared lineage, but archived candidates are appended without checking `c['run']` against that set. A newer compatible archive from another prepared profile can become the default and receive the stated reason “latest compatible completed lineage session.” Foreign archive existence can also suppress legitimate first initialization.

The archived path only checks role/status/version/identities/actor structure; it does not apply the live path's candidate identity, full panel coverage, policy/seed/reward validity, or recomputed mean checks. The archive index is separate from the hash-checked original registry, so altered index scores/coverage can select a different winner while original evidence still hashes correctly.

Required: scope archives and known-history decisions to recorded lineage; compare exported candidate metadata with preserved original registry/plan and apply the same complete-panel validation used for live sources. Test unrelated newer archives and modified index-only scores/coverage.

### R4 — P1: a recoverable result without an owned final receipt permanently blocks retention

`tools/run-hybrid-training.py:368-392, 235-241` and `tools/training_retention.py:206-218, 234`.

Recovery accepts an immutable rollout result when its recorded native process has exited, even if the controller died before writing `final-process.json`. That accepted rollout can later be consumed, or immediately rejected stale. Retention then requires the missing final receipt and raises, stopping the controller. The durable retention commit survives, so every later resume encounters the same refusal. This is an ordinary crash window between native completion and controller receipt publication.

The receipt requirement is correct for deletion; it should not turn preserved, nonreclaimable evidence into an endless controller error. Required: distinguish unreclaimable recovered outputs from corrupt authoritative receipts; preserve/report outputs lacking the required authority and permit valid learning/recovery to continue. Do not invent a Popen wait result.

### R5 — P2: interrupted sessions are labeled completed source sessions

`tools/training_sources.py:76-82`.

The live selector accepts any `stage='stopped'` training run. It does not require a terminal completion reason or expired deadline. A recent interrupted/controller-error session with a future deadline and one qualified candidate therefore supersedes the last completed session, while history correctly protects such a run as recoverable.

Required: share an explicit completed-session eligibility rule and keep interrupted future-deadline sessions out of the automatic completed-history source rule. Explicit actor overrides can remain available.

### R6 — P1: live sources do not verify their frozen input bindings

`tools/training_sources.py:57-67, 76-90`.

The selector validates the plan file against state, but never validates `plan['frozen_sha256']`. When `plan['identities']` exists, even trainer/catalog hashes are taken from metadata without rehashing the bound artifacts. Modifying a frozen panel scenario/map after training causes `panel_identity(plan)` to calculate a new identity while the old evaluation scores remain eligible. The selected source is then presented as evaluated under the changed panel. This conflicts with the requirement to reject archive/input validation failures and preserve evaluation identity.

Required: verify the bound trainer/catalog and evaluation-panel dependency closure before accepting a live candidate; do not substitute freshly hashed changed inputs for the original evaluated identity. Add changed scenario/map/trainer cases.

### R7 — P2: maintenance may remove the selected checkpoint before launch records its hash

`tools/launch-hybrid-training.py:82-85, 109-125`.

Source selection and actor copy precede automatic maintenance, but the selected checkpoint hash is read afterward. If the latest compatible evaluated source is older than three newer managed sessions with no eligible learned candidates, maintenance archives that source and removes its old checkpoint path. `sha(checkpoint)` then fails and the launch is abandoned despite having a valid selected actor and valid archive. This requires no corruption or concurrent writer.

Required: capture verified provenance before maintenance, or resolve the chosen checkpoint through the resulting archive transition before publishing the launch receipt.

## Followups, not release blockers by themselves

- `run-hybrid-training.py:483-486` does not display the storage figures/backpressure stage already present in status JSON; the accepted console observability requirement remains incomplete.
- `training_sources.py:175-177` groups all sessions with equal timestamp before comparing scores. Use a deterministic session tie-break first, then rank only candidates from that session/panel. Current timestamps make this uncommon, but it should not compare incompatible panels.
- `run-hybrid-training.py:259-271` caches the current bundle number even when retirement is deferred by Windows sharing or live references. Retries then wait for another bundle rollover. The helper test retries directly and does not test this controller throttle.
- The focused fixtures cover explicit archive retry and isolated counters, but not automatic-maintenance restart or counter parity through actual candidate publication. Native smoke success alone will not exercise these crash/accounting cases.

## Positive boundaries checked

Live payload disposal is restricted to `experience.json`, checks durable controller state and matching process/result identities, journals intent before removal, verifies content on retry, and keeps ready/staged/active references. Path helpers normalize the supported native Windows namespace and reject traversal/reparse paths. History transitions preserve original evidence bytes and retire old controller entry points before source disposal. Automatic maintenance filters unrecognized/unmanaged/research manifests before walking their job trees. Actor-only warm start is reported separately from in-session resume. No request is made here for native optimizer migration, model math changes, or research-history cleanup.

## Scoped fix re-review

Read-only re-review of current source after root/helper fixes; no tests or native runs executed by this reviewer. R1, R4, R5, R6 and R7 now address the concrete failures described above: exact preview persistence plus pending-index discovery, explicit unreclaimable missing-receipt handling, future-deadline interruption filtering, frozen/runtime input verification, and pre-maintenance checkpoint hashing. R2's publication omissions and R3's foreign-winner/evidence-validation gaps are also addressed. This is source-review disposition, not a claim of native qualification.

Two material residuals remain in the reviewed revision:

1. **R2 residual — P1: active-writer inventory can fail on a normal atomic rename.** `training_storage.py:15-18` performs `is_file()` followed by a separate `stat()` without handling disappearance. `safe_path` also has a `lexists()` / `lstat()` window (`training_retention.py:71-72`). The new active-output scans can encounter native temporary files. Rename a temporary file between those observations and `FileNotFoundError` reaches the controller's fatal `OSError` handler, stopping otherwise healthy training. The added temporary-file test renames between whole scans and therefore does not cover this race. Treat a disappearing inventoried file as a normal reconciliation event while preserving rejection of reparse/traversal paths; exercise disappearance during the observation itself.

2. **R3 residual — P2: foreign archives still suppress first initialization.** `training_sources.py:178` sets `history_known=True` for any archive/error before filtering candidates against lineage at line181. A new prepared lineage with a valid baseline, no launch history and a shared history directory containing another profile's archives still fails with “known history has no compatible available evaluated learned model.” Candidate winner scoping is fixed; known-history scoping is not. Limit this decision to the profile's own recorded lineage, keeping refusal when that lineage's known source is corrupt/missing.

Both residuals were sent to root. No other unresolved material issue was found in the scoped R1–R7 re-review. Previously listed minor followups are not promoted into blockers here.

## Final scoped disposition

The R2 and R3 residuals above are addressed in the subsequently reviewed source. Accounting now uses one file-stat result and reconciles `FileNotFoundError`; the path guard tolerates an entry disappearing before its reparse inspection while retaining containment and detected-reparse rejection. Known-history state now comes from recorded launch lineage, so foreign archives do not block first initialization and missing known lineage still refuses silent fallback. Equal timestamps now choose one deterministic session before score ranking.

Reviewed the additional preview dependency-discovery change: normalization errors for scalar JSON labels/URLs are ignored only while interpreting possible references; existing resolved in-root references still pass the normal path guard before entering dependency closure. No material issue found in this delta.

**No unresolved material finding remains from this scoped review.** Regression test source was inspected; this reviewer did not execute tests or native calls. Root-reported test results and subsequent native qualification remain separate evidence. This closes the requested review loop without a broader scope expansion.
