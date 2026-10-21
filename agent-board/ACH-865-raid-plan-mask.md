# ACH-865: bounded opt-in Raid plan-set probe

Status READY. Owner Claude. User authorizes next implementation step; root committed current work6c6c13b, training remains frozen independently. Implement now, no further design approval needed.

## Evidence and design

ACH-861 proves favorable Raid fails under learnedgeom6479 due Screen/Pincer60tickcycling; fixed Direct/Pincer win~889..985ticks. Implement an opt-in per-bot `raid_plan_mask: "no_screen"` with omitted/default `all`, scoped only to learned-policy Raid without a protected-asset success condition. Existing allowed plans/geometry/weights remain unchanged when absent. This is an explicit ablation, not a promotion or silent model correction.

Preserve existing public `action_mask` API/default semantics and implement a small option-aware mask/helper or narrow runtime filtering. Respect lifecycle/Withdraw/expiry/emergency-retreat and forced dwell masks; never create an all-false mask (e.g., currentScreen forced until dwell expires). No Screen removal on Defend/Hold/Delay/Withdraw or protected-asset goals. Other actions including legal Regroup must remain. Same actual mask must govern greedy, sampling, teacher, trace and PPO actor eligibility.

## Ownership

Own only core runtime.rs BotConfig enum/default+mask call, platoon_policy.rs option-aware helper if needed, relevant new core tests, runner artifacts.rs optional per-bot manifest disclosure, new runner mask-identity test, report ACH-865-report.md. Can export enum via existing lib reexport if needed. Root owns new scenarios/config/preparer changes/docs/mainresults/native evaluation. Do not change reward.rs, MiniBAR, formation/movement, learned feature/action dimensions, model weights or production defaults. No git commit/staging.

Nondefault serialized flag must affect config fingerprint; absent/explicitall preserve old config bytes/fingerprint/executor IDs. Manifest should disclose option (nondefault or existing resolved metadata) without mislabeling changed action set as old weights training. Training bundles already hash bot configs; newmask should naturally bind resume. If straightforward reject nondefault on unsupportedpolicy, document; avoid unrelated restriction changes.

## Required verification

RED/GREENfocused tests: old masks bitidentical on default, unknownflag rejected, all omission roundtrip, nonRaid/protected/lifecycle/dwell masks unchanged or nonempty, freshfreeRaidNoScreen legal Direct/Pincer/Regroup, runtime greedy/sampling traces excludeScreen oncefree; side0flag fingerprintdiff/oppositionunchanged. Run focusedcore/runner tests, strictclippy for owned tests, fmt. Set CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 to avoid disk growth. No fullworkspace/release build (root owns once source returned).

Stop after implementation/report so root can run native matched10case controls with geom6479 Assigned, then Line onlyifuseful. Any native gain must retain original missions/deadlines/stats, goals and casualties versus fixed controls. Publish any regressions.

## Root integration finding: revise non-Learned rejection before handoff

Root read the trainer: `prepare_cases` calls PreparedEpisode::new(config) BEFORE model injection; scenario templates are Coordinated. Also `evaluate_baselines` clones each scenario then sets fixed policies but preserves raid_plan_mask. Therefore the new non-Learned rejection prevents both normal CLI --platoon-model scenario load and training/baselines. Root approves/requests a narrower rule: remove the new non-Learned rejection and treat the option as configured but effective only in the existing Learned branch. Keep fixed policies usable and unchanged with the flag (like other inactive options). No forced policy change in the preparer. Change the focused rejection test to prove fixed controls remain valid/unchanged; add one meaningful tiny ach-train integration test for fresh PPO training+baseline evaluation with original Coordinated scenario templates carrying no_screen. Own that new test only in ach-train; no trainer/reward implementation edits. Update report and root status when returned. Root owns tools/preparer extension (12tests now pass), release build and full native qualification afterward. Do not commit.
