# ACH-1024: aggregate loss caps

Status: DONE (no promotion). Follow-up to [ACH-1018](ACH-1018-headroom-experiment.md): implement the aggregate-cap recommendation and test it.

Results: [aggregate-cap report](../../design-docs/ACH-Aggregate-Loss-Cap-Results-2026-10-23.md) and [JSON](../../design-docs/experiments/ach-1024-aggregate-loss-cap-2026-10-23.json). Aggregate caps raise ES feasibility from 0% to 2.5% up to 20%, but the safe incumbents' gains vanish on fresh seeds and on the new reserved set R3, so no day-scale run is justified.

## Changes

- `ach-train` safe-tempo: opt-in `aggregate_loss_cap` (default absent). Unit and native tests added; validated with all `ach-train` tests, fmt and strict Clippy in an isolated snapshot (`HEAD` plus the ACH-1018 and ACH-1024 trainer edits).
- New frozen reserved set [`examples/bar-headroom-platoons-r3`](../../examples/bar-headroom-platoons-r3/README.md) with generator `tools/prepare-headroom-r3.py` and tests. Spent.

## Coordination note

The working tree also holds another agent's uncommitted `safe_search` / `feasible_search.rs` work and v2-feature edits in `crates/ach-core/src/platoon_policy.rs`; the workspace does not currently compile because of them (`own_sight_ranges` missing from `ActorSnapshot`, and a `safe_tempo` test that expects a changed `improves_safe`). Those files were not changed by this task; only the `aggregate_loss_cap` hunks in `lib.rs`, `gradient_training.rs`, `safe_tempo.rs` and `tests/safe_tempo.rs` are ours. No commit was made.

## Tracking summary (2026-10-24)

Status: DONE. Owner: Claude.

[Aggregate loss caps](ACH-1024-aggregate-loss-caps.md), [results](../../design-docs/ACH-Aggregate-Loss-Cap-Results-2026-10-23.md); opt-in `aggregate_loss_cap` lifts ES feasibility from 0-2.5% to up to 20%, but incumbents' gains vanish on fresh seeds and on the new reserved R3 (all arms equal or slower than the warm start). Real headroom around the warm start at sigma 0.01 is about 0.5% or less; no day-scale. The snapshot was validated in isolation during concurrent edits; current v2/search workspace subsequently passes 676 tests plus focused recovery checks (Codex integration).
