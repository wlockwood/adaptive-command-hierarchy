# Coordinated platoon combat: ACH-806/807

The reported raid exposed a real participation failure: the team already knew the enemies, but independent avoidance routes kept several members outside their own weapon ranges. A factory kill masked that behavior. [Diagnosis](../agent-board/completed/ACH-805-engagement-diagnosis.md).

Coordinated execution now makes current combat contact a shared platoon engagement for named-target Direct/Pincer raids. Every squad receives the same tactical focus and uses each member's own firing range. Engagement movement bypasses the assault avoidance layer. A substantially closer main-force threat can replace a distant scout contact, while spatial hysteresis holds near ties. Stale contacts release immediately; retreat, expiry, mission revision and movement authority still take precedence. The named strategic objective is unchanged.

A previously observed, identified stationary factory supplies a search waypoint after it leaves sight. The cache stores only its observed position under the current mission. It supplies no live target, health, survival or destruction claim. This fixes survivors returning to the generic region center after defeating the defending army.

Claude implemented observed legacy asset defense: squads anchor around the exact live protected factory and use bounded interception positions for known threats. Root integrated it and qualified native pressure. A final execution bound also prevents aggressive selectors from chasing beyond the asset envelope. The historical executors remain an explicit `combat_execution: "historical"` comparison control; the default is `coordinated`. Executor identity is `deterministic-five-modes-shared-engagement-v4`. New manifests explicitly pin execution policy and include executor semantics in version-2 configuration fingerprints; old recordings remain inspectable. [Review resolutions](../agent-board/completed/ACH-808-resolution.md).

## Native reproduction

Same scenario, seed 53, starting units, source-backed statistics and frozen model as the user's replay. MiniBAR physics are unchanged. The historical control reproduces every one of the original 2,160 state hashes exactly. Each diagnostic firing trace also verifies every native world hash.

| Measurement | Historical execution | Shared engagement, old defender | Shared engagement, asset defender |
| --- | ---: | ---: | ---: |
| Peak distinct main-force combat shooters in 60 ticks | 3 | 5 | 3 |
| Peak main-force units concurrently in legal combat range | 3 | 5 | 3 |
| Main-force units recording combat shots | 3 | 6 | 6 |
| Blue losses | 1 | 4 | 5 |
| Blue factory objective | success | success | failure |
| Factory remaining health | 0% | 0% | 45.64% |
| Engine rejections | 0 | 0 | 0 |

The new engagement run gets all six main-force units firing at combat targets by tick 381. That does not mean all six fire at the same instant or survive until a common firing window. The faster units still arrive earlier; synchronizing approach and preserving short-range members remain open. The detached Tick is excluded from main-force concurrency counts. Counters identify launched shots and the selected target, not impact damage attribution; a removed unit's final shot on its removal tick can be absent from live-state capture. [Detailed metrics](../agent-board/completed/ACH-806-metrics-report.md).

Ready replays: `runs/combat-final-engagement/replay.html` isolates shared engagement against the original defender; `runs/combat-final-contested/replay.html` shows both corrected sides. The final executable matches every native hash of the earlier three qualifications, including the Historical control. The former was rendered offline at tick 380 with unit selection, visible engaged state and no browser exceptions; screenshot `runs/ach-806-browser/tick380.png`.

## Broad evaluation and limits

There are 336 additional native comparisons: seven policies across 24 assessment cases and 24 transfer cases, with zero rejected actions. The previous learned model now scores 17/24 assessment and 11/24 transfer, matching fixed Direct; the previously reported figures were 20/24 and 19/24 under different execution and weaker defense. This is not evidence of a learned improvement. All eight transfer raids fail under the corrected opponent. Models remain unpromoted.

The original synthetic narrow-raid avoidance qualification is retained under explicitly Historical execution. Forcing engagement in that same short-deadline case fails its factory objective; the new behavior has not recovered that tradeoff. No unit stats, objective thresholds, deadlines, or training/assessment partitions were changed. A contested-fixture test now handles decisive early asset loss: it verifies actual destruction and protection failure when the encounter ends before its deadline, while retaining reinforcement checks.

Verification: 349 Rust workspace tests, strict all-target Clippy, formatting, 16 viewer model tests, native matched controls and offline replay rendering. [Qualification receipt](qualification/2026-10-20-coordinated-combat.json). The known actor-side destruction-evidence gap remains separate from referee outcomes.

## Training and continuation

`runs/engagement-baseline-2026-10-20` runs PPO from checkpoint `6ae7625` using a frozen executable, copied training/development inputs, copied initial policy, four workers and 4,096 iterations. It is a control for the pre-correction executor and cannot repair those deterministic rules. The primary corrected-executor campaign is now `runs/coordinated-combat-training-2026-10-20`, frozen from `89a6ed9`, with four workers and 4,096 PPO iterations. Both sides explicitly pin Coordinated; train/development inputs and executable are copied and hashed. It is separate from the earlier control; an earlier checkpoint cannot be resumed across this source change. [Launch receipt](qualification/2026-10-20-coordinated-training-launch.json). Assessment and transfer remain outside training and checkpoint selection.

The next behavior work is synchronized approach and role-aware fire support against the credible defender, with joint firing opportunities and casualties measured alongside objective success.

### Early development checkpoint

A saved candidate from best iteration 68 (campaign snapshot at iteration 368, SHA-256 `81acd52e6602a6b12f20a09a37e0c56edbf148e4708a6caf31389a6bf2163e02`) was checked against the initial policy in 12 ordinary development episodes. Both policies win both raid and defense cases and fail both withdrawal cases, with zero rejected actions. Raid losses fall from 4 to 1 on seed 31 and from 4 to 2 on seed 43. Independent native traces verify every state hash in the four paired raid replays. All six main-force members shoot combat targets; peak distinct shooters in 60 ticks rise from 4 to 5 and from 4 to 6.

The improvement does not establish synchronized opening fire: seed 31's Rocketeer and Centurion first shoot at ticks 1137 and 1135. Issued direction changes per active combat unit-time also increase, while actual motion reversals remain zero. Pooled combat-command bearing flips rise from 40/199 (20.1%) to 75/339 (22.1%); increased command frequency accounts for much of the larger raw count. These are two development seeds with no plan-switch ablation, not held-out generalization or evidence for model promotion. [Detailed stability report](../agent-board/completed/ACH-810-early-training-report.md), [snapshot receipt](qualification/2026-10-20-coordinated-training-early-development.json).

Ordinary candidate replays: `runs/coordinated-training-early-eval/raid-ringed-nest-31-candidate/replay.html` and `runs/coordinated-training-early-eval/raid-ringed-nest-43-candidate/replay.html`. The saved candidate is static; the campaign's live best checkpoint can change afterward.

### Completed primary campaign

The frozen Coordinated campaign completed all 4,096 iterations: 73,782 native episodes and 123,217,380 ticks. Development selection retained iteration 640, score 686.19057; the final iteration scored about 345.91, so the run did not converge steadily. The selected checkpoint is preserved explicitly as [an unpromoted model](../models/platoon/coordinated-ppo-2026-10-20.json), SHA-256 `c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`. No default model changes.

Twelve ordinary development replays compare that fixed candidate with the initial policy. Both retain 4/6 goals: both raids and defenses win, both withdrawals fail, with zero rejected actions. Raid losses fall 4 -> 1 on each seed; all six main-force members survive and record combat-target shots, independently verified against all 1,980 native hashes per raid. Peak distinct combat shooters in 60 ticks are five and six. This does not mean simultaneous opening fire: the policy uses Screen through much of the approach (tick 60 until Direct at 1152), and combat-target launch timing differs by role. A first combat-target shot also excludes earlier factory shots; do not interpret it as the first launch of any kind.

These are development results, not a held-out gain, promotion or proof of overall platoon competence. Synchronized execution was not enabled during this campaign. [Completion receipt](qualification/2026-10-20-coordinated-training-complete.json). Final selected replay: `runs/coordinated-training-final-eval/raid-ringed-nest-31-candidate/replay.html`. Claude's ACH-813 continues the support firing-gate diagnosis.
