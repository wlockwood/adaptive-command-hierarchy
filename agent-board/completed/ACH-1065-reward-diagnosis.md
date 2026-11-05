# ACH-1065 reward and PPO diagnosis

Status: read-only source/artifact audit, 2026-10-24. No training, native execution, Cargo, source changes, or promotion. This note owns only this document. Intermediate policy comparisons and replay inspection belong to the root agent; the numerical evidence here uses the existing 12-case initial/final review.

## What the existing comparison establishes

Evidence: `runs/procedural-overnight-2026-10-23-review/comparison-plan.json`, `comparison-summary.json`, and `paired-results.json`. All 12 generated cases were included with matched scenario, seed and opponent. The review records matching training build fingerprints, initial policy SHA256 `effea787a923bc9ab4a5b1ab397703fc2be1f34fa07468edc02af842ba88fbb4`, and final SHA256 `0c420a390965256d5ccdabfbbddc6962c15946752df6a6919b7f4ce517117b65`. This is a small diagnostic sample, not a promotion qualification or population estimate.

Both actors complete 8/12 missions: 3/7 Raids and 5/5 Defends. Controlled-side losses rise from 190 to 193 units and from 70,234.166667 to 74,563.5 weighted value, an increase of 4,329.333333 (6.16%). Mean per-case retained fraction falls from 0.726089 to 0.617212. These fraction means weight cases equally; they are not the retained fraction of the pooled army. There are zero engine rejections and zero completion disagreements in both arms.

The three already-successful Raids all finish earlier, measured by referee success tick: case 0, 980→868; case 8, 4022→3106; case 11, 4161→3910. Faster completion alone does not establish improvement under the configured reward.

## Proven reward arithmetic

Source: `crates/ach-train/src/reward.rs` (`goal_qualified_for`, `score_components`) and `crates/ach-train/src/lib.rs` (`raid_progress_reward`). The frozen batch-0 report records the same resource reward contract.

Let `I`, `L`, `S` be initial, lost and surviving combat value, each `metal + energy/60`; `m` is the minimum initial combat unit value. Define `C=min(S,max(I-L,0))` and `B=3m/I`.

`score = 1000*qualified_goal + 12*C/I - 12*max(L-I,0)/I + 8*protected_health + 20*retained_named_raid_damage + time_bonus - action_penalty`.

Qualification requires matching requested mission, referee success, `actor_completed`, and Completed actor status. Withdraw additionally needs `C/I >= .75`. A Raid receives partial named-target damage credit even when the requested mission fails, provided the final retained mission is still Raid. This is target health progress, not measured damage to the enemy army, kill value, neutralization efficiency, scouting information, or HP damage to our force. All currently Combat-classified units, including unarmed recon units, enter resource accounting; this does not identify historical scout jobs.

The maximum successful Raid/Withdraw time bonus is `B`, and action penalty is at most `B/4`. Combined timing/action advantage is therefore at most `3.75m/I`, below one initial minimum-cost casualty's `12m/I`. With `m=0`, both are zero. This bound holds with other components fixed, not across mission-success changes, target-damage changes, different scenarios, or arbitrary reinforcement costs below the initial minimum.

Three quantitative implications:

1. One percentage point of initial force value lost costs 0.12 score; one percentage point of named-target damage gains 0.20. A failed Raid can rationally spend up to 1.6667 percentage points of its initial army's value for one extra target-health percentage point, before timing/action terms. A full army costs 12; 60 percentage points of extra named-target damage pay 12. This is an explicit tradeoff in the current scalar reward, not evidence of a simulator bug.
2. A newly qualified success pays 1000, versus at most 12 initial-roster preservation points. For losses up to the initial roster, an increase in success probability of roughly 1.2 percentage points can offset losing the entire initial army in expected score, with other terms fixed. At observed fixed success count, this success incentive remains a plausible training pressure, but the count alone does not show that the specific costly decisions increased success probability. Excess-loss debt means the loss penalty is not globally capped at 12 when reinforcements are destroyed.
3. Preservation is normalized by each episode's initial value. Equal absolute metal/energy losses are penalized less in a larger starting army. This differs from optimizing pooled absolute resource losses across heterogeneous scenarios.

The following values are reconstructed directly from stored metrics with the source formula, not a new native run. Action cost is the positive quantity subtracted from score.

| Case | Observed change | Survival delta | Raid progress delta | Time delta | Action cost delta | Total delta |
|---|---|---:|---:|---:|---:|---:|
| 0 | Successful Raid, no losses in either arm | 0 | 0 | +0.124444 | +0.028000 | +0.096444 |
| 2 | Failed Raid, losses 7→8, lost value 2768.667→3855.333; target damage 0→17.2622% | -2.275609 | +3.452441 | 0 | 0 | +1.176832 |
| 8 | Successful Raid, losses 13→18, lost value +1014 | -0.587665 | 0 | +0.000709 | 0 | -0.586957 |
| 9 | Failed Raid, losses 0→1, entire 1000-value initial force lost | -12.000000 | 0 | 0 | +0.066000 | -12.066000 |
| 11 | Successful Raid, same 6 losses but lost value +183.333 | -0.613811 | 0 | +0.002089 | 0 | -0.611722 |
| All 12 | Same completed mission count | -15.678385 | +3.452441 | +0.127242 | +0.153382 | -12.252083 |

Thus partial-damage shaping positively rewards the more costly failed case 2. Conversely, the faster but more costly successful cases 8 and 11 are worse under this very reward. Increasing the existing clock penalty is not supported as their primary remedy. Case 9 explains most of the aggregate score regression. These calculations identify incentives and outcomes, not the causal action sequence; replay inspection must establish the latter.

## Proven PPO credit path and frozen overnight settings

Source: `gradient_training.rs` (`generalized_advantages`, `episode_ppo_samples`, `actor_eligible`, `train_ppo`, `fork_run`) and the frozen controller plus completed batch configs/reports/history.

- The overnight configs use ResourceValueV1, `gamma=1`, `gae_lambda=1`, sampling temperature 4, entropy coefficient approximately .02, four epochs, minibatch size 128, actor learning rate .0003, critic rate .001, PPO clip .2. `actor_advantage_baseline` is omitted, selecting the default GAE, not InitialReference. Diagnostics are disabled; the enabled temperature diagnostics still record advantage counts and plan switches.
- The scalar episode score is converted to `f32` and divided by 1000. Intermediate policy-decision rewards are zero; the last recorded controlled-side decision receives the entire terminal reward. GAE runs backward over recorded decisions, not simulation ticks. With gamma=lambda=1 it telescopes to `A_i=terminal_reward-V(inputs_i)` and return targets equal terminal reward, subject to floating-point arithmetic. There is no gamma discount preference for finishing sooner in these configs.
- Consequently, successful-primary return is about 1, the whole initial preservation span is .012, and full named-target damage is .020 before normalization. A one-percent initial-value casualty change is .00012. There is no per-casualty temporal debit assigning the penalty directly to the decision that exposed the unit.
- Only sampled decisions with more than one enabled action enter actor updates. Forced decisions still enter critic fitting. Actor advantages are centered and divided by batch standard deviation across eligible decision samples before minibatch updates. This is not per-episode weighting: episodes with more eligible decisions supply more actor samples. The critic's residual, episode length and decision availability therefore affect credit allocation even when episode score ordering is fixed.
- Normalization preserves relative order within its sample set but can change the sign around its batch mean. A positive standardized advantage does not prove improvement against the initial actor or any matched reference. The InitialReference path exists in current source but was not selected here.
- PPO uses the sampled action's old log probability and a temperature-scaled actor view for ratios/gradients; final-layer gradients are pulled back through the temperature transform. Greedy review behavior differs from temperature-4 exploratory rollout behavior. Entropy encourages spread among legal actions, separately from terminal mission score; its .02 coefficient cannot be compared directly with unnormalized casualty reward because advantages are standardized.
- Forking carries raw actor, critic, both Adam states and sampler RNG into fresh batches. The frozen controller chains the raw learner, while separately writing each batch's best policy. In 42 of 92 completed batches, the retained batch best is iteration 0. This proves many updates did not beat their own batch-local greedy development baseline; fresh case sets make batch-best scores unsuitable as a common longitudinal quality curve. It does not prove all 42 updates were globally harmful.

Across the 92 completed history rows, mean sampled-train component means are primary 658.212560, survival 8.276187, raid progress 4.477495, protected asset 3.851242, time .076298, action cost .049442. The 195,287 eligible actor samples include 90,498 raw-positive and 104,788 raw-negative advantages (one raw zero); after normalization 98,582 are positive and 96,705 negative. These totals show that final actor credit is not simply the sign of raw reward advantage. They do not identify which action or casualty produced a changed sign. Existing disabled detailed diagnostics prevent retrospectively assigning causal credit or measuring critic calibration from these history aggregates alone.

## Hypotheses and work required before any new training

The reward's partial-target-damage tradeoff is demonstrated in case 2. Sparse episode credit, critic residuals under changing fresh scenarios, unequal decision-sample weighting, temperature-4 exploration and carried learner drift are plausible explanations for behavior that scores worse in cases 8, 9 and 11. None is established as the causal failure by this audit. Gamma discounting and an oversized explicit clock bonus are contradicted by the frozen settings and paired arithmetic as standalone explanations.

1. Complete the authorized fixed-case comparisons for intermediate checkpoints before choosing weights or another optimizer run. Report goal/actor agreement, value loss, target damage, reward components and success ticks per case, including previously successful and failed cases. Choose checkpoints by declared retention criteria, not fastest Raid time or moving-batch score. Preserve case 9 as a clear lost-force regression and cases 2/8/11 as separate shaping-versus-credit diagnoses.
2. Decide the desired partial-Raid contract explicitly. If extra named-target damage must not finance disproportionate losses, specify a preservation constraint or mission-conditioned ordering instead of merely saying “preserve resources.” Reducing target damage weight below 12 prevents 100% target damage from paying for the whole initial army, but does not eliminate all damage/casualty trades. A fixed minimum tradeoff cannot protect arbitrarily cheap units across all army sizes; a constraint or lexicographic rule can. Keep successful objective completion valuable and distinguish intentional mission sacrifice from failed-Raid attrition. Any change should be a new opt-in version, with the current profile and historical evidence frozen.
3. Before changing actor credit, add offline diagnostics on existing traces where available, or plan narrowly authorized matched evaluation captures: terminal component deltas, eligible decisions per episode, critic predictions, raw and normalized advantages, sampled action, time, stage and target-witness state. Compare the proposed estimator against a matched reference on the same cells. InitialReference is a candidate experiment, not a proven cure; centering and decision weighting must still be examined. Do not infer “safer gradient” from its name.
4. Retain the minimum-initial-unit clock bound and actor/referee qualification. There is no evidence here to enlarge the clock reward, relax completion evidence, credit an unseen kill, or add generic enemy-army damage/neutralization/scout rewards. Those require separately defined measurements and validation.

Required tests if changes are later authorized: exact regression arithmetic for failed Raid damage versus value loss (including case-2 proportions); identical-success costly-versus-cheap outcomes; objective success versus idle noncompletion; reinforcement loss debt; zero/minimum-cost clock bounds; actor/referee disagreement; matched reference/GAE direction under mixed success and varying episode length; forced-action exclusion; batch-normalization sign behavior and per-episode weighting; critic return targets at gamma=lambda=1; temperature-consistent ratios/gradients; old reward profile/serialization preservation. Replay/native validation must independently verify that changed behavior improves the declared fixed retention cells. No such fix or training experiment is performed by this note.

## Capture trace supplement: cases 4, 8 and 9

Read-only audit of root-produced `runs/ach-1064/captures/{04,08,09}-update-{000,092}`. Derived data: `runs/ach-1064/audit/reward-trace-analysis.json`, computed from `replay.json` and controlled-side records in `decisions.jsonl`; no new simulation or training was run by this audit. These captures preserve the old overnight energy-capacity behavior. Root independently confirmed the capacity defect and is preparing a future fix; changing that capacity does not retroactively validate these policies in the corrected environment.

Replay samples have strides 2–5 ticks. A disappearance is bounded by the last-present/first-absent samples, not an exact destruction-event timestamp. Shot totals below sum the last observed cumulative `shots_fired` counters of initial combat identities. They are observed totals and may omit a last shot between sampling and destruction. Plan-event counts include stage/state re-emissions, not just independent learned choices. “Carrying a plan” is inferred between emitted plan events, not proof that all units executed it successfully. No weapon-heading inference is used.

### Case 9: scarce ammunition, different surviving threat, then death

Both arms field the same one `legsrail` (2200 health, range 850) plus an unarmed radar. They start with only 1000 stored energy, no generation. The singleton fires **two** rounds in each arm, spending 400 energy each and remaining at 200 energy for the rest of its life. This two-round total is independently supported by economy spend 800 and stored energy 200, not merely by sampled shot counters. Neither arm damages the named `armlab` target. Continued absence of shots is therefore not evidence of a model choosing to hold fire: the known energy budget cannot afford a third round.

| Event | Initial actor | Final actor |
|---|---|---|
| First/second observed shot | 830 / 1040 | 776 / 990 |
| Enemy consequences | `armham` wounded to about 148HP; `armart` disappears between 1044 and 1046 | Same `armham` disappears between 994 and 996; `armart` remains at 620HP through deadline |
| First singleton health damage | None through tick 3900 | Tick 1162, health 2173.3955 |
| Later location | Settles near (2838.07,842.63), 2200HP | Settles near (2543.65,1046.56) by about 1440, under artillery threat |
| Final singleton | Alive, 2200HP, tick 3900 | Last present 3136 at 143.6416HP; absent 3138 |

Only this singleton is armed on its side, so the two-shot resource allocation removes a different opponent in each arm. This is a concrete encounter mechanism, rather than a conclusion drawn from the displayed plan name: the initial actor removes the long-range artillery, while the final actor spends the same budget removing the closer hammer bot and leaves the artillery able to fire.

The final singleton sits within surviving `armart` range: distance 697.6 versus range 710 at tick 1680, with artillery counter 6; distance 659.8 at tick 2880, counter 16. Its own counter remains 2 and health drops to 327.1411. At 3136 artillery counter is 17 and singleton health 143.6416. Other surviving enemy counters remain unchanged over these samples. The initial arm has already destroyed that artillery and remains undamaged. These observations support artillery exposure as the immediate damage mechanism. They do not prove which targeting-rule branch selected each rail shot or whether pathing, local station selection, or policy choice independently caused the final parking location.

The plan histories differ materially. Initial emits only direct/screen (6 events each); final emits direct 5, screen 3, pincer 4, regroup 2. Final introduces pincer at 822, regroup at 912, pincer at 972, regroup at 1032, screen at 1092, direct at 1374 and pincer at 1434. The final issues an advance toward the target at 210, a flank destination at 780, target-directed movement at 915/1035, retreat-like screen destinations at 1095/1305, then a far flank destination (3716.66,857.13) at 1380. Actual motion later stalls short of that destination. These are movement destinations, not successful arrivals.

Every singleton `combat_intent` has `target:null` and `pursuit:false` in both arms (initial 18 intents plus 2 cancels; final 15 plus 1 cancel). Thus the trace does not show an explicit attack order compelling the unit to shoot the named target. Native automatic acquisition, geometry and its limited energy budget determine the observed shots. The final emits no further movement intent after 1380; its eventual cancel is at 3015, when it is already badly damaged. The trace establishes a failure to escape lethal artillery exposure, but attributing this solely to neural plan choice requires inspecting native order/path state and acquisition decisions. Root's visual playback is complementary evidence.

### Case 8: earlier pincer execution and earlier shared energy exhaustion

Initial emits direct/screen plans (49/19 events); final emits regroup/pincer/direct (14/43/1). The initial carries direct for 2773 episode ticks and screen for 1254; final carries regroup for 780, pincer for 2316 and direct for the final 13. Final starts regroup at 0 and pincer at 60; initial begins direct, then screens before returning to commit at 636. These durations describe the recorded plan state, not achieved formation quality.

Observed combat-intent/cancel counts are 5238/109 initially and 2606/121 finally. Observed shot-counter totals are 3292 over 4027 ticks initially and 3028 over 3109 ticks finally; unequal horizons prevent interpreting the smaller final total as a lower firing rate. Both arms record only **two aggregate `legsrail` rounds across three surviving rail units**. Initial rail energy drops at 726 and 735; final drops at 216 and 426. Team energy reaches zero by sampled tick 975 initially, versus 488 finally, with no generation. The final therefore pursues most of its quicker Raid after exhausting the shared energy budget, a major confound for diagnosing expensive energy-weapon units as tactically ineffective.

The extra five losses are compositionally specific, not five equivalent units. Final-minus-initial deaths are: +1 `leglob` (68.333 value), +1 `legcen` (176.667), +2 `legaskirmtank` (1126.667 together), +2 `leggob` (74 together), +1 `legmrv` (278.333), offset by one fewer `legkark` death (-350) and one fewer `leggat` death (-360). Net +1014 weighted value. The final's `leglob` fires at least 10 shots before disappearing between sampled 1596 and 1598; the initial survives and records one shot. This supports different exposure and firing opportunities under the final maneuver. It does not establish that any one of those casualties was required for the target kill or identify its killer. The time bonus still pays only +.000709 versus -.587665 survival in the reward comparison; this trade remains a worse terminal score.

### Case 4: fewer deaths preserve cheap scouts while losing a costly survivor

Initial loses 158 of 160 combat units, retaining one `armmanni` and one `armwar`. Final loses 155, retaining three `armflea`, one `armfido`, one `armstump`. Source catalog costs explain the paradox exactly: final has one extra `armmanni` death (+1508.333 value) and one extra `armwar` (+321.667), offset by one fewer `armfido` death (-390), one fewer `armstump` (-260), and three fewer `armflea` deaths (-78). Net +1102 lost value despite three fewer casualties. Named target damage is zero in both arms.

Initial emits direct/screen (102/76 events); final emits regroup/pincer/direct (7/149/27). Initial movement-intent/cancel counts are 10229/246, final 8827/538. The final therefore cancels more than twice as often despite fewer movement intents. This is a measurable difference in execution history, not proof that cancel frequency itself caused the losses.

Both armies contain 21 `armmanni`, yet their combined observed counter is **one shot in each arm**. The shot coincides with the entire stored-energy budget going 1000→0 at sampled tick 630 initially and 650 finally, with no replenishment. Only one of those expensive units receives the one available shot budget; the remaining batteries cannot be assumed able to fire just because they have a target in range. Whole-force observed counters total 272 initially and 261 finally over the same 8700-tick horizon. This is severe frozen-environment weapon starvation, not evidence that moving turrets represent shots or that every expensive unit refused a valid shot.

### Recommendations from the traces, before further training

Preserve the original captures and qualification limits. Validate the root's corrected future energy capacity with explicit stored-energy and energy-per-shot accounting, multiple armed units sharing a team, sufficient firing horizon, and round counters under legal range/visibility gates. Do not carry the old policies' apparent resource efficiency or costly-unit effectiveness into the corrected setup without a new matched evaluation.

For the singleton regression, retain a focused scenario checking acquisition among a nearby short-range target, a lethal long-range artillery unit and the named objective under a limited energy budget. Record actual selected firing target and gate failure reasons, not heading. Check whether dry weapons lead to safe repositioning or an explicit infeasibility report instead of remaining within artillery range. The existing trace proves the dead singleton's outcome, not a safe fix.

For group Raids, compare formation exposure and casualty identity against the frozen initial actor at the same target-success stage and same resource configuration, alongside the full-horizon comparison. Add per-unit firing targets/shot counters, energy affordability, health loss, path destinations/arrivals and plan transition reasons. These measurements can distinguish a deliberate faster costly assault from a controller/pathing defect or a weapon-starved evaluation. All proposed fixes and tests remain future work; this supplement performs no new run or source edit.

## Tracking summary (2026-10-24)

Status: AUDIT COMPLETE. Owner: GPT-6.1 Sol Medium.

[Reward/PPO diagnosis](ACH-1065-reward-diagnosis.md); partial-damage tradeoff proven, clock does not explain successful costly raids.
