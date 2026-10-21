# ACH-845: independent opt-in motion experiments

Added independent per-bot experiment settings while retaining qualified nominal/stable defaults. Physical forecasting and approach-ordered stations have mixed native evidence (ACH-842/843/844), so neither is enabled by default and no model is promoted.

## Configuration contract

`BotConfig.travel_prediction` is `TravelPrediction::{Nominal, TurnAware}`, serialized as `nominal` / `turn_aware`. `BotConfig.station_ordering` is `StationOrdering::{Stable, Approach}`, serialized as `stable` / `approach`. Missing fields default to Nominal and Stable. Both default values are omitted when serializing a configuration, preserving legacy configuration bytes and fingerprints. Unknown enum strings are rejected.

Immediately before coordinated/synchronized positioner processing, runtime calls `configure(travel_prediction == TurnAware, station_ordering == Approach)`. The settings belong to each bot; one side can opt in while the opposing side retains both defaults. Historical execution rejects either nondefault option during bot construction, rather than silently ignoring it. Root owns the positioner/allocator implementation of this hook and the experimental algorithms.

Example fields for the selected bot in a scenario's `bots` array:

```json
{
  "travel_prediction": "turn_aware",
  "station_ordering": "stable"
}
```

This fragment illustrates the two fields; the bot's remaining mission/configuration fields still apply. No CLI flags, learned features, RNG changes or model defaults were added.

## Artifact identity

The executor prefix is `deterministic-five-modes-`; synchronized execution additionally uses `synchronized-` before the suffix below. An episode's version reflects experiment algorithms active on any eligible bot; its serialized per-bot configuration identifies which side enabled each option.

| Travel | Stations | Coordinated suffix | Synchronized suffix |
|---|---|---|---|
| nominal | stable | geometric-flanks-v10 | geometric-flanks-v11 |
| turn_aware | stable | turn-aware-ground-v14 | turn-aware-ground-v15 |
| nominal | approach | approach-slots-v16 | approach-slots-v17 |
| turn_aware | approach | turn-aware-ground-approach-slots-v18 | turn-aware-ground-approach-slots-v19 |

Existing complete-platoon/scripted bundle labels are retained: coordinated `complete-platoon-v3` / `scripted-poc-v2`, synchronized `complete-platoon-v4` / `scripted-poc-v3`, with Historical labels unchanged. Manifest `configuration.bots` explicitly records both effective settings, including defaults. Configuration identity remains version 2: FNV-1a64 over serialized `(executor_version, EpisodeConfig)`. Default flags are omitted from those identity bytes; nondefault flags and their owning side are included. The newer inspector accepts explicit effective defaults and reproduces the omitted-default identity bytes.

## Verification

TDD RED was captured before production edits: three core tests failed because the new fields were unknown, and the asymmetric runner test failed at scenario deserialization for the same reason. Focused GREEN after the positioner hook landed:

- `cargo test -p ach-core --test motion_config`: 4 passed, covering default omission/legacy round-trip, four distinct flag combinations, coordinated/synchronized acceptance, Historical rejection, and unknown variants.
- `cargo test -p ach-runner --bin ach-runner motion_identity_tests`: 1 passed, asserting all eight executor versions under both complete-platoon and scripted bundles (16 combinations).
- `cargo test -p ach-runner --test execution_identity`: 2 passed. Existing six policy/execution cases retain default labels; five new tiny three-tick cases cover four flag combinations and moving both flags from side 0 to side 1. All five fingerprints are distinct, equal an independently recomputed hash, expose effective per-bot flags, and pass ordinary artifact inspection. Existing executor-tampering rejection remains tested.
- Strict Clippy passed for the owned core configuration test and runner binary/identity test; owned Rust files were formatted and `git diff --check` passed.

The newly built debug inspector also verified the existing frozen-v10 artifact `runs/ach-838/raid-ringed-nest-31-learned-coordinated` without modifying it. Its stored executor is `deterministic-five-modes-geometric-flanks-v10` and its original configuration fingerprint remains `ab5516956fd7a940`. The output is `runs/ach-845/legacy-v10-inspected.html`. This confirms compatibility against an actual pre-option artifact rather than only round-tripping a newly generated default config.

All Cargo checks used `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_PROFILE_DEV_DEBUG=0`. No full workspace or release build was run by this agent. The tiny identity episodes prove wiring/provenance and inspector compatibility; native movement quality remains for root's separately controlled ordinary comparisons. Frozen training campaigns were untouched.

Owned files: `crates/ach-core/src/runtime.rs`, new `crates/ach-core/tests/motion_config.rs`, `crates/ach-runner/src/artifacts.rs`, and `crates/ach-runner/tests/execution_identity.rs`. Ownership returned after focused verification.
