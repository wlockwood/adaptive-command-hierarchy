# ACH-960: shared fire-target artifact metadata

## Changes

Added a per-side `fire_target_overrides` disclosure for enabled `shared_fire_target` settings in both full manifests and compact metrics. The contract is `shared-combat-focus-v1`. The disclosure records the planned coordinated engagement scope, current-contact region and 64-unit error limits, each shooter's conservative observed-range check, the v1 front-limited skip, ApproachPacer exclusion, CombatPositioner travel-held eligibility, and the soft-preference/no-movement/no-chase boundary. It states that native launch gates remain authoritative and that alternate-target fallback is not guaranteed for later firing checks.

The resolved configuration includes `shared_fire_target` only when enabled. The typed option remains the source of configuration identity; this change does not alter bundle or executor identifiers. Full manifests preserve the existing default `known_limits` array; opted-in manifests replace only the old no-focus-fire line with the soft-preference and native-gate limitation.

## Tests added

- Unit coverage for omitted and explicit Off identity equivalence, absent default field/override, both side indices, option-sensitive configuration identity, stable bundle/executor ids, and required disclosure details.
- Runner integration coverage for an Off full manifest and matching full/compact opted-in output with a one-sided override.

## Checks and handoff

`rustfmt --check` and focused `git diff --check` pass. I did not compile or run tests: root asked to wait for the shared ACH-954 runtime wiring and root-owned adapter preflight before compiling the combined checkout. No runtime, adapter, native, or 809-cache files were changed here.

Root's combined validation subsequently passes all603 workspace tests (including these metadata tests), strict all-target Clippy, final formatting,23 viewer tests and the separately run inspector identifier test. Root corrected two disclosure-wording assertions during review. The initial workspace format check found only private-module declaration ordering in `lib.rs`; that ordering was corrected before the final formatting and release build. Frozen release/source identity is in `runs/ach-961/root-ready.json`; combat qualification remains separate.
