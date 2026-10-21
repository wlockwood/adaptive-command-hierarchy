# ACH-867: fix no-Screen option integration with training and CLI setup

Status READY. Owner Claude. Implement now; user authorized continued implementation. ACH-865 implementation is accepted as a prototype but root found this concrete blocker by inspecting call order.

`ach-train::prepare_cases` invokes PreparedEpisode::new(config) before injecting models. Authoring templates use Coordinated. evaluate_baselines clones cases and explicitly chooses fixed policies while retaining raid_plan_mask. Runner load_scenario likewise validates before --platoon-model override. Thus the new rejection of no_screen with non-Learned policy blocks standard preparation and baselines.

Remove only that new rejection, letting the option remain configured but act only in the existing Learned mask branch. Fixed policies ignore the setting and must produce unchanged actions. This is safer and narrower than teaching the preparer to force a policy or mutating all baseline configs. Root approves this routine interface correction.

Own runtime.rs rejection removal, focused tests/raid_plan_mask.rs replacement of unsupported-policy rejection with valid/unchanged fixed-policy coverage, a new ach-train tiny integration test proving fresh PPO preparation+fixed baseline evaluation on original Coordinated templates carrying no_screen. No actual trainer/reward changes. Add RED reproduction before removing rejection; run focused core and integration test, clippy/fmt. Use CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 and prior isolated CARGO_TARGET_DIR runs/ach-809/target to avoid root build race.

Update ACH-865 report obsolete rejection claims to final behavior and write ACH-867-report.md with testcommands/result. Return source ownership to root. No stage/commit, fullworkspace or release build. Root owns tools/prepare-motion-experiment.py and test_prepare_motion_experiment.py (new --raid-plan-mask flag12tests green), native24runprobe script alreadyprepared, and final fullchecks/commit.
