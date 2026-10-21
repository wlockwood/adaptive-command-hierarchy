# ACH-941: source-only paced Screen-search candidate

Status: **implemented in isolation; source and ACH-809 debug-cache ownership returned to root for freeze and ACH-942 native qualification**. No main/sibling edits, release build or native episode. ACH-934 and all ACH-935 rejection evidence remain unchanged. This candidate is not promoted.

The fourth explicit option, `raid_screen_search: "paced"`, adds the existing unchanged ApproachPacer to Coordinated Screen search. It paces continuously across Screen/Hold and Screen/Engaged while the selected plan remains Screen. Exact scope: Coordinated execution, nonlegacy policy, live target-matched Raid/Destroy, Reposition plus ChangeFormation, before deadline/expiry. Blind geometry and current in-region contact handoff otherwise reuse ACH-934. Paced's geometry additionally requires ChangeFormation; the three earlier modes retain their frozen predicates.

Runtime collects formation goals for all eligible Screen members without converting blind Hold intent to Engage. It applies the pacer once across squads before CombatPositioner and passes existing held membership into positioning. Stage/current-contact changes do not reset pacing. Plan departure, permission/lifecycle loss and new mission keys clear the schedule through the existing disabled/reset paths. A changed owner or epoch of a surviving goal member conservatively clears the old schedule; ordinary disappearance/death only prunes members through the existing pacer, preserving surviving holds and released latches. No scout-death or episode-time refresh remains.

The pacer implementation, ETA formula, all constants, cohort rules, one-shot release, firing/exposure release, stall watchdog, hold cap and deadline reserve are **byte-identical** to the frozen baseline. Historical, ordinary Synchronized, Direct/Pincer/Regroup and existing options retain their behavior. No target authority, policy mask, plan/stage, learned weight, feature, reward, native physics, stats, goal or deadline change was made.

## Evidence

The initial meaningful RED (`runs/ach-941/red-runtime.log`) used an observed-factory Raid and then a real runtime Screen/Hold transition. The old plumbing left the fast member unheld; the test expected unit1 to be held. GREEN verifies the hold and final positioner output cannot advance it, with unchanged mission and owner authority.

The source review caught an overbroad draft token reset when a scout disappeared. `red-casualty-reset.log` mutation-checks that draft: a third member's death incorrectly restarted an already released survivor. The corrected implementation passes, retains stage/contact continuity, and verifies a surviving member's changed epoch establishes a new-authority hold point rather than retaining its old point. The overbroad draft is not in the candidate patch.

All306 legal recorded ACH-905 frames also exercise Paced. The Direct prefix through tick59 is byte-identical to frozen Coordinated. At60 the recorded-input run holds Pawns7296/7300, Blitz7297, Rocketeer7298 and Shellshocker7301 while Centurion advances. At155 and165 the fast three and Shell remain held, Rocketeer remains released across scout death. At305 only the fast three remain held. These are replay-fed source outputs, **not physical counterfactual trajectories or firing proof**; the new mode would change subsequent native observations and motion.

The frozen Off/Advance/Coordinated controls compare every serialized command+decision byte over all306 input frames, using FNV-1a digests captured before adding pacing behavior:

| Mode | Frozen digest |
|---|---:|
| Off |15978797995237999981 |
| Advance |14295440718792413129 |
| Coordinated |13415523447037156674 |

Other controls cover Screen-to-Engaged-to-Screen contact flicker; released member non-rehold; removal of Reposition/ChangeFormation; expiry; Withdraw revision; departure to Direct/Pincer/Regroup/Legacy; Historical/Synchronized; earlier search modes; owner/epoch change; and actual155/305 search geometry plus current-factory handoff for Paced. Existing public pacer tests preserve safety releases, detached/stalled support, finite holds, deadline reserve and unknown/imprecise-contact semantics.

Final validation:

| Check | Result | Log |
|---|---:|---|
| Core library (six new runtime tests) |83 passed |`runs/ach-941/core-tests.log`, strengthened authority assertion in `focused-runtime.log` |
| Public planner / existing mask / search / v3 / existing pacer |25 /7 /5 /11 /14 passed |`core-tests.log` |
| Runner identity |4 passed |`identity-tests.log` |
| Preparer |15 passed |`preparer-tests.log` |
| Strict core library/tests and runner binary Clippy |passed |`clippy.log` |
| Changed Rust files, edition2024 rustfmt |passed |direct check |
| Explicit-directory scratch patch reconstruction and whitespace-error reverse check |passed |`candidate-source.json` |

Total164 passing tests; no native episode test was run. Debug/test profiles used debug info0, `CARGO_INCREMENTAL=0` and the shared ACH-809 target. Source mtimes were refreshed before Cargo reuse to avoid the known cross-worktree cache issue. The new private Rust test module includes the already source-owned JSON fixture by a relative source path; no ignored runs-file dependency was added.

Runner disclosure/fingerprint now recognizes Paced, records unchanged pacing bounds and held membership, and leaves existing mode disclosures intact. Selected-side preparer `--raid-screen-search paced` is accepted; opponent, omitted/default behavior and old modes retain existing tests. Executor/bundle identity remains unchanged; serialized non-Off configuration binds the explicit mode.

## Portable handoff

Base Git commit: `f5aa4329fe314e375f0f8ba9025b6cb6317fc629`. Exact145-source baseline restored from `runs/ach-934/ach-source.zip`, SHA256 `d22748dd0e1f38cf65f82e77ea3538284f5160a14ef4eea90c56d6a2d201fe13`; restoration receipt `runs/ach-941/baseline-source.json`. All unowned baseline files, including `brains/sync_approach.rs`, retain baseline hashes. Read-only dependency junction: `runs/ach-941/minibar` to the sibling; no junction contents were written.

Incremental patch against that frozen baseline: `runs/ach-941/paced-screen-search.patch`, SHA256 **`0869086d2744312e068995bf6f09e71e6a86183c796062c30506ef6eead9e9e7`**. It reconstructs all seven normalized candidate contents in `runs/ach-941/patch-check` using explicit root-relative `git apply --directory`; it is not a patch against main or rejected ACH-929/913/919. Before/after hashes are in `runs/ach-941/candidate-source.json`.

Owned candidate paths relative to `runs/ach-941/wt`:

- `crates/ach-core/src/runtime.rs`
- `crates/ach-core/src/brains/platoon_plan.rs`
- `crates/ach-core/src/runtime_screen_pacing_tests.rs` (**new**, include in freeze)
- `crates/ach-core/tests/raid_screen_search.rs`
- `crates/ach-runner/src/artifacts.rs`
- `tools/prepare-motion-experiment.py`
- `tools/test_prepare_motion_experiment.py`

The unchanged portable fixture remains `crates/ach-core/tests/fixtures/ach905-screen-search.json`. Root owns release/freeze and ACH-942's predeclared matched native gate: reproduce ACH-935 Coordinated, then measure Paced's actual holds, motion, first damage/launch/death, support arrival, spacing, reversals, original deadline/goal and casualties<=3 with all six main launchers. Pacing can fail through its unchanged releases or inaccurate nominal ETA. Such failure must remain visible; source activation and a replay-fed hold are not native survival or learned-policy gains.
