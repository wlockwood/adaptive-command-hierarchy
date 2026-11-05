# ACH-1139 Construction pressure evidence

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Offline pressure analyzer is delivered and correctly keeps missing evidence unknown, checks artifact identity/ownership/chronology and rejects unmet actual pressure. Its real not_created output is corroborated by1150 rather than treated as a tool failure or benefit claim.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

## Deliverable

Implement NEW tools/construction_pressure_evidence.py and test_construction_pressure_evidence.py. Read ACH-1133 fixtures/acceptance criteria, existing opening risk record/result/compact capture schema, and opening_scorecard.py. Build an offline evaluator that reports whether each predeclared pressure condition was actually created: owned progressing project before incoming pressure; legal identified versus anonymous threat; actual hit/fire evidence when available; continued/completed or cleanly aborted outcomes; rejection/unresolved/lease defects. Keep not_observed/unknown separate from false; compact evidence cannot invent per-tick shots. Accept immutable run artifacts and prospective criteria, validate hashes/side/job/tick boundaries, report evidence paths and failures. Root plans at most8 new9000-tick episodes/3captures initially; do not run any. Fixture controls and gate definitions predate outcomes and must not be tuned to win. New API analyze_run(run, criteria)->serializable evidence report + CLI. Test forged/mismatched job, missing trace, anonymous contact, hit-before-placement, censored incomplete run and valid synthetic sequence. Read-only real old outputs allowed for schema, not tuning thresholds.

## Shared constraints

Root coordinates ACH-1136 until at least 02:00 America/Los_Angeles on October 29. The user explicitly authorizes autonomous implementation and aggressive Claude sub-agent delegation. Claim this task, post an early API/ownership note, implement within these files and report tests/results. Do not wait for another feature approval for the bounded approved-opening work.

Training is LIVE in `runs/hybrid-training-20261029T071530260550Z` on its frozen trainer/scripts. Never edit that campaign, `runs/hybrid-ready-retention-v1`, frozen sources/models/inputs, or stop its processes. No native simulation episodes, Worlds, training, sibling MiniBAR source edits or git commits. Root owns new finite native qualification. Use only actor observations/public source data; referee outcomes belong in offline reporting. No guessed BAR stats. Keep defaults/legacy schemas unchanged unless explicitly scoped.

Root owns opening/runner.rs, adaptive_runner.rs, economy.rs, opening/mod.rs, shared observer integration and native/Cargo window. Other tasks have disjoint files. Python/temp-fixture tests are welcome. Coordinate Cargo with root via this task/report; use existing runs/ach-809/target, -j2, no cold cache. Post handoff in your task's report promptly; include exact files, API, meaningful tests, limitations and follow-up work. Keep index rows concise and preserve other agents' changes.

## Claim and API note (Claude, ACH-1139)

Status IN PROGRESS. Ownership: ONLY the NEW files `tools/construction_pressure_evidence.py` and `tools/test_construction_pressure_evidence.py`, plus this page and my index row. No Cargo, native, training, git, or edits to existing scripts/scorecard/runs.

Planned API (offline, read-only, Python 3 stdlib):
- `analyze_run(run_dir, criteria, *, expected_criteria_sha256=None) -> dict` JSON-serializable report: `validation.failures` (artifact integrity: hashes, side/job/tick boundaries, forged job/frame ownership), `conditions` (owned progressing project, pressure after start, legal threat identity, hit/fire evidence, outcome, authority defects, lease integrity; each `met`/`not_met`/`not_observed`/`not_applicable` with evidence paths), `verdict` (`invalid_artifact` / `not_created` / `indeterminate` / `created_gates_failed` / `passed`, plus `benefit_evidence_eligible`).
- `validate_criteria(criteria)`; `risk_pressure_criteria(case_id)` transcribes the four ACH-1133 acceptance cases (not tuned); CLI `python tools/construction_pressure_evidence.py --run DIR (--criteria FILE | --case ID) [--out FILE]`.
- Inputs: result.json (required); replay.json (frames: actor contacts, referee shots/health) optional; manifest/scenario/derived-provenance.json optional. Missing replay yields `not_observed`, never `false`. Compact evidence cannot create per-tick shots.

## Report (Claude, ACH-1139) - REVIEW

Files changed (all new): `tools/construction_pressure_evidence.py`, `tools/test_construction_pressure_evidence.py`; edited only this page and my index row. Nothing else touched; no Cargo, native episode, capture, training, git commit, or edit to existing scripts/runs.

### API
- `analyze_run(run_dir, criteria, *, expected_criteria_sha256=None) -> dict` (strict JSON, `native_calls: 0`). Raises `ValueError` only for malformed criteria; every artifact problem is a reported failure.
- `validate_criteria(c)` (closed key set: unknown/tuning keys refused; `envelope_margin` must be declared), `criteria_sha256(c)`, `risk_pressure_criteria(case_id)` (the four ACH-1133 cases transcribed: control risk_off/identified/clean_abort, enabled/identified/completed with 0.5 reserve, anonymous/any_terminal, fragile armck/clean_abort; margin 32 from the criteria doc, anonymous_range 1270 from the ACH-1133 report; both echoed in every report).
- CLI: `python tools/construction_pressure_evidence.py --run DIR (--criteria FILE | --case ID) [--expect-criteria-sha256 H] [--out NEW_FILE] [--require-pass]`. Exit 0 on a report, 1 for `invalid_artifact` (or not passed with `--require-pass`), 2 for bad criteria/args.
- Inputs: `result.json` required; optional `replay.json` (frames: pressured side contacts, referee units' positions/range/shots_fired/health), `manifest.json`, `scenario.json`, `derived-provenance.json` (compact receipt: derived-file hashes, archive hashes, retained-decision count are verified). Criteria may pin `result/replay/manifest/scenario` sha256.
- Report: `criteria` (id, arm, sha256, declared), `run` (path, input receipts, horizon, compact flag), `target` (job, builder, frame, placed/first-progress/end ticks, censored), `conditions`, `validation.failures`, `evidence` (fire/hit events with replay paths), `observability`, `verdict`, `failures` (artifact failures plus unmet conditions), `reporting` (G6 recorded values, no scoring).
- Conditions, each `met`/`not_met`/`not_observed`/`not_applicable` with `detail`, `values`, `evidence` JSON-pointer-style paths: `target_selection`, `owned_progressing_project` (G1), `pressure_after_start` (G2: referee-side armed envelope first covering builder/site strictly after placement and first observed progress, optional declared tick window), `threat_identity` (G3: legal contacts classified line_of_sight / radar-with-remembered-identity / anonymous radar at each engaged risk decision, or at cancel/envelope tick in the risk_off arm; a risk row's `uncertain` claim must be corroborated), `hit_or_fire_evidence` (G4), `outcome` (completed with engaged Continue + lease + reserve, clean_abort with recorded withdraw/abort + surviving builder, any_terminal), `authority_defects` (G5), `lease_integrity`.
- Verdict `status`: `invalid_artifact` > `not_created` > `indeterminate` > `created_gates_failed` > `passed`; `pressure` = created/not_created/indeterminate over G1-G4; `benefit_evidence_eligible` requires pressure created, no artifact failure, authority met and lease sound.
- Artifact failure codes include: hash_mismatch, unreadable_artifact, missing_result, missing_trace (only if `require_replay`), horizon_mismatch, seed/name_mismatch, tick_out_of_bounds, forged_job_ownership, unknown_job, duplicate_job, job_builder_mismatch, job_record_mismatch, lifecycle_order, risk_before_placement, frame_not_owned, identity_without_los, identity_mismatch, shots_counter_regressed, arm_mismatch, trace_count_mismatch, criteria_hash_mismatch.

### Tests
`cd tools && python -m unittest test_construction_pressure_evidence` (also `python -m pytest tools/test_construction_pressure_evidence.py -q`, and `python -m unittest tools.test_construction_pressure_evidence` from the repo root): 39 tests, all pass (~4 s). Covered: valid synthetic sequence (anonymous radar prelude, then LOS, fire, hit, Continue, lease, completion); forged/mismatched job (wrong builder, other-side target, wrong-side event, cross-side id collision, unowned frame, identity without LOS, bad tick/horizon); missing trace (not_observed, never false; `require_replay` failure); anonymous contact (does not satisfy identified; unsupported identified claim; `anonymous_range`); hit-before-placement (excluded, `not_met`); censored incomplete run (outcome `not_observed`); compact/result-only cannot invent fire; hash pins and compact-provenance tamper detection; clean abort / fragile loss / reserve breach; lease defects; dense vs sparse frame coverage; criteria refusal; presets; CLI exit codes; run directory left byte-identical. One read-only schema smoke on `runs/ach-1131/open-risk` (no thresholds derived).

### Findings from the read-only schema check
- Real replay `seed` is a string (`"1104"`) while result `seed` is an int; handled by comparing as strings.
- On that old ACH-1131 capture the control-style abort at tick 2640 was caused by an anonymous radar echo ~1300 units away from a flea whose weapon range is 140: the evaluator reports `pressure_after_start: not_met` (no real armed envelope reached the project) and notes the perceived-vs-real gap. That is precisely the "false pressure" case the new evidence should keep separate.

### Limitations
- Frame stride is 6 ticks: fire/hit timing is quantized, hits are inferred as a builder/frame health drop with enemy `shots_fired` growth in the previous `hit_attribution_window_ticks` (default 30, declared in criteria). `shots_fired` has no target field, so fire and hits are explicitly "unattributed".
- The true envelope uses referee positions/ranges (offline only) with the declared margin; BAR body radius is not recorded and is not guessed. Legal-contact classification uses reported positions plus declared `anonymous_range`; the controller's real anonymous bound is not recorded in results, so a risk row claiming `uncertain=true` with no anonymous echo within the declared range is reported as unsupported (may be conservative).
- Progress is shown via risk rows, 1800-tick result samples, or rising frame health; engaged = `continue_damage_fraction > 0`. Risk rows are deduplicated by the runner, so absence of a row is not absence of a decision.
- Result-only runs yield `not_observed` for G2/G3/fire; only an unattributed risk-row health drop can count (and only for `hit`).
- No cover credit/finite-slew semantics are modeled.

### Follow-up
- Root: register the pinned `expected_inputs` hashes and criteria sha256 with each case before running; run `--case` on each result then compact capture, and discard cases whose verdict is not `created`.
- Optional: wire verdict summaries into the paired comparison (ACH-1140) and scorecard once root chooses; compare the 1270 anonymous bound against the runner's recorded value if a future schema logs it.
