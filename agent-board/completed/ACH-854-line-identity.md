# ACH-854: Line runner artifact integration

Status: complete; ownership returned to root. No production changes or commit.

Owned files: `crates/ach-runner/tests/line_identity.rs` and this report only.

Two new CLI integration tests serialize three-tick default `EpisodeConfig` scenarios and exercise the built native runner:

- Default Assigned remains omitted in scenario JSON and explicit on both bots in the manifest; its executor remains geometric-flanks-v10.
- All eight combinations of synchronized execution, turn-aware prediction, and approach ordering select the authored Line compatibility contract v20 through v27. Each actual native recording is inspected successfully, with three replay ticks verified. These eight configurations plus default Assigned have nine distinct configuration fingerprints.
- Only side zero receives Line and selected motion flags. The opponent's entire manifest bot configuration equals its unchanged Assigned baseline. Swapping all flags and Line to side one retains executor v27, preserves side zero's entire baseline bot, and changes the side-specific configuration fingerprint.
- Historical plus Line fails with InvalidInput and unknown formation fails enum parsing; neither creates its requested output directory.

Validation used `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_PROFILE_DEV_DEBUG=0`:

- `cargo test -p ach-runner --test line_identity`: 2 passed, zero failed; ten native recordings and ten successful `--inspect` verifications. Production support was already implemented by root before these integration tests, so no production RED phase was claimed.
- First `cargo clippy -p ach-runner --test line_identity -- -D warnings` encountered disk-full os error 112 before linting completed. Checks paused while root reclaimed generated PDB files. The identical retry then passed with no warnings.
- `rustfmt --check --edition 2024 crates/ach-runner/tests/line_identity.rs` and scoped `git diff --check` passed.

No whole-workspace or release builds ran. These short scenarios qualify configuration identity, serialization, rejection, and replay inspection. Root separately owns qualification of physical Line travel during a real raid.
