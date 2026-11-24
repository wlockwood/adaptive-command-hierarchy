# ACH-1310: Diagnose and fix large-force terrain navigation search cap and congestion

Status: DONE. Owner: Claude board_1310. Priority: P1.

## Root review, November 18

Integrated overflow-only Shortest/Safer route borrowing. Each recipient rechecks its own guard, body and corridor; deficit units with distinct keys get a turn. Passive capture preserves commands and separates borrowed routes from candidate/search records, including out-of-cap observations; explicit paired/pinned and learned paths retain original search semantics. 33 navigation, five headroom and 18 congestion tests pass. Large-force fixture proof does not estimate the individual tactical win deltas.

## Root review, November 18

Offline diagnostic: 18 tests pass. Navigation baseline: 32 tests pass. The proposed runtime patch remains unapplied: a borrowed path can be counted as an observed search candidate in headroom capture without a search, and the original fairness test uses 48 similar queries. Separate borrowed routes from capture, and add a distinct-key fairness fixture and guard refusal test before integration.

Claim (new files only): `tools/diagnose_navigation_congestion.py`,
`tools/test_diagnose_navigation_congestion.py`,
`agent-board/ACH-1310-navigation-cap.patch`, `agent-board/ACH-1310-report.md`.
Do not edit shared `crates/ach-core/src/` files in place while shared integration
is active; supply the Rust change as a patch. Follow
[parallel boundaries](../ready-work-2026-11-12.md).

Next action: build `tools/diagnose_navigation_congestion.py` and unit tests to
audit `MAX_SEARCHES = 32` exhaustion and `spacing_wait` cascades on 80+ unit
platoons.

Blocking dependency: none. Awaiting Root review and a Cargo window for the Rust patch.

Delivered 2026-11-17 (see [report](ACH-1310-report.md)): `tools/diagnose_navigation_congestion.py`,
`tools/test_diagnose_navigation_congestion.py` and [ACH-1310-navigation-cap.patch](ACH-1310-navigation-cap.patch).
Coordinator reran `python -B tools/test_diagnose_navigation_congestion.py`: 18 tests OK, and
`git apply --check` on the patch passes against the live tree (it touches only
`crates/ach-core/src/terrain_navigation.rs`; the patch was not applied). Not run: Cargo, any Rust test, native
runs; the patched file is uncompiled as a whole (only helper functions were compiled against stubs), so type
and borrow checking, Clippy and rustfmt are unchecked.
Design: pass-local shared route queries keyed by (movement class, radius, start cell, goal cell), re-anchored
and re-checked against each unit's own legality/guard/body checks; the next pass starts at the first unit left
deferred. Squad-representative routing was not done. Limits: the parser is tested only on synthetic traces
(no real trace with `search_deferred`/`spacing_wait` was found under `runs/`); the effect on lane-02 c14 and
lane-04 c24 is unknown; `MAX_SEARCHES` is per platoon pass and rotation already existed as a +16 stride, so the
starvation concern is narrower than originally stated; behaviour changes on purpose for passes that previously
deferred (for example Safer with threats and 17+ units).
Next action: Root runs, by name, `route_query_budget_is_bounded_and_deferred_units_receive_a_later_turn` and
`check_scale_refresh_liveness` in `crates/ach-core/tests/terrain_navigation.rs`, adds the suggested new tests
(80 units sharing start and goal, a guard rejecting the borrowed route, 96 units served within 3 passes), and
decides whether to apply.

## Context and findings

Two empirical failures appeared when enabling `terrain_navigation = "shortest"`
in [probe_raid_plan_masks.py](../../tools/probe_raid_plan_masks.py)
(`--remediate-choke-and-rally`):

- On `lane-02 c14` (`85` own mobile units in `6` squads on `ridge`), turning on
  `terrain_navigation = "shortest"` dropped both `initial` and `winner` under
  `assault_only` from `td = 1.00` (with navigation off) to `td = 0.00`
  (`72`–`77` losses, `evidence_unavailable`).
- On `lane-04 c24` (`116` own mobile units in `16` squads on `choke`), both arms
  took `13`–`56` losses with `td = 0.00` (`evidence_unavailable`) across masks.

Meanwhile, [terrain_navigation.rs](../../crates/ach-core/src/terrain_navigation.rs#L14)
hardcodes `const MAX_SEARCHES: usize = 32` across an entire execution pass, while
[prepare-procedural-battles.py](../../tools/prepare-procedural-battles.py) generates
up to `128` mobile units per force and now enables `terrain_navigation = "shortest"`
on non-flat terrain.

## Scope and required behavior

- Build `tools/diagnose_navigation_congestion.py` to inspect `terrain_navigation`
  and `combat_positioning` event traces across `32..128` unit cases, measuring
  per-tick route-search budget exhaustion (`unavailable`, cache misses),
  blocked endpoints, and `spacing_wait` / `spacing_wait_cascade` hold rates.
- Design a bounded patch (`agent-board/ACH-1310-navigation-cap.patch`) for
  `TerrainNavigator` that prevents large platoons from starving tail units:
  - share or reuse path queries across squads/cohorts with matching `(movement_class, start_cell, goal_cell)`
    or bounded squad-representative routing while preserving per-unit legality checks, and
  - scale or rotate unserved search slots fairly across ticks with deterministic unit ordering.
- Preserve existing `Off` and small-force (`<= 32` unit) route parity and
  fingerprint contracts.
