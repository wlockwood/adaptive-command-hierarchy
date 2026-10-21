# Motion and learning continuation

ACH-838 through ACH-845 continue the [formation repair milestone](ACH-Formation-Execution-Results.md) and [training headroom work](ACH-Training-Headroom-Results.md). Persistent spaced stations, natural flank assignments, conservative superior-force exclusions, physical ground arrival and source-backed turret limits are implemented. Shellshocker/armart has a 710-unit weapon range and a physical yaw limit of +/-90 degrees relative to its hull. Actual native launch counters distinguish firing from merely pointing a barrel.

## Current learned candidate

`models/platoon/geometric-headroom-candidate-2026-10-20.json` is an **unpromoted development candidate**, selected at PPO iteration24 from the frozen geometric-flanks campaign. Its SHA-256 is `fa41e63c6059ce75f621e6804f4e63afd346c91d0b61d7933babe0d005259b2a`. Selection used development scores; these results are not an independent generalization test. The existing production/default model remains unchanged.

Six ordinary development cases succeed: two Defend and two formation128 Withdraw runs have zero losses; two ringed-nest Raids lose one and two units. The initial C1 policy loses three on each raid under the same v10 executor. The README demo explicitly chooses the candidate, making this choice reviewable rather than silently replacing a default.

The seed31 replay wins at1327ticks with one scout loss and all six main-force members surviving. All seven units have native launch evidence, totaling185 events. Continuous Chromium playback was captured and inspected, including approach, staging and the late upper/lower assault. Late artillery holds the same position and hull heading from1100 through1327 while firing. There is no sampled physical yaw violation. [Playback review](../agent-board/completed/ACH-845-playback-review.md).

Two close passes remain: the full run has0.867 sampled seconds with multiple unit centers inside one radius37.5 disk, a minimum center separation of69.43, and a maximum disk occupancy of two. Screen staging lasts22 seconds. This is a substantial improvement over the reported persistent pile, not a guarantee of zero AoE exposure or perfectly smooth travel.

The subsequent [exact trace diagnosis](../agent-board/completed/ACH-846-staging-diagnosis.md) explains the Screen interval:101 of102 fully eligible decisions choose Screen. The switch to Direct at858 coincides with mean squad readiness rising from0.625 to0.75. This feature measures units settled at their actually issued stations. Changing only readiness in a model-only counterfactual reverses the preference at both852 and858; logged logits are reproduced within1e-5. This demonstrates learned sensitivity to formation readiness, not proof that an earlier commit would improve the battle. No policy timing clamp is added. The trace preserves actions and referee evidence byte-for-byte; its only summary difference is the extra logged platoon-event count.

## Ground-motion facts and explicit experiments

The adapter now supplies own-unit heading and adjacent-tick realized displacement velocity through a checked own-only sidecar. Unknown motion stays unknown; gaps, rollback, side changes, missing units and ID reuse clear history. Native drive velocity is not mislabeled as actual collision displacement. New catalog facts expose acceleration, braking and movement class; aircraft cannot enter the ground predictor. The43 learned input features are unchanged. [Own-data contract](../agent-board/completed/ACH-841-own-kinematics.md).

An opt-in forecast follows ground acceleration, braking, reverse selection, hull turning and arrival over1.25 seconds. Candidate paths obey authority, map, leash, forward and threat constraints along the predicted curve. It estimates private drive state from observed motion and omits terrain, native pathfinding and collision impulses. A separate station-ordering option tries the same finite lattice from the mover's approach side. Neither adds space, weakens objectives or changes unit statistics.

`travel_prediction: "turn_aware"` and `station_ordering: "approach"` are independent per-bot settings. Defaults remain nominal/stable with v10/v11 identities. Nondefault combinations have separate v14-v19 identities and configuration fingerprints; Historical execution rejects them. A fresh review caught unconditional helper constraints that could have changed default choices; those constraints are now gated with the physical experiment. Eight ordinary cases match frozen v10 **exactly** in summaries, issued actions and every referee frame. The new inspector also verifies an untouched pre-option artifact. [Configuration report](../agent-board/completed/ACH-845-opt-in-motion-config.md), [review](../agent-board/completed/ACH-845-review.md).

Earlier both-side pilots were mixed and confounded by changing opposition behavior. The final16-case matrix changes only side0, keeping side1 nominal/stable, and uses unchanged missions, catalog values and weights:

| Blue controller | Candidate raid31 | Candidate raid43 | Direct raid31/43 |
| --- | --- | --- | --- |
| Qualified defaults | win1327, loss1 | win1435, loss2 | both fail |
| Turn-aware travel | win1315, loss1 | win1279, loss2 | both fail |
| Approach stations | win1267, loss2 | win1273, loss2 | both win, loss4 each |
| Both options | win1291, loss4 | win1279, loss3 | both win, loss4 each |

The combined controller also passes both Defend and both formation128 Withdraw cases with zero losses. Every final matrix run has zero rejected orders and zero completion disagreements. Turn-aware raid31 increases close-spacing exposure to2.967 seconds despite retaining losses and finishing sooner; therefore no spacing or default-promotion claim follows from its speed gain. The earlier side-memory prototypes were rejected after native regressions. [Rejected experiment](../agent-board/completed/ACH-839-detour-side-memory.md), [frozen policy controls](../agent-board/completed/ACH-844-motion-policy-controls.md).

## Training and next work

The4096-iteration arrival/control campaign completed73,782 episodes and122,274,108 native ticks. Two separate8192-iteration frozen campaigns continue: `runs/formation-headroom-ppo-2026-10-20` and `runs/geometric-flanks-headroom-ppo-2026-10-20`. They preserve their original executables, inputs and checkpoints while source work proceeds. Current actors can regress, so evaluation uses the retained development-selected best rather than the last actor.

The [motion input preparer](../examples/bar-motion-experiments/README.md) produces relocatable, hashed train/development inputs with only the chosen learner's settings changed. It preserves opponents, goals and hyperparameters. The fresh8192-iteration campaign `runs/turn-aware-headroom-ppo-2026-10-21` is running from source commit6405694, starting from the candidate with only side0 turn-aware; it must earn any later adoption through retained goals, losses, spacing and held-out comparisons. Old runs are never resumed with changed source or inputs.

Next work remains reducing transient close passes and measuring the cost of staging versus readiness, finding competent choices on the original hard raids, qualifying broader terrain behavior and independent transfer, then promoting only comparative gains. Compact radius24/64 objectives remain separate from the explicitly authored formation128 goals. Higher hierarchy learning and full BAR integration follow lower-level competence, as in the approved plan.

## Verification

All469 workspace tests pass (one preexisting ignored test), all23 viewer model tests pass, and strict workspace Clippy, formatting and release build pass. Reviewed default and experimental paths have analytic motion/guard, own-data legality, serialization, identity and native replay controls. The seven native mechanics layers remain unchanged from their547-test qualification. The [machine receipt](qualification/2026-10-21-motion-learning.json) records exact artifacts, summaries, parity and limits. No full BAR or untouched assessment qualification is claimed.
