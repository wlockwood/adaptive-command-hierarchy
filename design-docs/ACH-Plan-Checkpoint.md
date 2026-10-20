# ACH implementation checkpoint

Current implementation checkpoint `89a6ed9` (following `6ae7625`): shared platoon engagement and observed asset defense are implemented and qualified under ACH-806/807. Historical execution remains an explicit matched control. All six main-force members now fire against combat targets in the reported raid, but coordinated arrival and offensive competence against the corrected defender remain open. See [results](ACH-Coordinated-Combat-Results.md); Claude's ACH-809 is active in scratch alongside the frozen primary campaign `runs/coordinated-combat-training-2026-10-20`.

2026-10-20 continuation checkpoint: gradient training, assault movement stability, and explicit withdrawal approach controls are implemented through `a619860`. ACH-805 reproduces the user's engagement concern with all 2,160 native state hashes matching: team contacts are shared, but independent factory routing separates the platoon's fire. Coordinated engagement is the next implementation step; afterward qualify protected-asset response against a genuinely contesting defender. Models remain unpromoted. See [engagement diagnosis](../agent-board/ACH-805-engagement-diagnosis.md) and [Claude's withdrawal feasibility report](../agent-board/ACH-802-report.md). Completed early board tasks have moved into `agent-board/completed` with their links updated.

Current continuation: the user's direction to train until platoons function is tracked in the [functional platoon plan](ACH-Functional-Platoons-Plan.md) and [TODO](../TODO.md). The v4 learned model passed the original 24-case functional assessment, while the separate transfer suite exposed a complete withdrawal failure (0/8). The model remains unpromoted; the [v4 qualification receipt](qualification/2026-10-20-functional-platoons.json) records the result, and the older checkpoint below remains a historical record of what was unimplemented at that commit.

This checkpoint records the completed work after the initial POC commit `8e0df61`.

Checkpoint commit: `bfd789c`. Subsequent [S1 headroom development results](ACH-S1-Headroom-Results.md) add a candidate and separate families; full S1 qualification remains open and the candidate is not promoted. The items below describe the checkpoint itself.

- Initial six-controller POC and MiniBAR adapter: complete within the [declared limits](ACH-First-Milestone-Results.md).
- Offline replay and hierarchy inspector: complete; [qualification](ACH-Replay-Inspector-Results.md).
- Target protection and contested objectives: complete; DEFEND protects an asset against opposing RAID, rather than excluding enemies from a circle; [qualification](ACH-Contested-Objectives-Results.md).
- Training workflow S1: initial fixed formation controls and matched comparison runner complete; [results](ACH-Formation-Baselines-Results.md). Both learner sides were evaluated over 13 development fixtures and two seeds, with zero engine rejections. The seeds produced identical reported metrics and are not independent trials.
- Full S1 qualification remains open: strengthen the baseline and introduce separate, more varied development families before claiming useful learning headroom.
- S2 trainable squad selector, optimization and checkpoint loading: not implemented. The native parallel trainer remains deferred under [ACH-410](../agent-board/ACH-410-native-parallel-training.md).

The next implementation step is S1 headroom qualification: preserve the existing heuristic for comparison, add a legal mission-aware candidate baseline, and add distinct development scenarios for range, composition, force ratio, terrain and stochastic combat. Keep formation executors and MiniBAR physics unchanged. These scenarios are development data, not a sealed test set.

Pre-commit verification: 160 Rust workspace tests, 11 JavaScript model tests, formatting and strict Clippy. Existing qualification receipts retain their actual pre-commit source identities; this checkpoint does not relabel those runs as a different Git revision. Follow [TODO](../TODO.md) for the active sequence; the old first-milestone checkboxes are historical instructions.
