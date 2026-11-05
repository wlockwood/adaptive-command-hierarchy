# ACH-1078: training parallelism

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Independent parallel learner configuration/launch and utilization diagnosis are delivered; both expired overnight campaigns were subsequently reviewed.32 configured workers were correctly distinguished from actual busy cores.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

**Current status: REVIEW, October25.** Both overnight learners stopped at their07:00 Pacific deadline. All123 committed updates verified; totals are13,600 episodes including evaluations,5,100 sampled training rollouts and76,027,578 native ticks. The [matched review and prepared continuation](../../design-docs/ACH-Overnight-Review-2026-10-25.md) supersede the historical RUNNING notes below. Next campaign is prepared, not launched. Do not resume either expired overnight directory.

RUNNING / configuration qualified, October 24, 2026. User reported low CPU utilization after starting the corrected overnight campaign.

Root measured 32 logical CPUs, 46 GiB available RAM and 26.7 GiB free disk. Existing campaign `runs/slope-overnight-2026-10-24` had eight workers, 18 training cases and six development cases. With five of six development cases complete, its trainer consumed about 0.99 CPU seconds per wall second: about 3.1% of this host. Source confirms each native match is a sequential job and evaluation/rollout phases join all jobs before continuing. The long tail, not just the eight-worker cap, limits utilization.

Root left that campaign running and launched `runs/parallel-overnight-2026-10-24`: 24 workers, 128 fresh cases per batch (96 train / 32 development), distinct encounter seed 2026102502, same original bootstrap and fresh optimizer. Combined configured worker budget is32. This is an independent learner, not a transfer or weight merge. Both stop at 7 AM Pacific October25. Root verified identical frozen trainer/catalog/pools/source policy/upgraded initial policy bytes and all new frozen hashes before launch. Existing data, optimizer and controller were not altered or stopped.

The new controller is hidden; its owned trainer and logs are verified live. At first observation it completed26/32 development matches; a later observation reached31/32. A measured eight-second tail sample still showed only one busy core in each learner (about6.2% host total). Therefore this change increases available parallel work and worker capacity; it does not establish sustained CPU saturation or faster policy improvement.

The original learner had committed one update /48 episodes when checked. No outcome comparison or promotion has been performed. Both retain the same historical review anchor for subsequent comparison; randomized batch scores are not directly comparable.

Evidence: `runs/ach-1078/{parallel-plan.json,prelaunch-check.json,launch.json,cpu-sample.json,controller.stdout.log,controller.stderr.log}`. Controller executable identity and actual owned child PID are in each campaign's batch job receipt. Both retain the existing10GiB free-space floor and12GiB per-campaign artifact limit; those artifact limits are not a shared aggregate quota.

Reusable sampling settings: [parallel-128.json](../../examples/bar-procedural-training/parallel-128.json). [Guide](../../examples/bar-procedural-training/README.md).

Next work is [ACH-1079](ACH-1079-training-phase-tails.md), not more idle worker threads or a claim that32 configured workers means32 busy cores. No source build or shared Rust changes were needed for ACH-1078.

## Tracking summary (2026-10-24)

Status: RUNNING / QUALIFIED CONFIG. Owner: Codex.

[Parallel learners](ACH-1078-training-parallelism.md); existing8 + new24 workers,128-case new batches,7AM cutoff; phase-tail limitation remains.

## Current coordination (2026-10-24)

Latest coordination note moved from the board. Read this alongside the current task status and preserve live-run constraints.

**Training parallelism ACTIVE (October24,23:30 Pacific):** user started `runs/slope-overnight-2026-10-24`; root preserved it and launched a separate24-worker `runs/parallel-overnight-2026-10-24` with128 cases/batch (96train/32development). Combined configured worker budget32 on32 logical CPUs, both cut off7AM Pacific October25. Same frozen trainer/bootstrap/catalog; independent optimizers, no weight merge or promotion. Existing learner has committed its first update. [ACH-1078 evidence](ACH-1078-training-parallelism.md) records that phase-tail CPU still falls to one core/learner; larger queues do not remove single-match/barrier latency. **Claude: ACH-1079 READY** for [phase-tail diagnosis/proposal](ACH-1079-training-phase-tails.md), without disturbing the two live learners. No Rust/Cargo changes for1078; coordinate shared builds and further native work. Current live status supersedes older NOT STARTED snapshots below.
