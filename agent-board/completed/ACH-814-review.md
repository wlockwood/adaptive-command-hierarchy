# ACH-814 independent review

No substantive correctness, privacy, or compatibility findings in the reviewed ACH-814 changes.

Reviewed `crates/ach-core/src/runtime.rs` (defaulted `BotConfig.arrival_radius`, default omission, validation), `crates/ach-core/src/brains/operations.rs` (initial Withdraw and Hold-to-Withdraw Reach areas), `crates/ach-train/src/lib.rs` (`goal_qualified` remains unchanged), the new core and MiniBAR arrival tests, the viewer model/app changes, and all three `examples/rally-probes` scenarios plus their handoff documentation.

The requested area is finite and positive, and its full circle is checked against travel authority for initial Withdraw and non-Sacrifice Hold configurations that can fall back to Withdraw. `#[serde(default)]` on `BotConfig` preserves deserialization of older configurations, while `skip_serializing_if` omits the default radius 24. The training goal qualification still requires referee success and at least 75% withdrawal survival; raw Reach semantics remain unchanged. Viewer survival labeling uses the recorded tick-zero combat force and is shown only with the final referee summary.

This was a source and artifact review. Native parity qualification and UI behavior qualification remain with the root task owner; this review does not claim those checks passed.
