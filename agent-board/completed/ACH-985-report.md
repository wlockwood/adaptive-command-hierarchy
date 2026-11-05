# ACH-985 report: ES warm start (PARTIAL: design only, no implementation)

Status: **PARTIAL. No source change, no test, no patch.** The coordinator asked me to wrap up immediately because credits are running out. I stopped after reading the code and creating the isolated copies. Nothing was built, run or tested. No Git write was made. The main tree was not edited except this report and my own ACH-985 row in `agent-board/index.md`.

## What was done

- Read `CLAUDE.md`, `AGENTS.md`, the ACH-985 task, `crates/ach-train/src/lib.rs` (ES trainer), the `initial_policy` handling in `gradient_training.rs`, the `DensePolicy` / `platoon_policy` validation in `ach-core`, `tests/training_smoke.rs`, and the ACH-976 report for the isolated-copy workflow.
- Created lean isolated copies under `runs/ach-985/`. Both are unmodified copies of the current main tree, whose `crates/` are clean against HEAD. Neither has a `target` directory.
  - `runs/ach-985/work`: the tree to implement in. It has the workspace `Cargo.toml` (with `ach-runner` removed from members, as in ACH-976), `Cargo.lock`, `crates/ach-core`, `crates/ach-minibar`, `crates/ach-train`, `crates/ach-runner/build.rs`, and `runs/ach-893/tests`, which `reference_advantage.rs` needs.
  - `runs/ach-985/basework`: the same tree, kept pre-change for the parity comparison.
  - `runs/ach-985/minibar`: a copy of the sibling `D:\code\BAR\minibar` (`Cargo.toml`, `Cargo.lock`, `src`, `viewer`, `examples`). Both work trees reach it through `../../../minibar`.
- Before-hashes of the files to change, from the main tree:
  - `crates/ach-train/src/lib.rs` sha256 `0c66be5be5d9d48e3c3fff6387c01a44b95df0aec1bc48eb36bf6db17c89e32c`
  - `crates/ach-train/src/gradient_training.rs` sha256 `c271ffe7ead871e445946fc7bda8ae84f5e08c3b29b9fb5efab5cc49861678fc`

## What was NOT done

- No `initial_policy` implementation.
- No tests. None are RED or GREEN, because none were written.
- No mutation checks.
- No parity run between `basework` and `work`.
- No clippy or rustfmt check.
- No `runs/ach-985/ach-985.patch`. There is no `git apply --check` result, and no after-hashes.

## Design plan (from reading the code, not yet implemented or verified)

Line numbers refer to the current `lib.rs`.

1. **Config field** (`TrainingConfig`, line 29). Add `#[serde(skip_serializing_if = "Option::is_none")] pub initial_policy: Option<PathBuf>` with default `None`. The container already has `#[serde(default, deny_unknown_fields)]`, so absent and `null` both give `None`. Default serialization stays byte-identical.
   - JSON form: `"initial_policy": "relative/or/absolute/policy.json"`.
2. **Required companion edit outside `lib.rs`.** `gradient_training.rs:244-261` (`as_parent_config`) builds `TrainingConfig` with every field listed and no `..Default::default()`. The new field breaks that compile. It needs one line, `initial_policy: None,`. That is a second changed file and needs root notice. `reward.rs:1038` and the tests use `..Default`, so they are fine.
3. **Path resolution.** Extend `resolve_config_paths` (line 869) to resolve `initial_policy` against the config directory with the existing `resolve_path`. This mirrors `resolve_gradient_paths` at `gradient_training.rs:717`.
4. **Load and validate.** Add a helper that does the following. It mirrors `initial_actor` at `gradient_training.rs:1111`.
   - Read the file.
   - Call `DensePolicy::from_json`, which checks schema version, parameter count and finiteness.
   - Call `platoon_policy::validate_model`, which checks exact feature schema, input names and action names.
   - Require `model.hidden == config.hidden`.
5. **Where the model is used.** In `run_new` (line 363), replace `platoon_policy::new_model(config.hidden)` with the loaded model when `initial_policy` is set. The existing lines then give theta = `model.parameters` and `best_model` = the policy, because they use `model` for both. `EvolutionStrategy::new` already rejects nonfinite theta. Load before `fs::create_dir(output)` (line 367) so malformed, nonfinite or incompatible models create no outputs.
6. **Content binding.**
   - `bundle_fingerprint` (line 881): when `initial_policy` is `Some`, also `push_blob` the canonical path and the file bytes. Nothing is added when `None`, so default fingerprints are unchanged apart from the existing source `build_identity`.
   - `bundle_inputs` (line 923): when `Some`, append `BundleInput { role: "initial_policy", path: canonical, sha256 }`. This is the same role name the gradient trainer uses.
7. **Resume.** `resume_run` (line 421) is unchanged. It rebuilds the fingerprint and manifest from the current model file. A changed, corrupted or missing model therefore fails at lines 440 and 443. It never reloads the model into theta; the ES state comes from `checkpoint.es`.
8. **Not touched:** rewards, rank fitness, selection, the ES algorithm, native execution, masks, feature schema, generations, and all critic, PPO and temperature code.

Observation: `EsConfig` defaults to `weight_decay = 0` and `l1 = 0`, and `TrainingConfig::es_config` keeps those defaults. A warm-start theta is therefore not shrunk toward zero by default. This does not change the ES algorithm.

## Tests still to write (per the task)

- Omission vs `basework` byte parity on the same native synthetic fixtures (compare every artifact except `build_identity` and `input_fingerprint`).
- Explicit warm start: initial theta, `best-policy.json` and the checkpoint `best_model` equal the supplied policy.
- Refusals with no outputs created: wrong schema, wrong architecture (`hidden`), invalid data, nonfinite values.
- Relative-path resolution.
- Changing the model file changes the fingerprint and blocks resume.
- Uninterrupted run vs split resume give an identical ES state.
- Refusal after the model file is corrupted or deleted.
- Existing default bundle behavior stays byte-identical.
- Mutation checks (ignore `initial_policy` for theta, reload on resume, omit the hash binding).
- Fixtures: reuse the `training_smoke.rs` fixture pattern, with `max_ticks: 30`, `population: 2` and a scratch Hold scenario.

## What root must do

1. Decide whether to restart ACH-985 from `runs/ach-985/work` and `basework`, which is ready to use, or to implement the plan above directly.
2. Build and test with `runs/ach-809/target`: debug profile, incremental off, test-profile and dev-profile debug info off, `-j 2`, and check `df -h /d` before each cargo command (1.8 GB free when I stopped).
3. Qualify the resulting binary separately before any ES experiment.
4. Delete `runs/ach-985` if the copies are not wanted.

`runs/ach-985` is about 17 MB in total.
