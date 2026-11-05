# Broader platoon training results

The new experimental policy passes all 40 exposed and stress cases. It completes the 28 optimization cases 195 ticks sooner in total and loses one fewer unit than its competent warm start. It also passes all eight separately held-out cases, but those episodes have identical final states and outcomes to the starting policy. This study demonstrates useful exposed-case changes; it does not demonstrate improvement on unseen situations or justify a day-long extension of this same recipe.

The saved policy is [diverse-review-2026-10-22.json](../models/platoon/diverse-review-2026-10-22.json), SHA256 `e450bec6ed780cdf2248d9f21cdb3a0f760cd09031e7ae583d1ee72c4e0c12c1`. It is an opt-in review model, not a production default. The [machine-readable results](experiments/ach-diverse-training-2026-10-22.json) preserve all 80 qualification observations, the eight paired evaluation outcomes, and runtime/model/evidence identities.

| Comparison | Competent warm start | Selected policy |
| --- | ---: | ---: |
| Optimization cases completed with actor agreement | 28/28 | 28/28 |
| Optimization Raid/Withdraw first-success tick sum | 26,702 | 26,507 |
| Optimization losses | 35 | 34 |
| Original six-Raid first-success tick sum | 6,777 | 6,669 |
| Original ten-case losses | 6 | 6 |
| All exposed cases including diagnostics and stress | 40/40 | 40/40 |
| Four historical stress tick sum | 4,902 | 4,902 |
| Held-out cases completed with actor agreement | 8/8 | 8/8 |
| Held-out losses | 11 | 11 |

Defend missions still require their full duration; they earn no early-finish credit. Tick sums combine separate episodes and run at 30 simulation ticks per second. The optimization improvement is 0.73%; original six-Raid improvement is 1.59%. Every exposed candidate case retains its individual warm-start loss cap, requested goal, valid clock and zero rejection/disagreement requirements. Aggregate gains do not excuse a failed case.

## What changed in play

The strongest new gain is the westbound rocket-screen raid, seed 31: first success 1344 to 1237, losses three to two. Moderate Crossfire improves 1234 to 1196 and 1323 to 1253. The oblique infantry case, seed 43, improves 1296 to 1287. South-flank guard seed 31 slows 1130 to 1159 without additional losses. Remaining optimization clocks are unchanged. These are policy changes through the existing four platoon plans; unit and squad execution, reward, physical unit statistics, and mission definitions remain fixed.

The earlier fastest policy from the narrow campaign failed a new westbound diagnostic that its initializer won. Both earlier optimized policies also physically killed the rocket-screen target without legal destruction evidence. The surviving rockets were 381.7 and 385.8 units from the target at its death: inside their 475 weapon range, just outside their 380 sight range. That replay demonstrates a tactical witness gap, not an observed event transport failure. Both failures remain recorded; goals and evidence rules were not weakened. The current selected policy passes both cases.

See the [familiar-case replay review](../agent-board/completed/ACH-1012-best-policy-replay.md) and [fresh diagnosis](../agent-board/completed/ACH-1014-fresh-diagnostics.md). Lagging units and mixed spacing remain open issues; this study does not claim to fix them.

The [final paired replay review](../agent-board/completed/ACH-1015-replay-review.md) reproduces the 107-tick westbound gain and reduced casualty count. Both full captures match their compact configuration, build, summary and final-state hashes, and both play through in Chrome without browser errors. The selected policy keeps a Pawn alive within sight of the factory at destruction; the rockets remain outside their own sight. That supplies the legal witness missing in the rejected earlier policy. The actor reports completion five ticks after destruction through its normal polling cadence.

Local playback: [selected policy](../runs/ach-1015/replays/selected/replay.html), [starting policy](../runs/ach-1015/replays/initializer/replay.html). These full artifacts remain local rather than entering Git. The committed model and portable scenario configuration can regenerate them with a compatible qualified runner.

## Training and selection

Two optimizer seeds, 83 and 89, each ran 32 generations with population 16, sigma 0.01, learning rate 0.003, eight workers, shared hidden width 8, and the existing success_time_v1 reward. Both started from the original competent review policy, SHA256 `9ac634f50863079c268c8f2794f207036b6a61e23f1163e320b8d556b6341b17`, after it passed all 36 exposed optimization/diagnostic cases. The faster earlier policies were rejected as initializers because they failed that competence screen.

Both owned trainer retries exited zero and completed 15,260 episodes each: 30,520 total in about 161 seconds of overlapping wall time, approximately 190 episodes/second. The first launches failed before optimization because the output parent was missing; their owned exit-2 receipts are preserved and their 56 reference episodes are counted separately. No build cache was copied, no native source was modified, and new full replays were bounded.

Seed 83's saved safe policy was last improved at generation 13, with optimization time 26,507. Seed 89's was last improved at generation 16, with 26,664. Both passed fresh 40-case qualification. Selection chose seed 83 using those exposed results and froze its hash at `2026-10-22T19:41:12.120571+00:00`, before either model ran the eight held-out cases. No raw development-best model was substituted, and no training or selection followed evaluation.

## Reproducing inputs and next work

The [curriculum README](../examples/bar-diverse-platoons/README.md) provides runnable replay inspection and the portable 28-case configuration mapping. The tracked source archive and generator reproduce every frozen scenario and manifest byte without depending on ignored run artifacts. Four static tests verify hashes, geometry, legal target reconnaissance, partitions and reproduction, including an isolated layout containing only the tool and preserved archive. That last check first exposed an old resource-path dependency and passes after its correction. Git attributes preserve exact JSON bytes across Windows checkouts.

Full local evidence is under runs/ach-1012 through ach-1016, with trainer checkpoints and owned process receipts under runs/ach-1015. The new study uses the same qualified frozen runtime: ACH identity `5e0963755bd47693`, native identity `c66ab00f98ca2d39`, runner SHA256 `b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889`. No new product build or Rust test run is claimed.

The next useful experiment needs cases that exercise more distinct learned decisions and stricter participation/spacing diagnostics, with a newly reserved evaluation set. The present held-out set has now been consumed and must not silently become another tuning target. Large training on these same cases would mostly repeat a small number of observed plan-timing changes. Higher command levels and full BAR integration remain later implementation work.
