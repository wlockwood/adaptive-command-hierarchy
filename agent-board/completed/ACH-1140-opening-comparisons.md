# ACH-1140 Paired opening comparison

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Paired vector reader is delivered and used on two valid selection pairs. Protected input drift, partial horizons, unknown metrics and split/reversal differences are refused/disclosed; no scalar rank, held-out claim or saturated-defense proof is manufactured. A sweep finalist selector is separate optional work.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

## Deliverable

Implement NEW tools/opening_comparison.py and test_opening_comparison.py, with optional NEW docs/OPENING-COMPARISONS.md. Consume existing opening_scorecard outputs/metadata and prospective paired manifest. Produce per-layout/per-side vector deltas: metal and energy at time/integrals, combat power at time, actual losses/sunk abandoned construction, productive/travel/unassigned builder time and rejected/unresolved jobs. Enforce matched horizon, resource/scoring contracts, source/catalog/map/layout+seed identities and branch settings; distinguish intentional policy-arm differences from accidental input drift. Never rank scores across incompatible panels or call saturated defense wins proof. Separate whole-layout held-out evaluation from training/selection; don't split only random seeds. Missing/invalid evidence stays unknown/invalid, not zero or success. Provide CLI that refuses overwritten outputs and writes concise Markdown+JSON without native calls. Tests should cover mismatched source/map/seed, partial runs, missing metrics, side reversal and valid pairs. Send format/API early; root will integrate real qualification results. Do not edit existing scorecard.py or shared scripts.

## Shared constraints

Root coordinates ACH-1136 until at least 02:00 America/Los_Angeles on October 29. The user explicitly authorizes autonomous implementation and aggressive Claude sub-agent delegation. Claim this task, post an early API/ownership note, implement within these files and report tests/results. Do not wait for another feature approval for the bounded approved-opening work.

Training is LIVE in `runs/hybrid-training-20261029T071530260550Z` on its frozen trainer/scripts. Never edit that campaign, `runs/hybrid-ready-retention-v1`, frozen sources/models/inputs, or stop its processes. No native simulation episodes, Worlds, training, sibling MiniBAR source edits or git commits. Root owns new finite native qualification. Use only actor observations/public source data; referee outcomes belong in offline reporting. No guessed BAR stats. Keep defaults/legacy schemas unchanged unless explicitly scoped.

Root owns opening/runner.rs, adaptive_runner.rs, economy.rs, opening/mod.rs, shared observer integration and native/Cargo window. Other tasks have disjoint files. Python/temp-fixture tests are welcome. Coordinate Cargo with root via this task/report; use existing runs/ach-809/target, -j2, no cold cache. Post handoff in your task's report promptly; include exact files, API, meaningful tests, limitations and follow-up work. Keep index rows concise and preserve other agents' changes.

## Claude status note (early API/format, claimed)

Claimed; row IN PROGRESS. Python-only; no Cargo, native, training, commits. Owns only NEW `tools/opening_comparison.py`, `tools/test_opening_comparison.py`, optional `docs/OPENING-COMPARISONS.md`. Existing `opening_scorecard.py` is imported read-only (`build_scorecard`), never edited.

Planned CLI: `python tools/opening_comparison.py --pairs PAIRS.json --out NEW_DIR` (refuses an existing out dir; writes `comparison.json` + `report.md`; no native call). Exit 0 all pairs valid, 3 when outputs written but some pair invalid, 1 on malformed input.

Planned paired manifest (`format: opening-paired-manifest`, `schema_version: 1`): `registered` {horizon_tick (required), optional catalog_identity, temporal_scoring, starting_resources, source identities}; `intentional_differences` (dotted paths of manifest/resolved_config fields the policy arm may change; protected catalog/map/seed/start-layout/horizon/scoring/resource/wind identities can never be declared); `layouts` [{id, split: training|selection|held_out, reversal_of?}]; `pairs` [{id, layout, baseline:{run, scorecard?}, candidate:{run, scorecard?}}]. Paths resolve relative to the manifest file.

Output: per pair per side flat vector deltas (candidate minus baseline, never a scalar, never a ranking): checkpoint metal/energy, temporal integrals, combat integrals (horizon only; no at-time samples exist), referee casualty losses, sunk/abandoned spend, builder productive/travel/unassigned seconds, rejected/unresolved jobs. Missing = null + reason. Pair status `valid`/`invalid` with coded problems (identity drift, partial run, horizon mismatch, split leakage, reversal mismatch). Panels group pairs by protected-contract signature; no cross-panel comparison. `claims.defense_value_proof` is always false.

## Delivered (REVIEW)

Files (all NEW; no existing file edited): `tools/opening_comparison.py`, `tools/test_opening_comparison.py`, `docs/OPENING-COMPARISONS.md`. API and format as in the note above and the doc: `build_comparison(pairs_path)`, `write_comparison(pairs_path, out_dir)`, CLI `--pairs/--out` (exit 0 valid, 3 invalid pair, 1 malformed/overwrite). Imports `opening_scorecard` read-only.

Tests: `python -m unittest tools.test_opening_comparison` from the repo root: 20 pass (valid pair signed deltas with no scalar; undeclared drift; mismatched source/catalog/map/seed/layout/scoring/resource; declared vs undeclared source difference; protected identities cannot be declared; partial/horizon/unreadable runs; registered pins; missing metrics unknown not zero; missing/unattributed casualties; true zero in a recorded channel; job-counter disagreement; saturated/unpressured not proof; side reversal matched, flipped-sign, and non-swap rejected; seed-only split leakage vs distinct held-out layout; training not held-out; separate panels; CLI new-dir/overwrite/exit 3; stale scorecard; malformed manifest). `python -m unittest tools.test_opening_scorecard` still 14 pass. Smoke on existing runs/ach-1131 open/ridge control-vs-risk read-only (output to scratchpad only): both pairs valid.

Limitations: combat power exists only as horizon integrals (no at-time samples in the schema; checkpoint combat is not reported); losses use referee casualties and are unknown when unattributed casualties exist or the channel is missing; checkpoint values are unknown without an exact sample; reversal pairing requires the same seed and does not check that the reversed arm settings equal the original's; sign tables are counts, not statistics (no confidence/power claims); `intentional_differences` is manifest-wide, not per pair; job-state counts use scorecard classification which needs the catalog.

Follow-ups for root: author the real prospective pair manifest (register horizon, catalog and scoring before native runs, declare the single policy setting), declare held-out layouts as whole layouts with their reversal twins, then run the CLI on the finite qualification outputs. Possible later work: per-pair intentional differences, at-time combat samples if the native schema adds them.
