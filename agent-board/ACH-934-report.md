# ACH-934: opt-in Raid Screen search execution

Status: **source candidate returned to root for freeze and ACH-935 native qualification**. Implemented only in `runs/ach-934/wt`; no main, sibling MiniBAR, release binary, or native episode changes. Source and shared ACH-809 debug-cache ownership returned before this report. The rejected ACH-929 mask and ACH-913/919 turn changes are absent.

The candidate preserves learned Screen selection and adds `raid_screen_search=off|advance|coordinated`. Off is the default and omitted from serialized configuration. Advance moves the blind Screen front toward the retained observed stationary-factory search point using the existing front offset and authority fitting. Coordinated additionally hands Screen/Engaged squads to the existing Engage execution path when a legal current in-region contact returns. Neither source fixtures nor Engage membership establish actual firing or a native improvement.

## Bounded implementation

Advance requires exact coordinated execution, an active unprotected Raid with Destroy success matching its ordered target, Reposition permission, Screen plan/Screen stage, zero current contacts anywhere, and the existing retained factory search point. Current unknown contacts also suppress blind geometry. No new target, extrapolation, death evidence, timer, stage, action, mask, reward, weight or parent policy is introduced. Existing covers, lateral offsets, slots and region/map fitting remain in use. Geometry is recalculated after stage advancement so the actual Engaged-to-Screen transition at tick155 receives the new geometry immediately.

The planner option is an ephemeral argument to `update_with_execution_and_raid_screen_search`; existing `update` and `update_with_execution` APIs pass Off. Both actor and teacher planner calls use the new option. Coordinated handoff additionally requires ChangeFormation and a current contact inside the mission region; it applies only to Screen/Engaged. The qualified CombatPositioner retains final focus, firing-envelope, support, superiority and authority decisions. Advance does not alter membership.

Non-Off runner disclosures use contract `raid-screen-search-v1`, identify side and mode, and bind the mode into effective configuration identity. Executor/bundle identity is unchanged. The preparer accepts selected-side `--raid-screen-search`; omitted mode leaves the old receipt fields and command behavior intact, explicit Off removes that override, and the opponent is preserved.

## Portable evidence and tests

The source-owned fixture `crates/ach-core/tests/fixtures/ach905-screen-search.json` contains 306 legal actor frames, recorded feedback, ownership/rosters, deduplicated profiles and checkpoints0/60/155/305 from qualified ACH-905 C1 ringed43. Its provenance records original replay, decisions, actions, manifest, catalog and qualified source/binary hashes. Snapshot profiles are reconstructed before validation from the frozen catalog using the source adapter mapping; no hidden hostile positions are introduced. Runtime tests bind the episode-resolved mission target, matching `ach-minibar/src/runner.rs` rather than treating the manifest's unresolved `target:null` as the runtime target.

Recorded REDs:

- `runs/ach-934/red-geometry.log`: real tick155 expected front `(2400,768)` but the old implementation emitted `(1648,768)`.
- `runs/ach-934/red-handoff.log`: with the exact matching Destroy target and legal current exchanging factory continuation, removing the new handoff produced null focus rather than factory4294967306.

Final GREEN checks:

| Check | Result | Evidence |
|---|---:|---|
| Core library, including exact handoff scope gates | 77 passed | `runs/ach-934/core-tests.log` |
| Existing public platoon planner tests | 25 passed | same |
| Existing All/NoScreen mask tests | 7 passed | same |
| Qualified v3 transit separation tests | 11 passed | same |
| New public Screen-search tests | 5 passed | same |
| Runner motion/default/effective identity tests | 4 passed | `runs/ach-934/identity-tests.log` |
| Preparer tests, including selected side and CLI | 15 passed | `runs/ach-934/preparer-tests.log` |
| Strict core Clippy, library and tests | passed | `runs/ach-934/clippy.log` |
| Strict runner binary Clippy | passed | `runs/ach-934/runner-clippy.log` |
| Changed Rust files, edition2024 rustfmt check | passed | `runs/ach-934/format-check.log` |
| Portable patch reconstruction and whitespace check | passed | `runs/ach-934/candidate-source.json` |

The five new public tests cover actual155/305 front2400 and unchanged current60 geometry; all306 Off input frames reproducing qualified checkpoint plan/stage/ages/squads and complete positioning reports; old planner wrappers and Off serialization parity; negative execution/mission/target/permission/lifecycle/observation gates; current unknown contact flicker with unchanged plan/stage ages; existing boundary fitting; and separate Coordinated versus Advance/Off runtime handoff. The handoff continuation is explicitly a legal synthetic snapshot, not a native trajectory. Replay-fed new modes cannot prove future sensor, motion, contact, launch, casualty or objective behavior.

Commands used the isolated source, debug/test debug info0, and shared `runs/ach-809/target`; final checks used `CARGO_INCREMENTAL=0` after environmental cache metadata warnings from earlier cache cleanup. Final strict checks are clean. An initial format check used the wrong Rust edition and was discarded; the correct edition2024 check passed without source changes.

## Handoff and hashes

Base Git commit: `f5aa4329fe314e375f0f8ba9025b6cb6317fc629`. Exact qualified141 source archive SHA256: `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`. All unowned baseline file hashes match that archive. Tools are compared with the same Git base. Explicit root-relative `git apply --directory` check/apply reconstructed all seven owned paths in `runs/ach-934/patch-check`, then normalized contents were compared with the candidate; whitespace-error reverse apply-check passed.

Patch: `runs/ach-934/screen-search.patch`, SHA256 **`20181bbc78b7b4d52931e6477437282eadf8e9858f711f22e61dce4d2482b299`**. Machine-readable before/after hashes and reconstruction receipt: `runs/ach-934/candidate-source.json`.

All candidate paths below are relative to `runs/ach-934/wt`:

| Path | SHA256 |
|---|---|
| `crates/ach-core/src/runtime.rs` | `566f2ae4f50f31aa4cb6cdc316d96e30db37435d36aae953a1c6bb0533c104a7` |
| `crates/ach-core/src/brains/platoon_plan.rs` | `4e6bbb636b278a75a01244200108c4d5930b356a87076f5d477f18a471f9bb25` |
| `crates/ach-core/tests/raid_screen_search.rs` | `4af738a8132cf265919829fcb316886707ee2692da63611e7ffd4c0e2817c5a0` |
| `crates/ach-core/tests/fixtures/ach905-screen-search.json` | `3a1834c68765ed2339ee188484ebf2a57e86fb12236f47590e7c19b07ae43ba6` |
| `crates/ach-runner/src/artifacts.rs` | `ee735fbe7d44034b0d8f2cb3a37506cd4748af609b1a55a49fb1715911ce8359` |
| `tools/prepare-motion-experiment.py` | `10f89835f964faa5de0650d15356e5e055e6e6ebe4b77c3ae4bbf1864ba88a26` |
| `tools/test_prepare_motion_experiment.py` | `f059d7b3bd9dec55d91d8a776d73a70e64ed26011380238e1558fa12c7a08e30` |

The new public test and JSON fixture must be included in the source freeze; its `include_str!` resolves entirely inside tracked candidate source. Root owns the authorized ACH-935 Direct-initial/Screen-after-existing-dwell Off/Advance/Coordinated probe plus old-source Off control. Only a passing mechanism permits the separate real learned C1 Off/Coordinated pair with the existing success/loss/participation gates. No default change or promotion is implied by this source handoff.
