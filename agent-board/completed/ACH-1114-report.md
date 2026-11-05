# ACH-1114: Opening evidence vector scorecard

Implemented `tools/opening_scorecard.py` and nine synthetic/temp-directory tests in `tools/test_opening_scorecard.py` after reading ACH-1105 and current native opening output contracts. Claimed the still-READY task with an exact-byte index recheck. No existing run artifacts were read or modified by this helper. No Cargo, native episode or training operation was invoked.

## Run

```powershell
python tools/opening_scorecard.py --run RUN_DIR --run OTHER_RUN_DIR --out NEW_REPORT_DIR
```

Output is `scorecard.json` plus `report.md`. The destination must not exist, even as an empty directory. Every input is read and validated before output creation. Existing results remain untouched.

## Evidence contract

The scorecard preserves each run and both own-side records separately. Metal and energy have independent generated, spent, stored, overflow and recorded income-rate columns at each registered 60-second checkpoint and the horizon. Earlier checkpoints use only the latest own sample at or before that tick, record its actual evidence tick and label missing exact samples. A final native economy result can supply the horizon, never an earlier checkpoint. Income rates are diagnostics, not an additional reward.

Horizon per-asset generation is grouped into declared commander, source-native extractors, other and unknown. Commander identity uses the scenario's explicit CommanderStart together with native catalog availability, not unit-name prefixes or guessed income rates. If the source catalog is inaccessible, the known actual total goes into unknown attribution and source-specific groups remain null. Earlier source splits remain null when the schema records per-asset attribution only at the horizon.

Per-job output retains job, builder/producer, project and frame identity; lifecycle timings; first income; productive ticks/seconds; state counts; completion history; cumulative project spend; and known terminal/unresolved sunk spend. Factory producer identity comes from owned unit/generation/job-frame mappings and native factory facts. Costs group into economy, production capacity, defense infrastructure, mobile and unknown only where those facts support the category. The tool never substitutes the project-spend sum for native total spending or upkeep.

Missing upkeep spend, unmet demand and unavailable native metrics remain null. Protocol `plan_completed` is explicitly labeled protocol-only. Source cost never establishes combat or defense strength. The referee channel preserves recorded physical objective outcomes, including null/unknown rather than failure, and keeps enemy trades, asset retention under actual attack and measured defense utility null without the required attribution/counterfactual evidence. It computes no scalar ranking, exchange rate or competitive victory.

Input receipts include SHA-256 for result, manifest and any available catalog. Catalog identity is checked against either the runner's recorded FNV-1a-64 identity or a SHA-256 identity; mismatch refuses classification. Native schema/version, duplicated side/job identities, malformed/nonfinite/negative metrics and impossible event/milestone timing are refused. Missing catalog/optional metrics instead produce explicit missing-evidence reasons.

## Verification

Tests were written before the tool and failed for the missing implementation. Initial seven tests passed after implementation. Two additional integrity/optional-outcome cases brought the suite to nine; their observed failure exposed boolean schema acceptance and unselected negative sample metrics, which were corrected before the final passing run.

```text
python -I tools/test_opening_scorecard.py
Ran 9 tests ... OK
```

Coverage: immutable inputs and SHA receipts; both same-run mirrored side summaries; separate resource columns; exclusion of starting bank; source-fact classification independent of names; checkpoint causality; missing catalog/metrics; actual producer-role identification; sunk versus native spending; catalog identity mismatch; malformed/nonfinite values; null physical outcomes; independent multi-run records; and refusal to overwrite output.

Root owns execution against actual qualification runs and interpretation of the resulting evidence. This helper has not inspected those results, inferred controls from names, paired unrelated layouts or claimed a qualified defense posture.
