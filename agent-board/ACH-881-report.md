# ACH-881: compact exact native CLI evidence

Status: implemented and qualified; ownership returned to root. No commit or release build.

Owned paths: `crates/ach-runner/src/main.rs`, new `crates/ach-runner/tests/metrics_cli.rs`, and this report. No runtime, positioner, artifacts module, dependency, or frozen-run edits.

## Usage and output

`ach-runner --scenario FILE --evidence metrics --out NEW_DIRECTORY` runs the existing native `run_episode_metrics` API with ordinary scenario, seed, tick limit, doctrine, selector/policy/model, execution, withdrawal, and selected-side handling. Full remains the default; explicit `--evidence full` follows the existing full-artifact path. Normal full console formatting is unchanged.

Metrics mode creates exactly one file, `metrics.json`, containing:

- `schema_version: 1`, `evidence: "metrics"`, native `summary`, side-indexed `objective_success_ticks`, exact `final_state_hash`, and `profiling`.
- Resolved `configuration`, including the actual learned model and explicit execution/motion/formation/mask values, matching the full manifest.
- The existing artifact module's `configuration_identity_version: 2`, `configuration_fingerprint`, `fingerprint_algorithm: "fnv1a64"`, `bundle`, `executor_version`, and embedded compiled `build` identity.
- Side-indexed `model_fingerprints` (null when absent), computed over serialized **resolved typed model** bytes rather than source-file whitespace, plus existing-style raw-file `catalog_fingerprint` and `map_fingerprint` when external inputs are supplied.

Physics, every native tick, controllers, and RNG are unchanged. The compact API avoids retaining full decisions/actions/state-hash history and avoids replay reconstruction. No fake `EpisodeResult` or replay is constructed. This artifact is summary/hash evidence, not an inspectable recording: use full mode for ordinary replay and detailed behavior diagnosis.

Both explicit evidence modes reject `--inspect`, `--compare-formations`, and `--compare-platoons`. Invalid evidence values, malformed options, invalid/missing scenarios or models, and existing output paths fail before creating a new output directory. Metrics resolution, source fingerprint reads, and serialization finish before directory creation. As with the existing full writer, a filesystem failure during the final write can still leave an incomplete directory; no stronger transactional-write guarantee is claimed.

## RED/GREEN and checks

All Cargo checks used `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_PROFILE_DEV_DEBUG=0`.

1. RED: `cargo test -p ach-runner --test metrics_cli` failed 2/2 with `unknown option --evidence` before implementation.
2. GREEN: the same test target passed 2/2 after implementation. The learned-policy test overrides **side one**, model, seed19, and max_ticks18; full/default, explicit full, and metrics summaries agree. Metrics matches the full final referee hash, resolved configuration, configuration fingerprint, executor and build identity. Its first-success clocks equal the direct typed compact API (`[None, Some(1)]`), distinguishing early success from truncated episode end18. Only metrics.json is emitted. Existing output is rejected without changing its bytes.
3. Invalid value, inspect/comparison conflicts, missing scenario, and invalid model controls all fail without output creation.
4. `cargo test -p ach-runner --test cli --test metrics_cli`: 10 passed, zero failed, one existing Node.js-dependent test ignored. Existing full artifact, inspector, overwrite, help and invalid-option checks remain green.
5. `cargo clippy -p ach-runner --bin ach-runner --test metrics_cli -- -D warnings`: passed. Owned-file rustfmt check and scoped `git diff --check` passed.

Identity limits are explicit: model fingerprints identify resolved weights using the project's existing FNV algorithm, not cryptographic hashes or the original model-file bytes. Metrics embeds compiled build identity but does not collect the full writer's current-worktree/executable receipt, native launch telemetry, per-tick replay proof, or source archives. Full configuration/summary schemas and executor identity algorithms are unchanged; root owns final release integration and broader native sweeps.
