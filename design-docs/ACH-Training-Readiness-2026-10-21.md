# Training readiness handoff, 2026-10-21

Work wrapped at the user's request after cleanup. Main product source remains the qualified995 implementation; no larger training is running. Cleanup reclaimed52.99GiB, leaving50.45GiB under runs and62.95GiB free. [Cleanup evidence](ACH-Run-Cleanup-2026-10-21.md).

Constrained ES found a real improvement, independently reproduced with optimizer seeds67/73: original six-Raid first-success7077->6819, losses8->6, all10 original goal/casualty gates retained. The experimental actor is tracked at models/platoon/safe-tempo-review-2026-10-21.json. These are familiar optimization/regression cases, not held-out generalization.

Broad annulus recovery1000 failed casualties and was rejected. Supported recovery1005 retains all20 casualty/goal gates; the learned actor improves6819->6777, but the older initializer slows7077->7193, so default integration still failed. Both source files were restored exactly to995; every failure remains recorded. [Native result](../agent-board/ACH-1005-supported-recovery-native.md).

Matched full replay1010 confirms that supported recovery lets the formerly idle Pawn fire19shots and survive fullhealth. Ringed worlds agree through960 and other units' states remain unchanged; Moderate7 completes42ticks sooner with unchanged survivor health/losses. The old45.11-unit pre-engagement close pass remains. [Replay report](../agent-board/ACH-1010-supported-participation-replay.md). Actual local playback files are under runs/ach-1010; these use frozen1005 and do not establish1008 parity.

The explicit StationRecovery Disabled/Supported option1008 is implemented only as an isolated, reviewed patch. Disabled is omitted from default JSON and preserves995 behavior; Supported is intended to reproduce1005.394core tests,3boundary tests, strict Clippy and formatting pass. The tracked [portable patch](experiments/ACH-1008-station-recovery-option.patch) and [isolated receipt](qualification/2026-10-21-station-recovery-option-isolated.json) preserve it outside ignored runs. It is not integrated or native-qualified.

Resume sequence:

1. Apply1008, refresh Rust mtimes before reusing the shared809 cache, and run full merged checks/release. Reuse the prepared1009 root qualification script only after verifying its declared file counts.
2. Bind and run1009's30cells: Disabled initializer/safe20 must exactly reproduce995; Supported safe10 must retain old caps and exactly reproduce1005. Do not declare Supported qualified for the older initializer or rewrite1005's failed gate.
3. Qualify the four frozen1006 stress cells and two existing translated training cells. Preserve per-case caps and timing gates; compare the new actual12-case reference before training. Mirrored995 baselines lose4 each, an explicit weakness.
4. Only after those gates and participation review, bind1007 and launch two fresh optimizer seeds67/73 from the common safe actor,32-generation chunks with64/128 reviews. The first128-per-seed scope is52,248 optimization episodes, about27minutes at the short-run32episodes/s observation. Further256/512 stages are conditional; no blind day extension.

1007/1009 inputs and wrappers are prepared but unbound under runs. No native option qualification, readiness calls, larger training or default promotion occurred. Higher hierarchy learning, transfer robustness and full BAR integration remain later work. Agent-board994 is on hold along with new work until the user resumes.
