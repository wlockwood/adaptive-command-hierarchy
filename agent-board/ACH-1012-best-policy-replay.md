# ACH 1012 best-policy replay review

The seed 67 generation 64 policy reproduces both familiar Moderate Crossfire timing gains without reducing casualties. The footage shows changed approach/engagement timing, not a general spacing or participation fix. The candidate Moderate 7 Centurion fires zero shots because no living enemy ever enters its own weapon range before the factory dies; no ignored in-range firing opportunity or allocator blockage is observed.

## Qualification and scope

Exactly three fresh ordinary full native captures were made; baseline seed 7 reuses the qualified `runs/ach-1006/participation1008/moderate7` artifact. No extra native diagnostics, builds, cache/profile cloning, source/reward/configuration changes, or Git commits were made by this replay task. Owned child exit codes are all 0. Frozen runner SHA256 `b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889`; source archive SHA256 `e5ba44b2d1b348bec300f5338164dcd284b5f7d5a94238924fca533e5dfb0f8c`; actual compiled ACH `5e0963755bd47693`, native `c66ab00f98ca2d39`.

Baseline model SHA256 `9ac634f50863079c268c8f2794f207036b6a61e23f1163e320b8d556b6341b17`; candidate `a2074322bacfc75eba9b9d28305755175fe6eb5a99805e01bc3ad0735a1e8cab`. Actual embedded model schema and f32 parameters match those immutable files. Each full configuration, build, summary and final native-state hash exactly matches its original compact reference. Supported recovery is side 0 / Nominal / Assigned / Separated; shared fire Off; real catalog.

| Seed | Baseline first success | Candidate first success | Change | Own losses |
|---|---:|---:|---:|---:|
| 7 | 1234 | 1196 | -38 ticks / -1.27 s | 1 → 1 |
| 19 | 1323 | 1260 | -63 ticks / -2.10 s | 1 → 1 |

All ticks run at 30/s. Physical world states match through tick 660 in both pairs; first divergence is 661. These captures do not support an earlier physical benefit.

## Approach, commitment and firing

Seed 7: both begin direct/approach, screen/engaged at 60, direct/engaged at 120, and direct/commit at scout death 437. The later screen transition shifts 288→294 and return 348→354 without a physical divergence yet. Baseline later screens at660, returns direct/commit720 and direct/engaged732, then direct/commit1098. Candidate stays direct at660, screens672 and returns direct/engaged732. At660 the first differing flash move goes to (1797.890,683.500) in baseline versus (2456.305,560.812) in candidate. Tactical focus histories subsequently differ; candidate focuses pawn735, flash840, artillery945, whereas baseline flash720, artillery885, factory1110. Tactical focus is not proof of every shot target.

Seed 19: histories agree through screen/screen510. Candidate exits that stage to direct/commit648 versus708; returns direct/engaged822 versus864. Execution changes at660, and first main-cohort launches move earlier across all six units. This is consistent with a useful earlier commitment; the paired episodes alone do not isolate the contribution of each later decision.

No explicit stop action occurs in any of the four captures. Motion-based pauses still occur: seed19 pawn7297 stationary600–729 baseline versus600–669 candidate; rocket7298 baseline645–720, candidate no ≥30-tick pause. Seed7 flash baseline1035–1137 versus candidate no comparable late pause. Stationary means <0.01 center movement per tick for ≥30 ticks; it does not prove idleness, since units can fire while stationary.

| Own unit ID suffix / type | Seed 7 first launch baseline→candidate | Seed 7 launches baseline→candidate | Seed 19 first launch baseline→candidate | Seed 19 launches baseline→candidate |
|---|---:|---:|---:|---:|
| 4294967296 / armflash | 770 → 795 | 120 → 60 | 990 → 901 | 92 → 88 |
| 4294967297 / armpw | 770 → 768 | 110 → 104 | 933 → 866 | 85 → 77 |
| 4294967298 / armrock | 781 → 781 | 4 → 4 | 964 → 891 | 4 → 4 |
| 4294967299 / armpw | 668 → 663 | 87 → 108 | 935 → 881 | 115 → 79 |
| 4294967300 / armart | 775 → 800 | 3 → 3 | 889 → 859 | 4 → 4 |
| 4294967301 / armwar | 1222 → none | 2 → 0 | 1279 → 1215 | 5 → 5 |
| 4294967306 / armflea | 98 → 98 | 6 → 6 | 98 → 98 | 4 → 4 |

Launch maxima cover the recorded episode; shorter episodes naturally offer less firing time. Scout7306 dies at437 in both seed7 arms and155 in both seed19 arms. Every main unit survives. Enemy pawn7304 dies880→831 and1098→987; enemy flash7303 dies881→932 and1150→1114. Enemy artillery7302 dies1096 in seed7 baseline but survives candidate at568.047 health; seed19 artillery survives both,246.991→620 health. Factory7305 dies at the success ticks above. The candidate can complete the Raid without destroying the surviving artillery; this is objective-specific bypass, not evidence of extra kills. No projectile victim is inferred from focus labels or shot counters.

## Seed 7 zero-shot Centurion investigation

Armwar7301 has a325-range turreted laser in the actual catalog (`turret=true`), so a fixed body-front cone is not the explanation. Candidate minimum distance to any live enemy is369.859 at1195, to factory7305; zero frames offer a living target within325. Baseline only enters own range1221 (factory distance323.883), first fires1222, and has13 in-range world frames1221–1233, ending at308.214 and2 launches. Candidate objective dies1196,26 ticks before the baseline first shot.

Both arms keep this unit moving: no ≥30-tick stationary run, no cancel/stop action, and no allocator blocked event in any candidate decision. At1100 its candidate position is(2065.256,908.842), heading0.255; the assigned station is(2595.117,1047.065), with artillery focus. It remains in squad3 with the artillery, rather than being a leading raider. Candidate keeps that farther artillery station through1185; baseline switches its station to(2309.696,920.858) with factory focus1110. Thus candidate path geometry leaves it farther from the goal, in addition to the shorter episode. At1195 candidate is(2203.141,944.810), still outside range, and at1200 it receives a rally-directed move after success.

This is a lagging unit with reduced realized participation, not an observed refusal to fire or station-recovery cancellation. The measured record rules out an actual own-range opportunity in this episode; it does not prove that an alternative earlier station could not improve useful participation. Do not promote a zero-shot count alone into a new firing regression, or claim the lagging cohort issue is solved.

## Goal health and spacing

| Factory health at tick | Baseline7 | Candidate7 | Baseline19 | Candidate19 |
|---|---:|---:|---:|---:|
| 660 | 2814.150 | 2814.150 | 2814.150 | 2814.150 |
| 900 | 2814.150 | 2814.150 | 2814.150 | 2814.150 |
| 1000 | 2356.702 | 2787.209 | 2554.370 | 2090.839 |
| 1100 | 2013.241 | 1685.167 | 1902.246 | 1629.522 |

Factory early scout damage is identical (first98); both remain2814.150 through900. Candidate7 is actually behind on goal damage at1000, then ahead at1100. This supports a later changed engagement trajectory, not uniformly stronger damage or uniformly earlier fire.

| Geometry | Baseline7 | Candidate7 | Baseline19 | Candidate19 |
|---|---:|---:|---:|---:|
| Minimum live own center spacing | 93.746 at599 | 82.326 at1051 | 27.217 at1327 | 72.032 at588 |
| Pair-frames below48 | 0 | 0 | 44 | 0 |
| Pair-frames below96 | 8 | 54 | 223 | 86 |
| Pair-frames below111 | 71 | 212 | 565 | 474 |

Seed7 minimum spacing worsens93.746→82.326; seed19 improves27.217→72.032. These are center geometry metrics, not collision validation. The inherited45.106 precontact Ringed close pass documented earlier is outside this review and remains unresolved; no spacing fix is claimed.

## Playback and artifacts

All5030 world frames were inspected quantitatively at stride1 (1238+1202+1328+1262). Installed headless Chrome loaded each actual replay.html in referee view and used the real8x speed/Play controls to reach final ticks1237/1201/1327/1261. Browser errors=[];24 screenshots plus filmstrip were captured. Visual inspection of the filmstrip and full candidate7 tick1100 confirms the lagging Centurion behind the concentrated leading group. Screenshot geometry supports the telemetry; it does not assign projectile victims.

Evidence under `runs/ach-1012/replay-review/`: `capture-verification.json`, three `*-native-receipt.json`, `analysis.json`, `timings.json`, `war-review.json`, `browser-receipt.json`, `screenshots/filmstrip.png` and24 original screenshots; `capture.py`, `analyze.py`, `browser.cjs`. Full captures are `baseline19/`, `candidate7/`, `candidate19/`; baseline7 reuse path is above. Replay task disk footprint approximately117.4MiB, below400MiB. No new native jobs are needed for this review.

Conclusion for curriculum work: retain the bounded timing gain and zero additional casualties as verified familiar-case evidence; carry lagging units, mixed spacing, surviving threats and unfamiliar-case evaluation forward as open diagnostics. This review does not establish generalization, reward causality, default readiness or the outcome of untouched evaluation.
