# ACH-810 early training movement stability

This is a development-only snapshot from source commit `89a6ed9`, completed iteration 368, best iteration 68 (model SHA `81acd52e6602a6b12f20a09a37e0c56edbf148e4708a6caf31389a6bf2163e02`). All four paired raid replays report verified native hashes. The underlying per-unit and per-phase values are in [stability-analysis.json](../../runs/coordinated-training-early-eval/stability-analysis.json).

The candidate improved both raid outcomes: seed 31 losses fell from 4 to 1, seed 43 from 4 to 2; both still destroyed the factory and all six main units recorded combat shots. Peak unique combat shooters in a 60-tick window rose from 4 to 5 and from 4 to 6.

Raw bearing flips rose from 26 to 48 (seed 31) and 24 to 41 (seed 43), but total move commands also rose from 180 to 305 and 218 to 283. Those raw totals include the detached flea. Excluding it, the six-unit force's flip/comparison rates moved from 25/170 (14.7%) to 46/292 (15.8%) on seed 31, and 23/206 (11.2%) to 39/270 (14.4%) on seed 43. Pooled across these two seeds, the rate rises from 48/376 (12.8%) to 85/562 (15.1%). That is a modest increase in direction changes per issued-command comparison, not the 70–85% increase suggested by raw flip counts alone.

I also isolated adjacent command pairs wholly inside the interval from the first to the last main-force combat shot. This controls for pre-combat approach and post-combat movement. Candidate combat phases were shorter (885 vs 1,093 ticks for seed 31; 811 vs 979 for seed 43), and had nearly the same eligible main-force unit-time (5,310 vs 5,598 and 4,856 vs 5,015 active unit-ticks). Combat-phase bearing changes were:

| Seed | Policy | Active main-force unit-ticks (avg active units/tick) | Command comparisons | >90° changes | Changes per 100 comparisons | Changes per 1,000 active unit-ticks |
|---|---|---:|---:|---:|---:|---:|
| 31 | Initial | 5,598 (5.12) | 84 | 21 | 25.0 | 3.75 |
| 31 | Candidate | 5,310 (6.00) | 180 | 41 | 22.8 | 7.72 |
| 43 | Initial | 5,015 (5.12) | 115 | 19 | 16.5 | 3.79 |
| 43 | Candidate | 4,856 (5.99) | 159 | 34 | 21.4 | 7.00 |

The candidate issued more direction updates per active unit-time during combat: 15.0 to 33.9 comparisons per 1,000 unit-ticks on seed 31, and 22.9 to 32.7 on seed 43. The chance that an individual command comparison flips fell slightly on seed 31 and rose on seed 43; pooled, it changed from 40/199 (20.1%) to 75/339 (22.1%). Pre-combat pairs had no bearing flips. There were no post-combat adjacent pairs in the candidate runs; the initial seed-31 run had 3 such pairs, all flips. Physical motion reversals remained zero for every run.

The movement report counts include the detached Tick and therefore are not a like-for-like six-unit denominator. The JSON includes per-unit comparisons and rates; the larger rates are concentrated in shorter-range members, while the two longer-range members' rates stayed low or fell. Candidate has eight platoon-plan switches in each seed versus zero in the initial runs. This is compatible with the 60-tick plan hold, but these two paired examples do not show that switching caused the improved outcomes or caused the extra update frequency. No ablation separates plan switching from other candidate behavior. Seed 31's candidate rocketeer and centurion only record their first combat shots at ticks 1137 and 1135, so the higher peak shooter count does not mean all six join the opening engagement.

Total emitted combat shots were 531 to 423 on seed 31 and 435 to 438 on seed 43. Shot counts describe launches, not damage, so they do not establish a strength gain. These results support better raid survival and stronger short-window participation on these two development seeds, with a preliminary command-stability cost concentrated in more frequent updates. The sample is too small and not held out; do not use it as a generalization result or as proof that planner switching helps.
