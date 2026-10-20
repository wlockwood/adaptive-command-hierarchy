# ACH-502: checked dense policy primitives

Implemented the simulator-independent `DensePolicy` in `crates/ach-core/src/policy.rs` and exported it with `pub mod policy;`. The API provides checked zero initialization, validation, linear or one-hidden-layer tanh inference, masked stable argmax, and validating JSON checkpoint helpers.

Schema version 1 stores feature schema, ordered input and action names, hidden width, and flat `f32` parameters. Each hidden neuron is `[bias, input weights...]`; each output neuron is `[bias, source weights...]`, with row-major neuron order. Limits are 64 inputs, 16 actions, 32 hidden neurons, and 4096 parameters. Empty or duplicate names, empty schema, mismatched dimensions, unsupported versions, nonfinite parameters/inputs/results, invalid masks, and malformed JSON are rejected.

Focused tests in `crates/ach-core/tests/policy.rs` cover hand-computed hidden inference, linear action masking and tie handling, exact validated JSON round trips, malformed dimensions, nonfinite values, unsupported versions, and invalid schemas/inputs.

Verification: `cargo test -p ach-core --test policy --locked --offline --target-dir target/policy-verification` passed (5 tests). It first failed as expected because `ach_core::policy` did not exist before implementation. `cargo fmt --package ach-core -- --check` passed. Broader workspace tests were not run.

No production feature/action schema was introduced; runtime integration owns those definitions and checkpoint loading.
