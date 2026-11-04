# Outpost cost-of-aggression assessment

User approved this extension November 3, 2026. Opponent willingness to pay is unknown. Measure observed requirements and burden for aggression, and expose explicit preference scenarios rather than a deterrence probability or universal score.

## Behavior

Add optional `mode: outpost` alongside existing `survival` evaluation. Preserve old settings/results by default. Outpost mode continues the 50%,60%,70%... fresh-world ladder through its ceiling even after a mission break. Test registered, opposite, left-flank and right-flank public-terrain approaches by default. Keep failed staging/routing, unqualified reports and horizon censoring visible. There is no claim of optimal attacker behavior or actual psychological deterrence.

Separate attacker force **committed**, resources actually **lost**, surviving force value, and observed objective time / approximate mobilized resource-seconds. Apply M+E/60 consistently to all capital/loss values, with build work separate. Do not treat the entire surviving army as spent or charge installed defense capital twice.

Measure protected production using per-extractor source income, actual generated metal, final survival and sampled death-time intervals. Report income generated/denied/preserved against the matching no-defense control; fraction of initial production lost; times/bounds to25%,50%,100% production destruction; all-extractor destruction. Richness matters, not extractor count. Preserve interval/horizon uncertainty and qualification.

Acquisition is an explicitly labelled **sampled foothold proxy**: all selected extractors destroyed, all armed placed defenses destroyed, and at least one living attacker observed inside the study region throughout a selectable sampled hold window (default10seconds). Walls alone do not need destruction. This does not model rebuilding, counterattacks or true ownership transfer. No false success when there are no resource targets, missing actor/frame evidence, insufficient horizon, or unqualified navigation. Native frames support bounded observations, not proof of continuous occupancy between samples.

For goals `deny_25`, `deny_50`, `destroy_extractors`, `foothold`, produce Pareto frontiers of qualified observed successes over committed resources, sampled cumulative losses by objective confirmation, and objective time. Retain exact final-episode losses separately: attrition after the objective is not automatically required cost. Per-goal loss bounds use complete initial attacker IDs and lower/upper sampled confirmation times; unknown timing/cost evidence cannot become a frontier success. Reports declare a method ID, and comparison rejects mixed/missing methods. Keep all nondominated alternatives; report minima as observed points, never exact thresholds. Unknown/missing trials must not improve a frontier. Keep defended and paired bare frontiers separate and retain failed-control status.

Show three labelled attacker-preference scenarios, not beliefs about a real opponent:

- Cheap harassment: deny25%; prioritize actual losses, then force commitment, then time; loss tolerance25% of committed force.
- Determined denial: destroy extractors; prioritize commitment, then losses, then time; loss tolerance100%.
- Resource acquisition: foothold proxy; prioritize commitment, then losses, then time; loss tolerance100%.

Profiles select among observed successful attacks satisfying their declared bounds. If none qualify, say **no observed acceptable attack** with coverage/unknown counts, not **deterred**. These assumptions are visible; report tradeoffs without inventing an overall willingness-to-pay estimate.

Compare against a saved outpost assessment. Require matching map/catalog/evaluator hashes, case/mission/targets/region, threat family, seed, horizon, approaches and hold window. Cost/layout differences are intended. Report matched attack signatures separately; differing sampled force coverage cannot support an aggregate winner. Overlay raw frontiers, show defense investment and comparable observed effects; retain source/evaluation binding in saved examples and JSON exports.

## Contracts and ownership

Root: service/HTTP/storage, documentation, final integration/native/browser checks. Metrics agent: new `tools/defense_workshop_assessment.py` and tests. Domain agent: existing core + tests and approach/evaluation integration. UI agent: existing workshop HTML/CSS/JS/helper/browser tests. Preserve all frozen campaigns, v9 executable, source input bundle and unrelated concurrent edits. No commits/publish/automatic training.

`validate_settings` adds `mode` (survival default), `approaches` (list of registered/opposite/left/right, default registered for survival, all4 for outpost), `occupation_seconds` (default10, 1..60). Native budget=2*levels*approaches. Outpost forces stop_on_break=False in normalized settings with explicit UI explanation. Approach generation uses only public terrain, keeps spawn positions outside the denial region, and records nominal/actual staging; unsafe approaches become unknown, not cheap successful raids. Flat wave indices stay unique across all approaches; each row carries percent, approach_id and level_index. Replay lookup supports the expanded finite row range.

Metrics exports: `assess_trial(request,result,catalog,*,hold_seconds=10)` -> JSON metrics; `assess_pair(request,result,control_result,catalog,*,hold_seconds=10)` -> {defended,bare,incremental}; `build_assessment(trials,*,defense_cost,context)` -> report; `compare_assessments(current,reference)` -> compatible comparison. Trial row: id/index/percent/approach_id/actual_cost/outcome/qualified/paired_qualified/assessment. `assessment` is assess_pair output, unavailable/error metadata for skipped rows. Exact fields communicated by metrics agent before integration.

Report: schema_version=1, format=ach.outpost_assessment, context, defense_cost, coverage, goals (pergoal defended/bare frontiers), profiles, trials, limitations. Report context includes case_id,mission,protected_nodes,region,map_sha256,catalog_sha256,executable_sha256,seed,threat,max_ticks,approaches,occupation_seconds. Attach final report as summary.assessment; save it in example.evaluation.assessment. Server GET job includes summary; POST `/api/compare` {job_id,example_id} compares current outpost report with a saved one. Example list exposes has_assessment.

UI: mode choice, visible hold-window assumption and approaches, full-ladder notice, per-wave absolute commitment/loss/time, production and income changes, defended-vs-bare frontier chart/table, preference scenario results, coverage/unknown badges, saved-example comparison, replay selection. Keep existing editor and survival operation. Clear stale assessment/comparison after relevant edits. No model promotion or true-acquisition claims.
