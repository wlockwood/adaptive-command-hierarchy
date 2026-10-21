# ACH-865 report: opt-in Raid no-Screen plan mask

Status: DONE (implementation and focused verification; native qualification is root's). Owner: Claude sub-agent. No Git write was run. Logs: `runs/ach-865/`.

## Verdict
A per-bot `raid_plan_mask: "no_screen"` now removes Screen from the learned-policy actor mask for free Raid decisions that have no protected-asset goal. The omitted/`"all"` form is byte-, fingerprint-, executor-ID- and behavior-identical to before. One mask site feeds greedy, sampling, teacher, trace and PPO. Weights, features and the 4-action dimension are untouched.

## Design
- `RaidPlanMask { All (default), NoScreen }` in `crates/ach-core/src/runtime.rs` (snake_case serde; unknown values rejected by serde, and `BotConfig` already has `deny_unknown_fields`). Field `raid_plan_mask` on `BotConfig` uses `#[serde(skip_serializing_if = "RaidPlanMask::is_all")]` and the struct-level `#[serde(default)]`, the same pattern as `travel_formation` / `destruction_evidence` / `withdrawal_approach`.
- `platoon_policy::action_mask` is unchanged (public API/default semantics). New `platoon_policy::action_mask_with_raid_plan_mask(order, s, ctx, option)` calls it, then clears Screen only if: option is `NoScreen`, `order.kind == Raid`, `order.success` is not `ProtectUntil`, Screen is currently legal, and at least one other action is also legal. So lifecycle/deadline/expiry/asset-loss/Withdraw masks (`[F,F,F,T]`) and forced-dwell masks (single action, including a forced Screen) pass through untouched, the result can never be all-false, and it can never enable an action that `action_mask` disallowed. Free Raid yields `[true,false,true,true]` (Direct, Pincer, Regroup).
- Final behavior (ACH-867): `HierarchyBot::new` accepts `raid_plan_mask` with any `platoon_policy`. The setting is consulted only in the Learned mask branch; fixed policies (Legacy, Coordinated, Direct, Screen, Pincer, Regroup) ignore it and produce unchanged actions, while the serialized config (fingerprint) still carries it. The original ACH-865 rejection of non-Learned policies was removed because `ach-train::prepare_cases` builds `PreparedEpisode::new` from Coordinated authoring templates before injecting models and `evaluate_baselines` retains the setting on fixed-policy clones; the runner also validates before its `--platoon-model` override. Unknown values are still rejected by serde.
- Runner manifest (`crates/ach-runner/src/artifacts.rs`): each bot's resolved `raid_plan_mask` is shown in `configuration.bots[i]` (same style as `travel_formation`), and a top-level `action_set_overrides` array (side, value, `active`, scope, weights note) is emitted only when some bot is nondefault. ACH-867 added `active`: true for a Learned side (scope as above, "weights unchanged; action set restricted, not equivalent to old-weights training or evaluation"), false for a fixed-policy side (scope starts "inert", weights note "not applicable"). Executor ID and bundle are deliberately unchanged: the fingerprint binds the option through the serialized config bytes (omitted when default, present as `"raid_plan_mask":"no_screen"` otherwise).

## Files and lines changed
- `crates/ach-core/src/runtime.rs`: enum 144-158 (L148 `RaidPlanMask`, L153 `is_all`); field 220-221; default 255; (ACH-867 removed the non-Learned rejection that was at 325-327); mask call 814-819 (the only mask-construction site).
- `crates/ach-core/src/platoon_policy.rs`: helper 218-240.
- `crates/ach-runner/src/artifacts.rs`: resolved value 290; override disclosure 292-313 and 314-316 (manifest insertion).
- New tests: `crates/ach-core/tests/raid_plan_mask.rs` (7 tests), `crates/ach-runner/tests/raid_plan_mask.rs` (1 test).
- `agent-board/index.md`: own row only. No lib re-export change needed (`pub use runtime::*` already exports the enum).
- Note: the task text says "ach-minibar runner artifacts.rs"; the file is actually `crates/ach-runner/src/artifacts.rs`, and the runner test crate is `ach-runner`.

## JSON form
Bot config: `"raid_plan_mask": "no_screen"` (alongside `"platoon_policy":"learned"` and `platoon_model`). `"all"` or absent is the old behavior and is omitted on re-serialization. Example for side 0 of an EpisodeConfig: `{"bots":[{"platoon_policy":"learned","platoon_model":{...},"raid_plan_mask":"no_screen"},{...}]}`.

## Mask sites audited
Only `runtime.rs` L814 (formerly `action_mask(order, s, self.plan_context)`) builds an actor mask. Everything downstream consumes that array: teacher fallback (`mask[desired_teacher]`, else first legal), `probabilities(&logits,&mask)` for sampling, `model.choose(&input,&mask)` for greedy, the `PolicyDecision.mask` trace, and ach-train's PPO/supervised paths (`gradient_training.rs` 421-424, 835-849, 889, 994-998, 1112, 1180) which read `decision.mask` from the trace (eligibility is "more than one legal action", so a free Raid keeps 3 legal). `features()` is unchanged (still sees the same inputs). The mission-revision reset of `plan_context` (L773) is unaffected. No other caller of `action_mask` exists in the workspace crates (checked `crates/*/src`).

## Verification
Env for every run: `CARGO_TARGET_DIR=D:\code\BAR\adaptive-command-hierarchy\runs\ach-809\target CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0`; free space was 4.4 GB before, 3.8 GB after (never under 2 GB).
- RED core (`cargo test -p ach-core --test raid_plan_mask`, filter temporarily neutralized with `if false &&`, then restored): 3 failed (fresh free Raid mask `[T,T,T,T]` vs `[T,F,T,T]`, dwell-end mask, runtime greedy trace), 4 passed. `runs/ach-865/red.log`.
- RED runner (`cargo test -p ach-runner --test raid_plan_mask`, manifest disclosure temporarily disabled, then restored): failed on the missing `configuration.bots[0].raid_plan_mask`. `runs/ach-865/red-runner.log`. (An earlier red attempt hit a bug in my own expected-fingerprint expression, fixed to hash the typed config; not a product failure.)
- GREEN core: 7/7 pass. GREEN runner: 1/1 pass.
- Full regression: `cargo test -p ach-core`, `-p ach-runner`, `-p ach-minibar` all exit 0 (`green-core-all.log`, `green-runner-all.log`, `green-minibar-all.log`); `cargo check -p ach-train --all-targets` OK.
- `cargo clippy -p ach-core -p ach-minibar -p ach-runner --all-targets -- -D warnings`: clean (`clippy.log`). `cargo fmt --check -p ach-core -p ach-runner`: clean, run after the last edits; the final test runs followed the last rustfmt pass.
- Coverage of the required list: default masks bit-identical over a grid of 5 kinds x protected x ticks x plans x dwell starts (`all_is_bit_identical...`, which also asserts no empty mask and no newly enabled action); unknown values (`screen`, `No_Screen`, `none`, empty, null, and runner-level `no_pincer`) rejected; `all` omission roundtrip including byte equality; non-Raid, protected-asset Raid, lifecycle, deadline, expiry, Withdraw and forced-dwell (including forced Screen) masks; fresh free Raid yields Direct/Pincer/Regroup; runtime greedy, sampled and teacher-rollout traces over 400 ticks never choose Screen and sampling probability of Screen is 0 (the control `all` run picks Screen first, proving the test model is Screen-biased); side-0 flag changes the fingerprint while executor ID, bundle and bot 1 config are unchanged; side-1 flag leaves bot 0 unchanged; (ACH-867: this last item was replaced) non-learned policies accept the flag and ignore it, with byte-identical decision output.

## Identity and fingerprint behavior
Absent or `"all"` produces identical serialized config bytes, so the v2 fingerprint `fnv1a64((executor, config))` and executor IDs are identical to before (the runner test recomputes the fingerprint independently from typed config bytes). Nondefault adds `"raid_plan_mask":"no_screen"` to that side's bytes and so changes the fingerprint only; opposition config/fingerprint contribution is unchanged. The manifest `configuration` shows the resolved value for all bots, which does add a `"raid_plan_mask":"all"` key to manifests of default runs (manifest display only, not hashed; all existing runner tests still pass). Training bundles hash bot configs, so resume binds to the mask naturally; this was not exercised in an ach-train test.

## Limitations
- This is an ablation: the loaded weights were trained with Screen available, so the renormalized 3-action policy is off-distribution. Report it as such, not as promotion or a model correction.
- Screen is only removed when free; a plan already in a Screen dwell finishes it. Because Screen cannot be chosen under the option, this only arises if a Screen plan is already running (e.g., config handed over mid-run), not in fresh runs.
- It only affects the actor mask. The planner's own expert/teacher (`Coordinated`) may still want Screen; the teacher falls back to the first legal action (Direct), as with any masked teacher action.
- No CLI flag was added (runner `main.rs` not owned); the option is configured through bot JSON only.
- Protected-asset Raids and every non-Raid mission keep Screen; Defend/Hold/Delay/Withdraw are intentionally unchanged.
- Manifest keys added: `configuration.bots[i].raid_plan_mask` always, `action_set_overrides` only when nondefault.

## Root: native qualification wiring
1. Build the runner from this source (root owns release/whole-workspace builds).
2. Author the native scenario/config so the learner bot (side 0 in the geom6479 Assigned controls) carries `"raid_plan_mask":"no_screen"` with the same `platoon_policy:"learned"` and unchanged `platoon_model` weights; leave the opposition and all other fields identical to the fixed Direct/Pincer and old-weights controls. If the preparer generates configs from templates, add a pass-through for this key (unknown spellings are rejected; non-learned policies accept and ignore it).
3. Run the matched 10-case controls with geom6479 Assigned, then Line only if useful; compare against the fixed controls retaining original missions, deadlines, stats, goals and casualties. Publish regressions.
4. Check each result's `manifest.json`: `action_set_overrides[0].side == 0`, `raid_plan_mask == "no_screen"`, a fingerprint different from the all-action control, and the same `executor_version`. Do not label the result as old-weights training.
5. Any training continuation must use a new bundle (bot config hash changes), not resume the all-action one.
