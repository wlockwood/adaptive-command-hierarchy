# ACH-1170 delivery report

Completed the user's investigation request. See [full diagnosis and replay links](../../design-docs/ACH-Overnight-Regression-2026-10-30.md). Two independent auditors delivered reward and update/scheduler reports in runs/ach-1170.

The original frozen trainer reproduces case 0010: initializer wins at tick 1075 without loss; pipeline v8 loses its force with the factory 85.5% damaged. Paired captures reproduce these outcomes and share native state hashes through tick 705. The first differing plan is tick 702, with movement at 705–706. The learned actor leaves useful Screen firing for Direct/encircle movement. A 0.002704-logit near tie tips toward Direct while 56.6 seconds remain. Offline controls isolate the remaining-time input as the local trigger. A common-prefix-then-Screen diagnostic actor on the original frozen backend restores the baseline score and finish. This isolates the harmful later sequence, not a universal clock cause or shipping timer.

Other established findings: completion-order sampling bias (consumed games average 4608 ticks, discarded 8710); 43 success-report mismatches across 37 candidates; missing pipeline PPO diagnostics; 15 of 26 local batch regressions followed by raw-learner continuation. No numerical blowup or PPO mathematics defect was demonstrated. Current/frozen source fingerprints differ and are disclosed. There is no held-out improvement conclusion. Sampled PPO episodes consumed total 11,328; 15,488 committed episodes include evaluations.

Follow-ups assigned Claude: [1171](ACH-1171-unbiased-pipeline-cohorts.md) and [1172](ACH-1172-pipeline-reporting-diagnostics.md). These implementation/qualification tasks remain separate from the completed diagnosis.

All 12 conservative process reservations are spent: 10 physical episodes, two initialization attempts (one preflight failure), two full captures, and zero optimizer updates or promotions. The budget is exhausted. All 61 original frozen hashes and five post-run review-index hashes remain unchanged. New evidence lives only under runs/ach-1170. Fixes are queued, not claimed applied. No commit.
