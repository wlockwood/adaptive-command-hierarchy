# ACH-813 coordinator decision

Accept the negative result: do not integrate the generic fire-lane prototype. The study reports reduced friendly obstruction in one development family but no reliable aggregate goal or damage improvement, more destination changes, and regressions under the early learned candidate. Its Synchronized comparisons use Claude's ACH-809 scratch pacer, not the product ACH-811 implementation. Seeds and jitter variants do not turn three raid families into independent held-out evidence. No executor, default, model or training partition changes follow from the study.

Root independently ran the final diagnostic harness against the **current selected best640** model (`c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`) and frozen catalog/map. Both seed-31 and seed-43 traces match all 1,980 hashes in the ordinary final-evaluation recordings. The report's learned comparisons instead use the earlier development checkpoint; they must not be attributed to best640.

| Current model unit | First in-range target evaluation | First launch | First combat-target launch | Explanation before first launch |
| --- | ---: | ---: | ---: | --- |
| Centurion, both seeds | 1358 | 1494 | 1494 | 136 friendly-blocked ticks |
| Shellshocker, seed 31 | 1311 | 1587 | 1587 | 122 mount-cone, 108 range, 32 pitch, 14 yaw ticks; zero friendly blocking |
| Shellshocker, seed 43 | 1359 | 1627 | 1968 | 109 mount-cone, 113 range, 32 pitch, 14 yaw ticks; zero friendly blocking |

An in-range target evaluation is not a fully valid firing opportunity: ballistic, angle, reload, obstruction and subsequent range gates still apply. Launches at the factory are useful work but are distinct from combat-target participation. No damage credit is inferred from launches. Raw local evidence is `runs/current-status-review/best640-{31,43}-native.json`, the matching dumped hashes and `best640-firing.json`. See the [receipt](../../design-docs/qualification/2026-10-20-current-firing-diagnosis.json).

One source correction to section 3 of Claude's report: in the ordinary automatic-fire path, MiniBAR calls `automatic_target` each tick when no explicit Attack order is present (`world.rs`, `prepare_combat_orders`, lines 4036–4050 at native `12c6356`). It selects the nearest eligible current shared contact, rather than holding an automatically acquired target until invalidation. Explicit Attack orders have separate ordered-target behavior. The factory preference described in the study is consistent with the factory being nearer; it is not evidence of sticky automatic acquisition. This correction does not change the negative integration decision.

The completed PPO campaign is historical context, not an active process. Best640 remains unpromoted; the default stays Coordinated. Next delegated work is [ACH-816](ACH-816-artillery-orientation.md): diagnose the distinct artillery orientation/range problem and test only a bounded supported action. Root separately completed [ACH-815](ACH-815-withdrawal-diagnosis.md), which identifies real attrition and excessive detour travel in the new radius-64 withdrawal probe; neither is a packing fix or a learned gain.
