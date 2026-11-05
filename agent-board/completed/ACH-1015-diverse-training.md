# Broader bounded platoon study

User authorization: "Do that" following the recommendation to review the best policy, probe fresh situations, broaden training, and reserve an untouched evaluation set. No runtime, reward, architecture, physics, or goal changes are part of this study. Use qualified frozen ACH-1009 executables; do not rebuild or clone caches.

The preceding campaign completed both optimizer seeds through 64 generations: 26,136 optimization episodes. Seed 67's best saved policy reduces the original six-Raid total from 6777 to 6676 ticks, with six losses unchanged. This is familiar-case improvement, not generalization evidence. The [replay review](ACH-1012-best-policy-replay.md) reproduces it and documents remaining spacing and lagging-unit issues.

The [frozen curriculum](ACH-1013-diverse-curriculum.md) has four diagnostic scenarios, four additional training scenarios, four regression scenarios, and four separate evaluation scenarios. Two seeds each. Original twelve optimization cells remain unchanged, giving 28 proposed optimization cells. Evaluation never enters the optimizer or initializer selection.

Predeclared initial scope: competent common warm start, two optimizer seeds 83 and 89, 32 generations each, population 16, sigma 0.01, learning rate 0.003, eight workers per seed, existing success_time_v1 reward. Safe-tempo mode requires every initializer case to pass goal, actor, clock, and error checks; casualty caps are per-case initializer observations. Compare original-case and diagnostic behavior separately so aggregate new-case gains cannot conceal old regressions. Select and freeze a policy before running the eight held-out cells, once, against its common warm start. No automatic day extension.

## Initializer gate and amendment

Root executed all 28 compact initializer cells with the previous fastest seed-67 policy, SHA256 a2074322bacfc75eba9b9d28305755175fe6eb5a99805e01bc3ad0735a1e8cab. Owned exits all zero; actual embedded model schema/f32 parameters and qualified runtime identities verified. Evidence: runs/ach-1015/preflight-plan.json, preflight-results.json and per-cell receipts.

Result: 27/28 pass. Westbound rocket screen seed 31 physically destroys the target at tick 1314, but actor completion fails with evidence_unavailable and an actor/referee disagreement. It loses three units. The scenario is retained unchanged. Independently, fresh westbound diagnostic seed 101 fails physically for this policy while the preceding initializer succeeds; see [diagnostics](ACH-1014-fresh-diagnostics.md).

Ruling before additional screening outcomes: test the preceding initializer on all 28 optimization cells and seed 73's saved policy on all 36 exposed optimization/diagnostic cells. Choose a fully competent warm start if one exists; do not filter cases or adjust goals after failures. The original initializer's eight diagnostic cells are already recorded. This fallback screen is exposed model selection, not held-out validation. If none passes, the safe-tempo launch remains blocked by competence and needs a separately recorded recovery stage; its initializer gate must not be bypassed. Evaluation stays unopened by execution until final selection.

## Launch decision

The original initializer passed all 28 optimization cells and its eight diagnostic cells. Seed 73 passed 35/36 exposed cells, failing the same legal-evidence case as seed 67. The original wrapper omitted-default parsing errors were preserved and corrected by revalidating the existing owned outputs, with no native reruns; see [screen report](ACH-1016-initializer-screen.md).

Ruling: use the original initializer, not either faster but less competent policy, as the common warm start. The frozen campaign-plan.json records two concurrent 32-generation runs, seeds 83/89, eight workers each (16 total on 32 logical CPUs), and 30,520 optimization episodes including both fresh references. Configs include the original twelve and sixteen new optimization cells only. Diagnostic cells remain external exposed guards, and all eight held-out evaluation cells remain outside training.

Before evaluation, saved safe incumbents must retain all 36 exposed goal/actor/error/clock gates and each warm-start loss cap, original six-Raid time at most 6777, and all four historical stress delays at most zero with sum at most 4902. Choose the lowest 28-case optimization timing among eligible saved incumbents, freeze its hash, then evaluate once against the warm start. If no candidate qualifies, preserve the failure and retain the warm start rather than substituting the raw development-best model. No automatic extension or scenario edit.

Training was launched through tools/supervise-training.py into runs/ach-1015/training/seed83 and seed89. Final-process.json records each owned child's actual exit; launch receipts alone do not establish completion. Runtime and reward remain unchanged. Physical failure and missing legal kill evidence remain distinct recorded problems.

The first two launch attempts exited 2: the experiment wrapper had not created the training parent directory, while the existing trainer uses create_dir for its individual output. Both owned exit receipts and stderr are preserved in processes/seed83 and seed89. The trainer checks its 28-case baseline before that directory creation, so account for 56 extra initializer episodes in those failed launches. Created the parent, corrected the preparation script, and retried the identical configs/runtime into processes/seed83-retry1 and seed89-retry1. No optimizer iteration or checkpoint was produced by the failed launches.

## Completed result

Both retries completed all 32 generations and 15,260 episodes each with owned actual exit zero. All 80 fresh qualification calls passed. Seed 83's generation-13 saved policy was selected and frozen before evaluation: optimization timing 26702 to 26507, losses 35 to 34, original six-Raid timing 6777 to 6669, original ten-case losses still six, stress sum still 4902. Seed 89 also qualifies, with optimization timing 26664.

The separate held-out comparison then ran exactly sixteen episodes: eight per model. Both pass all eight goals/actor checks with eleven total losses, and every paired final native state is identical. No held-out gain or day-scale extension is claimed. The set is now consumed; no selection or training follows its results in this study.

Saved tracked model: models/platoon/diverse-review-2026-10-22.json, SHA256 e450bec6ed780cdf2248d9f21cdb3a0f760cd09031e7ae583d1ee72c4e0c12c1. See the [results report](../../design-docs/ACH-Diverse-Training-Results-2026-10-22.md), [portable input instructions](../../examples/bar-diverse-platoons/README.md), and [machine evidence](../../design-docs/experiments/ach-diverse-training-2026-10-22.json). Full local selection/qualification/evaluation receipts remain in runs/ach-1015. Training wall time was approximately 161 seconds for both concurrent runs; failed launches account for 56 additional reference episodes. Final replay inspection is recorded under runs/ach-1015/replays.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

Current continuation: [broader training results](../../design-docs/ACH-Diverse-Training-Results-2026-10-22.md). The tracked review policy passes all 40 exposed/stress cases, reduces optimization time 26702 to 26507 and losses 35 to 34. It passes 8/8 separately held-out cases, with no changed final state or outcome. The evaluation set is now consumed; no automatic day-scale extension or production promotion. Higher hierarchy training and full BAR integration remain later work.
