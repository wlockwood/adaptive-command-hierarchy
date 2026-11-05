# Paired opening comparison

`tools/opening_comparison.py` compares two arms (baseline, candidate) of finite opening qualification runs, layout by layout, from existing `result.json` and `manifest.json` evidence. It reads the evidence through `tools/opening_scorecard.py` (unchanged) and never runs a simulator, trains, or edits runs.

```
python tools/opening_comparison.py --pairs PAIRS.json --out NEW_DIR
```

`--out` must not exist. It writes `comparison.json` and `report.md`. Exit code 0: every pair valid. 3: outputs written but a pair or the manifest is invalid. 1: malformed input or existing output.

## Paired manifest

`format: "opening-paired-manifest"`, `schema_version: 1`. Paths resolve relative to the manifest file.

- `registered`: `horizon_tick` (required, 1..9000) and optionally `catalog_identity`, `temporal_scoring`, `starting_resources`, `source_identities` (dotted path to expected value). Register before outcomes exist.
- `intentional_differences`: dotted paths (`manifest.*` or `resolved_config.*`) the policy arm is allowed to change, e.g. `resolved_config.adaptive_economy.risk_priced_continuation`. Catalog, map, seed, start layout, horizon, scoring, resource and wind identities are protected: declaring one is a manifest error. Source identities (`manifest.executable_identity`, `manifest.native_*`) differ only if declared.
- `layouts`: `{id, split: training|selection|held_out, reversal_of?}`. A layout is a map plus start placement; `reversal_of` names the side-swapped twin.
- `pairs`: `{id, layout, baseline: {run, scorecard?}, candidate: {run, scorecard?}}`. An optional archived `scorecard.json` is accepted only if its entry matches the run's result and manifest SHA-256 hashes.

## Validity

A pair is `valid` only if both arms load, end at the registered horizon with complete temporal evidence and both sides, match registered contracts, share one map/start layout and seed, and differ only in declared intentional settings. Undeclared branch or source drift, partial runs, stale scorecards, inconsistent job counters and malformed referee data make the pair `invalid` with coded problems and no deltas. Layouts sharing a map/start identity cannot sit in different splits (a seed-only or side-reversal split is leakage), and a reversal must be the exact start swap of its original with the same seed.

## Output

Per valid pair and side, flat metrics with `baseline`, `candidate`, `delta` (candidate minus baseline) and `unknown` (reason when any side is not recorded; null is never zero): `checkpoint.<tick>.<resource>.<field>`, `horizon.*`, `integral.*`, `cumulative.*`, `combat.dps_seconds|hp_seconds` (horizon integrals; no at-time samples are recorded), `recorded_score.total`, `loss.count.*` and `loss.source_cost.*` (referee casualties), `sunk.*` (spend of canceled, lost or unresolved jobs), `builder.*` seconds, `jobs.*`. Pairs are grouped into panels by their protected contract; counts of delta signs are given per panel and split, and only `held_out` pairs count as held-out evidence. There is no scalar, ranking or cross-panel comparison. `claims.defense_value_proof` is always false, with reasons such as an unpressured run or a saturated defense budget. `reversal_checks` report, for headline metrics, whether the per-start-slot delta has the same sign in both orientations.
