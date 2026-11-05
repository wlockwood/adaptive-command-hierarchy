# Overnight PPO regression diagnosis — October 30, 2026

The exposed fixed-panel regression is reproducible. We identified a specific tactical failure, a biased rollout-selection process, and two reporting/diagnostic defects. No optimizer update, model promotion, or extended campaign was performed during this investigation. The original campaign, policies, indexes, and all 61 registered frozen inputs remain unchanged.

## The tactical failure

Case 0010 has one Armada armfast raiding a Legion factory defended by legcen and leggob, using environment seed 4591580263961189491. The original frozen trainer reproduces both recorded results:

| Policy | Score | Result |
| --- | ---: | --- |
| Starting actor | 1033.599750 | Win at tick 1075, zero losses |
| Best learned actor, pipeline v8 | 16.961040 | Lost force; factory 85.5002% damaged |

This case accounts for 99.975% of the best learned policy's mean-score deficit. The other 15 cases together account for about -0.0159 mean score.

[Starting-policy replay](../runs/ach-1170/capture-initial/replay.html) and [learned-policy replay](../runs/ach-1170/capture-learned/replay.html): inspect tick 702, or 23.4 seconds. These captures use a separately frozen older runner; they are not claimed to use the overnight trainer's identical source. Their outcomes and episode ticks reproduce the frozen trainer within 1e-6 numeric tolerance. The paired captures' native state hashes match through tick 705 and first differ at 706.

Both policies begin with Direct, then switch to Screen at tick 378. The starting actor stays on Screen, leaving armfast at a useful firing position. At tick 702, the learned actor switches back to Direct: its squad receives an encircle assignment focused on a defender. Movement starts at tick 705. The unit circles and later damages the defenders while the factory remains unfinished with about 420 HP. The starting actor destroys the factory at tick 1075 and survives with about 78 HP; the learned unit is lost at tick 1101 and absent from captured frame 1102.

At the first policy difference, armfast still has about 60% HP, the factory about 50%, and 56.6 seconds remain on the deadline. This was not an imminent timeout.

A diagnostic actor retaining the common Direct-to-Screen sequence and then continuing Screen restores the original score, tick 1075 finish, and zero losses on the ORIGINAL frozen trainer. This isolates the damaging later plan sequence; it does not uniquely prove that the single tick-702 switch alone explains every subsequent effect. The control is an exposed-case diagnostic, not a learned improvement or a proposed shipping timer.

Constant Direct, Screen, and Pincer each fail this case. Constant Regroup wins because this fixture's Raid rally is the enemy factory. A global plan ban would not follow from this evidence.

## A small decision margin changes the plan

A diagnostic rollout on the original frozen trainer collected actual features and logits at sampling temperature 1e-7, without an optimizer update. It exactly reproduced the learned greedy score and episode length. Recomputing the original actors' unscaled f32 logits on these states gives:

| State | Starting Direct / Screen | Learned Direct / Screen |
| --- | --- | --- |
| Tick 696 | 2.331591 / 2.441262 | 3.350634 / 3.350959 |
| Tick 702 | 2.331117 / 2.438750 | 3.349998 / 3.347295 |

At tick 702, Direct wins by only 0.002704 logits. The margin moved from -0.000326 to +0.002704, a swing of about 0.003030. This is a small final decision margin; the size of the accumulated parameter updates is not established by it.

Only two inputs change between those two states: remaining deadline fraction 0.7100 to 0.7075, and target health fraction 0.5064444 to 0.49776518. Offline single-input counterfactuals on the frozen actor show:

- Actual tick-702 state: Direct wins by 0.002704.
- Restore only the old target health: Direct still wins, by 0.003962.
- Restore only the old time remaining: Screen wins, by 0.001589.

The clock input therefore triggers this local decision boundary, conditional on the other inputs; falling target health opposes the switch. This does not establish a general clock-only cause across encounters.

At training temperature 4, Direct and Screen have probabilities 37.4536% and 37.4282% on the tick-702 state. Greedy deployment commits to one plan. Modest stochastic-policy KL does not guarantee preserved greedy competence. Available batch diagnostics show no numerical blowup. The exact v8 gradient responsible cannot be reconstructed from retained data because pipeline optimization diagnostics were discarded and much experience was retired.

## Training-process findings

**Completion-time sampling bias is demonstrated.** The frozen scheduler takes the first 32 finished experiences, updates the actor, and discards later games from the old version. Consumed games average 4608 ticks, discarded games 8710. Games exceeding 7800 ticks are 9.06% of consumed versus 59.76% of discarded. The difference also appears within individual versions and within each mission type. Keeping stale experiences out of PPO is appropriate; selecting a cohort by completion order biases the encounter distribution. Its contribution to this particular tactical regression remains unisolated.

**Success reporting disagrees with scoring.** There are 43 positive success receipts across 37 complete candidates that do not earn resource-qualified primary success: 37 have actor evidence_unavailable, six lost_force. The initializer/v8 comparison is unaffected. Scalar scoring already rejects these cases. Displayed success should use the same profile-aware predicate, preserving the separate referee and actor facts.

**Pipeline PPO diagnostics were not retained.** The config requests diagnostics, but update receipts omit the returned PPO statistics. Saved batch approximate KL is 0.00161–0.00495, clipping fraction 0.00163–0.03320, and entropy 1.3218–1.3568. These do not show numerical explosion. Missing pipeline statistics limit retrospective diagnosis; gradient norms must remain unknown.

**Learner advancement does not preserve measured competence.** Fifteen of 26 batch updates worsened their own local development comparison, but the next batch still forks the raw actor, critic, and optimizer. The initializer remains the best fixed-panel candidate, without guarding subsequent updates. This is the implemented advancement design, not a checkpoint-reset bug. No degraded candidate was promoted to production.

The reward prices this failure correctly: about 1033.60 for the win versus 16.96 for the failed partial attack. The 1000-point goal term dominates the marginal speed and preservation differences here. No success-sign, discount, or temperature/log-probability mathematics defect was demonstrated. The repeated 16-case panel remains exposed selection/regression data, not evidence about a fresh held-out distribution.

## Follow-up work

[ACH-1171](../agent-board/completed/ACH-1171-unbiased-pipeline-cohorts.md) assigns Claude a versioned preselected-cohort mode: membership fixed before launch, explicit failure/resume handling, strict on-policy checks, and useful alternate work during cohort tails. Frozen old contracts remain unchanged.

[ACH-1172](../agent-board/completed/ACH-1172-pipeline-reporting-diagnostics.md) assigns Claude profile-consistent success reporting and retention of actual bounded pipeline PPO diagnostics. It changes neither fitness coefficients nor optimizer mathematics.

After those fixes, use a small preregistered comparison to test greedy incumbent preservation, sampling temperature, and episode/decision weighting. Treat this panel as exposed regression data and use fresh whole-layout evaluation before any improvement claim. Do not ship the hand-timed control or assume that masking Screen solves the problem.

Accounting correction: 15,488 is committed training-plus-evaluation episodes. Consumed sampled PPO episodes total 11,328: 2496 batch plus 8832 pipeline. The 302 optimizer updates remain correct.

## Evidence and budget

All 12 diagnostic process reservations are spent: 10 physical episodes, including two full captures, plus two initialization attempts. One initialization failed preflight; neither initialization simulated an episode. No optimizer update, promotion, or long campaign occurred. Failed attempts remain recorded. All 61 original frozen hashes and five original post-run index hashes still match.

Independent audits: [reward and credit](../runs/ach-1170/reward-audit.md), [updates and scheduling](../runs/ach-1170/update-audit.md). Machine-readable evidence is in runs/ach-1170: investigation-audit.json, decision-margins.json, calls.jsonl, and update-audit-derived.json. Current Rust source fingerprints differ from the frozen trainer and are disclosed in the audits. The frozen-backend reproductions, policy trace/control, and actual frozen Python scheduler evidence do not require assuming today's Rust is identical.
