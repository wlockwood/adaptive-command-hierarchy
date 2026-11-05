# Extended training readiness

Status: ACTIVE, Codex. User requested continuing until an extended training campaign can be meaningful. Existing mission goals, per-case casualty constraints, physical unit data and production defaults stay fixed.

Latest retained result: [ACH-1030](ACH-1030-reference-preserving-bootstrap.md) adaptive seed 127 passes all 40 historical goal/casualty checks and 12/28 new cases, versus its fixed-center baseline's 10/28. The two new successes are combat seeds in one Raid geometry, not two independent geometries. No individual case adds losses; totals improve 88 to 84 on the new cases and 51 to 50 on historical cases. Seed 131 regresses historical checks and is rejected. The retained model is a research bootstrap, not a production policy. [ACH-1033](ACH-1033-full-retention-learning.md) now binds all 68 exposed cells inside training before considering a longer competence campaign. E3 is untouched.

The completed decision-coverage/headroom studies show two concrete limits: the v1 policy lacks target, sight, strength and spacing information, and rank-ES moves its center into infeasible behavior. Small uniform perturbations cannot reach Pincer from the Direct-teacher initializer. Earlier held-out sets are consumed; their results cannot select new models.

Bounded implementation in existing interfaces:

1. Add an explicitly versioned 64-input platoon policy: existing 43 values unchanged plus 21 legal tactical inputs. Migrate v1 weights by appending zeros, preserving exact initial logits and choices. Runtime dispatches by model schema. Own effective sight is observed through the adapter; no hidden enemy state or native engine edits.
2. Add opt-in deterministic antithetic elitist search. Named input-weight/output-bias scales let new inputs and suppressed plans explore without scrambling the inherited network. Adaptive center adopts an evaluated feasible improvement and otherwise stays fixed; fixed-center mode provides an equal-budget random-search control. Old ES configs/checkpoints retain their default algorithm and serialization.
3. Correct infeasible-reference semantics: an infeasible bootstrap is clearly labeled and does not publish a certified safe policy. First feasibility wins regardless of clock; once feasible, retain all case gates/caps.
4. Freeze a fresh 28-cell optimization curriculum and a separate 16-cell final evaluation set before running either. Preserve all failures and legal-witness requirements. Baseline migration and old runtime behavior must pass native parity before training.

Pilot: two paired search seeds, population 16, 16 generations per adaptive/null arm, common migrated review model; base sigma .01, new input-weight sigma .1, Pincer output-bias sigma 1.5. Each adaptive/null arm receives the same 256 proposals per seed, with reference counts separate. Use native worker throughput and bounded outputs. If baseline competence fails, record bootstrap separately rather than dropping cases. Keep a known competent legacy guard set outside every proposed promotion.

Readiness requires real feasible improvements in both adaptive seeds, measurable advantage over the matched null, retained old guards, useful plan/feature coverage, and a fixed choice before final fresh evaluation. Review replay participation, spacing and legal witness evidence. If this gate fails, continue diagnosing the measured limitation; do not simply launch a longer copy of the failed recipe. The eventual extended campaign must have finite limits, exact resume, actual process exit receipts, useful progress and storage bounds.

Ownership: [policy interface](ACH-1020-policy-interface-v2.md), [search](ACH-1021-feasible-search.md), [curriculum](ACH-1022-extended-curriculum.md). Root owns build orchestration, experiment execution, final integration and this ledger. Preserve concurrent Claude ACH-1018 source/report changes.

## Verified progress and competence continuation

Initial workspace checks passed 676 tests with one ignored; focused search/override and journal recovery checks also pass, as does strict Clippy before the later witness intervention. The source-bound pilot runtime is ACH 4614553565b96051 with native c66ab00f98ca2d39. Native parity passes all 80 comparisons: both old v1 and migrated v2 exactly reproduce the previous selected model's 40 original/stress summaries, clocks and final state hashes.

Fresh baseline completes 10/28 cases. All failures remain. Fixed Direct and Pincer controls complete 14/28 and 15/28 respectively, establishing useful but incomplete plan headroom. Add the original twelve exact-seed guard cells inside optimization using scenario_seed_overrides, giving 40 cases per proposal; train/development are both exposed optimization data. E3 remains unexecuted.

The paired 16-generation screen completed all four arms with actual owned exits zero, 41,120 episodes. Adaptive seeds reduce the initial 18 failed-case predicates to seven and six, versus nine and eight for the paired fixed-center nulls. No model is fully feasible: casualty caps also remain violated. Artifacts are explicitly bootstrap search-policy.json; no certified safe-policy.json exists and no promotion/evaluation occurred.

Ruling: continue the identical frozen-runtime paired competence probe to generation 64, 48 additional generations each, preserving reference rows and every cap. This adds 122,880 episodes without recreating references. Snapshots at generation 16 and the declared continuation plan are under runs/ach-1019. It does not satisfy the final readiness/promotion gate yet.

Independent review also found the inherited interruption window during artifact publication. The new pending-generation journal is implemented and fault-injection/native resume tests pass; it is not silently injected into the already running frozen pilot. A fresh final runtime will bind that recovery fix. The [watcher](../../tools/watch-safe-tempo.py) now correctly counts proposal-only search work, seed overrides and bootstrap state, and stops at chunk/owned process completion; all 27 Python tests pass.

The [hard Raid diagnosis](ACH-1026-hard-raid-diagnosis.md) exposes an execution-level sight-ring mismatch. [Default-off sight support](ACH-1027-target-sight-support.md) is being qualified separately. Original frozen scenario bytes stay unchanged; derived overlays will record the sole execution-option addition if the new controller is tested. Claude can independently implement the [bounded campaign supervisor](ACH-1025-safe-campaign-supervisor.md).

## Follow-up competence experiment

All four first-pilot arms completed 64 generations (164,000 optimization/reference episodes total). Adaptive seed 131 reached six failed cases and four excess losses; its incumbent stopped improving after generation 12. Neither adaptive seed became feasible. E3 remains unexecuted. More identical training is not justified.

The first default-off witness prototype preserved all 80 default parity states but failed 13 of the 40 old individual casualty caps despite improving fresh goals from 10/28 to 13/28. Those failures and frozen binaries remain under runs/ach-1019/witness-runtime and witness-guards; this prototype is not qualified. Diagnosis found unbounded remembered-factory reacquisition before ordinary engagement. The corrected variant adds the same engagement gate as current-contact allocation and avoids redundant witnesses when an authorized short-range unit approaches its normal sight-preserving station.

The next search variant adds opt-in bootstrap_reward_tiebreak: only equal complete infeasible keys may prefer larger sum of the existing raw reward. Hard goal/casualty key dominance and feasible clock selection remain unchanged. It is a new declared probe, not a reinterpretation of the completed pilot. Corrected execution and search must pass source/native qualification before new training; old per-case caps remain binding.

## Additional bounded probes

The opt-in dense tie-break comparison completed all four 32-generation arms with owned exits zero: 82,080 episodes. Adaptive seeds ended with seven/six failed goal predicates, versus eight/eight for fixed-center controls. Best adaptive seed 131 still has four excess casualties and stopped adopting at generation 12. No safe policy was published. These results do not justify extending this recipe.

Two 16-iteration v2 PPO probes used the same migrated initializer and default executor, initial-reference actor advantages, temperature 2, actor learning rate 0.000075, and optimizer seeds 157/163. Temperature 2 deliberately explores the inherited suppressed plans; it is a new diagnostic, not a validated optimum. Fresh-only training completed 1,128 episodes. Raw iteration 16 improved fresh goals from 10/28 to 14/28 in both seeds, but old exact 40-cell qualification fell to 36/40 and 35/40 with 22 and 20 casualty-regressing cases. Both candidates are rejected.

A separately declared rehearsal control appended the three preserved old training and three old development families, retaining every fresh case and every hyperparameter. PPO lacks scenario-specific seed overrides, so those added families use fresh global seeds rather than historical exact seeds. It completed 1,620 episodes; raw iteration 16 scores 14/28 and 12/28 fresh, 36/40 and 38/40 old, with 19 and 14 casualty-regressing cases. Scalar development selection also fails retention. No extension or promotion. Each probe separately qualified all predeclared raw 0/8/16 plus development-selected unique actors (476 calls per probe); all 952 child calls verified transport/process identity with zero native order rejects.

Static Direct/Screen/Pincer/Regroup selectors score 14/7/15/4 of 28 fresh cases. Ten cases fail all four fixed selectors, which does not prove dynamic-plan impossibility. ES's best bootstrap completes 22/28 fresh cases and all 12 internal old goal checks; its six remaining goal failures are three rocket/artillery Raid families after short-range observers die. That is why sight-support execution remains the next targeted intervention.

Current pre-refactor source qualification: 691 workspace tests passed, one ignored; strict Clippy passed. Every default native parity comparison remains exact (80/80). Frozen runtime ACH 5b5ea36931555e3c, MiniBAR c66ab00f98ca2d39. E3 remains unexecuted. Summary receipts are tracked in design-docs/experiments/ach-1019; detailed bound binaries, failed models and per-case outputs remain in runs/ach-1019.

## Qualified tooling checkpoint and current execution experiment

The multiscale proposal-size comparison completed 82,080 episodes with actual exits zero. Adaptive keys end at 8 failed cases / 13 or 17 excess losses; the nulls have 9 failed cases / 7 or 8 excess losses. This is worse than the previous broad adaptive result. No extension; preparation defaults retain broad scales. The optional interface and exact-resume tests remain for explicit future experiments.

The [native sight diagnosis](ACH-1028-report.md) played exactly three new source-bound replays through completion. Ringed's probe needlessly redirected a unit whose actual preceding authorized ordinary station was already inside sight; it gave no LOS-time benefit and added a casualty. Low-sight factory damage improved from 7.58% to 29.06% in the third prototype, but repeated armed-focus changes erased the observer constraint. This corrects an earlier assumption that target damage was unchanged; goals/loss-only change tables had hidden the partial damage improvement.

Witness4 now recognizes matching actual ordinary stations and retains an already authorized observer across competing contacts, preserving the peers' current combat focus and the observer's standoff, authority and superiority guards. A regression first reproduced the erased job, then passed with the correction. Independent source review found no blocker. All 702 workspace tests pass (one ignored), formatting and strict Clippy pass; new frozen runtime ACH 5a315e4d19c39001 / MiniBAR c66ab00f98ca2d39. Native default parity is 80/80 exact, and all 40 historical goals and individual casualty caps pass with the option enabled. Fresh initializer goals are 11/28; some fresh failed cases have higher losses, so this is not a broad safety/competence qualification.

A separately declared four-arm 32-generation witness-on pilot is now running under that frozen runtime, with the same initializer, original physical cases/opponents/exact seed mapping and broad search scales. It has 82,080 planned episodes. Current-mode references remain truthful; because some fresh reference losses change under the new execution option, current-mode feasibility does not certify historical safety. Every original old 40 and original fresh 28 individual cap remains an external promotion gate. E3 remains unexecuted.

The [bounded workflow](../../docs/BOUNDED-TRAINING.md) now has preparation and supervisor tools. Preparation's three focused tests pass; all preparation-related Python tests total 35, plus 12 controller and 27 watcher tests. A real preparation-to-controller smoke completes four chunks / two seeds / 400 episodes with four actual zero exits, retains exactly 40 reference episodes per seed, stops at the generation limit, and stores frozen executable/model/resource bytes. The earlier direct-controller 400-episode smoke also passes; completed resume launches nothing extra. These are operational checks, not learned-policy promotion.

The witness-on continuation completed all four arms at generation 64 (164,000 total episodes) with actual exits zero. All remain internally infeasible; no further extension or G64 external qualification. Its full [receipt summary](../../design-docs/experiments/ach-1019/witness-g064-result-summary.json) distinguishes internal reference caps from original external retention limits.

The reference-preserving bootstrap passes 704 workspace tests, one ignored, strict Clippy and formatting before the separate scout port. Its four-arm 32-generation comparison completes 82,080 episodes and 272 external compact checks with zero process/transport errors. Every accepted proposal must preserve the reference's successful cases and individual casualty counts; missing outcomes, rejected orders and actor/referee disagreements cannot count as acceptable bootstrap evidence. Resume rechecks that invariant against the immutable reference. Partial-goal search artifacts remain explicitly uncertified.

The expanded preparation smoke freezes all 34 scenarios / 68 cells and completes four exact chunks across two seeds (680 episodes, 68 reference episodes per seed), with actual owned exits zero. The controller now bases patience on strict constraint progress at completed chunk boundaries; tiny equal-key reward adoptions remain diagnostic and do not prolong a campaign indefinitely. Legacy resumes receive one persisted patience window; chunk boundaries introduce up to one chunk of timing imprecision.

The current distinction is explicit: a longer competence research campaign requires retained baseline behavior and useful additional mission progress; complete current-case feasibility and fixed-choice E3 evaluation remain necessary for production qualification. The earlier full-feasibility gate was not met by any previous experiment. The full-retention comparison tests whether the new partial competence headroom is sustained, rather than treating unsafe wins as readiness.

Checkpoint for commit/push: the all-68 comparison completed 139,536 episodes, four owned zero exits, no reference regressions and no new mission successes beyond the 12/28 initializer. It is stopped without extension. The scout port passes 744 Rust tests, strict Clippy and 148 exact default native comparisons; its nine-cell opt-in screen adds mission/casualty regressions and remains default off. Focused Python checks total 57 (preparation 5, retention archive 6, controller 16, watcher 30). Current work is implemented and reviewable, while day-scale training and production qualification remain open.

## Tracking summary (2026-10-24)

Status: CLOSED / EXPERIMENT COMPLETE. Owner: Codex.

[Extended training readiness](ACH-1019-extended-training-readiness.md); integration, tests, native parity and paired pilot before a long campaign.

The bounded readiness experiments ended without extension; broader day-scale training and production qualification remain unapproved. The old ACTIVE label above is historical. See [ACH-1033](ACH-1033-full-retention-learning.md) for the completed full-retention comparison.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. Root alone owns the narrowly scoped MiniBAR routing correctness patch; helpers keep that dependency read-only. The exact patch is `patches/minibar-route-start.patch`, applied after automated approval; it changes the next campaign's identity. Claude is monitoring for defined tasks; Codex owns final integration. See [TODO](../../TODO.md) for the sequence.
