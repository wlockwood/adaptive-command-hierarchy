# ACH-895: isolated shooting-yield v2 native qualification

Status: DONE; v2 fails native casualty and residual-clearance gates. Owner: Codex campaign-results helper, 2026-10-21. No promotion.

V2 preserves the original Pawn/Blitz clearance above 75, but the later Pawn/Pawn crossing remains below 75 in both favorable full cases. No firing holds appear in either favorable capture or the C1 ringed-43 regression capture. All forty positive metrics runs win, but multiple per-case casualty/time regressions remain. Preserve this exact v2 evidence for ACH-900's repair work; do not relax spacing or reinterpret aggregate success as safety.

## Exact main cohort

Cells show episode ticks / losses. Both models and modes win all ten ordinary cases. Defend remains 1,800/0 and formation128 withdrawal 1,350/0 for both seeds.

| Raid | Seed | Formation off | Formation v2 separated | C1 off | C1 v2 separated |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ringed nest | 31 | 1,213 / 2 | 1,249 / 3 | 1,501 / 3 | 1,891 / 4 |
| Ringed nest | 43 | 1,213 / 2 | 1,219 / 2 | 1,513 / 3 | 1,585 / 4 |
| Favorable open road | 7 | 997 / 1 | 1,009 / 1 | 1,351 / 1 | 1,345 / 1 |
| Favorable open road | 19 | 997 / 1 | 1,009 / 1 | 991 / 1 | 1,027 / 1 |
| Moderate crossfire | 7 | 1,279 / 2 | 1,249 / 1 | 1,531 / 1 | 1,603 / 2 |
| Moderate crossfire | 19 | 1,315 / 1 | 1,303 / 1 | 1,537 / 1 | 1,585 / 1 |

Formation totals 13,314 ticks/nine losses off versus 13,338/nine separated. The equal loss total hides an extra ringed-31 casualty and a saved moderate-7 casualty. C1 totals 14,724/ten off versus 15,336/thirteen separated. Its ringed-31 delay is 390 ticks, with an extra casualty; ringed 43 and moderate 7 also add a casualty. These are per-case failures of the gate despite 10/10 goal completion.

Serialized objective-success clocks confirm genuine delays in the favorable full cases: formation seed 7 changes 991 -> 1,004, while C1 seed 19 changes 990 -> 1,024. Their episode ends change 997 -> 1,009 and 991 -> 1,027 respectively. Both clocks are preserved independently.

## Sixteen unchanged hard controls

All hard controls fail retained goals in both modes; they remain report-only. Formation hard crossfire stays at five losses for both seeds (v1 had six); its hard open-road losses improve from 4/3 to 2/2. C1 hard crossfire stays 5/5 and hard open road stays 3/4. Deadlines remain 1,980 crossfire and 1,800 open road. No negative case, model, threshold or criterion was changed after observing results.

## Full native evidence

Captured four authorized favorable runs and root-requested C1 separated ringed-nest seed 43. Every full summary and final native state hash exactly matches its metrics run. All original main units fire in the three separated full captures. Favorable formation launches are Pawn 113, second Pawn 125, Blitz 45, Rocketeer 1; C1 favorable has 107/134/47/1. C1 ringed 43 has 55/78/6/2/70/5 across its six main units; its Centurion records only two launches versus seventeen off. These are launch events, not hit or kill attribution.

| Favorable full capture | Original Pawn/Blitz minimum | Later Pawn/Pawn minimum | Later pair <=75 frames |
| --- | ---: | ---: | ---: |
| Formation off, seed 7 | 26.50 | 99.01 | 0 |
| Formation v2 separated, seed 7 | 91.10 | 54.77 | 32 |
| C1 off, seed 19 | 26.50 | 61.10 | 28 |
| C1 v2 separated, seed 19 | 89.64 | 56.18 | 36 |

Thus the original crossing passes the >=75 gate, but the later pair fails in both separated examples. The later-pair two-center R37.5 exposure is approximately 1.07/1.20 seconds for formation/C1. These are actual sampled alive-unit centers, not station preferences or predicted damage. No `travel_holds` field is emitted in any of the three separated full traces; empty holds are omitted by the source contract. There is no accepted native yield or timer release to claim as successful.

## Why a native useful hold is not accepted

Saved all four own reservations, exact positions/headings, previous poses, inferred adjacent velocities, station goals, latest actual native commands, catalog movement facts, focus/contact error, mission/ownership and squad reports for each 900..990 decision. A Python port of the frozen collision-free forecast provides gate estimates, not native branch instrumentation:

- Formation at 900 predicts 97.01 minimum clearance, so there is no predicted conflict. At 915 the first Pawn remains outside effective focus range; the in-range second Pawn's cancellation predicts only 74.92 clearance, below the existing 96 requirement. By 930 both are in range, but candidate stop clearances are only 60.07/60.51.
- C1 at 930 predicts 101.80, so no conflict. At 945 the first Pawn's stop would predict 118.80 clearance but it is still outside effective focus range; the in-range second Pawn's stop predicts 73.95. At 960 the first Pawn is in range but its stop predicts only 84.62, still below 96; the second predicts 59.92.

The current native trajectories therefore offer no jointly in-range-and-safe stopping window at those decisions. The old v1 tick-915 fixture is not the current v2 native state. Motion-model and eligibility timing need investigation; spacing must not be relaxed to force a hold. Unknown stopped-latch/engagement details remain available in the raw snapshots, and ACH-900 owns exact private-helper reproduction and any repair. This task adds no source hypothesis as a proven fix.

C1 ringed 43 first diverges from off at native tick 961, after armed-Blitz-focus detours at 960 steer Rocketeer/Centurion. V1's factory-focused tick-930 divergence is removed. V2 then repeatedly detours Centurion through much of 1,080..1,275 and later; no firing hold is recorded. The override trace was handed to ACH-900 alongside the full replay for causal investigation, without another variant or native run.

## Identity, parity and limits

Root-ready isolated runner SHA-256: `7ccd4f26e641c3c43aff498892293395b431e243fcc1d5f64dc27b485732cad6`. Root's 138-file [source receipt](../../runs/ach-895/source-receipt.json) records archive `277a6ea815ed052385821f411b1e8af8f2a5b1c88213840a9958026878595fe5`, with source revalidated after build. Root owns core/public/review/workspace checks; this report supplies the native gate results.

Directly reused every ACH-882 frozen model/scenario/resource path read-only. All twenty main Off controls and eight negative Off controls match v1 summaries, final native hashes and exact configuration fingerprints. Only side-0 transit differs within pairs; nominal Assigned All, model, opposition and goals remain unchanged. Frozen input hashes are unchanged. All fifty-six metrics episodes have zero rejected actions and zero completion disagreements. Workers were capped at two; the 1 GiB free-space guard stayed unchanged, with approximately 1.25 GB remaining after the additional regression capture.

V1 evidence, active campaigns, model files, source and builds were not modified. No assessment/transfer cases, new cohort, mask, Line variant or default promotion was introduced. Ownership returns to root with the exact v2 artifacts preserved.

Evidence: [main matrix](../../runs/ach-895/metrics-matrix.json), [negative matrix](../../runs/ach-895/negative-metrics-matrix.json), [Off comparison](../../runs/ach-895/v1-comparison.json), [negative Off comparison](../../runs/ach-895/negative-v1-comparison.json), [full analysis](../../runs/ach-895/full-analysis.json), [full/metrics parity](../../runs/ach-895/full-metrics-parity.json), [would-yield states and estimates](../../runs/ach-895/favorable-would-yield-states.json), [forecast port](../../runs/ach-895/yield_probe.py), [C1 ringed override trace](../../runs/ach-895/C1-ringed43-override-trace.json), [input receipt](../../runs/ach-895/preparation-receipt.json), [harness](../../runs/ach-895/pilot.py).
