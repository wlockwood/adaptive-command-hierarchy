# ACH-863: corrected Line with turn-aware weights

Status: DONE bounded native pilot, 2026-10-21. Owner: Codex campaign-results helper. No source edits, builds or promotion.

The latest corrected Line executor is not a casualty-safe replacement for Assigned with the iteration-520 turn-aware policy. Assigned wins 6/6; Line wins 5/6, doubles losses from nine to eighteen, and fails ringed-nest seed 43. Keep Line experimental. This pilot does not support choosing it for a new training default.

| Ordinary Raid case | Seed | Assigned ticks/losses | Corrected Line ticks/losses |
| --- | ---: | ---: | ---: |
| Development ringed nest | 31 | 1,279 / 1 | 1,351 / 2 |
| Development ringed nest | 43 | 1,285 / 1 | 1,980 / 5, failed |
| Training open road, favorable two defenders | 7 | 949 / 1 | 961 / 2 |
| Training open road, favorable two defenders | 19 | 979 / 1 | 1,009 / 1 |
| Training crossfire, moderate three defenders | 7 | 1,387 / 1 | 1,375 / 4 |
| Training crossfire, moderate three defenders | 19 | 1,351 / 4 | 1,357 / 4 |

All twelve runs have zero rejected actions and zero actor/referee completion disagreements. The failed Line run reaches its deadline with two survivors, five losses and raid damage fraction 0.99246037; the protected target remains alive at health fraction 0.007539641. It is an actual retained-goal failure, not merely missing actor evidence after a referee success.

Assigned totals 7,230 episode ticks; Line totals 8,033 including the deadline failure. These totals are not a matched-success speed comparison. The moderate seed-7 twelve-tick reduction costs three additional casualties; favorable seed 7 and development seed 31 each also add one casualty.

## Frozen execution and inputs

Copied `target/release/ach-runner.exe` into this task's frozen directory before execution and verified SHA-256 `8b02370ba505fb6428190a459c307f7204499249a25e90a39f816c9031abf7dc` before/after the copy and after the pilot. The exported build identity is ACH fingerprint `6862838a4580df02` over 126 files and MiniBAR fingerprint `6425aad742f1fb46` over 61 files. The source working-tree base is HEAD `13e149a95364b442402d323bc098408df4f92e09`; this SHA alone does not identify its uncommitted corrections. The frozen executable and embedded build identity identify the actual tested implementation.

Used the exact iteration-520 policy `bf5d63e032f07581a2a041488eb27292d8da9780ebe9a80e383c5001e6be37a1`, copied from the earlier continuation's frozen initial policy. Both arms use side-0 `travel_prediction: turn_aware`; only side 0's `travel_formation` differs between `assigned` and `line`. The source cases are the current `examples/bar-formation-combat` development ringed nest and the two original positive training Raid cases. Side 1 is unchanged; resolved opponent configurations match in all six pairs. No current or frozen assessment/transfer cases were inspected.

Frozen scenario variants, map, catalog, model and executable are retained under [runs/ach-863/frozen](../../runs/ach-863/frozen). Input hashes match after execution. Twelve episodes ran with at most two processes concurrently, and every full ordinary replay, action trace, manifest and exact invocation is retained.

## Native launch participation

Every original main combat unit records native launches in all twelve runs: six units in ringed nest and moderate crossfire, four in favorable open road. The detached Flea fires separately in each. Thus the Line failures and casualty regressions occur despite full main-force firing participation; barrel arrows or issued commands were not used to infer firing.

For Line ringed-nest seeds 31/43, observed main launch-event counts are Pawn 45/12, Blitz 47/30, Rocketeer 4/9, Centurion 25/53, second Pawn 26/22 and Shellshocker 3/7. The losing run still has launches from every main member. Launch events are not damage, hit or kill counts. Complete per-unit counters and first-launch ticks are in the matrix artifact.

## Disposition

Preserve this latest corrected-Line result separately from the earlier flattened-Pincer frozen reward comparison. That campaign's source and conclusions remain separate; the new correction did not retroactively change its executable. Additional training could be an explicit opt-in experiment, but this pilot supplies no evidence that corrected Line is safe enough to replace Assigned. No model or configuration was promoted.

Evidence: [paired matrix, summaries and launch counters](../../runs/ach-863/matrix.json), [freeze receipt](../../runs/ach-863/freeze-receipt.json), [resolved opponent parity](../../runs/ach-863/opponent-parity.json), [pilot script](../../runs/ach-863/pilot.py).
