# November 18 board integration review

Five workers handled 32 Review and In Progress tickets, regardless of owner. Four execution slots allowed the root and three workers at once, so five workers ran in two waves. Root kept one private, offline Cargo target, integrated shared changes and checked them together. No frozen run, campaign, input, or allowance was modified or reused. No new native qualification or training ran.

## Accepted and archived

| Tickets | What is usable now | Evidence and boundary |
| --- | --- | --- |
| [ACH-1277](ACH-1277-resilient-pause-resume.md) | Resilient packages can expose pause, resume, stop and explicit status. Terminal handling wins over queued resume at cutoff. | 155 focused Python tests, including a real disposable Windows Job Object regression. Existing frozen packages do not acquire commands retroactively. |
| [ACH-1306](ACH-1306-budgeted-investment-refill.md), [ACH-1313](ACH-1313-refill-validation-integration.md), [ACH-1314](ACH-1314-refill-scheduler-integration.md) | Optional Teacher refill uses one per-side cap, skips unnecessary off-cadence scans, and shares the charged decision across accounting and selection. | 54 refill tests, included in the 599-pass Host suite. No qualified native donor or unsafe-site case under the new policy. |
| [ACH-1285](ACH-1285-replay-review-annotations.md), [ACH-1286](ACH-1286-replay-decision-explanations.md), [ACH-1287](ACH-1287-replay-comparison.md), [ACH-1288](ACH-1288-replay-scale-performance.md) | Offline replay feedback and explanations share exact native tick context. Comparisons preserve controls on local reload, and rendering caches preserve display behavior. | 130 viewer, 4 comparison and 9 benchmark tests; 17 headless Edge checks; 1,841 matched scripted steps. Runner embeds the live assets (28 tests). No GPU speed claim. |
| [ACH-1290](ACH-1290-operations-objective-ranking.md), [ACH-1295](ACH-1295-quartermaster-stress-fixtures.md) | Public advisory objective scorer treats unknown delivery conservatively. Ten source-priced Quartermaster fixtures replay exact commands and ledger amounts. | Six ranking tests and all ten replays. Validator passed 11 adversarial checks; fixture bytes and catalog pricing are pinned. Neither replaces live Operations or supply logic. |
| [ACH-1302](ACH-1302-defensible-outpost-layouts.md) | Public outpost candidate planner preserves the attained builder position and the travel path across extractor, solar and defenses. | Three regressions failed before the repair; ten tests pass through the real public import. Placement legality is distinct from actual cannon coverage. No automatic job assignment. |
| [ACH-1315](ACH-1315-route-opposing-witness.md) | Closed negative source investigation of the current TRAIN02 route witness. | Five preflight tests and immutable pin checks passed. Its late-turn margin is insufficient to prospectively distinguish the arms; no new call. |

## Work left and its next check

| Tickets | Concrete step |
| --- | --- |
| ACH-1217 | Keep one integration owner and use the independent source surfaces above. Preserve existing behavior until native evidence supports enabling it. |
| ACH-1307, ACH-1308 | Confirm the actor's labels against actual Coordinated traces and complementary mission parity; use the contested Defend generator to freeze an independent panel and calibrate its win band. Offline tests passed (27 and 17). |
| ACH-1309, ACH-1310 | Compare the preserved target-focus draft with the existing `MissionTargetFirst` configuration before adding another flag. Route sharing needs unambiguous capture labeling, a different-key fairness fixture and per-unit guard refusal. The old navigation path passed 32 tests; diagnostic passed 18. |
| ACH-1311, ACH-1312 | The archive reevaluator now binds the real mission and reward profile in each result (30 tests passed). Start any real use with an independent panel and a bounded smoke. The first-update gate passed 33 synthetic tests and still needs a trainer producer for its stratified advantage counts. |
| ACH-1291, ACH-1293, ACH-1294 | Tie continuity changes to exact revision acknowledgment; account for serial factory queue ETAs and reconcile dispatched spend; prove aggregate reclaim headroom and priority leases. Standalone tests pass (4, 5 and 10). ACH-1293's late-delivery/canceled-authority bugs are repaired, but it remains advisory. |
| ACH-1272 | The retained producer envelope matches the new runner. Exact pinned read-only audit rerun rejects consumed-value drift: of 208 model parameters, 98 have different decoded JSON numbers and none differ at f32 precision. Prospectively prove the comparator on actor operands and bind all other fields strictly before preparing a fresh finite contract. |
| ACH-1271, ACH-1270, ACH-1266, ACH-1253 | Still need a fresh byte-bounded metered-wake donor/unsafe-site packet, actual current Reclaim forecast tied to a settled Host consumer, Goal-enabled SafePower witness, and genuine multi-class paid opportunity. Existing synthetic tests cannot establish any of these. |
| ACH-1274, ACH-1316, ACH-1258 | Spatial Join passes 15 source runtime tests. The negative pressure witness passed 50 tests and 23 pins; price alone does not establish enough time to join. Audit the adversary's first legal firing station before proposing matched V1/V2 collection. |
| ACH-1257 | The TRAIN02 candidate remains ineligible. Establish realized-time bounds after route shortcuts and require a deadline that separates both legal arms, or choose another consequence. |
| ACH-1048 | The 53-unit v4 pair settled at most 50 with no support launches. Reproduce the two roadmap storage refusals in retained geometry and separately prove cancel/zero drive before retargeting the overlapping start. |

Combined `cargo check --workspace --all-targets --locked --offline` passed. Full Host library tests: **599 passed, two ignored**. No combination of these source, test-fixture or retained negative results qualifies a long training run or promotes a policy.
