# ACH-1175 report: corrected-campaign learning audit

Written for: root and the native coordinator, who choose the next contract. Status: delivered for review. Read-only: no native episode, Cargo, optimizer, campaign mutation or production source change.

Machine-readable summary: `runs/ach-1175/summary.json` (regenerate with `python -I tools/audit_corrected_campaign.py --run runs/hybrid-training-20261031T064441800615Z --out runs/ach-1175/summary.json`, about one minute). Tests: `tools/test_audit_corrected_campaign.py` (12 pass; breaking the cumulative-lineage logic makes one fail). Sources: the campaign's `plan.json`, `state.json`, `registry.json`, `panel/manifest.json`, `pipeline/cohorts/*.json`, `requests/*.json`, every `jobs/pipeline-update-*/output/{result,checkpoint}.json`, `batch/batches/*/learning-000/{report.json,training.jsonl}`, plus `runs/ach-1173/review-after-0700`.

## What is verified

| Check | Result |
| --- | --- |
| Full consumed cohorts | 144 updates, each consumed exactly the 32 declared members of its cohort; 145 cohort records (index 144 never consumed). |
| Membership and bindings | For every consumed job the request seed and sampler seed match exactly one declared member, no member consumed twice, scenario file names match the declaration, rollout snapshot equals the cohort parent, update parent hash equals the cohort parent hash, `accepted_episodes` = 32. 0 findings. `used_job_ids` is cumulative along the lineage, so each update's own 32 are the new ids; the audit checks the lineage never loses earlier ones. |
| Discards | `discarded_experiences` = 0 in state. |
| Failed calls | 3 failed jobs (`pipeline-rollout-00010719/20/25`), all in the unconsumed cohort 144; each final receipt has `deadline_reached: true`, exit 1. Deadline-only. |
| Diagnostics coverage | 144 of 144 updates carry an actual `ppo_diagnostics` block; 40 of 40 batch iterations carry PPO diagnostics. Unavailable and therefore unknown for every update: `actor_gradient_norm`, `critic_gradient_norm`, `policy_entropy`. |
| Diagnostic distributions (pipeline, 144 updates) | approx_kl median 0.0039 (p10 0.0021, p90 0.0069, max 0.0125); clip_fraction median 0.034 (p90 0.067, max 0.129); non-finite ratios 0 in total. Batch (40): approx_kl median 0.0036, clip_fraction median 0.024. |
| Sampled PPO episodes vs committed | Batch: 40 iterations record `total_episodes` 256 each = **10,240** committed; the PPO update uses the 96 sampled `train_episodes` per batch (3,840 in total) and 32 development episodes per batch (1,280). How the remaining 128 per batch are composed is not stated by any retained field: unknown. Pipeline: 144 updates x 32 = 4,608 PPO episodes. |
| Plan | `plan_sha256` matches state; sampling `preselected_cohort_v1`, `halt_pipeline_v1`, 2 attempts, temperature 1.0. The plan's own disclosure still says `qualified: false`. |

## What the exposed-panel curves show

All numbers are on the 32 selection cases that also chose the candidates (exposed). Greedy evaluation; one seed per case; one campaign.

- Initializer 737.67 (23 of 32 successes); best pipeline v9 801.49 (25); late v142 672.89 (21); best batch v24 800.62 (25).
- **v9 versus the initializer is two additional raid successes** (+63.8 = 2 x ~31.9, one case flip is about 1,000/32). The best batch candidate is three gained and one lost.
- **99.0% (pipeline) and 99.0% (batch) of all adjacent-version absolute score movement is whole-case success flips.** Only 18 of 32 cases ever flip along the pipeline curve and 10 along the batch curve; the five most volatile cases account for 225 of 416 flip events. Defend cases are saturated (15 of 16 solved by each actor compared, paired deltas about 0). All movement is in the 16 raid cases: late-versus-best loses 4 raid successes (10 -> 6), mostly in the >100-unit stratum (4 -> 1 successes).
- Adjacent updates move the parameters by a relative L2 of about 3% (median 0.030); v9 is 9.9% from the initializer, v24 17.7%, v142 42.5%. Yet adjacent versions flip 2.9 cases on average (416 events over 142 steps), and 65% of consecutive steps reverse direction (batch 72%).
- Curve shape by thirds of the pipeline run (mean of evaluated versions, best, worst): 659 (801/482), 693 (801/577), 718 (801/642). The ceiling is the same 801 in each third; the worst version rises. Only 22% of evaluated versions (both branches) beat the initializer. Early versions (v18 to v36) fell to 514 to 642 before recovering.
- 19 of 32 cases are solved by all four named actors and 3 by none (case-0008, case-0024, case-0026), so about 22 cases carry no discriminating information.
- Strata for best-pipeline versus initializer: raid +127.9 (8 -> 10 successes), defend -0.3; army >100 units +512 (2 -> 4), other bins about 0. Late v142 versus initializer: raid -129.0, 1-3 units +90.9, 21-100 -254. Cases per bin are 4 to 13: treat as descriptive.

## Throughput and idle telemetry (state.json)

Pipeline idle slot time while a cohort was incomplete: 212,237 slot-seconds (`cohort_members_running_no_eligible_evaluation`) plus 4,091 (`learner_running_no_eligible_evaluation`), against 196,899 busy slot-seconds: **52.4% of accounted pipeline slot time was idle**, almost entirely cohort stragglers. Summed pipeline job CPU/wall is 0.90, batch 4.49 (a ratio of summed job times, not slot utilization). `unmeasured_jobs` 0.

## Attribution and limits

- The cohort fix and the temperature change (4 -> 1) landed together. Nothing here attributes any score movement to either. The earlier campaign was not re-read for a before/after contrast.
- Selection effect: v9 is the maximum of 143 curve points on an instrument whose steps are one-case flips. This audit does not show it generalizes; the fresh paired evaluation (ACH-1174 recovery) is the instrument for that.
- No confidence interval is claimed (one campaign, one seed per case). Missing fields stay unknown.

## Strongest remaining problem

The selection signal is noisy relative to the learning signal: a ~3% parameter step flips about three of the 16 raid cases while the "improvement" being selected is two cases. If a random parameter move of the same size flips as many cases, picking the best of 143 evaluations selects noise (for 143 independent draws with standard deviation of one case, 31.9, the expected maximum is roughly 2.6 sigma = 83, above the observed +63.8; this is an illustration of scale, not a result). Neither a gradient-norm nor an entropy value exists to help, because those statistics are unavailable.

## One small preregistered experiment: null-perturbation control (proposal, not authorized)

Question: do random parameter moves of the size the optimizer actually made produce the same case flips and best-of-N gains on the 32 exposed cases?

- Frozen inputs: the initializer actor (sha256 `6de782bf...`), the same trainer and the same 32 exposed cases, seeds and `resource_value_v1`, greedy evaluation, via the existing pipeline evaluate CLI and owned-child behavior. No capture, optimizer or training.
- Arms (7 actors, 32 cases each = 224 calls, plus the controller's accounting): repeat of the initializer (reproducibility), and Gaussian parameter perturbations at relative L2 0.03 (the median adjacent update) and 0.10 (the v9 distance), 3 independent perturbation seeds each (6 actors). Perturbation seeds are fixed before any call.
- Primary statistics: flips versus the initializer per actor, and mean score range across the three 0.10 perturbations.
- Predeclared reading: (a) the repeat must reproduce the initializer exactly, otherwise stop and report non-determinism; (b) if any 0.10 perturbation scores at least +2 cases (63.8) above the initializer, or the three 0.10 perturbations have a score standard deviation of at least one case (31.9), the v9 gain is within random-move range and exposed-panel max-selection must not be used as evidence; (c) if all six perturbed actors stay within +/- 1 case of the initializer on average and flip fewer cases than the adjacent-update average (2.9), the optimizer's moves carry more than random structure and fresh paired evaluation is worth its budget.
- Needs: an offline helper that writes seeded perturbed actors with recorded hashes (not yet written; I can supply it as a pure tool on request), and a native contract of at most 224 evaluation calls and 90 minutes, charged before launch, with no replacement or refund. It uses no optimizer authority and consumes no training budget.

## Addendum after ACH-1174 recovery-v2 (fresh 64 disjoint cases)

[Recovery-v2](ACH-1174-recovery-v2-report.md) measured what this audit could not: on fresh cases the start scores 736.2 (46 successes) and v9 720.8 (45), paired delta -15.4 [-78.0, +33.0]; v24 -63.4 [-143.1, +1.8]; v142 -64.6 [-192.1, +62.8]. The exposed-panel gain of v9 did not reproduce. That is what the selection-noise reading predicts, but it does not prove that reading (a real small gain, no gain, and a small loss are all inside these intervals), and it says nothing about the cohort fix or temperature separately. The null-perturbation control above is therefore a lower priority than ACH-1180 and the acceptance experiment in [ACH-1178](ACH-1178-proposal.md); keep it as a cheap, no-training follow-up.
