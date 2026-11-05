# ACH-926: matched v3 GAE arm

Status: coherent4096 training and all milestone qualifications completed; no eligible candidate. Actual final OS exit code is **unknown** because the original supervisor failed after reading the code and before persisting it. [Final audit and future-only supervisor repair](ACH-937-supervisor-and-926-audit.md).

## Arm and provenance

Prepared `runs/ach-926` as a fresh 4096-iteration PPO GAE run matched to ACH-910. The arm uses ACH-910's frozen trainer (SHA-256 `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`) and ACH-912's frozen runner (`62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`); both come from the frozen source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12` and source receipt `c3b9d15ffa6e6941f1387d683e9f9ae7b770a1a65a22f7c0d0867828f0260e0a`. No ACH-919 runner or source was used.

The frozen GAE config is [ppo.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/frozen/ppo.json), SHA-256 `bbee5fadf72e516364f10b79a275507f3906669ed0dc5c14627390b02a0abd22`. Parsed comparison against ACH-910 proves the only config change is removal of `actor_advantage_baseline: initial_reference`; the GAE serde default applies. Iterations 4096, seed 67, one worker, hidden 8, entropy 0, gamma/lambda 1, learning rates, batch/epoch counts, archive interval 32, teacher, reward profile, train/development cases and seeds all match. Initial policy bytes match at `a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68`. Catalog and map hashes remain `7fe015b5ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¦8d75acc` and `a6cfe2c1ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¦4449a12`; scenario files are byte-identical. The smoke checkpoint resolves bundles under `runs/ach-926/frozen`, as expected, so its bundle paths and fingerprint differ from ACH-910.

The new frozen receipt, complete source receipt/archive, copied ACH-910 native report/checkpoint and qualification receipt, and ACH-912 native parity record provide source, input, initial-stat, and resource closure. See [receipt.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/frozen/receipt.json), [native-closure.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/native-closure.json), [input-comparison.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/input-comparison.json), and [preparation-receipt.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/preparation-receipt.json). The initial native references are provenance/control data only; they are not carried into GAE config, checkpoint, or report metadata.

## Historical startup smoke and preparation resource cost

Before the long run, a one-iteration startup smoke using the frozen trainer was completed. It exited 0, completed one update, 56 episodes and 88,078 native ticks, wrote initial/final actor snapshots at iterations 0 and 1, and contains no `initial_reference` table. The smoke report and process receipt are [startup-smoke.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/startup-smoke.json) and [smoke-process.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/smoke-process.json). The first verification pass stopped after training because a Windows `\\?\` path prefix defeated a string-prefix assertion; I normalized the path and verified the existing result without rerunning it. The captured child process returned 0.

ACH-910's completed 4096 run used 29,639,402 bytes total, including 1,366,261 bytes for 258 archive files. ACH-926 currently occupies 9,760,530 bytes including the frozen trainer/runner/source archive and smoke. A comparable output estimate is about 30 MB, making the prepared arm roughly 40 MB total; this is an estimate based on ACH-910's measured run. Free D: space after preparation is 1,702,055,936 bytes, above the 1 GiB guard.

The predeclaration freezes the 512/2048/4096 milestones and the first native case (`defend-eastern-factory`, seed 31, at iteration 512), retains the ACH-910 evaluation gates, and keeps development-best selection unchanged. See [predeclaration.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/predeclaration.json). The intended fresh-run command is:

```text
D:\code\BAR\adaptive-command-hierarchy\runs\ach-926\frozen\ach-train.exe --gradient-config D:\code\BAR\adaptive-command-hierarchy\runs\ach-926\frozen\ppo.json --out D:\code\BAR\adaptive-command-hierarchy\runs\ach-926\training
```

That fresh 4096-iteration command was authorized and launched at 17:37:59 UTC; live process, observer, and milestone status are recorded below.
## Historical launch and interim observer observations

The following launch/live observations are historical, superseded by the final audit below. They do not assert current running state or a recorded final exit code.

The reviewed fresh run launched at 2026-10-21T17:37:59.212806+00:00 as PID 65088. Its command and frozen trainer hash are recorded in [launch.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/launch.json) and [process.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/process.json). Windows process inspection confirmed image `D:\code\BAR\adaptive-command-hierarchy\runs\ach-926\frozen\ach-train.exe`, matching hash `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`, and running state. It did not resume the startup smoke and did not override the configured iteration limit. A hidden supervisor (PID76660) was launched to wait on the trainer handle and write an expected `final-process.json`. It later failed before writing that file; no final exit receipt exists.

The qualification observer is live as PID 79204; readiness validated the frozen trainer, runner, GAE config, observer/evaluator hashes, 238 reusable native cells, the ten ordinary cases plus four negative report-only cases, and the 16-model direct archive cohort. It uses the exact-content reuse gate and the predeclared 512/2048/4096 milestones. Its current [status.json](/D:/code/BAR/adaptive-command-hierarchy/runs/ach-926/qualification/status.json) reports `watching; no promotion` with milestone 512 completed and no errors. The first milestone froze actual iteration 537; its selected GAE actor was ineligible (74 new native cells, 10 exact-cache reuses).

**Inherited identifier caveat:** the immutable 512 cohort/result uses selected actor ID `reference-selected`, inherited from the older observer template. This ID is a label only: its enclosing arm is `gae`, its selected-policy JSON exactly matches the captured checkpointÃ¢â‚¬â„¢s `best_actor` (best iteration 136 at actual checkpoint iteration 537), the config omits `actor_advantage_baseline`, and all raw/assessment rows are GAE. No initial-reference actor was evaluated. Future comparisons should call this actor `gae-selected` or describe the existing identifier explicitly; the completed cohort/result and running observer are unchanged.

At the latest live checkpoint read, training had committed iteration 780, 7,846 episodes and 11,248,883 native ticks; the selected development-best actor was iteration 136 with score 1020.854193. The archive contains 25 model snapshots through iteration 768. Free disk was 1,244,372,992 bytes, about 177 MiB above the 1 GiB guard; the observer checks that guard before each uncached native cell. Training and the observer remain active; the 512 result has no eligible candidate, later milestones remain pending, and no promotion claim is made.


## Final4096 artifact completion and unknown OS exit

The read-only [ACH937 audit](ACH-937-supervisor-and-926-audit.md) verifies4096 checkpoint/report/history iterations,41006 episodes,57792035 native ticks, selected best136 and development score1020.8541934423602. All129 native archive model/metadata pairs0..4096 step32 pass SHA/fingerprint/build/bundle checks. The observer status is complete for512/2048/4096 with no errors; trainer and observer stderr are empty. These coherent artifacts prove the bounded run's persisted completion, not its OS exit code.

The original supervisor stderr contains a274-byte WinError31 traceback from QueryFullProcessImageName after Wait/GetExitCodeProcess, before receipt persistence. The numeric code was read into memory but lost when the finally block closed the handle. The actual final trainer exit is **UNKNOWN**, never retroactively0. Launch259 is historical. Original supervisor/script/logs/process receipts and immutable training data are preserved. Future jobs may use the owned-Popen v2 helper and short exit0/7 proof under `runs/ach-937`; that repair does not recover926's exit code.

| Requested milestone | Actual capture | Best iteration | New native cells | Exact reused cells | Eligible candidates |
|---|---:|---:|---:|---:|---|
|512|537|136|74|10|None|
|2048|2073|136|54|36|None|
|4096|4096|136|32|58|None|

Selected136 retains10/10 ordinary goals but its six-Raid first-success sum7545 is468ticks slower than its v3 initializer7077. Favorable7/19 and moderate19 each add one casualty against both the initializer and C1 Off budgets, so safety also fails. The final sixteen-raw fallback has fourteen guard failures, one development failure and only the initial actor safety-passing at7077. Earlier raw cohorts likewise yield no changed safety-passing candidate. Hard controls are report-only. No model is promoted; artifact/source/metrics closure and complete final hashes are recorded in `runs/ach-937/926-audit.json` and ACH937.
