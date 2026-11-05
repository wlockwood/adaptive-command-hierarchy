# ACH-848: completed campaign results

Status: DONE development evaluation, 2026-10-21. Owner: Codex campaign-results helper. No promotion.

The selected turn-aware weights modestly improve raid completion time and survival against the previous candidate in the same frozen runtime. The selected geometric weights improve survival but are slower in aggregate. Neither establishes less stopping or cleaner convergence: this evaluation measures retained goal completion, time and losses, not movement quality.

## Completed training

All three reports and their final training rows agree on 8,192 completed iterations and 180,282 completed episodes each. Best models were copied after completion; the serialized report best model equals each copied model.

| Frozen campaign | Native ticks | Best iteration | Best development score | Selected model SHA-256 |
| --- | ---: | ---: | ---: | --- |
| Formation v8 | 284,629,113 | 232 | 1019.9312380952382 | `a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68` |
| Geometric flanks v10 | 287,024,571 | 6,479 | 1019.8932380952382 | `8b744f4629313b99ff34705e6c55b9a6f1260edbcf6ae3176348cada46591995` |
| Turn-aware ground v14 | 285,507,059 | 520 | 1019.9472380952383 | `bf5d63e032f07581a2a041488eb27292d8da9780ebe9a80e383c5001e6be37a1` |

These development scores belong to their respective frozen runtimes and inputs; they are not independent held-out evidence. Formation v8 was recorded, not replay-evaluated. The row field `elapsed_seconds` describes its iteration, so it is not reported as total campaign wall time.

## Matched ordinary development replays

Ran each newer selected model on its own three frozen development scenarios with seeds 31 and 43. Also reran the previous candidate in both frozen runtimes on those same inputs, giving 24 ordinary runs total. Each run used that campaign's frozen `ach-runner.exe`, `--platoon-model`, and `--learner-side 0`; there were no execution or opposition overrides. At most two evaluation processes ran concurrently.

The previous candidate is `fa41e63c6059ce75f621e6804f4e63afd346c91d0b61d7933babe0d005259b2a`. Its original model and metadata are copied into the evidence directory. Both selected models and both previous-candidate controls win 6/6. Every run has zero rejected actions and zero actor/referee completion disagreements. Side 1's resolved configuration is identical between the old and new model in every pair.

| Runtime and raid seed | Previous ticks | Selected ticks | Previous losses | Selected losses |
| --- | ---: | ---: | ---: | ---: |
| Geometric, 31 | 1,327 | 1,435 | 1 | 1 |
| Geometric, 43 | 1,435 | 1,405 | 2 | 1 |
| Turn-aware, 31 | 1,315 | 1,279 | 1 | 1 |
| Turn-aware, 43 | 1,279 | 1,285 | 2 | 1 |

Geometric raid total increases from 2,762 to 2,840 ticks: 78 ticks slower, or 2.82%. Turn-aware raid total falls from 2,594 to 2,564 ticks: 30 ticks faster, or 1.16%. Each reduces raid losses from three to two, but neither is casualty-free. Turn-aware seed 43 is six ticks slower, so the speed gain is aggregate rather than uniform.

Defend remains 1,800 ticks with zero losses for both seeds and both models in both runtimes. Withdraw remains 1,350 ticks with zero losses throughout. Their terminal times therefore show no additional speed improvement. Selected all-case totals are 9,140 geometric ticks and 8,864 turn-aware ticks versus previous totals 9,062 and 8,894 respectively.

## Evidence and limits

- [Selection receipt and final completion rows](../../runs/ach-848/selection-receipt.json)
- [Machine-readable paired results](../../runs/ach-848/ordinary-development-results.json)
- [Source hashes before evaluation](../../runs/ach-848/source-hashes-before.json) and [after all selected/control evaluation](../../runs/ach-848/source-hashes-final.json)
- [Evaluation script](../../runs/ach-848/evaluate.py) and [summary checks](../../runs/ach-848/summarize.py); each ordinary run also retains exact command arguments, stdout/stderr, manifest, summary, decisions, referee and replay artifacts.

All files listed by each campaign's frozen launch hash manifest match its recorded SHA-256. Source archives, frozen executables/inputs, selected source policies, reports, checkpoints and training logs remained unchanged across evaluation. No original run, source, build, default model or production setting was modified.

Next: retain the turn-aware selection as an unpromoted development candidate while independently qualifying movement and formation behavior. Broader assessment/transfer and stronger-opponent controls remain outstanding. Do not extend training merely because the final update is worse than the selected update: these campaigns already preserve the best development checkpoint, and no monotonic convergence claim follows from the 8,192-iteration endpoint.
