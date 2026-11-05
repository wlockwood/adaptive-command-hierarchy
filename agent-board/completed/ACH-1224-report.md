# ACH-1224 report: a prospective pressure-availability contract that does not erase the pressure a correct response removes

Status: delivered for review. New files only: [tools/pressure_availability.py](../../tools/pressure_availability.py), [tools/test_pressure_availability.py](../../tools/test_pressure_availability.py), [runs/ach-1224/contract-v1.json](../../runs/ach-1224/contract-v1.json), [runs/ach-1224/extract_final_v3_episode.py](../../runs/ach-1224/extract_final_v3_episode.py) and its outputs `final-v3-episode.json` and `final-v3-availability.json`. No World, preview, Cargo, native call, optimizer, training, source edit, old input/result edit or budget. The closed final window, the strict consumer, its `not_created` verdict and the retired treatment are unchanged. Nothing here relabels a case or claims a benefit.

## 1. The captured timeline, independently checked
Read-only from the immutable final-v3 risk-off `result.json` and `replay.json` (sha256 pins are in `final-v3-episode.json`). Every time in the task statement reproduces, and the geometry adds two corrections.

| Fact | Tick / value | Source |
|---|---|---|
| Frame 4294967315 placed, progressing | 2680 | construction `placed` event; replay frame appears |
| Blue first sees Pawn (LOS, identified, error 0) | 3245 | Blue contact list |
| Pawn within weapon range 180 + registered margin 32 of the SITE | **3250** | replay positions: site (1920,768), distance 211.9 |
| Quartermaster abort decision / native `canceled`, frame removed | 3255 / **3256** | `economic_decisions`; construction event; frame absent from 3256 |
| Pawn within raw range 180 of the (already removed) SITE | **3262**, six ticks after removal | replay |
| First Pawn shot | **3349** | `shots_fired` increment; Pawn then 178.4 from the builder |
| Pawn within raw range 180 of the BUILDER | **3348** | replay |
| First builder HP loss, attacker field | 3364, `attacker: null` | construction trace |
| Builder destroyed | 3698 | replay |

Corrections to the working picture. (a) The abort envelope covered the **unfinished frame's site**, not the builder: the builder stood 161.6 from the site, 347.6 from the Pawn at cancellation. (b) The Pawn was never within range of the *frame* while it existed; it reached the site's range six ticks after removal. So the strict gate did not miss a hit the frame suffered, and the retained fact is "predicted reach, then removal", not "shot at". After 3256 no shot can be a hit on the frame, and the first shot was at the builder it reached later. Pawn approach orders (mission 3) were already converging on the site area from tick 3195, 60 ticks before the cancel, so the approach was commanded before the response; whether Red's orders were themselves caused by seeing the frame is unknown, and the contract keeps `response_independence: unknown`.

Native attribution is absent: **0 of 855** damage rows carry an attacker, and **0 of 694** recorded decisions carry an order acknowledgement. The 3330 retreat intent therefore stays "issued, unconfirmed".

## 2. Why the strict gate censors, and what stays untouched
The strict criterion ends the exposure window at the frame's own terminal. A correct early cancellation therefore ends the window before the first shot and the verdict is `not_created`, as registered. That is a property of the gate, not a finding about the enemy. The conservative baseline can terminate every qualifying window before a hit; one run does not prove all future controls would. The gate is kept; the new contract is separate and answers a different question.

## 3. The contract
`analyze(episode, contract)` returns five separate axes and refuses to merge them.

| Axis | Statuses | Rule that keeps it honest |
|---|---|---|
| availability | `credible_and_reached`, `credible_not_reached`, `credible_reach_unobservable`, `uncertain`, `none`, `unobservable` | credible needs an **actor-visible** contact that is fresh, accepted-visibility, identified, within the declared error bound, with a known armed profile, whose range + declared margin + error covers the frame (only while it is unfinished) or the living builder. Referee positions give physical reach only and never make a threat credible. Stale, radar, anonymous, large-error or unarmed-unknown contacts are `uncertain`. Reach is typed: `frame_reached_while_unfinished`, `site_reached_after_removal_only`, `builder_only`. |
| fire | `none`, `recorded_fire_target_unknown`, `recorded_fire_at_target`, `unobservable` | a launch is fire, never a hit; ordered against the response (`before`, `after`, `same_tick_unordered`). |
| harm | per frame and builder: `none`, `attributed_hit`, `hp_loss_unattributed`, `unobservable` | `attributed_hit` needs an attacker that is a declared threat; null attacker is never credited; frame damage after its terminal tick is an invalid record. |
| response | none / confirmed / unconfirmed, kind, exact recorded reason, `threat_related` by exact match to the contract's reason codes, lead after first legal envelope | a native terminal event or accepted command with an ack confirms; a selected waypoint or issued command does not. |
| outcomes | safe builder, target completion, cancellation cost, time value | four fields, never combined into a score. |

Contract values (`contract-v1.json`) are existing registered or source numbers, not derived from final-v3: margin 32 (ACH-1133 criteria), position error 64 (the positioner's own contact-error bound), contact age 30 ticks (one second, the strict consumer's default window), line-of-sight only, identity required. `registered_before_observation` must be true, every key is mandatory, unknown keys are refused, and every report echoes the contract sha256, so a changed threshold is visible.

Verdicts name availability and ordering only: `pressure_available_harm_before_response`, `_unanswered`, `_response_before_harm`, `_response_preceded_legal_envelope`, `_response_not_threat_related`, `pressure_uncertain`, `pressure_unobservable`, `no_credible_pressure` (with `_response_unsupported` and `_response_unrelated`), `invalid_record`. Every report lists what it does not claim: the outcome of an uncanceled project, causation of post-response damage, the target of recorded fire, a shooter for unattributed loss, native application of an unconfirmed response, and any benefit.

## 4. Required comparisons, as synthetic cases (all in the test file)
| Case | Result under the contract |
|---|---|
| Cancellation before a shot (final-v3 shape) | `pressure_available_response_before_harm`; reach of the site only after removal; later fire and unattributed builder HP loss reported as after-response, not credited to the frame |
| Successful evasive withdrawal, no damage | credible, no fire, no harm, frame completes: `response_before_harm`, no benefit claimed |
| Spurious proximity, unarmed scout | `no_credible_pressure` |
| Stale, radar-only, anonymous, large-error contact | `pressure_uncertain` for each, with the response listed beside it; a cancel with no contact evidence at all is `no_credible_pressure_response_unsupported` |
| Cancellation for a non-pressure reason | `no_credible_pressure_response_unrelated`; with real pressure present, `pressure_available_response_not_threat_related` |
| Real hit before cancel | `pressure_available_harm_before_response`, attributed |
| Adversarial: launch read as hit; hit on removed frame; ack inferred from waypoint; referee knowledge as credibility; missing channel read as none; null attacker credited; negative lead called supported | all refused or kept separate (34 tests) |

## 5. Applying it to final-v3 (read-only, for illustration)
Under `contract-v1.json`, fixed before the extraction was run: `pressure_available_response_before_harm`; availability `credible_and_reached`, first legal envelope 3250 (covers the frame), reach `site_reached_after_removal_only` at 3262, builder reach 3348; confirmed cancel at 3256 (6 ticks after the envelope); fire first recorded 3349, after the response, target unknown; frame harm `none`; builder HP loss from 3364 `hp_loss_unattributed`, after the response; abandoned 42.67 metal and 426.67 energy over 576 ticks; builder lost at 3698. This is an availability finding about the control arm, not permission to relabel it, and not evidence the frame would have been hit.

**Sensitivity, stated because it matters.** With the registered margin 32 the response follows the first legal envelope by 6 ticks. With margin 16 or 0 the first legal envelope is the builder reach at 3333 or 3348, so the cancel (3256) PRECEDES it (lead −77 or −92) and the verdict becomes `pressure_available_response_preceded_legal_envelope` only for the response ordering, while availability is unchanged. The margin is therefore load-bearing for judging the response, not for availability. It was fixed from the earlier registration, not chosen to make this case read well; changing it needs a new contract with its own hash. Contact age and radar acceptance do not move the result here.

## 6. Does it need new passive instrumentation? Yes, two items
1. **Shooter and target attribution.** Without it the contract can never return `attributed_hit` or `recorded_fire_at_target` on native data; every real hit stays `hp_loss_unattributed`. Needed: a passive engine event per weapon launch and per damage application carrying shooter id, target id, weapon index and tick. It must be an output of the run, never a controller input.
2. **Native order-application receipts** for movement and combat orders (the tick a command became the unit's active order, and whether it was accepted). Construction cancellation already has a native event; movement has none (0 acks in 694 decisions), so a withdrawal's timing stays unconfirmed.
Not needed and not wanted: any referee fact reaching an actor. A third optional item is the opponent's target intent, only to resolve `response_independence`; not required for availability.

## 7. Proposed fresh finite comparison (for root to register or reject; no budget claimed)
One scenario family, one frozen contract, written before any run. Arms: **calibration** (no opponent; reuse the corrected-engine calibration structure and require zero combat damage); **exposure probe** (same scenario with defensive cancel and retreat disabled by a declared scenario flag for a declared window ending at the calibrated completion tick, no actor information changed); **risk-off**; **risk-on**.
- Order and stop rules: (1) calibration passes its existing gates; (2) probe on seed A, and if availability is not `credible_and_reached` with `frame_reached_while_unfinished` before the calibrated completion, STOP and retire the family; (3) risk-off and risk-on on seed A; (4) repeat probe, risk-off, risk-on on seed B only if step 2 passed. Maximum seven native calls including calibration; no retries, no force or timing tuning after any observation.
- Reporting: the five axes per arm, separately; paired differences are descriptive at n=2, with no statistics and no benefit claim. If the probe shows no availability, benefit is unavailable and that stays the finding. A cancellation cost, time and resource value are reported next to completion and builder safety, never netted.
- Precondition: instrumentation item 1 delivered and source-reviewed first; without it only unattributed harm is possible and the probe cannot distinguish enemy fire from other loss.

## 8. Verification, and what it is
- 34 synthetic tests, all pass (`python -I tools/test_pressure_availability.py`, pure dictionaries). **27 mutants of the module were run; all 27 are killed.** Four survivors from the first pass (referee contacts leaking into the uncertain list, unarmed contact inside the envelope, position error ignored, cost shown for a non-canceled frame) each got a test; the sensitivity check above added the preceded-envelope verdict, a destroyed-builder rule and a rule that the site is threatened only while the frame is unfinished, each with a test and mutant.
- Module sha256 `28513bf2535ae8b45b4c507f73d36fb94c65609a66b259da58c8e38322c8403f`, tests `0664605a16516a1e10ec36f0f2490757fc5a1f428d6ed7afcf38a70ced568b09`, contract `bbd74a4e032a6784ab07085f963afbd5f6efcca255c65c865d224a7a421e1644`, worked-example report `83f7d6a17ced4fd6efeb5e9f767b50aa5bb0bdd5543845556b9ba7d9551c0d41`.
- Not executed: any simulator, preview, Cargo, native call, or the existing strict-consumer tests (untouched).

## Limits
The module judges a normalized episode; building one from a run is a separate, run-specific extraction (the final-v3 one is included and was checked against the independent replay numbers above). `physical_reach` uses per-tick referee positions and the weapon range from the replay; range is treated as an actor-legal public profile fact, which is true for the table but was not re-derived here. Reach is geometric within weapon range; it ignores line of fire, heading and reload. Any target-intent claim stays unknown.
