# ACH-867 report: no-Screen option no longer blocks preparation or baselines

Status: DONE. Owner: Claude sub-agent. No Git write was run. Logs: `runs/ach-867/`. Source ownership returns to root.

## Verdict
The ACH-865 rejection of `raid_plan_mask != all` for non-Learned policies is removed. The option stays configured and serialized (so the config fingerprint still differs) but acts only in the existing Learned mask branch. Fixed policies ignore it and produce byte-identical decision output. Fresh native PPO preparation plus the six fixed baselines now succeed on the original Coordinated authoring templates carrying `"raid_plan_mask":"no_screen"`.

## Root cause (confirmed)
`ach-train::prepare_cases` calls `PreparedEpisode::new(&config)` on the authoring template (not Learned) before any model is injected, and `evaluate_baselines` clones the case config, overrides only `platoon_policy`/`platoon_model` with a fixed policy and keeps `raid_plan_mask`. The runner's `load_scenario` also validates before the `--platoon-model` override. Each of those paths hit `HierarchyBot::new`'s new `InvalidInput`.

## Changes
- `crates/ach-core/src/runtime.rs`: deleted only the `!raid_plan_mask.is_all() && platoon_policy != Learned` rejection in `HierarchyBot::new`. Unknown-value rejection (serde) is unchanged; the Learned mask site is untouched.
- `crates/ach-core/tests/raid_plan_mask.rs`: replaced `restriction_is_rejected_for_non_learned_policies...` with `fixed_policies_accept_the_option_and_ignore_it`: for Legacy, Coordinated, Direct, Screen, Pincer and Regroup it runs 401 ticks with a contact and asserts the serialized `BotStep` (commands and decision record) sequence is identical with and without `no_screen` (and that real commands were issued), the config bytes (fingerprint input) differ, and the value round-trips.
- NEW `crates/ach-train/tests/raid_mask_preparation.rs`: tiny scenarios (max 20 ticks, train+development, seeds 7/11) with side 0 Raid, `platoon_policy: coordinated`, `raid_plan_mask: no_screen` on disk; `gradient_training::run_new` (PPO, hidden 2, 1 iteration, 1 epoch) must succeed; asserts all six baselines (legacy, coordinated, direct, screen, pincer, regroup) have episodes and zero invalid episodes and 1 completed iteration. No real training.
- `crates/ach-runner/src/artifacts.rs`: the manifest `action_set_overrides` entries previously claimed "learned-policy Raid ... Screen unavailable" even for a fixed-policy bot, which this change newly permits. Entries now carry `"active"` (true only for Learned); inactive entries read scope "inert: this side's platoon_policy is not learned, so the setting is ignored and actions are unchanged" and weights "not applicable; no learned policy on this side". Learned wording is unchanged. Default manifests still have no `action_set_overrides`.
- `crates/ach-runner/tests/raid_plan_mask.rs`: the former "unsupported policy fails" case became "fixed policy accepted, fingerprint differs, disclosure inert"; asserts `active` true for the learned case.
- `agent-board/ACH-865-report.md`: obsolete rejection claims updated to final behavior (design bullet, line refs, coverage list, wiring note, manifest description).

## RED (before the runtime change)
- `cargo test -p ach-core --test raid_plan_mask`: 6 passed, 1 failed: `fixed_policies_accept_the_option_and_ignore_it` panicked `fixed policy accepts the option: InvalidInput` (`runs/ach-867/red-core.log`).
- `cargo test -p ach-train --test raid_mask_preparation`: failed `no_screen on a Coordinated template must not block preparation or baselines: "InvalidInput"` from `run_new` (`runs/ach-867/red-train.log`).

## GREEN (after the change and the last rustfmt pass)
Env: `CARGO_TARGET_DIR=D:\code\BAR\adaptive-command-hierarchy\runs\ach-809\target CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0`; free space stayed at 3.8 GB (never under 2 GB).
- `cargo test -p ach-core --test raid_plan_mask`: 7/7. `cargo test -p ach-runner --test raid_plan_mask`: 1/1. `cargo test -p ach-train --test raid_mask_preparation`: 1/1 (`green-focused.log`).
- `cargo test -p ach-core`, `-p ach-runner`, `-p ach-train`: all test results ok, no failures (`green-full.log`).
- `cargo clippy -p ach-core -p ach-train -p ach-runner --all-targets -- -D warnings`: clean (`clippy.log`). `cargo fmt -p ach-core -p ach-train -p ach-runner --check`: clean.

## For root
- Native probe/prep may now keep the original Coordinated templates and add `raid_plan_mask: "no_screen"` for the learner side (no forced policy needed); the runner path (`--platoon-model` override) validates fine too.
- Manifests of any run with the option include `action_set_overrides[i].active`; check it is true for the learned side in matched controls.
- Not run: whole-workspace/release builds, the runner CLI end to end with `--platoon-model`, and `ach-minibar` tests (unchanged crate). Root owns the final full checks and commit. Files touched by this task: the six files listed above plus my index row; `cargo fmt` may have reformatted nothing else (git status unchanged set).
