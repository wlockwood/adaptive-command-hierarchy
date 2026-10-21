# ACH-503 evaluator foundation

Implemented the native evaluator foundation in `crates/ach-minibar/src/runner.rs`.

- Added `PreparedEpisode`, which stores immutable `Arc` map/catalog inputs and validates each run against frozen map size, source paths, and sensor settings. Bot settings, seed, and valid in-map spawns can vary. Loaded files are snapshots; disk edits after preparation do not change the prepared data.
- Added `EpisodeMetrics`, `PreparedEpisode::run_metrics`, and `run_episode_metrics`. Full and compact evaluation share the same world construction, controllers, observations, feedback, event processing, referee logic, and final legal observation.
- Compact evaluation counts emitted actions, proposed and suppressed decisions, tier events, rejections, outcomes, and completion disagreements without retaining decisions, actions, jobs, or per-tick hashes. It computes the final world hash once. Full evaluation keeps the existing evidence and replay contract.
- Existing `build_world` and `run_episode` remain available. `lib.rs` already reexports `runner::*`.

The new compact integration tests first failed to compile because the requested API was absent, then passed after implementation. Focused verification passed:

```text
cargo fmt --all -- --check
cargo test -p ach-minibar --test compact --test objectives --test production --target-dir target/compact-verification
```

Results: compact 3/3, objectives 9/9, production 9/9. Compact parity covers assault, raid, protected-target defense with production, two seeds per fixture, full replay preservation, frozen-input rejection, allowed seed/spawn variation, `Send + Sync`, and the one-shot metrics helper.
