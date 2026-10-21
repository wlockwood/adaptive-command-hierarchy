# ACH-917 read-only training milestone diagnosis

Observed2026-10-21 17:16 UTC. No new native episodes, trainer/source/config changes, or campaign mutations were made. ACH901 remains reserved to Claude; this report does not claim that work. Root's ACH913 native work is independent.

No completed milestone has produced a faster actor that passes every declared ordinary safety gate. ACH910's v3 selected actor1026 improves aggregate Raid timing but adds casualties in two positive cells. ACH904's older Off reference actor538 is safer and faster than its matched GAE selected actor, but remains slower than its own initializer. Original independent-development score does not reliably predict the required combined safety/time result.

| Run / requested milestone | Actual captured iteration | Development-selected actor | Ordinary goals | Six-Raid first-success sum | Safety / useful-gain result |
|---|---:|---:|---:|---:|---|
| ACH910 v3 /512 |519|39|8/10|Incomplete|Fails favorable7/19 goals; no candidate |
| ACH910 v3 /2048 |2068|1026|10/10|6924 vs initializer7077|Two extra-loss cells; no candidate |
| ACH904 GAE /512 |514|13|10/10|8586 vs initializer6991|Moderate19 extra loss; no candidate |
| ACH904 reference /512 |512|34|10/10|7755 vs initializer6991|Favorable7/19 extra losses; no candidate |
| ACH904 GAE /2048 |2049|13|10/10|8586 vs initializer6991|Unchanged failure, exact evidence reused |
| ACH904 reference /2048 |2049|538|10/10|7309 vs initializer6991|Passes per-cell safety;318ticks slower, no candidate |

The v3 and old Off initializers have different witnessed clocks/budgets. ACH910 is not a matched causal comparison against ACH904. Each run must beat its own initializer; a learned actor can beat C1 Off while still losing to the stronger initializer it started from. At this read, ACH910 was2822/4096 iterations, selected1026; ACH904 was6227/8192 GAE selected13 and6221/8192 reference selected538. These live counts are point-in-time observations; only the completed coherent milestone receipts support the comparisons above. Final4096/8192 outcomes remain pending.

## Per-cell evidence at2048

Cells show first referee-success tick / combat casualties. `*` means added casualties against that actor's own initializer and against C1 Off. All listed2048 selected actors retained the requested goals and actor/referee completion. Defend/Withdraw show no changes; first-success clocks are not whole-episode durations.

| Case / seed | v3 initializer Separated | v3 selected1026 | Old Off initializer | Old Off reference538 | C1 Off |
|---|---:|---:|---:|---:|---:|
| Favorable7 |1014/1|1018/1|991/1|884/1|1348/1|
| Favorable19 |1014/1|1013/2*|991/1|884/1|990/1|
| Moderate7 |1276/1|1268/2*|1278/2|1576/0|1525/1|
| Moderate19 |1323/1|1419/1|1311/1|1366/1|1534/1|
| Ringed31 |1229/2|1105/1|1208/2|1300/1|1499/3|
| Ringed43 |1221/2|1101/1|1212/2|1299/1|1508/3|
| Defend31 |1800/0|1800/0|1800/0|1800/0|1800/0|
| Defend43 |1800/0|1800/0|1800/0|1800/0|1800/0|
| Withdraw31 |827/0|827/0|827/0|827/0|827/0|
| Withdraw43 |827/0|827/0|827/0|827/0|827/0|

V3 selected1026 saves153 Raid ticks in aggregate,2.16%, but favorable19 saves just one tick while adding one death; moderate7 saves eight ticks while adding one death. It saves one casualty in each ringed development cell, so aggregate casualties are unchanged even though the positive-cell safety contract fails. The predeclared per-cell gates correctly reject this cancellation. Moderate19 also slows96ticks. This is not a qualified efficiency gain.

Old Off reference538 reduces total casualties by four versus its own initializer and satisfies C1 Off casualty budgets in every cell as an additional read-only comparison. It is318 Raid ticks,4.55%, slower than its own initializer; it is1095ticks faster than C1 Off. This demonstrates a genuine measured safety/time tradeoff, not the requested faster-safe improvement relative to the starting actor. Old GAE selected13 remains unsafe at moderate19,1577/2 versus its initializer1311/1 and C1 Off1534/1.

## Raw cohorts and evaluation counts

Each cohort was frozen before its new outcomes. All raw actor iterations were rechecked against the actual captured milestone; there is no future-snapshot leak. Initial actors remain mandatory. Guard rejection means the later development cells were intentionally not evaluated; it does not prove failure in unobserved cells.

| Milestone evaluation | Raw actors evaluated | Rejected on four positive guards | Rejected after reaching development | Safety-passing changed raws | New native cells | Reused cells |
|---|---:|---:|---:|---|---:|---:|
| ACH910 /512 |16|13|1|224:9467 Raid ticks, slower2390|86|10|
| ACH910 /2048 |16|14|1|None|68|22|
| ACH907 /512 GAE + reference |16+16|14+12|1+2|Reference160:9636ticks, slower2645|118|74|
| ACH907 /2048 GAE + reference |16+0|14+0|1+0|None; reference selected passes safety, so its fallback is not executed|62|42|

The remaining safety-passing raw in each evaluated arm/cohort is the unchanged initial actor, which exactly reproduces its reference. V3 raw32 at512 passed positive guards but added losses in both ringed cells. V3 raw2048 at2048 passed positive guards but had four ringed casualties in each development seed, losing the ringed43 goal. Thus positive guards alone also cannot replace the independent development checks.

Across these four completed milestone evaluations there are482 cell assessments:334 new native episodes and148 exact-evidence reuses. This review itself added zero. Selected actors each received four report-only hard controls: all failed their requested goals, excluded from candidate selection. No rejected-order failure appears in the completed assessments. The existing ten-cell cohort and raw fallback outcomes are evaluated regression evidence, not untouched transfer.

ACH907512 selected ordinary20 plus hard8 cells reuse ACH902 evidence because every parsed model field/value matches; original byte SHAs and canonical full-model identities are retained despite checkpoint indentation differences. At2048 GAE selected13 again reuses all its prior cells, while changed reference538 gets new native selected evaluation. ACH910512 selected39 and2048 selected1026 each get new native selected evaluation. ACH910 initial raw evidence reuses exact ACH905 v3 separated results, bound to merged production-source/native parity. Other reused raw cells retain original metrics paths and hashes. New/reused counts above are assessment occurrences, not unique candidates.

## Selection diagnosis and next bounded question

ACH910 initial development score was1020.280771; selected39 reaches1020.813836 while losing two positive-training goals. Selected1026 reaches1020.862153, keeps all goals, but adds two positive-cell casualties. Both retain6/6 development goals. In old Off training, initial development was1020.282592; GAE13 reaches1020.841087 but fails safety, reference34 reaches1020.843673 but fails safety, and reference538 reaches1020.846023 with safety retained but lower speed than its initializer. Development improvements therefore do not certify safety/time across the positive cases. They reflect the independent development objective, whose ringed improvements can coexist with positive-case regressions.

This evidence supports retaining external per-cell qualification and the original raw-selection record. It does not show that changing the selector alone would make learning discover a useful faster-safe policy: the bounded raw cohorts contain none. It also does not show that initial-reference advantages cure the problem under v3: ACH910 has no matched v3 GAE control, and its geometry differs from the old Off matched pair.

The next bounded causal question is: **under fixed v3 Separated physics and the same positive cases/initializer, does initial-reference actor advantage improve the safety/time frontier over entropy-zero GAE at the same iteration/native-work budget?** First consume the already-running4096/8192 endpoints and their predeclared qualification; do not extend these runs or reinterpret the failed gates. If that evidence warrants another learning experiment, the minimal control is one otherwise-identical fresh v3 GAE arm, with only the actor-baseline field changed and unchanged per-cell acceptance. No sweep, reward redesign, movement change, ACH901 reassignment, or new run is authorized by this report.

## Exact provenance

ACH910 uses trainer `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`, source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`, runner `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`. ACH904 uses frozen trainer `c0ae37d22af13ea4b6959283d72cc9ab13638af1cbd70553898302e8773d685e`, source archive `c1d2a4ab040547e9171c55db9fb3142dfacee828788fa34486865abbc2e49231`; ACH907 evaluates it with frozen882 runner `ac3d4cf67439f7b62f161dd75eca3ed0b65274d260315df9a001b60287355100`. Common initial model SHA is `a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68`.

| Receipt / result | SHA256 |
|---|---|
| `runs/ach-910/source-receipt.json` |`c3b9d15ffa6e6941f1387d683e9f9ae7b770a1a65a22f7c0d0867828f0260e0a`|
| `runs/ach-910/qualification/preparation-receipt.json` |`73b02519be2a36b076b62fa9d7d8a1ee9c84b34ecc61425bfba67a2d1b748afe`|
| `runs/ach-912/native-parity.json` |`ff1739919f04b514bbb6392ed4d25d9992199a4fbfea98b9d24b21914bb26565`|
| `runs/ach-904/source-receipt.json` |`2f9630ad71cbc813489cfcd521f236e5659cf97e80cab7ac35524ec6b7618e07`|
| `runs/ach-907/preparation-receipt.json` |`dd06619d32314c5478b43896ce48d7dafe2e85ed6643f9743a75eac8157492ab`|
| `runs/ach-910/qualification/milestones/512/result.json` |`497a97cd6a6537061fb56b078e306a13935a2b8bb6b2e7418e331059a57741b6`|
| `runs/ach-910/qualification/milestones/2048/result.json` |`f4b094cd2b7689ee23ba9069fd29abeb04175e8774463d485af3b81ca3b6fbef`|
| `runs/ach-907/milestones/512/result.json` |`be38b1f8bd059228d35dfc03dacf4af09585ea8346a5fcf7a551e036f1da1d1d`|
| `runs/ach-907/milestones/2048/result.json` |`976058d25523b40454003e967e27486cd77789a12d3f0f145c83cf9b64cfe68e`|

Read-only verification rehashed every original immutable archive/model/metadata bound by all four completed cohort receipts and checked all assessed raw iterations against the milestone bounds. No hashes changed. Result receipts bind their exact cohort SHA; per-cell metrics paths/SHAs remain available for audit. Ownership returned; no promotion or new execution occurred.
