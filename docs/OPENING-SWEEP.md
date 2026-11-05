# Finite opening baseline sweep plan

`tools/opening_sweep_plan.py` writes a bounded, prospective manifest for a **tuned scripted policy**: a small deterministic search over existing `AdaptiveEconomyConfig` scalars (`crates/ach-minibar/src/opening/economy.rs`) applied identically in every state. It is not PPO and not learning (no policy network, log-probability, critic or sampling). It is the control arm a learned opening policy must beat on held-out whole layouts. The tool runs no simulator, training or native call, reads no outcome, and never ranks arms.

```
python tools/opening_sweep_plan.py plan     --spec SPEC.json --out NEW_DIR
python tools/opening_sweep_plan.py verify   --plan NEW_DIR/sweep-plan.json --spec SPEC.json
python tools/opening_sweep_plan.py held-out --plan NEW_DIR/sweep-plan.json --spec SPEC.json --arm ARM_ID --out NEW_DIR2
```

Exit 0 success, 1 refusal (stderr names a stable code such as `budget_exceeded`). Outputs are immutable: an existing `--out` is refused, and a refused plan writes nothing.

## Spec (`opening-sweep-spec`, schema 1, unknown fields refused)

- `declaration`: exactly `{"policy_kind": "tuned_scripted_baseline", "learning_claim": false}`.
- `registered`: `horizon_tick` (1..9000), `catalog_identity`, optional `source_identities` and `starting_resources` (carried into the ACH-1140 `registered` block), and the required `reward_contract`: `temporal_scoring` (the four-channel normalizers and weights, declared before outcomes) and `selection` (`metric` `recorded_score.total`, `aggregate` `mean_delta_over_selection_pair_sides`, `min_improvement`, `feasibility` tolerances that must at least bound `jobs.rejected` and `jobs.unresolved`, `tie_break` `baseline`).
- `baseline.adaptive_economy`: overrides on the documented defaults; unknown fields are refused. The baseline is frozen by hash.
- `grid`: axis -> values over `interval_ticks`, `max_expansions`, `max_defenses`, `max_power_topups`, `max_one_way_seconds`, `min_productive_seconds`, `target_metal_income`, `energy_buffer_seconds`, validated as `AdaptiveEconomyConfig::validate` does. Booleans and `safety` are not sweepable. Hard limits: 4 axes, 6 values per axis, cross product 64.
- `inputs`: the whole-layout split manifest path and its pinned `layout_manifest_sha256` (a changed manifest is refused).
- `evaluation`: `search_splits` (`selection`, optionally `training` as diagnostic only; `held_out` is refused), `seeds` per split, `capture_replay` must be false.
- `budget`: caps on arms, cross product, episodes, bytes, wall seconds, parallelism (<= 4) and per-episode timeout (<= 900 s), plus the per-episode byte and second estimates the anticipated totals use. Wall time is bounded conservatively as `ceil(episodes / parallel) * timeout`.

## Plan (`opening-sweep-plan`)

`sweep-plan.json` holds the frozen identities (baseline config, scoring and selection-rule hashes, catalog, horizon, input hashes), the distinct arms (identical resolved configs are merged and listed under `merged_duplicates`; a grid point equal to the baseline is merged into it), every selection-stage episode (`choice` for selection layouts, `diagnostic_only` for training), anticipated episodes/bytes/walltime, and a held-out stage that stays `locked_until_selection` with a reserved count (baseline plus exactly one finalist).

`paired-manifest.selection.json` is a skeleton in the ACH-1140 `opening-paired-manifest` format (the run directories do not exist yet; the swept fields are the declared intentional differences).

`verify` regenerates the plan from the registered inputs and refuses any drift. `held-out` emits the one-shot held-out pair manifest for a named finalist and writes `held-out-lock.json` beside the plan, so a second finalist is refused.

## Layout leakage rules

Layouts are split whole. A family id or content hash appearing in two splits is refused (`split_leakage`), as is a reversal twin in a different split, a twin of a different family, or a missing twin in a searched or held-out split (both orientations are required). Seeds are never a split. The layout input contract is isolated in `_normalize_layouts` (`id`, `split`, `family_id`, `content_hash`, optional `reversal_of`; a few aliases are accepted) pending alignment with the ACH-1147 manifest.

Tests: `python tools/test_opening_sweep_plan.py`.
