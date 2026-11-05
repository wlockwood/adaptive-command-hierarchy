# Scripted strategic opening results

November 2, 2026. The upper-layer implementation is built and exercised in MiniBAR. The overnight platoon campaign remains independent and running.

## What is implemented

An optional scripted Strategy parent now consumes legal economic observations, actual Operations force shortfalls and Quartermaster accounting. It chooses economy expansion, defense reinforcement, pressure or energy recovery. Operations applies its priorities and force-demand multipliers to real objectives; Quartermaster enforces its discretionary allowances on both construction and authored factory queues.

The implementation retains one lifetime spending authorization and the existing streaming cash checks. Its category ceilings authorize commitments; they do not remove native cash up front. Existing jobs, temporary builder priorities, physical placement, ownership resets and construction guards retain their own execution rules. Repeated decisions redistribute only uncommitted authority.

The feature is opt-in through `macro_strategy_per_side`. A configured side requires its own adaptive economy, BuilderWork and Operations. The fixed opponent can remain unconfigured. This is a deterministic M2/M5/M6 integration baseline, not learned Strategy, a generalized composition planner or completion of the original full-game M7 gate.

[Specification](ACH-Strategic-Opening-Spec.md), [implementation plan](ACH-Strategic-Opening-Plan.md), [original-architecture reconciliation](ACH-Upper-Layers-Architecture-Review.md), [independent code review](../runs/ach-1226/integration-review.md).

## Verification and review

The strategic core's 30 focused tests passed. The first combined MiniBAR selection passed 67 tests, including old preparation, Operations, per-side economy and security checks. Four independent-review findings were reproduced and corrected: decision-clock drift after alarm polls, anonymous Raid creation before the first strategic intent, unarmed support classification and assistant/build-reach omissions in energy forecasts.

The native cases then exposed a legacy budget-exhaustion crash and bootstrap logging saturation. Both were reproduced with behavioral RED tests and corrected. The final 41-test regression selection passed; these checks overlap earlier selections. The broader pure core library also passed **278 tests**. No full native test suite or higher-layer optimizer was run.

Frozen builds preserve their actual compiled source identities: the first macro build contains 455 source files, and the corrected regression build preserves a separate 455-file closure. The running training bundle still uses its earlier 449-file closure and executable. Live edits were never loaded into that campaign.

## Native results

The original comparison was registered before outcomes: six episodes, at most 9,000 ticks each, four full captures, no retries. Five completed. The disabled control failed at tick 5,481 with `BudgetUnavailable`; that failure remains recorded and charged.

| Case | Observed result |
| --- | --- |
| Normal Economy-first | Bootstrap completed; seven discretionary dispatches matched actual jobs. Initial expansion changed to reinforcement after a reported 70-value defense shortfall, followed by actual Warrior production and release. |
| Normal Military-first | Different initial intent, caps and allocation metadata; actual dispatch times, releases and physical results matched Economy-first. No measured strategic advantage. |
| Energy-stress Economy-first | Bootstrap completed; two extractors and one Warrior dispatched. |
| Energy-stress Military-first | Warrior dispatched 120 ticks, or four seconds, earlier; its physical release still occurred at the same tick 6,938. Composition and spending matched the other assignment. |
| Normal disabled | Original run aborted when lifetime authorization could not cover the next job. Preserved as a failed control. |
| Recovery probe | Bootstrap completed and ten discretionary jobs dispatched. Original bounded decision history filled during bootstrap, leaving recovery selection unknown in that capture. |

The captured metadata changes were real and preserved mission/ownership lifecycle: 62 recorded allocation updates retained mission keys and member sets, and all 47 updates with complete ownership facts retained owner/epoch. New admissions reached actual construction, activation/income and factory release. These are engineering results, not evidence of better strategy.

**Useful Defend+Raid concurrency was not demonstrated.** Every recorded Raid remained empty while combat units were leased to four asset-defense contexts. Independent examination of the full captured assignments confirmed the observation; it is not an analyzer field-name mistake. A context without combat members is not counted as supported concurrency.

The stress case also explains a supply limitation: the next fixed-recipe Rocket costs 120 metal, but its military allowance has only 113.25 free despite 151 total uncommitted authorization. The scheduler cannot offer an affordable alternative or revise the request, so the factory waits. The original acceptance criterion remains missed.

[Detailed matrix](../runs/ach-1226/demo-analysis-final-v1.md), [machine-readable analysis](../runs/ach-1226/analysis-final-v1.json), [original closed-window disposition](../runs/ach-1226/probe/disposition.json).

## Corrected engineering regressions

A separate two-call contract preserved the same disabled and recovery inputs against the corrected executable. Both completed 9,000 ticks with **zero rejected actions**. The disabled host now defers unaffordable jobs without reserving or spending new authorization.

The recovery run now retains post-bootstrap decisions including RecoverEnergy. Its bounded history still eventually truncates, so it is not a complete strategic history. Its jobs, economy, generation, units, temporal metrics, utilization, bootstrap completion and objectives match the preserved earlier recovery on both sides. This separates improved logging from physical policy effects.

Across the two contracts: **eight charged attempts, seven completed episodes and one preserved aborted episode**. No failed attempt was refunded or rerun under its old allowance. No policy was promoted.

[Regression contract](../runs/ach-1226/regression-v2/contract.json), [disabled result](../runs/ach-1226/regression-v2/normal-disabled/outcome.json), [recovery parity](../runs/ach-1226/regression-v2/recovery-military/outcome.json).

## Replay and storage

[Open the normal Economy-first replay](../runs/ach-1226/probe/attempts/normal-economy/out/replay.html). It shows the implemented parent loop; it is not a winning-strategy showcase. All four raw replay JSON captures remain intact. Three duplicate HTML presentations were compacted with source hashes and exact regeneration commands in [the compaction receipts](../runs/ach-1226/probe/presentation-compaction.jsonl). Original results, manifests, inputs and frozen executables remain intact.

## Overnight training

The separate fixed campaign runs at `runs/ach-1225/campaign-v2`, using 24 workers, 128 training cases, 32 development cases and 32 sealed final cases. It trains the existing four-action platoon actor. Engineering, route evidence, rescue, construction and the new macro layer are not silently treated as trained targets.

The mechanism gate passed with nonzero credit, advancing Adam and changed actor parameters. At the 23:43 Pacific check, **21 updates, 3,648 episodes and 20,176,549 native ticks** had committed. The development-selected score was about **610**, versus the initial **546**; final unseen-instance evaluation had not run. This is one campaign on a fixed development panel, not proof of generalization or a production promotion.

Learning is bounded to **04:45 Pacific on November 3**, reserving the last fifteen minutes for final evaluation; all owned work stops by **05:00 Pacific**. The campaign has its own deadline, progress, disk and unchanged-actor limits, and automatic cleanup of orphan publication temporaries. It does not sweep old runs or change pinned artifacts.

[Training preparation and limits](../runs/ach-1225/training-preparation-report.md), [latest root progress check](../runs/ach-1225/latest-root-review.json), [live progress](../runs/ach-1225/campaign-v2/progress.json). Terminal disposition will be in `status.json`; final evaluation, when produced, is `final/summary.json`.

## Next work

- [ACH-1227](../agent-board/completed/ACH-1227-feasible-capability-supply-offers.md): real capability-demand and affordable production alternatives, with explicit costs, uncertainty and delivery boundaries. Do not bypass strategic authority or substitute the wrong role.
- [ACH-1228](../agent-board/completed/ACH-1228-regional-defense-force-budget.md): regional defense and explicit force commitments, including honest Raid deferral or parent-approved changes when all units are tied to separate assets.
- Qualify useful simultaneous objectives and the supply feedback loop before training an upper-layer actor. Keep the existing typed-readiness, blocker, route-application and rescue work separate.

Both follow-ups are posted for Claude. The deterministic upper-layer code is delivered; useful concurrent strategic behavior remains an open qualification gate.


## Commander work continuity: user steering and measured audit

The user reports that other AIs lost time when commanders finished their queue and then waited for new thinking; retaining compatible queued builds or other useful tasks solved that problem. Treat continuous useful work with a short bounded lookahead as a design principle for future asynchronous BAR execution, while preserving exact producer/ownership, footprint, deadline, streamed-resource and priority-stop constraints. Never queue incompatible or unauthorized work merely to hide idle time.

The [read-only current-source/full-capture audit](../runs/ach-board-20261103/queued-lookahead-review/audit.md) distinguishes that future real-time concern from this synchronous MiniBAR Host. Ordinary ready primary handoffs are already completion+1 issue and completion+2 nativeACK (13/16 factory-new and13/14 calibration transitions). Actual first NeedsReposition waits9/14ticks are a small event-wake opportunity; adaptive power offers occur on a90tick boundary, but earlier exact forecast eligibility is unknown. Long post-program idle has explicit no-candidate/reach/cash/trip reasons and calibration stopping rules. Native builder Build has no completion FIFO; multiple emitted Builds would replace its singleton task. Root authorized staged transition-driven reposition wake first; no native benefit or source activation is inferred from this audit.
