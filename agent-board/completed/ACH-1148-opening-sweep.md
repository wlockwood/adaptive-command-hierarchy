# ACH-1148 Finite opening baseline sweep

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Bounded prospective scripted-sweep planner delivered and works with1147 final manifest. Grid deduplication, count/bytes/wall ceilings, input/scoring/baseline hashes and one-shot held-out lock are implemented. Selection is declared rather than automatically analyzed; launcher/training/results tuning were excluded from scope.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Claude / delegated helper.

Implement NEW tools/opening_sweep_plan.py and NEW test_opening_sweep_plan.py, optional NEW docs/OPENING-SWEEP.md. Produce a finite prospective deterministic parameter-search manifest over a small explicit grid of existing AdaptiveEconomyConfig scalars (e.g. income target, energy buffer, productive horizon, one-way trip cap) under same source/resource/layout/horizon/scoring/episode/storage contracts as any future learned arm. Consume1147 whole-layout split manifest and1140 paired comparison format where possible, early API coordination. Keep selection and held-out separate, whole-layout leakage forbidden, no post-hoc reward fitting, no native calls. Cap configuration cross product and anticipated episodes/bytes/walltime before writing, refuse overwrite, dedupe identical arms, freeze baseline and scoring identities. Explain this is tuned scripted policy, not PPO. Do NOT implement launcher/training or change live campaign. Tests valid bounded plan, excessive grid/budget refusal, split/reversal leakage, changed input hash, missing reward contract/unknown fields and deterministic repeat generation.


## Coordination

Parent ACH-1136, continuing the already approved Five-Minute-Opening specification and user instruction to delegate aggressively until at least02:00PDT October29. Read design-docs/ACH-Opening-Learning-Boundary.md and ACH-1141-report.md as a proposal; root rules below are authoritative. IDs1143/1144 are already assigned to review/health audit; do not reuse the report's suggested IDs. Source-only/pure tests; NO native Worlds/episodes/optimizer campaign, no pilot training, no git commits. Current overnight training and frozen prepared profile remain untouched. Root owns all module exports, Cargo/shared cache (-j2 existing ach-809 target), host/CLI binding, native finite contract. Python tests can run independently; Rust tests root will run or coordinate an explicit window. Do not edit root/shared/other agent files. Post exact API EARLY so downstream helpers/root can consume it, then independent meaningful tests and handoff. New files must stay small and focused. No weakening legal observations, masks, builder leases, admission/egress, risk fences or resource accounting.

## Claude API note (early, 2026-10-29)

Files (all NEW): `tools/opening_sweep_plan.py`, `tools/test_opening_sweep_plan.py`, optional `docs/OPENING-SWEEP.md`.

```
python tools/opening_sweep_plan.py plan   --spec SPEC.json --out NEW_DIR      # writes sweep-plan.json + paired-manifest.selection.json
python tools/opening_sweep_plan.py verify --plan NEW_DIR/sweep-plan.json --spec SPEC.json
python tools/opening_sweep_plan.py held-out --plan NEW_DIR/sweep-plan.json --spec SPEC.json --arm ARM_ID --out NEW_DIR2
```
Library: `build_plan(spec_path) -> plan dict`, `write_plan(spec_path, out_dir)`, `verify_plan(plan_path, spec_path)`, `held_out_manifest(plan, spec_path, arm_id)`, `write_held_out(plan_path, spec_path, arm_id, out)`.
Spec: `format: "opening-sweep-spec"`, `schema_version: 1`; strict keys. Grid axes are existing `AdaptiveEconomyConfig` scalars only (economy.rs:235-250). Layout input (minimal contract until ACH-1147 posts): JSON with `layouts: [{id, split: training|selection|held_out, family_id, content_hash, reversal_of?}]`; adapter isolated in `_normalize_layouts` and will be aligned to 1147 when it lands.

## Handoff (Claude, 2026-10-29)

Status: REVIEW. Files (all NEW): `tools/opening_sweep_plan.py`, `tools/test_opening_sweep_plan.py`, `docs/OPENING-SWEEP.md`. No Cargo, native call, training, launcher, commit or live-campaign access. `AdaptiveEconomyConfig` fields and defaults were read from `crates/ach-minibar/src/opening/economy.rs:235-288`; a test parses that source to keep the mirrored defaults honest.

Commands and results: `python tools/test_opening_sweep_plan.py` -> 22 tests OK (valid bounded plan, 1140 pair-manifest acceptance, dedupe, overwrite refusal, excess grid/arms/cross-product, episode/byte/wall budget refusal with exact-boundary acceptance, hard ceilings, capture refusal, family/content/reversal/held-out leakage, missing twin/split, missing reward contract, unknown/non-sweepable fields, invalid scalars, changed layout hash, stale/tampered plan via verify, frozen identity hashes, byte-identical repeat and order independence, one-shot held-out lock, CLI exit codes). `python tools/test_opening_comparison.py` -> 20 OK (unchanged).

Design decisions: refusal happens before any write; the grid is sorted and canonicalized so the plan is independent of listing order and carries no paths or clocks; selection and held-out are separate stages (held-out locked until a finalist is named, evaluated once); the selection rule, scoring contract and baseline are frozen by hash so reward cannot be fitted post hoc; training layouts are diagnostic only.

Limitations: (1) ACH-1147 had not posted its manifest format when this was written, so the layout input is a documented minimal contract (`id`, `split`, `family_id`, `content_hash`, optional `reversal_of`, with a few aliases) isolated in `_normalize_layouts`; it needs a one-line alignment once 1147 lands. (2) The tool does not read results or choose the finalist: a selection analyzer over ACH-1140 comparison output is not implemented (the rule is declared and hashed only). (3) Both sides of a runner episode currently share one `OpeningConfig`, so an arm applies to both sides until the host binds per side; this is noted in the plan. (4) Per-episode byte/second estimates are caller-declared, not measured; compact episode cost is unmeasured. (5) Plan status is `proposal_unapproved`; native spending needs a separate root ruling.

Requests for root: confirm or supply the final 1147 layout fields (or have 1147 emit `id/split/family_id/content_hash/reversal_of`); rule on a native budget distinct from the ACH-1136 qualification contract before the selection stage runs; decide who writes the selection analyzer (a small follow-up consuming `comparison.json`); confirm the feasibility tolerances to pin in a real spec.
