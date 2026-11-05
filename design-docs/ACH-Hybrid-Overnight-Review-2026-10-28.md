# Hybrid training review, October 28, 2026

The requested eight-hour session stopped after **3 hours 24 minutes**, at **1:21 AM Pacific**. It hit the **12 GiB per-campaign artifact limit**, not the previous registry permission error. It also restarted from the same older initializer as the previous session, rather than continuing from that session's strongest model. These were independent training attempts, not cumulative nights of training.

Campaign: `runs/hybrid-training-20261028T045757038550Z`. [Read-only audit](../runs/hybrid-review-20261028-045757/audit.json), [immutable candidate shortlist](../runs/hybrid-review-20261028-045757/shortlist.json), [previous session review](ACH-Hybrid-Overnight-Review-2026-10-27.md). No new native evaluations, training, promotion, campaign edits or cleanup were performed in this review. The separate defense-budget campaign was left untouched.

## Actual run and stop

- Started **9:58 PM October 27**; planned finish **5:58 AM October 28**, Pacific.
- Stopped **1:21 AM October 28**, with about 4 hours 36 minutes of the requested window remaining.
- Completed **176 pipeline updates**, **16 batch updates**, **7629 pipeline rollout matches** and **181 complete selection panels**.
- Pipeline accepted **5632 episodes / 26,161,944 ticks**. It discarded 1991 completed experiences, about **26.1% of completed rollout matches**; six experiences remained ready. This is an episode fraction, not a measured CPU fraction.
- Native training/evaluation processes consumed about **67.2 CPU-hours**, averaging **19.8 logical cores** during the elapsed 3.39 hours against a 32-slot budget.
- One batch job hit its 1800-second watchdog. The controller recovered and continued; it did not cause the final stop.

The read-only inventory found **12.008 GiB of logical run files**, including about **10.175 GiB of `experience.json`**, across 109,223 files. About 19.3 GiB remained free on the drive at inspection. The stop condition checks logical file sizes, so NTFS compression alone would not avoid this cap. Simply increasing requested hours does not increase the hardcoded 12 GiB budget.

The new frozen registry writer includes the bounded Windows replacement retry. That error did not recur in this session; this is not proof that every future locking failure is eliminated. All 194 candidate identities/immutable actor and checkpoint hashes validated, as did all **56 frozen campaign hashes** and 2916 recorded evaluation actor/seed/validity identities.

## Comparison with the previous night

The panel's 16 scenarios, seeds, catalogs and maps are identical between sessions, so these recorded results can be compared directly. The panel remains a repeatedly used selection set, not a new generalization test.

| Model | Mission successes | Raid | Defend | Mean score |
| --- | ---: | ---: | ---: | ---: |
| Common starting actor | 11/16 | 3/8 | 8/8 | 705.21 |
| Previous pipeline best, version 114 | 15/16 | 7/8 | 8/8 | 961.23 |
| New pipeline best, version 45 | 15/16 | 7/8 | 8/8 | 961.83 |
| New batch best, version 10 | 13/16 | 5/8 | 8/8 | 833.42 |
| New latest fully evaluated pipeline, version 174 | 14/16 | 6/8 | 8/8 | 834.93 |

There is no clear overall improvement over the previous winner. The new best has a slightly higher mean score but solves a different set of raids:

- **Three-vs-four Cortex raid:** the previous winner failed, losing 55.9% of army resource value. The new winner destroyed the target with no combat-unit losses, finishing at 119.23 seconds within a 120-second horizon.
- **One Armada attacker vs two defenders:** the previous winner succeeded and survived. The new winner failed and lost its attacker.
- In **all six raids both winners completed**, the new winner took longer. For example, the 14-vs-14 raid went from 72.03 to 106.43 seconds; resource-value losses increased from 21.1% to 28.8%. In the 36-vs-50 raid, completion slowed from 116.83 to 214.43 seconds, while resource losses decreased slightly, from 32.0% to 30.9%.

Keep both winners for fresh evaluation rather than replacing the previous model because a new session ran. The new winner is useful evidence of an alternative policy, not a general successor. Defense remains at its initial 8/8 ceiling. This still trains single-platoon tactical choices in Raid/Defend situations, not construction, economy or full-game self-play.

## Why the nights were not cumulative

The launch receipt selected the old source checkpoint:

`runs/long-training-20261026T150328933528Z/batches/batch-000009/learning-000/checkpoint.json`.

The hybrid launcher delegates selection to the older long-training profile and its launch history; it does not select the previous hybrid registry winner. Both sessions' canonical initial actor file SHA256 is `0ea6131e4d91e47e08822c078aac38ef2729b0ce69b1a1e64b8ddd478579d0a3`. The launch receipt's `5a455...` actor hash uses a different serialization convention; the common plan-bound actor files are the direct comparison here.

Batch actor versions **0 through 14 are byte-identical between sessions**. Much of the batch work repeated an existing trajectory. Pipeline scheduling produced different learned candidates, so the entire new run was not a duplicate, but it did not extend the earlier winner.

## Before another overnight run

The two workflow priorities are explicit continuation from a selected compatible checkpoint and bounded retention of finished rollout data. Retention must preserve pending/current-version update inputs, recoverable state, model/checkpoint identities, evaluation evidence and accounting; deleting arbitrary campaign files or silently editing a frozen run would be unsafe. A higher storage cap alone also needs enough actual free space and a plan for continuing growth.

After those changes, use fresh seeds and paired replays to compare the previous and new winners. The common panel cannot establish a broad strength improvement, and the latest checkpoint is again weaker than the best saved one. No automatic production promotion is warranted.
