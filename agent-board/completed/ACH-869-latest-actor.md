# ACH-869: latest actor snapshot qualification

Status: DONE bounded ordinary qualification, 2026-10-21. Owner: Codex campaign-results helper. No promotion.

The live training actor at iteration 1,530 completes all ten ordinary cases, but doubles losses from nine to eighteen against its turn-520 initializer. It is competent at completion and is not a safer or stronger replacement. It remains distinct from the development-selected model, whose best iteration was still zero at this snapshot.

## Snapshot and frozen execution

Read one complete checkpoint JSON byte snapshot at 2026-10-21 13:20:32 UTC and preserved those exact bytes before extracting `actor`. The snapshot has 1,530 completed iterations, 33,718 episodes and 53,467,349 native ticks. It was read from `runs/turn-aware-success-time-ppo-2026-10-21/training/checkpoint.json`; `best-policy.json` was not used as the candidate.

- Checkpoint SHA-256: `33a807bd87f1627d7514ecf1562ea8fc78a39c684af0e185107bf1c0d0fdbcd0`.
- Extracted actor JSON SHA-256: `30a4253f8ace05ae3fe0e536ba4c2eb470e31e403d8d92f19cd42ec8b06e8459`.
- Initial turn-520 policy SHA-256: `bf5d63e032f07581a2a041488eb27292d8da9780ebe9a80e383c5001e6be37a1`.

Used the campaign's own frozen runner `8b02370ba505fb6428190a459c307f7204499249a25e90a39f816c9031abf7dc`, frozen scenarios/map/catalog and original Assigned turn-aware configuration. Its source archive is `6b574bf0a7e454fac2be6df2cd1111f96928b5c730e3034eea405ffd47e15188`; checkpoint build identity is ACH `6862838a4580df02`, MiniBAR `6425aad742f1fb46`. No experimental NoScreen mask, Line, opposition or source override was applied.

Reran all ten initial-policy controls under those exact frozen inputs and executable, avoiding source-parity assumptions about earlier controls. Candidate and initial evaluations are greedy, with only side 0's model replaced. Resolved side-1 configurations match in every pair. All frozen launch-manifest hashes match before and after the 20 runs, which used at most two native workers. The running campaign was never modified.

## Matched ordinary results

| Case | Seed | Initial ticks/losses | Latest actor ticks/losses |
| --- | ---: | ---: | ---: |
| Development defend eastern factory | 31 | 1,800 / 0 | 1,800 / 0 |
| Development defend eastern factory | 43 | 1,800 / 0 | 1,800 / 0 |
| Development raid ringed nest | 31 | 1,279 / 1 | 1,327 / 4 |
| Development raid ringed nest | 43 | 1,285 / 1 | 1,327 / 4 |
| Development withdraw southwest column | 31 | 1,350 / 0 | 1,350 / 0 |
| Development withdraw southwest column | 43 | 1,350 / 0 | 1,350 / 0 |
| Training favorable open-road raid | 7 | 949 / 1 | 1,129 / 1 |
| Training favorable open-road raid | 19 | 979 / 1 | 1,069 / 2 |
| Training moderate crossfire raid | 7 | 1,387 / 1 | 1,303 / 4 |
| Training moderate crossfire raid | 19 | 1,351 / 4 | 1,303 / 3 |

Both models achieve retained goals and actor completion in 10/10. Every run has zero rejected actions and zero actor/referee completion disagreements. Total ticks increase from 13,530 to 13,758 (+228, 1.69%) and losses increase from nine to eighteen. Development raids are both slower and three casualties worse per seed. Moderate seed 19 improves both timing and survival, while moderate seed 7's faster result costs three additional casualties. That isolated seed-19 improvement does not establish an overall gain.

## Actual launch participation and disposition

Native cumulative launch counters show every original main combat unit fires in every candidate and initial Raid run: six main units in ringed nest and moderate crossfire, four in favorable open road. The detached Flea also fires separately. Latest ringed-nest main counts for seeds 31/43 are Pawn 13/13, Blitz 9/9, Rocketeer 5/5, Centurion 24/24, second Pawn 27/28 and Shellshocker 5/5. These are launch events, not hit or kill attribution. Full participation does not prevent the observed attrition regression.

Retain the snapshot and full successful replays as non-selected training evidence. Do not label it a best-development gain or promote it. No assessment/transfer cases were inspected, no production model was copied, and no source/build edits were made. Training may continue independently; this report describes precisely the preserved iteration-1,530 actor.

Evidence: [checkpoint snapshot](../../runs/ach-869/checkpoint-snapshot.json), [extracted actor](../../runs/ach-869/latest-actor.json), [snapshot/hash receipt](../../runs/ach-869/snapshot-receipt.json), [paired summaries and per-unit launch counters](../../runs/ach-869/paired-results.json), [qualification script](../../runs/ach-869/qualify.py). Each run retains its complete replay, actions, decisions, manifest and invocation receipt.
