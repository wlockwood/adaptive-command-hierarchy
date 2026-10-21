# ACH-850: typed first referee success clocks

Status: implemented and qualified; ownership returned to root. No commit made.

## Integration contract

`EpisodeResult`, `EpisodeMetrics`, and `PolicyEpisode` now expose the identical public field `objective_success_ticks: [Option<u64>; 2]`. Side index is 0 or 1. The private `PreparedRun` carries the same clocks. These result types have no Serialize derivation; `EpisodeSummary`, `SideOutcome`, referee schemas, model inputs, actor observations, and persisted summaries are unchanged.

Each clock is the first existing native world tick at which the existing referee objective-success latch becomes true for the retained mission revision. The clock resets exactly beside the existing latch reset when a revision changes. Repeated success never overwrites the first tick. The existing final fallback objective evaluation fills an absent clock at that final world tick. Objective evaluators, actor polling, actions, RNG, world stepping, episode termination, and success qualification are unchanged.

Claude's ACH-849 reward code should consume `result.objective_success_ticks[side]`, with its own mission/agreement/retained-goal eligibility gates. Do not substitute `summary.ticks` or actor completion time. `Some(0)` is a valid typed clock and differs from `None`; current validated native episodes first evaluate after world step 1, so zero preservation is covered directly at the shared recording helper rather than by changing referee timing.

## Owned paths

- `crates/ach-minibar/src/runner.rs`
- `crates/ach-minibar/tests/success_clocks.rs` (new)
- `crates/ach-minibar/tests/compact.rs`
- `crates/ach-minibar/tests/policy_episodes.rs`
- This report.

No `ach-train` files or external literal initializers required edits.

## RED/GREEN evidence

All Cargo commands used `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_PROFILE_DEV_DEBUG=0`.

1. RED: `cargo test -p ach-minibar --test success_clocks` failed with E0609 for the missing typed field on all three result types. The first fixture run then exposed an invalid rally outside its small authority circle; the fixture was corrected to put each rally at its own circle center.
2. GREEN: the same command passed 3/3 native tests. A Withdraw already reached at actor poll tick 0 records referee tick 1 while the opposition and episode finish at tick 24. Full, metrics, and policy paths agree. Hold, Defend, and Delay record only requested duration ticks 12/24. Truncated failures record `None` on every path.
3. RED: `cargo test -p ach-minibar --lib success_clock_tests` failed with E0425 before the shared recorder existed. GREEN: 1/1 passed after implementing the recorder; failed evaluations leave `None`, `Some(0)` remains zero, and later evaluations never overwrite it.
4. `cargo test -p ach-minibar`: 104 tests passed, zero failed; doc tests passed (zero tests). This includes existing native objective, replay, production, sensor, and policy checks. After expanding the duration test and adding learned-policy/compact clock assertions, `cargo test -p ach-minibar --test compact --test policy_episodes --test success_clocks` passed 10/10.
5. `rustfmt --check --edition 2024` on the four owned Rust files and `git diff --check` on owned paths passed.

Native parity tests retain equality of summaries and final hashes, repeat exact actions/hash sequences, and replay recorded actions without controllers. The new summary serialization assertion confirms the clocks do not enter persisted summary JSON. No historical golden-output comparison or whole-workspace/release build was performed.
