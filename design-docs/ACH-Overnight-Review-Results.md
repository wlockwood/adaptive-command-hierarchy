# Overnight checkpoint review and combat funding correction

October 24, 2026. The user authorized checkpoint comparison, costly-raid investigation and preparation, explicitly excluding another training launch. No training campaign was started. Old inputs, models, executable and overnight receipts remain unchanged; no model was promoted and E3 was not opened.

## Checkpoint comparison

The plan was frozen before new outcomes in `runs/ach-1064/comparison-plan.json`. Eight raw actors at updates 0, 8, 16, 32, 48, 64, 80 and 92 were compared on the same previously exposed 12 encounters. Existing initial/final results were reused after verifying policy equivalence and executable identity. Ranking used mission completions first, aggregate lost source value second, and successful Raid completion ticks third. Candidate selection happened before the separate 24-case confirmation outcomes.

| Policy | Selection goals / 12 | Selection lost value | Confirmation goals / 24 | Confirmation lost value |
| --- | ---: | ---: | ---: | ---: |
| Starting actor | 8 | 70,234.17 | 14 | 129,456.00 |
| Update 80 | 8 | 66,556.17 | 17 | 121,878.00 |
| Update 92 | 8 | 74,563.50 | 15 | 151,266.67 |

Update 80 improves the small confirmation sample by three actor-confirmed missions and 5.85% less lost value versus the starting actor. Unit losses are 337 versus 349. Update 92 loses 387. There are zero rejected engine actions; actor/referee completion disagreements are respectively 1, 0 and 2 for the starting actor, update 80 and update 92. Success above requires both referee success and actor completion, so disagreements are not relabeled as wins. Completion-tick sums across different winning cases are not used as a speed comparison.

These results apply to the **legacy energy-starved encounters** described below. They are not funded-combat or production qualification. Update 80 is preserved as an unpromoted research artifact at `models/platoon/procedural-overnight-update80-2026-10-24.json`, with a provenance sidecar.

## What the captures show

Six full initial/final captures cover the large failed Raid, the successful costly Raid and the singleton regression. All six were opened in the browser, played and inspected at event-aligned ticks; 28 tactical-map screenshots and browser receipts record the review. Actual launch counters, health changes and sampled disappearance establish firing and loss evidence; headings do not.

- **Singleton, case 9:** both actors fund only two 400-energy railgun shots. The starting actor destroys the artillery; the final actor instead destroys a Hammer, leaves the artillery alive, later stops within its 710 range and is killed between sampled ticks 3136 and 3138. The starting unit survives at full health. This is a combination of geometry, native automatic target acquisition and scarce ammunition, not proof that a particular PPO estimate caused the behavior.
- **Successful Raid, case 8:** the final force exhausts its shared energy by tick 488 versus 975 initially. Its railguns collectively fire only two shots in either arm. It wins sooner but loses five more units. The reward scores this costly success worse; the explicit time bonus does not finance those casualties.
- **Large Raid, case 4:** 21 Mannis collectively fire one observed shot in either arm. That shot exhausts their shared 1,000-energy bank. The final actor loses an additional Manni and Warrior while preserving cheaper units: three fewer bodies lost still means 1,102 more lost resource value.

The detailed [reward/trace audit](../agent-board/completed/ACH-1065-reward-diagnosis.md) and [encounter/resource audit](../agent-board/completed/ACH-1066-encounter-audit.md) distinguish source facts, measured behavior and hypotheses. Terminal-only credit, decision-sample weighting, high exploration temperature and raw learner drift remain hypotheses; these captures do not identify their causal contributions.

## Resource-capacity defect and correction

The scenarios requested 100,000 starting energy, but the adapter left native base storage at 1,000. MiniBAR correctly clamps a starting bank to capacity. The adapter supplied no scenario capacity field, so these encounters silently ran with a different budget than intended. No energy generators supplied replacement income. This also handicapped opponents; its effect is not a one-sided learner penalty.

`EpisodeConfig.base_storage` is now an optional explicit resource capacity. Omission retains the exact old storage, clamping and serialization behavior. Supplied capacity must be finite and nonnegative. Native initialization uses that capacity before creating the starting resource pools.

The procedural generator is now `ach-procedural-ground-v2-funded`. It sets explicit capacity and the same finite energy bank for both sides. The bank is at least 100,000 and covers the larger side's conservative captured-weapon launch ceiling through the horizon: at most one charged burst shot per mount per native tick, plus two ticks of margin. Projectile fanout is not another resource charge. The qualified 43-definition pool has no shield-regeneration, cloak, upkeep, stockpile or metal-shot costs; extending the pool requires revisiting that budget contract. These deliberately generous banks isolate combat execution and are not modeled economy income or normal BAR starting resources.

Twelve separately planned native calls in `runs/ach-1067/validation-plan.json` tested the correction and legacy controls. Both legacy singleton controls preserve their exact final hashes. With actual funding, all three actors win the singleton Raid with zero losses. The final railgun fires 13 shots and spends 5,200 energy; previously it fired two shots and died. The large Raid becomes a win for all three actors. Conversely, the previously successful case 8 becomes a loss for all three against now-funded defenders. Old win rates therefore cannot be transferred to the corrected setup.

## Reward finding and next campaign

One failed Raid buys 3.45244 points of extra named-target damage credit for 2.27561 points of additional survival loss. That is a proven incentive in ResourceValueV1: partial target-damage weight 20 can outweigh whole-initial-force preservation weight 12. It does not explain the successful costly Raids, which already score worse under the reward. The old reward profile remains frozen; no unreviewed reward redesign was applied.

The [next-campaign review recipe](../examples/bar-procedural-training/next-campaign-review.json) is prepared, with `launch_enabled: false`, no assigned cutoff and a newly generated funded anchor suite. A new campaign should use the corrected runtime and funded generator, start from the original bootstrap with fresh optimizer state, and measure the same funded anchors at declared checkpoints. The three corrected diagnostic cases favor that bootstrap over the legacy-trained candidates on cost/speed, but do not establish general superiority. Do not carry an optimizer checkpoint across the changed native source identity. A bounded pilot and common-case checkpoint comparison should precede another day-scale campaign. The partial-damage contract and credit-estimator experiments remain explicit follow-up decisions, not silently changed settings.

## Verification

The capacity test first failed on the missing API; the generator tests first failed on missing explicit capacity/allowance. Five capacity tests now pass, including actual native five-shot consumption versus one shot under legacy capacity with a labeled synthetic 600-energy weapon. Full workspace: 833 passed, one existing ignored. Strict Clippy, formatting and release build pass. Eight generator, nineteen controller and one CLI Python tests pass. Independent source review found no critical blocker for the qualified pool. Default native controls and all frozen overnight hashes remain preserved.

This review made 150 native calls under the checkpoint/capture plan and 12 under the storage-validation plan. Compact outcomes are retained alongside seven full replays. The main review artifacts occupy about 1.66 GiB, below the declared full-capture ceiling. No training campaign, production promotion, commit or push was performed.

Useful replays:

- [Legacy final singleton](../runs/ach-1064/captures/09-update-092/replay.html)
- [Funded final singleton](../runs/ach-1067/funded-replay-09-update-092/replay.html)
- [Legacy costly successful Raid](../runs/ach-1064/captures/08-update-092/replay.html)
