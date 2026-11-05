# ACH-862: interrupted continuation selection qualification

Status: DONE bounded ordinary qualification, 2026-10-21. Owner: Codex campaign-results helper. No promotion.

The interrupted turn-aware continuation's iteration-54 selection wins all ten requested ordinary cases. It improves development raid timing slightly, but is much slower on favorable training raids and adds a casualty on moderate seed 7. It does not establish a broadly stronger or casualty-safe replacement for iteration 520.

## Exact matched results

| Frozen case | Seed | Iteration 520 ticks/losses | Iteration 54 ticks/losses |
| --- | ---: | ---: | ---: |
| Defend eastern factory | 31 | 1,800 / 0 | 1,800 / 0 |
| Defend eastern factory | 43 | 1,800 / 0 | 1,800 / 0 |
| Raid ringed nest | 31 | 1,279 / 1 | 1,267 / 1 |
| Raid ringed nest | 43 | 1,285 / 1 | 1,267 / 1 |
| Withdraw southwest column, formation128 | 31 | 1,350 / 0 | 1,350 / 0 |
| Withdraw southwest column, formation128 | 43 | 1,350 / 0 | 1,350 / 0 |
| Raid open road, favorable two defenders | 7 | 949 / 1 | 1,291 / 1 |
| Raid open road, favorable two defenders | 19 | 979 / 1 | 1,291 / 1 |
| Raid crossfire, moderate three defenders | 7 | 1,387 / 1 | 1,525 / 2 |
| Raid crossfire, moderate three defenders | 19 | 1,351 / 4 | 1,363 / 2 |

Both models achieve actor/referee-agreed retained goals in 10/10. Every compared run has zero rejected actions and zero completion disagreements. Opponent resolved configurations match within every pair.

Development totals improve from 8,894 to 8,864 ticks with two losses unchanged. The two development raids improve by 30 ticks total, or 1.17%. Favorable training raids worsen by 654 ticks with equal losses. Moderate raids worsen by 150 ticks total; seed 7 increases from one to two losses, while seed 19 decreases from four to two. Across all ten cases, ticks increase from 13,530 to 14,304 (+5.72%) while losses decrease from nine to eight. The aggregate casualty reduction does not remove the per-case regression.

## Provenance and native participation

Selected model: `ba7555a767a2c378092c852f88aa2130fef538891250ccc327e705604e9fcde1`, copied into this task's evidence directory from the preserved interrupted run. Previous model: `bf5d63e032f07581a2a041488eb27292d8da9780ebe9a80e383c5001e6be37a1`, the continuation's frozen initial iteration-520 policy. This is a fresh continuation selection number, not iteration 54 of the original 8,192 campaign.

All new runs use the continuation's exact frozen `ach-runner.exe` SHA-256 `af07c9d10daa1f0efa2af2037cecd84ba3c31023675cd5cee7d1be6a0e0baebc`, frozen cases and side-0-only model override. There are no execution/opposition overrides. All launch-manifest hashes match before and after evaluation. Original executable/input/model artifacts remain unchanged.

Reused the six iteration-520 development controls from ACH-848 after verifying identical runner, selected-model, scenario, catalog and map bytes. Ran ten new selection cases and four new matching training controls, at most two processes concurrently. Each new run retains exact command arguments, summary, decisions, referee, replay and manifest.

Native cumulative launch counters show every original main combat unit fires in every one of the six selected Raid runs; the matching previous-model Raid runs also have full original-main participation. Ringed nest has six main units, favorable open road four, and moderate crossfire six; the detached Flea also fires separately. For the new ringed-nest selection, launch-event counts by main role are Pawn 36/37, Blitz 63/63, Rocketeer 3/3, Centurion 19/19, second Pawn 62/62 and Shellshocker 2/2 for seeds 31/43. These are observed launch events, not hit/kill attribution or proof that more launches are better.

## Limits and disposition

Retain the selection as unpromoted development evidence. Its small development timing improvement coexists with substantial positive-training timing regressions and one additional moderate-seed casualty. No assessment or transfer cases were inspected, no production model was replaced, and no source or build changes were made. The older turn-aware executor here does not include the coordinator's newer Line/reward changes.

Evidence: [paired results and per-unit native launch counters](../../runs/ach-862/paired-results.json), [reused control receipt](../../runs/ach-862/reused-control-receipt.json), [reused map/catalog closure](../../runs/ach-862/reused-control-input-closure.json), [before hashes](../../runs/ach-862/source-hashes-before.json), [after hashes](../../runs/ach-862/source-hashes-after.json), [qualification script](../../runs/ach-862/qualify.py).
