# Builder task continuity and factory release

The commander should have feasible useful work ready before finishing its
current task. The host DAG already holds future builds and ordinary successors
dispatch next tick. MiniBAR's construction API replaces a singleton task, so
sending several future Build commands would not create a safe native queue.

## Implemented completion-driven selection

`builder_scheduling.event_driven_refill: true` opts into immediate reconsideration
of economic construction, incremental extractors and builder utility. Existing
periodic retries remain. False is omitted from serialized scheduling settings,
preserving old defaults and prepared plans.

The wake observes validated bridge completion plus activation, cancellation,
rejection or loss, and current builder availability after lease, factory-exit
and retreat restrictions clear. Accepted receipts, ordinary work progress and
income do not repeatedly wake it. Primary construction is attempted before
utility; a freshly validated continuing approach remains reserved even on ticks
where its movement command does not need reissuing.

Current source capability, owner/epoch, route, placement, safety, quota,
authorization and streaming-resource checks stay in the existing selectors and
admission path. No extra budget or speculative native Build is created. The
bounded learned investment policy cannot yet combine with this mode because
its additional decision opportunities need a separate training contract.

Fifteen new refill regressions include real Host/StrategyController/adapter
execution. Initial failing tests and the independent review finding are kept.
The reviewer identified a cross-tick utility override; its two-tick regression
failed before the fresh primary-approach reservation fixed it. All 28 host
checks and 16 configuration checks then passed, as did workspace compilation.

## First native comparison: mixed, not promoted

Four new 9000-tick development episodes compared periodic and event scheduling
in the existing normal and resource-stressed strategic openings. Both sides
used the declared mode. Physical inputs and prepared job lists matched within
each pair. All calls completed with zero native command rejections; their
contract is closed with no retries or optimizer updates.

| Side 0 measure | Normal: event minus periodic | Resource stress: event minus periodic |
| --- | ---: | ---: |
| Metal generated | -677.27 | +109.47 |
| Energy generated | -1171.62 | 0 |
| Recorded idle-builder seconds | +232.77 | -39.67 |
| Completed jobs, including products later lost | 10 versus 20 | 20 versus 18 |

No casualties occurred in either event-mode episode, but the normal force was
largely idle behind a stalled bootstrap. That is not evidence of better combat
decisions. Objective populations also change when expansion and production
change, so raw success counts are not comparable matched-goal win rates. Raid
goals still fail in the stressed pair.

## Mechanical issue exposed by the normal case

The event-mode constructor assists production slightly earlier. The Armwar
releases at tick 2558 instead of 2561, then remains in its factory's release
lane. The next Pawn reaches full work at tick 2777 but is still unreleased at
9000. The real blocker is Armwar 4294967314 at (943,736), touching the Pawn
4294967318 at (917,736), under owner 1029/epoch 2 and Defend mission 1/revision 1.

The recorded reason is `inside_final_leash`: the Armwar is already inside the
extractor's 256-unit final station leash. No route query is attempted. That
condition confuses being near the defended asset with occupying a safe parking
station. The frozen release trace has 209 full-work/unreleased rows through the
horizon. The mandatory prepared prefix never completes, so the strategic parent
never admits further economic work. More planner wakeups cannot repair this.

[ACH-1230](../agent-board/completed/ACH-1230-local-factory-lane-clearance.md) tracks a bounded
correction: let local lane occupants use the existing guarded clearance route,
while preserving quiet local stations, the final leash, parent constraints and
all current route/body/threat/ownership checks. Multi-leg local clearance must
continue to reprove current facts after the first lane-exit waypoint.

## Evidence

- [Implementation plan](../docs/superpowers/plans/2026-11-03-builder-refill.md)
- [Paired raw outcome audit](../runs/ach-refill-20261103/results-review.json)
- [Exact normal-case blockage](../runs/ach-refill-20261103/normal-factory-jam.json)
- [Initial independent review](../runs/ach-refill-20261103/independent-source-review.md)
- [Reviewed approach fix](../runs/ach-refill-20261103/independent-source-review-followup.md)
- [Local lane review](../runs/ach-refill-20261103/independent-local-lane-review.md)
- [Frozen refill build](../runs/ach-refill-20261103/build-receipt-v1.json)

This is engineering development evidence from two exposed contexts, not a
held-out training result, tactical superiority claim or production promotion.

## Final guarded-clearance qualification

The local clearance and numerical contact corrections are now integrated and
qualified on separately frozen source. A local lane occupant retains guarded
multi-leg movement even after first entering a quiet area; each new update
reproves geometry and authority. Missing geometry cancels rather than reusing
an old proof or an unchecked chord.

Native f32 collision resolution can leave friendly mobile bodies a few ULPs
inside tangency. The new recovery permits only the first edge from the exact
current origin, only for an initial penetration of at most 0.001 world unit.
That edge must never move deeper and must end fully clear. Every later edge
remains strict. Static footprints, enemy contacts, terrain and current mission
constraints are unchanged; inactive mobile products are included as own bodies.

The final V3 normal and stressed openings both reach tick 9000 with the
strategic bootstrap complete, zero native rejections and no fully built factory
product still unreleased. Ordinary unfinished work remains horizon-censored.
Within the normal run, a recorded tiny-contact escape joins an owned planned
route and issued proposal at 2580, native ACK at 2581 and real movement by 2586.
The same factory's Pawn releases, completes and activates at 2785. This is more
than an issued Move, but does not isolate that escape as the sole release cause.

The final comparison is V3 event mode against frozen V2 event mode, not a new
V3 event-versus-periodic comparison. Normal metal generation is unchanged;
recorded idle rises 1.57 seconds. Stress metal generation falls 106.93 while
final active combat resource value rises 274.67 (metal plus energy/60), with
three additional released side-0 factory products. Stress idle rises 20.6
seconds and stalled build-power time rises 348.6 seconds. The earlier +109-metal
result is intermediate evidence and must not be described as the final gain.
Raid objectives still fail. This exposes a production/allocation tradeoff for
future strategic learning; it is not a tactical or model promotion.

A separate stressed side-1 product still waits 1500 ticks at full work before
release: its blocker is a Raid unit outside quiet Defend authority. That
remaining owner-coordination case is assigned to Claude as
[ACH-1232](../agent-board/completed/ACH-1232-raid-factory-release-waits.md).
The local-ingress phase can also retain extra conservative route queries after
ordinary station settling; this nonblocking optimization remains deferred.

Current validation: **1,322 Core tests, 28 host tests, 16 configuration tests,
workspace/all-target compilation**. Frozen ACH identity is `24b4a232d8461502`;
MiniBAR remains `30ce3010c5e17d46`. Three closed windows charged 4 + 4 + 2 calls,
all completed with zero native rejection; no retry, optimizer or promotion.

- [Final raw outcome and verification audit](../runs/ach-refill-20261103/results-final-review.json)
- [Independent native review](../runs/ach-refill-20261103/independent-native-final-review.md)
- [Numerical source review](../runs/ach-refill-20261103/independent-numeric-contact-review-followup.md)
- [Runnable opt-in examples](../examples/bar-opening/continuous-builders/README.md)
- [Final normal replay](../runs/ach-refill-20261103/comparison-v3/normal-event/result/replay.html)
- [Final stressed replay](../runs/ach-refill-20261103/comparison-v3/resource-stress-event/result/replay.html)

## Commander queue handoff audit

The final normal V3 event capture dispatches the solar on tick181, exactly when its preceding mex activates; the next six commander successors also dispatch on activation. These are ordinary host-queued jobs, with no wait for a periodic economy poll. After the last authored wind activates at1776, however, the next economic build dispatches at3240 (48.8s later). Parent bootstrap gating overlaps this gap, with no-candidate/over-budget utility diagnostics. This does not establish that every tick was avoidable or that an alternative was safe and affordable. [ACH-1234](../agent-board/completed/ACH-1234-bootstrap-builder-lookahead.md) asks Claude to analyze useful lookahead during factory bootstrap; [audited chronology](../runs/ach-side-learning-20261103/commander-handoff-audit.json) preserves the exact raw-result hash.
