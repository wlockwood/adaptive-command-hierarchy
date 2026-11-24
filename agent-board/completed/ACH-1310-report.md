# ACH-1310 report: large-force navigation cap and congestion

Worker: Claude board_1310 (sub-agent). Status of delivery: diagnostic tool and
tests done and run; Rust change delivered as a patch only, NOT compiled with
Cargo or linked, NOT run natively, NOT applied to the tree.

## Files

- `tools/diagnose_navigation_congestion.py` (new)
- `tools/test_diagnose_navigation_congestion.py` (new, 18 offline tests)
- `agent-board/ACH-1310-navigation-cap.patch` (new; touches only
  `crates/ach-core/src/terrain_navigation.rs`)
- scratch: `runs/ach-1310/` (a/ and b/ copies, stub_check.rs, helper includes)

## What the source shows (why the cap bites)

- `MAX_SEARCHES = 32` is per `process_with_guards` pass, per platoon runtime.
  Each non-direct unit costs 1 search (Shortest) or up to 2 (Safer with known
  threats), so Shortest can defer only above 32 units, Safer from 17.
- A unit over budget gets status `search_deferred`, holds its pose
  (`replacements[index] = unit.position`), then `spread_route_stations` may add
  `spacing_wait` / `spacing_wait_cascade` holds.
- Rotation already exists but is a fixed stride: `cursor = (begin + 16) % count`,
  independent of who was actually left unserved.

## Diagnostic

Reads replay `decisions` arrays, bare decision lists or JSONL rows, optionally
gzip, from files or directories. Event formats were taken from the Rust
producers, not invented: `terrain_navigation` detail is a serialized
`TerrainNavigationReport` (`searches`, `cache_hits`, `unavailable`, `entries[]`
with `unit`, `status`, `choice`, `selection_refresh_deferred`);
`combat_positioning` detail is `PositioningReport` (`blocked_units`, `stations`,
`travel_waypoints`). Events are read from `decision.events` and
`decision.team.platoons[].decision.events`; passes are keyed by
(side, platoon, tick).

Per case it reports: pass counts; `budget_reached` (searches >= `--cap`, default
32) versus `budget_exhausted` (at least one `search_deferred`, direct evidence
of starvation); cache hits and misses (`selected` entries); refresh deferrals;
navigation-blocked entries (`no_admissible_candidate`, `corridor_invalidated`,
`positioning_guard`, `prepared_pair_unavailable`, `cached_pair_no_candidate`,
`invalid_candidate_facts`) and positioning `blocked_units`; `spacing_wait` and
`spacing_wait_cascade` rates and cascade share; per-unit starvation (units ever
deferred, never served after deferral, longest consecutive deferral run);
`unavailable` reasons (note these are static-geometry reasons such as
`own_static_budget`, not search-budget exhaustion); the patch's `shared_queries`
counter when present. Case size is the distinct unit ids seen; `in_scope` marks
32..128 (`--min-units/--max-units`). Usage:

    python tools/diagnose_navigation_congestion.py TRACE_OR_DIR... [--cap 32] [--json out.json] [--no-per-pass]

Limits: no real trace was found or used. A bounded search of `runs/` for
`search_deferred`/`spacing_wait` returned nothing, so the parser is verified only
against synthetic traces that copy the Rust field names. Rates are descriptive;
no pass/fail threshold is asserted. A trace with sparse event retention
undercounts passes. Unit count is a lower bound (units that never appear in any
event are invisible).

## Patch design (`ACH-1310-navigation-cap.patch`)

All new behavior is gated on overflow, so a pass that never hits the budget is
bit-for-bit the old code path.

1. Shared query reuse. Every real search is remembered in a pass-local
   `BTreeMap<(movement_class, radius_bits, start_cell, goal_cell), SharedQuery>`
   (cell = floor(position / movement-layer cell size); at most 32 entries; never
   stored on the navigator). Only when `searches + required > MAX_SEARCHES`
   would otherwise yield `search_deferred`, the unit may borrow a donor route
   with the same key: the polyline is re-anchored at the unit's pose and exact
   goal, length/threat cost recomputed, then EVERY segment must pass the unit's
   own `legal_point` + `guard.allows_segment` check and its own
   `segment_with_obstacles_passable` body-clearance check, and then the existing
   `bounded` filter. Failed donor routes are never shared. Any failure falls
   back to `search_deferred`. Borrowed units are counted in the new
   `shared_queries` report field (skipped in serialization when zero, so existing
   fingerprints are untouched).
2. Fair rotation. `first_unserved` records the first unit in rotation order that
   ended `search_deferred` or `refresh_deferred`; the next pass starts there
   (`cursor = first_unserved`), so a starved tail unit is at the head of the next
   pass. If nothing was left unserved the cursor stays `(begin + 16) % count`.
   `prepare_group_routes` copies the shortest arm's cursor to the safer arm so
   the paired arms do not diverge.
3. Squad-representative routing was not implemented; the shared-key reuse covers
   the same ground with per-unit legality.

Parity: Off returns before any changed code. Any pass without a deferral
(always true for Shortest with 32 or fewer units) runs the old code with the same
search order, cursor and serialized report. Parity is NOT claimed for passes that
previously deferred (for example Safer with threats and 17+ units): those
intentionally change. Existing Rust tests that encode deferral behavior
(`route_query_budget_is_bounded_and_deferred_units_receive_a_later_turn`,
`check_scale_refresh_liveness`) were not run and should be run by root.

## Verification performed

- `python -B tools/test_diagnose_navigation_congestion.py`: 18 tests OK.
- `git apply --check` on the live tree: passes. `git apply --check --cached`
  (HEAD): passes. Base file SHA-256 when generated:
  `0a2f9911552a613e353c252ddd4f0ae3dc303b1a6fcf6ffbe21f4bb453777e4d` (the live
  file already carries another worker's uncommitted headroom-capture edits; the
  patch uses 1-line context so it applies with or without them). The patch was
  never applied to the tree.
- Plain `rustc --edition 2024 --emit=metadata` on the patched file: only
  unresolved-import errors (same family as the unpatched file, plus `serde`
  attribute because serde is not available); no syntax errors.
- `runs/ach-1310/stub_check.rs`: the verbatim new helper block (`is_zero`,
  `QueryKey`, `SharedQuery`, `query_cell`, `rebase_shared`) compiled with plain
  `rustc` against stub types and its assertions pass.

## NOT verified

- The patched `terrain_navigation.rs` as a whole is UNCOMPILED (no Cargo
  allowed): borrow-checking and type-checking of the changed main loop, Clippy
  and rustfmt are unchecked.
- No Rust tests, native runs, World runs, or lane-02 c14 / lane-04 c24 repro were
  executed; the effect on `td` is unknown.

## Integration notes for root

Apply with `git apply agent-board/ACH-1310-navigation-cap.patch` inside the
integration window, then run named filters only (no whole-package run):
`route_query_budget_is_bounded`, `check_scale_refresh_liveness`/scale tests in
`crates/ach-core/tests/terrain_navigation.rs`, and the paired-route tests in
`coherent_terrain_transaction_tests`. Suggested new tests: 80 units sharing one
squad start cell and goal (all served within one pass, `shared_queries > 0`,
`search_deferred == 0`), a unit whose guard forbids the borrowed polyline (stays
deferred), and a 96-unit run proving every unit is served within
`ceil(96 / 32)` passes.
