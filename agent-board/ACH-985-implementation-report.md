# ACH-985 implementation report

Status: implemented and verified in `runs/ach-985/work`; portable patch ready for root integration. Main source remains unchanged. This report supplements, and does not replace, Claude's design-only `ACH-985-report.md`.

## Scope and ownership

Changed exactly three isolated files:

- `crates/ach-train/src/lib.rs`: optional ES `initial_policy`, omitted when None; config-relative resolution; exact platoon schema/input/action validation and hidden-size matching; supplied model initializes both theta and incumbent before any output creation; canonical policy path and actual bytes enter fingerprint and SHA256 manifest.
- `crates/ach-train/src/gradient_training.rs`: one `initial_policy: None` initializer field required by the existing parent-config literal. PPO behavior unchanged.
- `crates/ach-train/tests/es_warm_start.rs`: four focused integration tests.

Resume remains unchanged: it verifies current input identities and restores checkpoint ES state. No initial-model reload on resume, ES/RNG/reward/selection/native/PPO/temperature algorithm change, main source edit, Git write, cleanup, sibling MiniBAR modification, or native campaign occurred. Tiny 30-tick synthetic episodes were used for tests and default parity only.

Deliverable: `runs/ach-985/ach-985.patch`. `git apply --check runs/ach-985/ach-985.patch` passed against main. `runs/ach-985/source-hashes.json` records raw and LF-normalized before/after SHA256 values for every patch path and proves existing main files still equal their before copies. Full isolated crates comparison found exactly the three paths above changed.

## Verification

Tests were written first and observed RED against the original implementation: unknown `initial_policy` field in the three initial tests and the separately added initial-state test. GREEN after implementation; an expected Windows verbatim-path assertion needed correction to compare the actual canonical config-directory resolution.

Final command, in isolated work, passed: `cargo test -p ach-train -j 2 --target-dir D:/code/BAR/adaptive-command-hierarchy/runs/ach-809/target`. All 91 tests passed (46 library, 1 binary, 44 integration), plus doc tests. Log: `runs/ach-985/ach-train-test.log`.

The new tests verify:

- Omitted and explicit-null initial policy preserve default serialization.
- Supplied nonzero weights initialize ES theta, checkpoint best_model and exact best-policy bytes. Sub-ULP sigma and learning rate expose the unchanged initial center after one generation; best_generation stays zero.
- Relative paths resolve against config directory. Manifest records canonical path and exact SHA256. Semantically identical JSON with changed bytes changes fingerprint; changed, corrupted or missing inputs refuse resume without changing checkpoint. Restored original bytes allow continuation; full uninterrupted and split checkpoints and best-policy bytes match exactly.
- Wrong policy schema version, feature schema, ordered inputs/actions, hidden architecture, parameter count, malformed JSON, overflowing/nonfinite numeric input and missing files fail before output creation.

Four mutation checks all failed their intended tests, with restored production bytes afterward: ignoring initial model, resetting theta on resume, omitting fingerprint model bytes, and omitting policy manifest. Evidence: `runs/ach-985/mutation-results.json`, `mutation-*.log`, and repeatable `verify-mutations.py`.

`cargo clippy -p ach-train --all-targets -j 2 --target-dir D:/code/BAR/adaptive-command-hierarchy/runs/ach-809/target -- -D warnings` passed; `runs/ach-985/clippy.log`. Focused `rustfmt --edition 2024 --check` for all three files passed.

A workspace test run was started before root advised the focused suite was sufficient. It stopped at three pre-existing isolated-fixture path failures in ach-minibar `bar_curriculum`: `bar_force_physically_approaches_and_engages_on_the_imported_movement_layers`, `real_roles_retain_weapon_and_movement_differences_in_native_observations`, and `source_backed_families_run_without_sensor_boosts_or_rejected_orders`. Each failed with Windows path-not-found while reading omitted curriculum data. Log: `runs/ach-985/workspace-test.log`. No fixture copying or unrelated changes were made to repair this isolated-workspace limitation.

## Pre-change default parity

Built the preserved basework and changed work debug binaries independently using the same cache and 2 jobs, refreshed isolated Rust mtimes before initial/cache reuse, and ran identical two-generation, population-two, 30-tick synthetic fixtures with initial_policy omitted. Copies: `runs/ach-985/base-ach-train.exe` and `warm-ach-train.exe`. Full outputs, config, logs and `comparison.json` are under `runs/ach-985/parity`; script `verify-default-parity.py` records the comparison. Config byte segment equality is additionally recorded in `parity/config-byte-parity.json`.

Complete checkpoint/report equality holds after removing actual build_identity and dependent bundle_fingerprint only. Policy bytes are exactly equal. History rows match after removing episodes_per_second and eta_seconds wall-clock measurements only. ES state, RNG, learning controls, baselines, outcomes and complete bundle manifests match. Actual identities: base ACH `b21e381c8f5d5d9b`, changed ACH `33b19ad5c115bd3d`; MiniBAR `c66ab00f98ca2d39` in both. This proves focused synthetic default parity; root owns merged/release qualification and the separate frozen native default control.

All builds used CARGO_PROFILE_DEV_DEBUG=0, CARGO_PROFILE_TEST_DEBUG=0, CARGO_INCREMENTAL=0 and at most two build jobs. Every Cargo launch had a >=1 GiB D: free guard; final free space about 11.2 GiB. Debug cache `runs/ach-809/target` is returned to root. No release-cache use or new target cache.

This enables warm-start ES experiments; it provides no claim of learned improvement. Remaining work belongs to root: review/apply patch, qualify merged build, run frozen native default control and separately authorized ES comparisons.
