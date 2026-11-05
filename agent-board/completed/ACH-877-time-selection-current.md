# ACH-877: success-time selection in current Assigned execution

Status: DONE final bounded portability probe, 2026-10-21. Owner: Codex campaign-results helper. No promotion or further variants.

The newly selected success_time_v1 iteration-2,217 weights complete all ten ordinary cases in the current default nominal Assigned executor, but regress timing and casualties against both current C1 and formation 232. Completion transfers; the earlier old-Line improvement does not establish a stronger current-default model.

## Same-build ordinary comparison

Every table entry succeeds and shows episode ticks / side-0 losses. C1 and formation controls reuse ACH-872/870 with exact executable/build and equivalent case/resource configuration verified.

| Case | Seed | Current C1 | Formation 232 | New-profile selection 2217 |
| --- | ---: | ---: | ---: | ---: |
| Development defend eastern factory | 31 | 1,800 / 0 | 1,800 / 0 | 1,800 / 0 |
| Development defend eastern factory | 43 | 1,800 / 0 | 1,800 / 0 | 1,800 / 0 |
| Development raid ringed nest | 31 | 1,501 / 3 | 1,213 / 2 | 1,561 / 4 |
| Development raid ringed nest | 43 | 1,513 / 3 | 1,213 / 2 | 1,459 / 4 |
| Development withdraw southwest column, formation128 | 31 | 1,350 / 0 | 1,350 / 0 | 1,350 / 0 |
| Development withdraw southwest column, formation128 | 43 | 1,350 / 0 | 1,350 / 0 | 1,350 / 0 |
| Training favorable open-road raid | 7 | 1,351 / 1 | 997 / 1 | 1,357 / 1 |
| Training favorable open-road raid | 19 | 991 / 1 | 997 / 1 | 1,363 / 1 |
| Training moderate crossfire raid | 7 | 1,531 / 1 | 1,279 / 2 | 1,453 / 1 |
| Training moderate crossfire raid | 19 | 1,537 / 1 | 1,315 / 1 | 1,693 / 2 |

All three models achieve 10/10 retained goals. Selection 2217 totals 15,186 ticks and thirteen losses, versus C1 14,724/ten losses and formation 13,314/nine losses. Because all compared cases succeed, these aggregate timings are matched-success totals: selection 2217 is 3.14% slower than C1 and 14.06% slower than formation.

Against C1, moderate seed 7 improves by 78 ticks with the same one loss. Development seed 43 improves by 54 ticks but adds one casualty; development seed 31 is sixty ticks slower and also adds one casualty. Favorable seed 19 is 372 ticks slower, and moderate seed 19 is 156 ticks slower with an extra casualty. Favorable seed 7 is six ticks slower. No aggregate safety claim is warranted.

Against formation, selection 2217 is slower in all six Raid pairs. Moderate seed 7 saves one casualty (one versus two) while taking 174 more ticks; the other cases supply no safer/faster dominance. Duration cases are unchanged.

All ten new runs have zero rejected actions and zero actor/referee completion disagreements. Full ordinary replays and traces are retained. No baseline episodes or extra modes were generated.

## Frozen model, runtime and participation

Used the consistent selected snapshot from ACH-876: policy SHA-256 `0d18f949db24ef0f8397e601aa8173b22a31947a91a19106a1d9506d9ccf6463`, selected iteration 2,217. It was trained under the earlier nominal Line/flattened-Pincer source and success_time_v1 profile. This task deliberately reuses its weights under a different controller, so it is a portability experiment, not its original training result.

Copied the current qualified ACH-870 executable and input closure: runner SHA-256 `a6b9e0371403ce5cd2824d7e0af9779510f72dff2443a703c8e826e5f2c99556`. Both reused comparison models have identical executable and embedded build identity. Case configurations match after removing model parameters/resource paths, with map/catalog content fingerprints verified equal. Side 1 is unchanged.

The tested configuration is nominal, Assigned and default All. No Line, turn-aware, NoScreen or other execution variant was applied. Frozen files remain hash-identical after the pilot. Ten episodes ran with at most two native workers; final free space was 1,581,387,776 bytes, above the 1 GiB guard. No active campaign, source, build, model default or production file was changed.

Native cumulative launch counters show every original main unit fires in all six new Raid runs: six members in ringed nest/moderate crossfire and four in favorable open road; the detached Flea also fires separately. Ringed-nest counts for seeds 31/43 are Pawn 42/44, Blitz 45/44, Rocketeer 6/5, Centurion 57/52, second Pawn 22/21 and Shellshocker 5/4. Full participation therefore does not remove the observed casualty regressions. Launch counts are not hit/kill attribution.

## Disposition

Keep selection 2217 unpromoted. ACH-876 establishes a useful changed selection in its exact old-Line runtime, with per-case casualty limits; this probe establishes that its gains do not carry over as a general improvement in the current default controller. Neither result isolates the time bonus, since success_time_v1 also changes casualty credit and action penalty. No assessment/transfer cases were inspected. No further variant is recommended or launched by this task.

Evidence: [ten outcomes and per-unit launches](../../runs/ach-877/matrix.json), [exact C1/formation comparison checks](../../runs/ach-877/paired-results.json), [frozen model/runtime/input receipt](../../runs/ach-877/freeze-receipt.json), [pilot script](../../runs/ach-877/pilot.py).
