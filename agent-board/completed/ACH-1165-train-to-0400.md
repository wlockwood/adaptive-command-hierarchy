# ACH-1165 Train to 04:00 Pacific and review

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: The bounded run stopped at its deadline and the scheduled read-only review completed. No learned actor beat the warm-start initializer on the reused fixed panel; no promotion. Two jobs timed out and one was canceled at the deadline; shutdown required the wrapper's90-second grace limit. Delivery is complete with these outcomes retained.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: RUNNING. Owner: Codex / local deadline wrapper.

User requested training until about 4 AM, followed by review. At launch preparation it was October29 around23:00Pacific, so the bound is October30at04:00PDT /2026-10-30T11:00:00Z. The qualified runnable path is single-platoon whole-match PPO. The opening-policy executor is still pending; this is not construction/economy learning.

The prior session stopped at05:40Pacific with a controller PermissionError while attaching a Windows Job Object to a fast child. The exact child's receipt has exit0; a local live reproduction also returns WinError5 after observed exit0. Added attach_owned_job: only WinError5 plus a fresh exact-child exit observation may return no handle. A still-running child or other error remains fatal. No broad permission rule or ownership bypass was added. The old run/frozen scripts remain unchanged. The [Microsoft API contract](https://learn.microsoft.com/en-us/windows/win32/api/jobapi2/nf-jobapi2-assignprocesstojobobject) documents ownership/access constraints; the specific fast-exit diagnosis is supported by the local traceback, receipt and reproduction.

Tests: five attachment regressions including actual Win32 reproduction,21controller tests,9launcher tests,4supervisor tests pass. The new read-only review helper passes9tests and a real historical probe. New prepared profile runs/hybrid-ready-20261030-0400 passes CheckOnly with32workers (16batch/16pipeline), automatic compaction and10GiBminimum free disk. The frozen source actor is the old run's complete-panel qualified pipelinev14, mean1025.46versus its initializer961.83on the reused fixed panel; not held-out evidence. This is an explicit warm start with fresh critic/Adam, not exact continuation of the failed campaign.

The background deadline wrapper is runs/ach-1165/train-until-review.py. Request/provenance: runs/ach-1165/training-request.json. It allows at most three exact same-session recovery attempts, always using that session's frozen scripts, optimizer/checkpoint and original deadline, never a new budget. It records failures and terminates only its known child if shutdown overruns. Normal stop is controlled by the trainer's own absolute cutoff.

At the cutoff, the frozen, hash-checked review helper creates runs/ach-1165/review-after-0400/review.md and review.json outside the source run. It reports actual terminal status/errors, native ticks and learning counters, discarded experiences, complete-panel qualified learned-versus-initializer comparison, unknown values, retention and frozen hashes. It does not promote a model or claim generalization. A read-only historical review is already available at runs/ach-1165/previous-run-review.

Monitor background-process.json, wrapper-state.json and session.json under runs/ach-1165. session.json is populated when the owned launch returns; the prepared profile's single launches/*/launch.json gives the active run path earlier. Source/profile/frozen inputs must remain intact while this session runs. Do not launch a second trainer or use the new review target for other output.

Launch verified: runs/hybrid-training-20261030T055956484738Z is running, both branches occupy 16 slots, first pipeline update committed 32 episodes and no failed jobs. Plan deadline is 04:00:00.36 PDT, within one second of the requested cutoff. Four mocked deadline-wrapper checks pass (scheduled review, exact-resume/original-deadline, known-child timeout cleanup, changed-actor refusal). Monitor/receipt: runs/ach-1165/launch-verification.json. The review is scheduled, not already complete.

October30terminal review: wrapper-state is review_complete. The run stopped for deadline at04:00PDT; wrapper cleanup reached its90-second grace limit, and the scheduled review finished04:01:31PDT. It committed26batch updates/6,656episodes and276pipeline updates/8,832usedepisodes. Three failed/canceled job receipts remain: two1,800secondtimeouts and one deadline cancellation. Best qualified newly learned fixed-panel mean961.905 was below initializer1025.461 (success15/16versus16/16). No model promoted. Current review and61frozen input checks are recorded in runs/ach-1165/review-after-0400; this closes the task without treating training as an improvement.
