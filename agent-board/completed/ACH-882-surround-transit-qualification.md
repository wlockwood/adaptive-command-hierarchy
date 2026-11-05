# ACH-882: surround-transit v1 native qualification

Status: DONE v1 qualification; native safety gate failed. Owner: Codex campaign-results helper, 2026-10-21. No promotion, source edits or builds by this task.

Separated transit improves the diagnosed close pass but fails the required per-case casualty/time gate. All forty positive metrics runs win, but formation ringed-nest seed 43 and C1 ringed-nest seed 43 each add a casualty. Hard-crossfire formation controls add a casualty on both seeds. Formation favorable seed 7 still reaches 43.17-unit separation, below the intended 75-unit exposure threshold. Keep v1 experimental while ACH-886 investigates the cause.

## Positive outcomes

Cells show episode ticks / side-0 losses. Both models and modes win all ten ordinary cases. Defend remains 1,800/0 for seeds 31/43; formation128 withdrawal remains 1,350/0 for seeds 31/43.

| Raid | Seed | Formation off | Formation separated | C1 off | C1 separated |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ringed nest | 31 | 1,213 / 2 | 1,243 / 2 | 1,501 / 3 | 1,705 / 3 |
| Ringed nest | 43 | 1,213 / 2 | 1,243 / 3 | 1,513 / 3 | 1,681 / 4 |
| Favorable open road | 7 | 997 / 1 | 997 / 1 | 1,351 / 1 | 1,351 / 1 |
| Favorable open road | 19 | 997 / 1 | 1,051 / 1 | 991 / 1 | 1,033 / 1 |
| Moderate crossfire | 7 | 1,279 / 2 | 1,249 / 1 | 1,531 / 1 | 1,561 / 1 |
| Moderate crossfire | 19 | 1,315 / 1 | 1,321 / 1 | 1,537 / 1 | 1,579 / 1 |

Formation totals 13,314 ticks/nine losses off versus 13,404/nine separated. Equal aggregate losses hide ringed seed 43's extra death and moderate seed 7's saved casualty. C1 totals 14,724/ten off versus 15,210/eleven separated. No case or criterion was changed after seeing results.

Serialized first-objective-success clocks distinguish actual objective timing from actor polling. Formation favorable seed 7 changes 991 -> 992, despite equal episode end 997. C1 favorable seed 19 changes 990 -> 1,028, with episode end 991 -> 1,033. C1 ringed seed 43 changes 1,508 -> 1,678. All clocks are retained in the matrix.

## Hard controls, report only

All sixteen hard-control runs fail their retained goals in both modes. They are unchanged hard training cases, not tuning inputs added by this task.

| Model / hard case | Seed | Off ticks/losses | Separated ticks/losses |
| --- | ---: | ---: | ---: |
| Formation crossfire | 7 | 1,980 / 5 | 1,980 / 6 |
| Formation crossfire | 19 | 1,980 / 5 | 1,980 / 6 |
| C1 crossfire | 7 | 1,980 / 5 | 1,980 / 5 |
| C1 crossfire | 19 | 1,980 / 5 | 1,980 / 5 |
| Formation open road | 7 | 1,800 / 4 | 1,800 / 4 |
| Formation open road | 19 | 1,800 / 3 | 1,800 / 3 |
| C1 open road | 7 | 1,800 / 3 | 1,800 / 3 |
| C1 open road | 19 | 1,800 / 4 | 1,800 / 3 |

Favorable open-road enemy weapons have AoE 4; moderate positive crossfire already includes Shellshocker AoE 37.5. Hard crossfire adds Centurions/stronger-wall pressure rather than introducing the first real splash case.

## Full replay and visible qualification

Captured the four planned full runs and root-authorized C1 separated ringed-nest seed 43. All five exactly match their corresponding metrics summary and final native hash. Metrics has no firing counters; participation comes from full replays.

| Common replay window | Minimum pair distance off -> separated | R37.5 two-center exposure off -> separated |
| --- | ---: | ---: |
| Formation favorable 7, 0..997 | 26.50 -> 43.17 | 2.80 -> 1.23 seconds |
| C1 favorable 19, 0..991 | 26.50 -> 92.29 | 3.03 -> 0 seconds |

Formation's collision-radius pin is relieved but proxy exposure is only partly removed. C1 clears the threshold with a 42-tick episode delay. These are sampled alive combat-unit center geometry measures, not predicted splash damage; unequal-duration exposure percentages are avoided.

Watched both new separated captures continuously at 4x: formation 26 sequential samples through tick 997, C1 27 through 1,033. Viewed five crossing screenshots. Formation still has close front members as Blitz takes a wider approach; C1 shows a clearer gap followed by later completion. Neither establishes uniform spacing or a line formation.

Representative images: [formation tick 745](../../runs/ach-882/watch-formation-separated/0739.png), [formation 785](../../runs/ach-882/watch-formation-separated/0779.png), [formation 823](../../runs/ach-882/watch-formation-separated/0817.png), [C1 789](../../runs/ach-882/watch-C1-separated/0783.png), [C1 829](../../runs/ach-882/watch-C1-separated/0823.png).

Every original main member fires in both modes of the favorable full pairs. Formation separated launches are Pawn 115, second Pawn 123, Blitz 39, Rocketeer 1, versus off 104/121/65/1. C1 separated through common tick 991 has 92/117/43/1 versus off 98/123/59/1. Launch counts are not hit/kill attribution.

## C1 ringed-43 first perturbation for ACH-886

First native state-hash difference is tick 931, following the first detours at 930. Initial focus is factory 4294967306. Rocketeer 4294967298 and Centurion 4294967299 are steered first, both full HP with zero launches. They are 593.84/703.71 from the enemy Shellshocker, inside its 710 nominal center-range. This is referee geometry, not proof of firing-gate eligibility or a particular hit. Enemy launches at 930 are Shellshocker 0, Centurion 1, Blitz 0, Pawn 17.

Eleven surround decisions emit detours. Both Pawns appear later; the extra casualty is Blitz 4294967297 at tick 1,350, which never directly appears in the detour lists. Second Pawn dies 1,376 -> 1,188, first Pawn 1,299 -> 1,259. It is therefore insufficient to say the extra-death unit was itself steered into danger.

Own first-launch changes are mixed: Rocketeer 960 -> 945, Centurion 1,149 -> 1,080, Blitz 1,147 -> 1,099, second Pawn 1,148 -> 1,144, first Pawn 1,165 -> 1,195, Shellshocker unchanged 974. First Pawn turns 466.6 -> 702.4 degrees during 900..1,200 and launches 40 -> 20 before death; second Pawn launches 51 -> 14 before earlier death. These establish preceding motion/firing changes, not a final causal explanation. ACH-886 owns that analysis and repair decision.

## Provenance and unchanged defaults

Frozen root-ready runner SHA-256 is `ac3d4cf67439f7b62f161dd75eca3ed0b65274d260315df9a001b60287355100`. Root's [138-file source receipt](../../runs/ach-882/source-receipt.json) records unchanged source across build, HEAD `1bc9f12da541a271814c17de7f91dfc4ac9e9b37`, archive SHA-256 `ee98440f0c07fe13f6b06008cb3f36fed64487060df4da4b0a71ae5cf1e1e944`, recomputed here. Workspace checks are root-owned, not independently claimed by this report.

All twenty off controls exactly match ACH-870/872 summaries and final native hashes, with normalized case/model/resource equality verified. Builds differ from those historical controls; binary identity is not claimed. Separated configuration and `surround-transit-v1` override are explicit and fingerprint-bound. Models remain formation `a4069e0c...` and C1 `c1f4d116...`; only side-0 transit differs per pair.

All fifty-six metrics episodes have zero rejected actions and zero completion disagreements. At most two native workers ran concurrently. Final observed disk headroom was about 1.54 GB, above the unchanged 1 GiB guard. No original evidence, active actor/checkpoint/config, source or build was modified. No assessment/transfer case was inspected. This v1 cohort and criteria remain frozen; no promotion occurred.

Evidence: [main matrix](../../runs/ach-882/metrics-matrix.json), [main pairs](../../runs/ach-882/paired-results.json), [negative pairs](../../runs/ach-882/negative-paired-results.json), [off parity](../../runs/ach-882/off-vs-old-parity.json), [full/metrics parity](../../runs/ach-882/full-metrics-parity.json), [formation audit](../../runs/ach-882/formation-separated-audit.json), [C1 audit](../../runs/ach-882/C1-separated-audit.json), [C1 first perturbation](../../runs/ach-882/C1-ringed43-first-perturbation.json), [C1 firing/turn/deaths](../../runs/ach-882/C1-ringed43-participation-turns.json), [detour decisions](../../runs/ach-882/C1-ringed43-surround-waypoints.json), [harness](../../runs/ach-882/pilot.py).
