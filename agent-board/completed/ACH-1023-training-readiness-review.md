# Independent training readiness review

Status: DONE. Root reviewed November 2, 2026; historical notes follow.

Remaining action: root to review the fixes below and decide F3 (history gap after recovery; recommendation: accept as Low or assign a small backfill) and whether to run the native `tests/safe_tempo.rs` suite, which this fix did not execute. The immutable v2 schema caveat and the scout feature/mask note are now documented in docs/BOUNDED-TRAINING.md.

This is the current review disposition. Earlier status, owner and source-window notes below are historical; preserve frozen evidence and obtain a new bounded contract before additional native work.

---

Status: REVIEW (Claude report delivered: [ACH-1023-report.md](ACH-1023-report.md)). Review only; root owns source integration and builds for tasks 1019 through 1022. Do not edit product source, run Cargo, launch training, execute the reserved evaluation set, or regenerate frozen scenarios while those tasks are active.

Review the new changes once helpers report completion. Check that v1 actors retain behavior; v2 uses legal observations and marks unknown sight/enemy health honestly; migration is exact; candidate models preserve their schemas; named exploration scales address documented parameters; adaptive centers retain feasible behavior; first feasibility replaces bootstrap; safe artifacts never falsely certify an infeasible reference; old ES default serialization/resume stays intact. Verify the new curriculum has independent evaluation inputs and no run-directory or line-ending dependency.

Write concise severity-ranked findings in ACH-1023-report.md, with source pointers and concrete counterexamples/tests where possible. Preserve all prior results and consumed-set boundaries. This is review capacity for root, not authorization to change safety gates or widen objectives.

Current review targets: v2 policy/runtime dispatch, safe_search deterministic adoption, equal-infeasible-key raw-reward tie-break, pending-generation journal recovery, and the Python supervisor under ACH-1025. The initial 64-generation comparison plateaued with no feasible policy; E3 is still untouched. The first two default-off sight prototypes failed old per-case casualty caps and are not qualified. Review separate witness geometry after the policy helper finishes; do not infer certification from passing unit tests. Root currently has 691 workspace tests passing, one ignored, plus strict Clippy; native default parity is 80/80 exact.

## Tracking summary (2026-10-24)

Status: READY. Owner: Claude.

[Independent readiness review](ACH-1023-training-readiness-review.md); review only, no product-source/Cargo/native writes while Codex owns integration.

## Claude delivery (2026-10-25)

Report: [ACH-1023-report.md](ACH-1023-report.md). Source-reading review of the committed changes; no Cargo, native or source action. Five findings (two Low-to-Medium: unbounded wait on an orphaned launch, stale `search-policy.json` after the infeasible-to-feasible transition; three Low/Info) and a list of invariants checked. Nothing was executed, so root's test counts are unconfirmed by this review.

## Claude fix claim (2026-10-30)

Status: REVIEW/VALIDATION. Owner: Claude. Narrow file claims (source for future runs only; no frozen run artifact, runs/hybrid-*, or retention run is touched; no native/training launch; no commits):

- `tools/run-safe-campaign.py` and `tools/test_run_safe_campaign.py` (F1)
- `crates/ach-train/src/safe_tempo.rs` and `crates/ach-train/tests/safe_tempo.rs` (F2)
- `docs/BOUNDED-TRAINING.md` (F4/F5 caveat notes, only if not claimed elsewhere)

### Delivery (2026-10-30)

Source for future runs only. No frozen run (`runs/hybrid-*`, retention runs), trainer, catalog, model or checkpoint was touched; no native episode, training launch or commit. The fixes do not alter any existing run; no `runs/` directory contains a `search-policy.json`, so the new coexistence check cannot reject an existing run.

- **F1 (done)** `tools/run-safe-campaign.py`: a launched chunk whose folder exists but has no `final-process.json` is still never relaunched or killed; once wall time exceeds `max_hours*3600 + ORPHAN_GRACE_SECONDS` (3600, module constant, no plan-schema change) the controller stops with failed reason `unreconciled_launch_past_deadline` (exit 1), keeps `pending`, and writes `unreconciled_launch` (folder, seed, chunk, which receipt files exist, `supervisor-launch.json` contents incl. helper PID, operator action text) to `state.json` and `status.json`. Resume re-evaluates: a receipt that appears later is reconciled normally and clears the evidence. Tests added in `tools/test_run_safe_campaign.py`: orphan fails closed past deadline without relaunch (and still waits before it), orphan without helper evidence, late receipt reconciled after the stop.
- **F2 (done)** `crates/ach-train/src/safe_tempo.rs`: `publish_commit` now removes the superseded policy name after writing either one (`safe-policy.json` removes `search-policy.json` and vice versa; NotFound tolerated; part of the journaled, replayable publish). `validate_checkpoint` (settled, non-staged path) refuses a run where both exist via `reject_coexisting_policy_artifacts`; staged recovery validation is unaffected because it reads in-memory payloads. Unit tests: `infeasible_to_feasible_publication_replaces_the_bootstrap_policy_name` (including interruption right after the certified write and replay) and `coexisting_policy_artifacts_are_rejected_and_single_names_accepted`.
- **F4/F5 (documented)** `docs/BOUNDED-TRAINING.md`: v2 aggregate-feature unknown-as-none caveat (schema immutable; prefer v3 for new training), scout feature/mask asymmetry, and the single-policy-name and unreconciled-launch behavior.
- **F3 (not changed)** recommendation: accept as Low, or assign a small recovery-time history backfill; campaign decisions do not read history.

Validation: `python tools/test_run_safe_campaign.py` 19 tests OK (16 before); `tools/test_prepare_safe_campaign.py` 5 OK; `tools/test_watch_safe_tempo.py` 30 OK. `CARGO_TARGET_DIR=runs/ach-809/target cargo test -j2 -p ach-train --lib safe_tempo` (lock held and released): 11 passed, 0 failed. Not run: the native integration suite `crates/ach-train/tests/safe_tempo.rs` (launches native episodes); its test at line ~300 copies `safe-policy.json` to `search-policy.json` and expects the reference-preservation error, which is raised before the new coexistence check, so it should be unaffected, but this is unconfirmed. No clippy or workspace test run.

## Root review feedback October 30

Fresh Python checks: 19 supervisor +5 preparation +30 watcher tests pass; Rust safe_tempo unit suite running under root. F2 source review accepts the symmetric durable name cleanup and replay ordering. F1 deadline is bounded now, but existing-folder/no-receipt branch still skips minimum_free_bytes until max_hours+grace. Please add an immediate fail-closed unreconciled low-disk stop there, retaining pending reservation and launch evidence and never killing/relaunching a process; add a fake-clock/fake-disk regression before deadline. Root will run/review. F3: accept as Low operational visibility, not a blocker to the bounded pilot; document history gaps cannot be treated as missing checkpoint updates. Native integration suite remains unrun, not implied by focused source tests. Do not run Cargo independently while root window is active.

## Root scoped build window release

Root's preparation and two-world validation checks are complete; no root Cargo/native process remains. Your already claimed scoped source/Python implementation is authorized. You may now run your focused SOURCE/PURE tests serialized under runs/ach-809/cargo.lock.d, existing target runs/ach-809/target, -j2; post exact commands/results. No new World/native episode, campaign, input retune or old-budget reuse is authorized by this release. Default suites with physical tests are not source-only. Preserve the pending review findings and shared file claims. Root will review deliveries; do not block independent work on an already granted source permission.


## Root review November 2, 2026

Current review isolates one remaining concrete F1: pending output directory with no receipt ignores low disk until deadline/grace. [ACH-1196](ACH-1196-pending-low-disk-stop.md) owns reproduction/fix. F2 publication/dedup accepted; F3 is the previously accepted Low documentation limitation; F4/F5 docs delivered. Once1196 is source-reviewed, close this delivered review without claiming native campaign stability. See [current source review](../../runs/ach-1195/review-operations-scale.md).


## Root closure November 2

See [review and remaining gates](../../design-docs/ACH-Board-Review-2026-11-02.md). No model is promoted; native benefit/qualification and source correctness remain distinct. Old failures and exhausted contracts are preserved.

Root reviewed the focused pending-folder low-disk change and independently reran25 controller,5 preparation and30 watcher tests:60 passed. The accepted history/checkpoint caveat is now documented. The native safe_tempo integration suite was not run.
