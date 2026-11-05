# ACH-1022: frozen extended curriculum

Status: READY (inputs and static qualification). Native preflight and training are owned by the parent integration task. No native episode, build, training, cached run, policy assessment or historical assessment was executed/read by this preparation task. Brief ACH-1017/1018 narrative reports supplied the identified interface/curriculum gaps; no case outcome was used to choose these inputs.

The frozen [curriculum](../../examples/bar-extended-platoons/README.md) supplies 16 training cells (8 Raid scenarios, seeds 307/311), 12 development cells (4 Raid, 1 Defend, 1 Withdraw, seeds 313/317) and 16 untouched E3 cells (6 Raid, 1 Defend, 1 Withdraw, seeds 401/409). Optimization is 28 cells per model, below the requested 48-cell pilot cap. Defend and Withdraw retain their existing physical goals and competing missions; Withdraw is explicitly a masked Regroup guard rather than a promised learned decision.

T3/D3 seed sets are new and disjoint. E3's numeric seeds repeat prior R2's requested 401/409; its scenario identities and combinations are new. Neither seed-only variation nor full seed independence from historical R2 is claimed. No E3 episode or outcome may be read during preflight, training, selection, feasibility probes or debugging. Final assessment needs separately authorized one-time execution after final selection.

Changes are limited to a standalone generator, focused Python tests, new frozen data and this receipt. The generator pins source scenario/catalog/map bytes from the existing portable source archive, refuses overwrite, preserves actual unit health/damage/ranges/sight/speed, and copies the unchanged map. Rosters and placements were authored before any native results. All points and rallies are in bounds; every pair of spawns clears both 60 world units and the sum of physical radii. Named mission targets remain actual assets rather than the unrelated mission-region center.

The manifest measures input diversity: mobile combat HP ratios 0.792–2.049, two exposed arrival spreads above 25 seconds, rocket-majority rosters, slow short-range guards mixed with long support, visible and hidden contacts, hidden flanks, and tight versus broad starts. Legal Flea scouts start within their actual sight of the asset. Knowledge is generated only through normal LOS; later visible-to-remembered transitions require native replay verification and are not asserted as a guaranteed outcome.

Validation: `python -m unittest discover -s tools -p test_prepare_extended_platoon_curriculum.py -v` passes all six tests. These verify exact byte reproduction in an isolated checkout containing only this generator plus preserved sources; changed input/overwrite refusal; exact counts and seed separation; no duplicate name/seed/path-independent identity against earlier source/archive input receipts; unchanged stats, sensors, goals and missions; physical spawn clearance; and measured diversity. Reading earlier input identity receipts does not read assessment outcomes.

The generator emits approximately 144 KiB of JSON, under its 225 KiB data limit. Added generator, tests, documentation and generated data together stay under the 250 KiB tracked-data budget. All cases and failures must be retained after preflight; no source/stat/goal/seed adjustment is authorized as a response to performance. Model competence and native feasibility remain unverified by this input task.

## Metadata correction after baseline preflight

Review found that `rules.train` incorrectly excluded development from search fitness. Safe-search evaluation and candidate ranking use both the 16 training and 12 development cells. Development is exposed optimization/selection data. The generator, manifest wording, README partition description and focused test now state that behavior explicitly; E3 remains untouched.

This correction changes only manifest metadata after the parent's 28-row baseline preflight; all 28 rows and failures remain retained, without filtering or tuning. The manifest SHA256 changes from `e863d8d70f34669964efdaf59775b3f11130881fffe7d5aa2208816ef32d2fe0` to `36cff9d18b3bd590e07301c859eefd06b9ce30b0fd1973b1be7afd87f24af13e`. Every scenario, seed, geometry, map and catalog byte remains identical to the initial freeze. The only changed manifest field is `rules.train`; all existing `output_sha256` entries were verified before and after. All seven focused tests pass, including byte-exact regeneration and the new partition wording assertion.

## Tracking summary (2026-10-24)

Status: INPUTS FROZEN. Owner: Codex curriculum helper.

[Fresh extended curriculum](ACH-1022-extended-curriculum.md); 28 optimization cells and 16 untouched evaluation cells, no episode execution by author.
