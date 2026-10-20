# V3 platoon training iteration (historical)

The complete-plan runtime and native trainer are implemented. Platoons demonstrably attack a named asset, defend one, and withdraw with persistent squad assignments. **The predeclared performance gate remains unmet, and the learned model is unpromoted.** This is a synthetic ground-combat vertical slice, not competitive BAR qualification.

## Delivered behavior

The platoon chooses Direct, Screen, Pincer or Regroup as a complete plan. Persistent squads receive distinct roles, anchors, targets and formation requests together. Mission revisions reset plan context; dwell, authority, unknown contacts, expiry and withdrawal constrain selection. The inspector displays the actual recorded plan and stage.

A shared checked network receives 43 legal normalized inputs. Linear and small tanh networks use the same action schema and runtime feature extraction. Scripted controls remain available. Coordinated execution settles near stable waypoints and uses bounded, observation-legal withdrawal detours and post-arrival escape. The original legacy selector remains the default for historical configurations; the curriculum explicitly selects coordinated behavior.

Native diagnosis fixed half-open map destinations, bounded endpoints without relaxing authority, and two MiniBAR routing faults. MiniBAR commit `3d758b07029cb54fdd01a886fe3588d22291ae8a` preserves exact route endpoints in cache identity and omits the implicit source from movement destinations. The [portable patch](../patches/minibar-route-start.patch) also works on the pinned original dependency. Bootstrap verifies it and requires explicit authorization before modifying an existing checkout. Unrelated staged MiniBAR changes were preserved.

## Training and selection

The corrected experiment ran four campaigns: linear and eight-hidden-unit networks, each with optimization seeds 1 and 2. All used 64 generations, population 32, eight persistent workers, six training families, three development families, and the declared seed lists. Assessment and transfer were excluded from optimization and development selection.

Together they evaluated **104,664 episodes and 57,630,000 native ticks**, with zero rejected actions. Each campaign ran about 373–380 episodes/second while two campaigns shared the machine. These are aggregate independent-episode rates; the native 30-tick physics and observation loop were unchanged. The earlier worker-scaling check measured about 91.5 versus 489.1 episodes/second with one versus eight workers and identical optimizer/model results; that benchmark belongs to the earlier execution bundle.

| Network | Seed | Best generation | Development score |
| --- | ---: | ---: | ---: |
| Linear | 1 | 2 | 685.055 |
| Linear | 2 | 1 | 685.068 |
| Hidden 8 | 1 | 7 | 685.357 |
| Hidden 8 | 2 | 0 | 685.025 |

The hidden-8 seed-1 checkpoint was selected by development score before reevaluating either regression suite. The strongest scripted development baseline was Direct at 685.025. The small score difference does not establish a useful learned advantage: development qualified-goal completion remains 4/6. The selected portable weights and metadata are in [models/platoon](../models/platoon/README.md).

The `ach-mission-effect-v2` reward gives 1000 points for a qualified retained goal, with bounded secondary rewards: survival 12, protected-asset health 8, named-RAID target damage 20, and action penalty at most 3. Target damage uses the exact target's actual initial HP and referee destruction evidence, never an actor input. A replacement withdrawal cannot earn RAID progress. Withdrawal still needs at least 75% combat survival; reaching its rally alone is insufficient. Any engine rejection hard-invalidates the candidate.

## Measured outcomes

Both suites have six encounter families and four seeds. The seeds are not independent encounter families. All their outcomes are now exposed; neither suite is sealed.

| Suite | Policy | RAID | DEFEND | WITHDRAW | Total | Combat losses |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Assessment | Legacy | — | — | — | 9/24 | 61 |
| Assessment | Coordinated | 4/8 | 8/8 | 8/8 | 20/24 | 47 |
| Assessment | Selected learned | 4/8 | 8/8 | 8/8 | 20/24 | 36 |
| Transfer | Legacy | — | — | — | 8/24 | 76 |
| Transfer | Coordinated | 8/8 | 8/8 | 0/8 | 16/24 | 66 |
| Transfer | Selected learned | 8/8 | 8/8 | 0/8 | 16/24 | 64 |

Every compared policy issued zero rejected actions. The [machine-readable receipt](qualification/2026-10-20-platoons-v3.json) retains all six scripted controls, the learned candidate, per-case outcomes, source identities, model hash and training summaries. Fewer casualties without more completed goals are insufficient for promotion.

Ordinary selected-model replays show:

- RAID: three squads with fixing/flanking roles, 218 units of centroid advance before tick 150, then commitment and destruction of the ordered factory; four of six combatants survive.
- DEFEND: the ordered factory survives at full health under an advancing attacker; five of six combatants survive.
- WITHDRAW: movement toward the ordered rally followed by bounded escape from pursuers; seven of eight survive through the horizon.
- Failed RAID: the narrow covering-gun encounter retains one of four combatants and damages the factory by 51.6%, but does not destroy it by the deadline. It remains a failure.

Four ordinary exports match their compact comparison summaries at schema `f32` precision and match terminal hashes exactly. The offline browser verified 12 plan/time states, side filtering, and zero script/network errors; a current raid screenshot was inspected. The same selected weights use Pincer for RAID and Direct for DEFEND. Regroup on WITHDRAW is forced lifecycle behavior, not learned goal conditioning.

The two [goal-pair diagnostics](../examples/platoon-curriculum/probes/README.md) freeze identical physical setups, change the opposing mission pairing, and demonstrate different purposeful plans with the same weights. Both learner objectives succeed. Because the opponent's objective also changes, this is not a causal neural ablation or another performance gate.

## Limits and continuation

The original assessment fails the 75%-per-mission gate because narrow RAID remains 4/8. Transfer ambush withdrawals remain 0/8. Bounded focus leases, gun approaches, tank-first timing, longer escape distances and shared escape corridors did not provide a repeatable rescue in the tested probes; unsupported variants were not promoted. These experiments do not prove the encounters mathematically impossible.

The costly development withdrawal retains four of six units on seeds 31 and 43. An intermediate bundle's five-survivor result did not reproduce after correctness changes. The native regression now explicitly records raw Reach success together with failed preservation; the performance threshold was not lowered. Disabling withdrawal navigation on the corrected engine drops assessment coordinated completion from 20/24 to 12/24, all through failed withdrawal preservation, so that component has a measured benefit despite remaining hard cases.

Named-RAID actors can still lack legal proof of destruction when a target disappears from contacts. Their `evidence_unavailable` report is retained separately from authoritative referee success; referee facts are not fed back into the actor. Native obstacle routes also retain an intermediate-waypoint arrival limitation. This milestone qualifies neither arbitrary terrain/movement profiles nor full BAR hosting.

Verification: 276 Rust tests, 16 viewer model tests, formatting, strict workspace Clippy, 497 MiniBAR library tests, and 26 ordinary release evidence/semantics checks. The smoke receipt includes ten correctly failed continuous-HOLD outcomes, not 26 victories. Both original withdrawals and reinforcement delivery checks pass. A standalone strict MiniBAR Clippy run reports existing diagnostics outside the routing patch; it is not claimed clean.

The current plan position is **platoon runtime/training implemented; performance qualification and promotion open**. Next work should address the demonstrated combat/support and ambush-control gaps, legal actor completion evidence, and terrain routing before expanding hierarchy learning. More generations alone are not supported as the next intervention.
