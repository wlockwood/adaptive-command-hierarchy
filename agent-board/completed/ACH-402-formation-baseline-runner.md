# ACH-402: Matched formation baseline runner

Status: DONE, Codex. User directed proceeding to the next implementation step; training workflow S1 follows the completed first POC, inspector and contested-objective corrections. [Results and limits](../../design-docs/ACH-Formation-Baselines-Results.md) link the final receipt. This delivers initial comparison infrastructure/development evidence, not a strong-baseline or learned-superiority claim.

Implement `ach-runner --compare-formations SCENARIO_DIRECTORY [--seed N] [--learner-side 0|1] [--out NEW_DIRECTORY]`. Default seeds 7 and 19, learner side 0. Compare heuristic/charge/hold/orbit/encircle/kite with exactly the same initial scenario and unchanged opponent configuration. Normal single episodes gain `--selector NAME` to inspect a chosen baseline with ordinary full replay artifacts.

Outputs: compact JSON per-case mission summaries, actual requested/accepted formation counts and switches, matched comparison and configuration/build provenance; progress counts and throughput. Use the existing native episode runner sequentially without exporting every episode. This is not the deferred worker-pool/training implementation and claims no learned policies. Lifecycle applicability and dwell remain visible.

Validate inputs before evaluation; refuse output overwrites, unsupported schemas/selectors/sides and mixed CLI modes. Report paired mission outcomes and losses, keep heuristic reference and label hindsight best fixed as a diagnostic rather than a deployable upper bound. All 13 current synthetic fixtures are development cases, not sealed tests.

Claude owns core files in [ACH-401](ACH-401-fixed-formation-selectors.md). Codex owns runner files/tests, runnable docs and qualification. One fresh review follows integration. No MiniBAR writes or commits.

Final qualification after one [Claude runner review](ACH-403-report.md): 160 workspace tests, one explicit Rust/JavaScript bridge, 11 model tests, seven browser checks, 312 fixed/heuristic comparisons and 26 ordinary release scenarios pass. Every comparison has matched seeds/configurations/opponent identity and zero engine rejections. Revised-mission gain/regression lists, seed sensitivity, named-mode request shares, external-source fingerprints and uppercase JSON/error paths are covered. Original ach-demo evidence remains unchanged. All changes remain uncommitted.
