# Functional platoon implementation and training results

The platoon vertical slice passes its original functional assessment: **24/24 retained goals, with 8/8 each for RAID, DEFEND and WITHDRAW, and zero engine rejections.** Both the coordinated scripted fallback and the development-selected learned policy pass. The learned policy loses 24 combat units across those cases, versus 35 for coordinated and 32 for fixed Pincer. This qualifies purposeful platoon behavior in the declared synthetic ground-combat slice. The learned model remains **unpromoted**: transfer ambush withdrawals fail, and these exposed families do not establish competitive BAR strength or generalization.

## Delivered behavior

A platoon selects a complete Direct, Screen, Pincer or Regroup plan. Persistent squads receive distinct roles, anchors, targets and formation requests together. Mission revisions reset context; authority, current contacts, dwell, expiry and withdrawal constrain selection. The offline inspector displays the actual recorded plan, stage and squad assignments.

One shared checked network receives 43 legal normalized inputs. Linear and small tanh networks use the same feature/action schema. Squads and units retain their own execution state. Scripted controls remain available; legacy remains the default for historical configurations, while the curriculum explicitly selects coordinated behavior.

Coordinated execution settles near stable waypoints, uses bounded observation-legal withdrawal detours and escape, and routes named raids around intersected short-range covering threats. The last change resolved the narrow assault: the unit selects a legal lateral waypoint outside the covering gun's firing envelope. It uses current identified LOS profiles, excludes the ordered target, preserves proposal authority and enforces map/mission bounds. It adds no focus-fire action or learned executor. [Claude's probe](../agent-board/completed/ACH-508-report.md) and the [production integration report](../agent-board/completed/ACH-509-assault-integration-report.md) distinguish the diagnostic from the integrated path. The original five formation formulas and four plan choices remain intact, apart from endpoint boundary corrections.

MiniBAR dependency commit `3d758b07029cb54fdd01a886fe3588d22291ae8a` fixes route-cache endpoint identity and omits the implicit route source from movement destinations. The [portable patch](../patches/minibar-route-start.patch) works on the pinned original dependency. Bootstrap verifies it; modifying an existing checkout requires the explicit `-ApplyRoutingPatch` switch. Unrelated staged MiniBAR changes were preserved.

## Training and selection

The final v4 experiment ran four fresh campaigns: linear and eight-hidden-unit networks, each with optimization seeds 1 and 2. All used 64 generations, population 32, eight persistent native episode workers, six training families and three development families. Training seeds were 7/19; development seeds were 31/43. Assessment and transfer were excluded from optimization and development selection.

Together these campaigns evaluated **104,664 episodes and 57,630,000 native ticks**, with zero rejected actions. Each ran about 354–371 episodes/second while two campaigns shared the machine. These rates aggregate independent episodes; the 30-tick physics and observation loop were unchanged. An earlier worker-scaling check measured about 91.5 versus 489.1 episodes/second with one versus eight workers and identical optimizer/model results; that benchmark belongs to an earlier execution bundle.

| Network | Optimization seed | Best generation | Development score |
| --- | ---: | ---: | ---: |
| Linear | 1 | 3 | 685.025 |
| Linear | 2 | 1 | 685.301 |
| Hidden 8 | 1 | 53 | 685.566 |
| Hidden 8 | 2 | 5 | 684.958 |

The hidden-8 seed-1 checkpoint was selected by development score before either suite was reevaluated. The strongest scripted development control was Coordinated at 684.947. Development qualified completion remains 4/6: both costly withdrawals reach the rally but retain only four of six combatants, below the unchanged 75% preservation threshold. The small fitness advantage alone does not justify promotion. Portable weights, provenance and a runnable command are in [models/platoon](../models/platoon/README.md).

The `ach-mission-effect-v2` reward gives 1000 points for a qualified retained goal, with bounded secondary rewards: survival 12, protected-asset health 8, named-RAID target damage 20, and action penalty at most 3. Target damage uses the exact target's actual initial HP and referee destruction evidence; it is never an actor input. A replacement withdrawal cannot earn RAID progress. Any engine rejection hard-invalidates the candidate. Full optimizer/random-state checkpoints resume exactly and reject changed source/input identities. Training avoids per-episode full trace export.

## Measured outcomes

Each suite has six encounter families and four seeds, with two families per mission. Repeated seeds do not add independent encounter families. All outcomes are exposed regression evidence; neither suite is sealed. No forces, objectives, deadlines, authority bounds or gate thresholds were relaxed after failures.

| Suite | Policy | Qualified goals | Combat losses | Per-mission gate |
| --- | --- | ---: | ---: | --- |
| Assessment | Legacy | 9/24 | 61 | Fail |
| Assessment | Coordinated | 24/24 | 35 | Pass |
| Assessment | Direct | 20/24 | 26 | Fail |
| Assessment | Screen | 17/24 | 48 | Fail |
| Assessment | Pincer | 24/24 | 32 | Pass |
| Assessment | Regroup | 16/24 | 30 | Fail |
| Assessment | Selected learned | **24/24** | **24** | **Pass** |
| Transfer | Legacy | 8/24 | 76 | Fail |
| Transfer | Coordinated | 16/24 | 50 | Fail |
| Transfer | Direct | 16/24 | 53 | Fail |
| Transfer | Screen | 8/24 | 57 | Fail |
| Transfer | Pincer | 16/24 | 46 | Fail |
| Transfer | Regroup | 8/24 | 44 | Fail |
| Transfer | Selected learned | 16/24 | 48 | Fail |

Assessment learned completion is RAID 8/8, DEFEND 8/8, WITHDRAW 8/8. Transfer learned completion is RAID 8/8, DEFEND 8/8, WITHDRAW 0/8. Every compared policy has zero rejected actions. The [machine-readable receipt](qualification/2026-10-20-functional-platoons.json) retains all policies, per-case outcomes, source identities, model SHA-256, campaign summaries and verification. Fixed Pincer has fewer transfer casualties than the learned candidate; useful comparative generalization remains open.

## Replays and verification

Final selected-model ordinary exports use seed 53:

- `runs/platoon-v4-raid/replay.html`: three fixing/flanking squads advance approximately 213 world units toward the target before tick 150, commit, and destroy the factory; five of six combatants survive.
- `runs/platoon-v4-defend/replay.html`: the named factory survives at full health against an advancing attacker; five of six combatants survive.
- `runs/platoon-v4-withdraw/replay.html`: rally-directed withdrawal and bounded escape preserve seven of eight combatants.
- `runs/platoon-v4-narrow-raid/replay.html`: the previously failed covered approach destroys its ordered target; three of four combatants survive.
- `runs/platoon-v4-failed-withdraw/replay.html`: an ambush withdrawal loses all four units and remains a failure.

These five exports match their compact summaries at schema `f32` precision and have identical terminal hashes. The offline browser verified 12 actual plan/time states, side filtering and zero script/network errors; a current screenshot was visually inspected. The same selected weights choose Pincer for the raid and Direct for the initial defense. Forced Regroup on withdrawal is lifecycle behavior, not evidence of learned goal conditioning. The two [goal-pair diagnostics](../examples/platoon-curriculum/probes/README.md) also complete both learner objectives from identical physical states. Their opponent objective changes too, so they are not a causal neural ablation or another gate.

Verification: **282 Rust workspace tests**, 16 viewer model tests, formatting, strict workspace Clippy, 497 MiniBAR library tests, and 26 ordinary release evidence/semantics checks. The smoke receipt includes ten correctly failed continuous-HOLD outcomes; 26 passing checks do not mean 26 victories. Original withdrawals and reinforcement delivery pass. Representative DEFEND, WITHDRAW and Legacy executions retain byte-identical actions, summaries and referee hashes across the v3-to-v4 assault change. Six native training/development raid controls destroy their targets with zero rejected actions; 459 actual navigation waypoints were checked against map and mission bounds. Standalone MiniBAR strict Clippy has existing diagnostics outside the routing patch and is not claimed clean.

## Limits and plan position

The original functional gate is achieved; the runtime, native trainer, portable experimental model and replay evidence complete this platoon milestone. [Historical v3 results](ACH-Platoon-v3-Results.md) and their receipt remain separate: that earlier executor/model failed the narrow raid. Further generations are not a demonstrated remedy for remaining ambush failures. Bounded focus, alternate gun approaches, tank-first timing and expanded withdrawal corridors did not provide a repeatable rescue in recorded probes.

Named-RAID actors may lack legal proof of destruction when a target disappears from contacts. Their `evidence_unavailable` report remains separate from authoritative referee success; hidden referee facts are not fed to the actor. Native obstacle routes retain an intermediate-waypoint arrival limitation. Arbitrary terrain/movement profiles and full BAR hosting remain unqualified.

Next work is ambush withdrawal, explicit legal destruction-confirmation semantics, and terrain routing/generalization before model promotion or broader hierarchy learning. Squad-selector learning and learned Operations/Strategy remain separate unfinished plan items.
