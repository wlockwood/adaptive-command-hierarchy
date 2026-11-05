# ACH-1178 proposal: competence-preservation mini-experiment

Written for: root, who chooses and registers the next native contract. Status: design only, nothing run, no source change, nothing authorized by this page. Evidence read: [ACH-1175 report](ACH-1175-report.md), [ACH-1174 recovery-v2](ACH-1174-recovery-v2-report.md), [ACH-1174 follow-up proposal](ACH-1174-next-experiment-proposal.md), [ACH-1180](ACH-1180-conservative-update-probe.md), campaign `plan.json`/`registry.json`.

## What the evidence does and does not say

- Exposed 32-case panel: initializer 737.7, best v9 801.5, late v142 672.9. Fresh 64 disjoint cases (recovery-v2): starting 736.2 (46 successes), v9 720.8 (45), batch v24 672.8 (42), v142 671.6 (42). Paired score deltas versus start, 95% bootstrap: v9 -15 [-78, +33], v24 -63 [-143, +2], v142 -65 [-192, +63]. **No candidate is distinguishable from the start on fresh cases, and none is distinguishably worse either.** The exposed gain is consistent with max-of-143 selection noise ([ACH-1175](ACH-1175-report.md): 99% of curve movement is single-case success flips); that is a reading, not a proven cause.
- Per update the optimizer is not visibly out of range: approx_kl median 0.0039 (max 0.0125), clip fraction median 0.034, no non-finite ratio. Drift is cumulative (relative L2 from the initializer 10% at v9, 42% at v142), and the only strongly consistent harm is the exposed regression control (case 0010: start succeeds, all three trained actors fail with lost value 223). That is one case.
- So the premise "learner competence is unstable" is supported by a noisy exposed instrument and one control, not yet by fresh data. I do not assert a PPO defect: nothing retained (gradient norms and entropy are unavailable) can show one. The experiment below is designed to be informative either way.

## Mechanism comparison

| Mechanism | On-policy compatibility | Optimizer / critic / RNG | Stale experience | Leakage | Cost |
| --- | --- | --- | --- | --- | --- |
| A. Fresh-batch acceptance, whole rollback | Rollback restores the parent exactly, so the next cohort is rolled out from the policy being updated. On-policy preserved. | Actor, critic, both Adam states and RNG all restored to the parent snapshot; a partial rollback (actor only) would mismatch critic and Adam and is not allowed. | A rejected cohort's experience is discarded; it must not feed a second update from a different state. | Acceptance cases must be NEW per update; re-using one batch makes the rule a selector on that batch. | 2 x N evaluations per update (parent and child, same cases, same seeds). |
| B. Actor-only incumbent, raw learner unchanged | Rollouts still come from the raw learner (the policy updated); the incumbent is a deployment label only. | Learner lineage is untouched, so no state to restore. | None. | Highest: the incumbent is chosen by max over evaluations, exactly the selection that inflated v9. Needs a separate unexposed final panel. | N evaluations per candidate, no extra rollouts. Protects the deliverable, not the learner. |
| C. Conservative update / decision weighting | Lower learning rate, fewer epochs or tighter clip keeps data on-policy; a KL anchor to the initializer changes the objective. | Same states; an anchor term needs new state and source work. | None. | None by itself. | Lower rate is free; weighting or anchor loss needs source qualification and a new contract. |

[ACH-1180](ACH-1180-conservative-update-probe.md) already covers C at one quarter of the learning rate. A adds the only mechanism that can decline a harmful step; B cannot repair the learner and adds selection bias. So the recommendation tests A against raw continuation, in the same frame as 1180, and does not duplicate it.

## Recommended frozen mini-experiment: acceptance with rollback versus raw continuation

- Shared state: starting actor `6de782bf...` with fresh critic and Adam (as 1180), campaign learning rate and all optimizer constants unchanged, sampler temperature 1, `preselected_cohort_v1` cohorts of 16, trainer `a65b9613...`. Arms R (raw: always keep the child) and A (accept the child only if it passes the rule below), 6 updates each.
- Matched data: rollout case lists and sample seeds for every cohort position are frozen up front (96 NEW training cases, seed to be assigned by root, disjoint from the 2026110101 to 2026110105 panels). Update 1 starts both arms from the identical state, so the first child must have identical actor, critic and Adam hashes in both arms (gate: otherwise STOP). Arms diverge only through an A rejection; after divergence each arm rolls out its own current parent and never reuses the other arm's experience.
- Acceptance data: 24 NEW cases per update (6 batches = 144 cases, frozen before launch, not training cases, not used for final). Both parent and child are evaluated greedily on the same batch with the same simulator seeds. Rule, frozen now: reject iff child successes minus parent successes <= -2 on the batch. Both arms are measured on the batches (R as a shadow), so the number of times A's rule would fire on R's own lineage is recorded.
- Final: 64 NEW untouched cases (not read before the end): starting actor, R final, A final, evaluated once each. A rejected update is not retried and not replaced.
- Budget: rollouts 96 (R) + at most 96 (A) = 192; acceptance evaluations at most 2 x 24 x 6 for each arm = 576; final 192; **at most 960 episodes**, 12 optimizer updates, no capture, 16 concurrent owned children, 10 GiB free floor, 60 minute UTC cutoff. Observed mean child wall is about 15 s per evaluation (recovery-v2), so compute is minutes; the serial chain of 6 updates is the long pole. Every attempt charged before launch, no refunds, any incomplete cohort marks that arm unsuitable.
- Reported, not interpreted beyond the data: exact lineage hashes, actual returned PPO diagnostics, number of rejections and which, paired final deltas (A-start, R-start, A-R) with exact discordance and bootstrap, losses and times. A is informative only if A rejects at least once or |A-R| is at least 4 of 64 cases (about 6%); otherwise the result is "no separation at this budget", which is a legitimate outcome and not grounds to extend the budget.
- Not claimed: no promotion, no tactical benefit, no day-scale conclusion; the noise floor (one case = 1.6% on 64, 4.2% on 24) means an acceptance rule with a margin of 2 cases can fire by chance, and the shadow arm exists to measure exactly that.

## What I would not do

- Gate on the exposed 32-case panel, or make any acceptance rule a production default. Introduce a second controller by implication. Edit optimizer or scheduler source for this probe (arm A needs only a controller that can re-launch from a recorded parent snapshot; whether the existing frozen CLI and controller can do this with a recorded parent checkpoint is for root to confirm).

## Companion cheap check

The null-perturbation control in the ACH-1175 report (224 evaluation calls, no training) tests the same question from the other side (is a random parameter move of optimizer size distinguishable from learning). It needs a perturbed-actor helper that I can write as a pure tool when asked.
