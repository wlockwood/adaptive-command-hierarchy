# ACH-924 full endpoint archive screen

Status: **completed all1290 declared cells; no faster-safe learned actor qualifies.** This is exploratory development screening, not sealed evaluation or promotion.

| Actor iteration | Ten-cell safety | Six-Raid first-success sum | All-ten episode ticks | Faster-safe |
| --- | --- | ---: | ---: | --- |
| 0, initializer | pass | 7077 | 13392 | unchanged reference |
| 224 | pass | 9467 | 15798 | no |
| 864 | pass | 9862 | 16182 | no |
| 3136 | pass | 8864 | 15186 | no |

The remaining125 actors fail at least one fixed cell. Full endpoint archive coverage reveals one additional safe actor3136, but its Raid first-success total is1787 ticks slower than the initializer; the sparse sampling did not miss a faster-safe actor among these129 archived policies. Faster unsafe actors remain rejected and visible in the complete table, including raw448 (6269 Raid ticks, four failed casualty cells) and raw800 (6805, moderate19 losses4 versus both budgets1).

Final raw4096 fails three cells: ringed31 fails the requested objective and loses3 versus initializer2; ringed43 wins with3 versus initializer2; favorable19 fails the objective despite retaining its casualty budget. Its all-ten episode ticks16840 mix failures and successes and are not a speed gain. It has no complete six-Raid success-clock sum.

Across1290 cells:215 requested-goal failures,216 actor-not-completed cells,302 initializer casualty regressions and257 production casualty regressions (overlapping reasons); zero native rejected orders. One completion disagreement is retained at raw3584/ringed43: referee target death1967, actor failed `evidence_unavailable`, episode1980, losses5 versus initializer2/production3. That cell is rejected on both completion and casualties, rather than counted as safe because the referee observed a kill.

Actual work is **584 new compact native episodes**, all explicit return codes0, plus **706 exact reused cells**. New work totals934123 native ticks. The result includes every actor and every cell; `actor-table.csv` provides all129 rows. No full capture, new training, broader case or source/observer mutation occurred. There is no newly qualified actor requiring a full-review capture under the fixed gates.

Post-run checks independently rehashed all bound inputs/archives, script, manifest and every recorded metrics path with no mismatch.1280 cells carry merged ACH fingerprint `9a06c36355da94e0` (134 build-source files); ten older initializer cells carry `1deec6f42d842d28` (132), retained under the documented production-source/native parity closure. Every cell has native MiniBAR `6425aad742f1fb46` (61 files). Exact frozen runner SHA remains62b8 below; the older initializer executable build is not represented as identical.

`execution-handshake.json` freezes prelaunch script SHA256 `a62e3a4f4d18d6070568a7111353e0920a4b0ef0bb07cb4c4971b144e37678a2` and the authorized manifest. Result SHA256 is `ce41b3dd02e85094c9bbf92cccfd57633f4b361461aaf9370808a4e5c4d84ce1`; `completion-receipt.json` binds counts, hashes, source/native identities and safety table. New native output/logs use13.9MiB and final verified free space is1.596GiB. Execution stayed within two own workers and the1GiB guard.

## Frozen preparation record

The immutable `runs/ach-924/manifest.json` declares **129 actors**, exactly iteration0 and every native archive32 through the completed4096 endpoint, across the original unchanged ten ordinary cells (**1290 cells**). The coherent4096 observer checkpoint, matching history/cohort, model bytes and native metadata bind all candidates before cached outcomes are read. No selected-only actor, future actor, new training, broader scenario, hard-negative expansion or full replay is included.

Manifest SHA256: `c65abec7a8f3888fad1a4aa028486b333ec77361cd1753b9473c5c04ef9b36f6`.

The standalone `screen.py` retains ACH-920's exact nominal Assigned stable All, v3 separated-transit inputs, original opposition/goals/stats, both per-cell casualty budgets and**7077** six-Raid first-success threshold. It references ACH-910 frozen resources/scenarios read-only. Runner SHA256 `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`, qualified141-file source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`, and native MiniBAR fingerprint `6425aad742f1fb46` remain bound. ACH-919 TurnChecked is excluded.

| Cost snapshot | Count |
| --- | ---: |
| Declared actors / distinct actor contents | 129 /129 |
| Total declared cells | 1290 |
| Exact reusable cells | 706 |
| New unique compact native cells | **584** |
| Actor contents with missing cells | 60 |
| Conservative new-output allowance at40KiB/cell | **22.8MiB** |
| Free disk at preparation snapshot | 1.63GiB |

Reuse includes all650 completed ACH-920 cells plus56 additional exact ACH-910 endpoint/observer cells. ACH-920's result and manifest are checked against its completion receipt, its original bound inputs are rehashed, and every model identity/byte hash and metrics hash is verified. ACH-910 reuse remains bound through its frozen cohort, model and result hashes. Every reused cell passes normalized resolved-configuration, catalog/map fingerprint and native-build checks. The older ten initializer results retain their explicitly documented production-source/native-parity closure rather than a claim of identical workspace builds. `preparation-cost.json` lists every cell and reuse path/hash; no native result is produced by planning.

Execution remains gated by explicit `--execute --root-ready-runner-sha256 HEX`. At most two native workers, >=1GiB before each genuinely new cell, compact metrics only, immutable prior evidence, full ten-cell coverage per actor and post-run input closure remain enforced. No safety early stopping hides later failures. Safety requires every requested goal and actor/referee completion, zero rejects/disagreements, and losses no higher than **both** initializer and production C1 Off in each cell. Only a fully safe actor with six-Raid first-success sum<7077 can qualify as learned faster-safe; whole-episode clocks remain separate.

Python syntax and preparation assertions passed; all129 archive boundaries and1290 cells are present. `readiness.json` binds script/manifest/cost hashes. Source920, training910 and its observer were not mutated. No new native evaluation or full capture has launched; results await authorization.
