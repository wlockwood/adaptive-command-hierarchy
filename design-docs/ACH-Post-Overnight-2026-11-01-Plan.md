# Post-overnight review and four-hour implementation plan

> Agent workers: execute assigned tasks independently, use focused regression tests and coordinate source/native ownership on the agent board. The user requested this plan and immediate execution, including bounded mini-training alongside implementation.

**Goal:** establish whether the corrected trainer improves fresh encounters, repair demonstrated operational defects, and advance the existing commander-opening milestone through a bounded native gate.

**Architecture:** preserve the completed campaign as immutable evidence. Separate fixed-panel selection, fresh paired evaluation, source corrections and new optimizer experiments. Root coordinates integration; Claude takes independent board tasks; a native coordinator owns frozen evaluation/probe processes.

**Stack:** existing Rust/MiniBAR executables and Python/PowerShell orchestration. No new dependencies.

**Spec:** the approved training and five-minute-opening designs, the user's request to review the overnight run and begin four hours of work, and the additional authorization for mini-trainings.

## Findings available before new experiments

Campaign `runs/hybrid-training-20261031T064441800615Z` stopped at the October 31 07:00 PDT deadline. Forty batch updates committed 10,240 training-plus-development episodes; 144 pipeline updates consumed 4,608 on-policy rollout episodes. These counts have different meanings and must not be summed as sampled PPO episodes without inspecting batch configuration. Pipeline discarded zero experiences.

On the exposed 32-case panel, the starting actor scored 737.671528 with 23 successes; selected pipeline version 9 scored 801.485342 with 25 successes. Pipeline version 142, the last completely evaluated version, scored 672.894442. Selection improvement is real on these recorded cases; generalization and monotonic learning are unverified.

All three reported failed jobs were interrupted at the campaign deadline. The wrapper returned 124 after its 90-second cleanup grace, although controller state already recorded a normal deadline stop. Investigate post-stop maintenance versus native activity before changing shutdown logic. Recorded compaction reclaimed 6,610,173,978 bytes; retained session bytes were 1,020,830,637. All 93 frozen inputs matched.

## Choices and constraints

Starting another long campaign immediately would spend time before validating the selected actor. Replacing the learner with whichever exposed-panel candidate wins would introduce selection leakage and mishandle optimizer state unless carefully designed. We therefore run fresh paired comparisons first, preserve both actor and optimizer provenance, and investigate small controlled experiments without automatic promotion.

- No mutation, resume or cleanup of frozen historical campaigns, actors or qualification contracts.
- No production promotion, reward retuning or claim of general tactical improvement from reused cases.
- Every new native experiment has its own preregistered maximum calls, deadline, output limit, actors, seeds and immutable input hashes. Failures remain charged.
- Native coordinator: at most 16 concurrent frozen evaluation processes, with root retaining source/build/opening qualification ownership. No Cargo from the native coordinator.
- Claude source tasks remain independent; post file claims before edits. Existing shared Cargo target and lock, `-j2`, no new debug incremental cache or broad PDB-producing build.
- Automatic historical compaction remains authorized only through managed retention and existing pins; no ad-hoc deletions.

## Four-hour sequence

| Elapsed | Root/native coordinator | Claude |
| --- | --- | --- |
| 0–60 minutes | Verify evidence and launch a frozen paired comparison: starting actor, selected pipeline actor, best batch actor and late pipeline actor on the same 64 fresh cases; maximum 260 calls including four exposed regression controls | ACH-1175 offline curves/cohort/diagnostic audit; ACH-1176 shutdown and preflight investigation; ACH-1177 opening executor/binding review |
| 60–120 minutes | Review paired wins/losses and qualification limits; preregister a small experiment only after choosing a supported hypothesis | Deliver operational repairs and tests; ACH-1178 design a competence-preservation experiment without silently changing optimizer lineage |
| 120–180 minutes | Review existing guard/profile deliveries, freeze current opening binaries and qualify the next opening gate under a new small contract | Review pressure-v2 fixture invariants and produce a concrete native-run handoff; repair proven opening defects within claimed scope |
| 180–240 minutes | Integrate focused checks, inspect selected replays, review any mini-training outputs, and deliver the next campaign command plus remaining gates | Independent review of integrated changes; archive only reviewed complete tasks |

## Review focus

- Deadline cancellation is distinguished from unexpected native failure; cleanup grace cannot kill unaccounted active workers.
- Fresh evaluations freeze all actors and cases before observing results; unavailable or failed cases remain explicit and paired.
- Pending cohort inputs survive compaction and resume; actual PPO diagnostics, rather than synthetic zero statistics, remain available.
- Opening previews and native effective plans bind exact input bytes; mismatches never enter learning.
- Guard movement respects its occupation boundary while preserving in-range fire and ordinary raid pursuit.

## Tasks and acceptance

- [ ] ACH-1174: native coordinator freezes 64 fresh cases and four actor identities, registers at most 260 calls and publishes paired results, success/resource/time summaries, failures and exposed regression controls. First action is hash verification and a manifest; no outcome-based case replacement.
- [ ] ACH-1175: independent offline audit reports curves and per-case deltas, actual diagnostic coverage and cohort accounting; fixes no source without a new claim.
- [ ] ACH-1176: reproduce shutdown/preflight behavior with fake clocks/children, implement only demonstrated operational defects, keep absolute cutoffs and owned-process cleanup, and publish focused tests.
- [ ] ACH-1177: review existing executor/binding/guard delivery for native blockers; root owns Rust compilation and new native budgets. Produce exact commands and minimal fixes with RED/GREEN tests if needed.
- [ ] ACH-1178: derive a bounded competence-preservation experiment from evidence; distinguish actor selection from continuing optimizer state and fresh validation from exposed selection. Design first, no automatic guard or campaign changes.
- [ ] Root: integrate independent review, qualify source changes, then register a small opening or optimizer pilot according to the proven remaining gate. Do not manufacture qualification receipts or reuse exhausted budgets.

Progress and exact ownership are recorded in task pages and reports. Four hours is a work allocation, not a reason to run needless tests or wait idly for results.


## Execution checkpoint near02:25PST November2

Fresh64-case evaluation and four-update learning-rate controls completed without a qualified gain. Deadline shutdown/storage preflight repairs passed172 source checks and a separate live cutoff probe. Native controller profiling passed full trajectory/action identity checks and measured a World-dominated bottleneck. The construction/guard pipeline now completes the forward extractor and clears the captured factory-release trap, including native partial movement. Native path qualification covers408 static routes; the selected six orientations passed the separate live gate. The first real opening PPO reference/update/exact-resume pilot completed6episodes/1update; it exposed near-deterministic initial logits rather than reward-driven learning. A separately budgeted exploratory initialization then exposed neutral-feature loss accounting, repaired under1193 with pure tests/source review and fresh qualification pending at this checkpoint. No production model was promoted.

Claude delivered the operational repairs, allocator/routing fixes, executor/driver groundwork and RMS option. Codex helpers independently reviewed, found/reproduced the remaining defects, coordinated finite native work, and completed the final critical-path fixes where Claude follow-ups were unclaimed. Completed reviews are swept into the archive; unresolved pressure-fixture validity and future native learning ablations stay explicit on the live board. See the combined overnight review for full evidence and limits.


## Work block complete

The corrected exploratory opening pilot now passes six real episodes, one reward-informed actor/critic update, paired evaluations and exact resume without additional native/optimizer calls. The neutral-only accounting fix preserves the failed B rollout physics exactly and separates its one proven wreck death; actual unknown losses still refuse. All owned training/native children and Cargo reservations are finished. Completed task/review files were archived with all board links verified. The next scoped design/preparation job is ACH-1194; no day-scale campaign or model promotion was started.
