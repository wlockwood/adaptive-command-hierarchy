# Board review and implementation progress, November 3

This records the V11 handoff. The subsequent
[builder-continuity and factory-clearance report](ACH-Builder-Continuity-2026-11-03.md)
contains the newer source, native comparisons, runnable examples and remaining
Raid-blocker work. Its final verification is 1,322 Core tests plus 44 focused
host/config checks and workspace compilation.

This pass reviewed all 26 starting tickets individually, integrated and corrected
delivered work, and archived 19 completed deliveries. Seven operational or
qualification parents remain open. A separate concurrent effort has since added
ACH-1229, an outpost assessment. Source validation, a bounded MiniBAR
demonstration, tactical benefit and training readiness are distinct conclusions.

## Demonstrated changes

- **Scripted upper-layer opening:** capability-based production now retains a
  known stationary target's identity after LOS loss. In the stressed opening,
  actual new Armrock/Pawn production reaches the Raid, completes native resets,
  moves and fires. At tick 7350, distinct current Defend/Raid units simultaneously move
  toward accepted mission orders with exact ownership. The bounded scripted
  milestone is accepted; no learned strategic policy is claimed.
- **Honest cost of that behavior:** an extra 174 metal / 1900 energy, additional unit
  losses and a lost defended extractor. The Raid goal still fails. This is a
  functioning control boundary, not tactical superiority.
- **Factory release:** the diagnosed Pawn releases/activates at tick 7358; the old
  build leaves it stuck through tick 9000. The accepted Armrock movement, exact
  reset/command ACKs, actual clearance and native release chain are audited.
- **Terrain:** the first-distinct route designation is corrected. Twenty new
  calls pass transport/designation checks and determinism twins; no contextual
  Shortest/Safer outcome headroom appears. An opt-in deterministic station
  fallback now uses the existing real producer/allocator when default terrain
  is inadmissible. That station slice has source checks, not native benefit.
- **Rescue prerequisites:** atomic opening-context preparation fixes four
  partial-state leaks. Original cohort/prices/caps stay sealed; additional
  owned-support and named-split planning primitives are reviewed. Actual
  automatic refuge policy and survivor Release remain unsupported.
- **Commander task continuity:** ordinary successor builds already issue
  next-tick. A measured first-reposition poll wait now wakes on status change.
  An isolated V10/V11 pair advances actual motion/work and two generator
  completions by 14 ticks (about 0.47 seconds), with zero rejections/losses. Extra
  energy is overflow, final usable resources and aggregate idle time unchanged.
  MiniBAR Build replaces one task; it is not a FIFO. Bounded host lookahead and
  future safe BAR queue mapping remain the standing design.

  The opening requirement is continuous useful task supply: prepare a feasible
  successor while the current task runs, then dispatch on completion, failure or
  cancellation. Recheck ownership, placement and resource conditions before
  dispatch. Distinguish avoidable planner delay from travel, resource shortage
  and deliberate waiting; a queue alone does not establish productive work.

## What training and experiments taught us

The frozen platoon campaign completed 100 updates, 16,288 learning episodes and
89,591,141 native ticks, followed by 64 valid paired final evaluations. The selected
actor is iteration 7. Held-out successes rose from 17/32 to 18/32; losses fell from 257 to 245.
Raid successes rose from 1/16 to 2/16; Defend remained 16/16. Nearly all score gain comes
from one extra Raid success, and most later updates did not improve selection.
No model was promoted.

More training of the same four-action platoon policy cannot repair missing
upper-layer production/ownership/mission interfaces. The next learning target
needs useful resource-valued strategic alternatives, rather than another long
fixed-panel run or a two-route selector with zero observed contextual headroom.

The pressure evaluator now recognizes credible conditional approach before
cancellation while retaining unknown current fire/causal attribution. Its
control/treatment have identical physical and economic outcomes: cancel at 85.3%
and lose the builder later. Original strict unfinished-project-fire evidence
remains unmet. The loss model's tie and current-disc escape estimate warrant
review; neither an alternative success nor a positive teacher label is proven.

## Verification and remaining work

Current source passes 1,316 Core tests, 84 focused MiniBAR checks and workspace-wide
all-target compilation. The V11 freeze binds ACH 6f989dbf2c14645e and
MiniBAR 30ce3010c5e17d46; Core is byte-identical to the fully tested V10. Two
concurrent Codex trees' changes were preserved and independently reviewed after
a transient source/test replacement race. Shared Cargo ownership is explicit.

Remaining parents cover actual survivor transactions/priced rescue, automatic
refuge host policy, unified terrain/refusal/staging, combat reserve-delivery
qualification, strict pressure/decision improvement and route-learning readiness.
Strategic quality and completion-driven economy/utility refill continue under
ACH-1217. They are not marked complete by a source-only prerequisite.

## Review artifacts

- [Runnable opening examples](../examples/bar-opening/strategic-supply-v1/README.md)
- [Latest stressed opening replay](../runs/ach-board-20261103/supply-identity-v8/stress/result/replay.html)
- [Native concurrent-opening audit](../runs/ach-board-20261103/supply-identity-v8-independent-native-review.md)
- [Factory repair audit](../runs/ach-board-20261103/growth-v5-factory-v6-independent-review.md)
- [Queue wake audit](../runs/ach-board-20261103/queue-wake-pair-v1-independent-review.md)
- [Training final audit](../runs/ach-board-20261103/campaign-final-review.json)
- [Pressure comparison](../runs/ach-board-20261103/pressure-v5-independent-review.md)
- [Route pilot](../runs/ach-board-20261103/route-arm-table-pilot-v2-results.md)
- [Current source validation](../runs/ach-board-20261103/v11-source-validation.json)
- [Parallel source coordination](../agent-board/ACH-1217-parallel-root-coordination.md)

About 1.7 GB of duplicate, regenerable HTML from this pass was compacted while raw
evidence, selected presentations, frozen inputs and model records were retained.
No new extended training campaign or model promotion was started.
