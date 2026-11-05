# Overnight hybrid training review, October 27, 2026

The run produced useful saved raid-policy candidates, but stopped early. It ran from **11:09 PM October 26 to 2:01 AM October 27 Pacific**, about 2 hours 51 minutes, instead of its planned 6:09 AM finish. This was a partial overnight campaign, not a completed seven-hour run.

Campaign: `runs/hybrid-training-20261027T060951418299Z`. Read-only [audit](../runs/hybrid-review-20261027-060951/audit.json) and [candidate shortlist](../runs/hybrid-review-20261027-060951/shortlist.json). No new simulation, training, promotion or campaign mutation was performed for this review.

## What improved

All rows below use the same fixed 16-case selection panel and seeds. Both branches started from the same actor and exactly equal initial scores.

| Actor | Successful cases | Raid | Defend | Mean score |
| --- | ---: | ---: | ---: | ---: |
| Starting actor | 11/16, 68.75% | 3/8 | 8/8 | 705.21 |
| Best batch actor, version 10 | 13/16, 81.25% | 5/8 | 8/8 | 833.42 |
| Best pipeline actor, version 114 | 15/16, 93.75% | 7/8 | 8/8 | 961.23 |
| Latest fully evaluated pipeline actor, version 141 | 14/16, 87.5% | 6/8 | 8/8 | 896.66 |
| Latest batch actor, version 14 | 11/16, 68.75% | 3/8 | 8/8 | 705.59 |

Version 114 completed four raids the starting actor failed, without losing any previously successful cases. Representative source-cost outcomes, using metal + energy/60:

- **14 vs 14 mobile units:** failed raid became successful; losses fell from 9 to 4 units and from **59.4% to 21.1%** of initial army resource value. The target was destroyed at a 2161-tick episode finish instead of remaining undamaged at the 4500-tick failed horizon.
- **187 vs 44:** failed raid became successful; resource-value losses fell from **65.3% to 40.9%**. Unit counts alone do not imply resource advantage; this curriculum samples mixed units and resource ratios.
- **One attacker vs two defenders:** failure with the attacker lost became success with the attacker surviving.
- **36 vs 50:** the target was finally destroyed, but resource-value losses rose from **16.2% to 32.0%**. Objective completion improved at a higher price, so this is not uniform loss-efficiency improvement.

One small **3 vs 4 Cortex raid** still failed with version 114, although the best batch actor succeeded there. Preserve both candidates: the leading policy does not dominate every individual fight. Continuing to train also regressed some cases, so the latest checkpoint is not automatically the best.

All eight defense cases already succeeded initially, with their protected targets at full HP, and remained successful. This panel is saturated for the defense objective. It cannot establish that defense improved. One previously successful raid also took 246 extra ticks with the same casualty count; speed gains are not uniform either.

These are outcome differences. No decision-trace playback was generated in this review, so they do not establish which flanking, terrain or coordination choices caused the gains.

## Training and throughput

- Pipeline: **143 committed updates**, **6222 completed rollout matches**, **4576 accepted episodes** and **21,013,751 accepted native ticks**.
- **1646 completed pipeline experiences, 26.45%, were discarded** under exact-version PPO rules. That is an episode fraction, not a measured fraction of CPU time.
- Batch: **14 committed updates**. Its 3584 reported episode runs include evaluations; the training configuration has 96 training and 32 development cases per batch, so this count is not directly comparable to accepted pipeline rollouts.
- **157 complete 16-case panels**, from 159 registered candidates. Pipeline versions 142 and 143 have incomplete panel coverage and are not ranked as fully qualified.
- Native workers consumed about **58.6 CPU-hours** over 2.86 elapsed hours: about **20.5 logical cores on average**, against the 32-slot budget. The status file's 47.5% CPU figure is a final sampling interval, not the whole-run average.

The pipeline produced substantially more updates on this machine, but used about 1.91 times the batch branch's measured CPU time and different amounts of learning/evaluation data. This does not prove greater sample efficiency or a universally better learning algorithm.

The batch branch still suffers a long final-job tail. At shutdown, its current phase had finished **223 of 224 episodes**, with one active worker out of 16 and about **22 minutes spent in the single-job tail**. The remaining case contained 306 total spawns and a 9600-tick horizon. Its episode had run for about 28 minutes when the controller interrupted it. Shorter jobs finished, but the whole-batch barrier still prevented the next update.

## Why it stopped

The recorded error is **Windows Access Denied, WinError 5**, during an atomic replacement:

`hybrid_registry.py::_atomic_write` → `os.replace(temporary_registry, registry.json)`.

The successful evaluation result was being committed to the candidate registry. The error propagated to `HybridController.run`, which recorded `controller_error` and stopped owned in-flight jobs. It was not the planned deadline, disk guard, or a recorded native training-job failure. Zero failed jobs were recorded before the controller failure; interrupted jobs are a separate category.

A transient reader/file lock is consistent with this failure, but the locking process was not recorded. Blaming antivirus or a particular watcher would be speculation. The frozen writer has no retry around this replacement. Bounded retry for Windows sharing/access conflicts, with safe exhaustion and immutable evidence retained, is the immediate reliability work before another long run.

Registry validation succeeded for all 159 candidate identities, immutable actor/checkpoint hashes and panel coverage. All **56 frozen file hashes** match the campaign plan. The failure did not erase the existing qualified candidates.

## What to do with the result

Keep pipeline **114** as the primary candidate for fresh evaluation and batch **10** as a useful alternative. Their exact immutable actor/checkpoint paths and hashes are in the shortlist. Do not replace them with the latest versions solely because training advanced farther. Neither has been promoted to production.

Before another overnight run:

1. Address the registry atomic-write failure and verify interrupted-result recovery without modifying the original frozen campaign.
2. Reduce or isolate long batch evaluation tails so one match cannot leave most reserved workers idle for tens of minutes.
3. Evaluate the shortlist against new seeds, both sides and stronger defensive pressure, then inspect paired replays for the improved and costly raids.

The 16-case panel was reused throughout 157 complete candidate evaluations. The selected 15/16 result is promising selection evidence, not an independent generalization test. The run trains a **single-platoon policy choosing direct/screen/pincer/regroup** in Raid/Defend scenarios. It does not train construction, economy, multiple-platoon allocation, Withdraw/Delay behavior or emergent full-game self-play.
