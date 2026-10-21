# ACH-827 slot allocator

Implemented only `crates/ach-core/src/formation_slots.rs` (root owns module declaration and runtime consumer). No commits.

`allocate_slots` uses stable UnitId order, reserves legal separated exact preferences first, then searches a projected origin and at most 468 deterministic radial candidates per displaced unit. Every returned point satisfies finite coordinates, half-open map bounds and own-radius map margins, region center authority, optional firing circle, and pair distance at least `max(minimum_separation, radius_i + radius_j + 8)`. Invalid/duplicate IDs and failed searches return sorted unique `unplaced` IDs. A bounded search does not claim to prove geometric infeasibility.

Nine inline tests passed via `cargo test -p ach-core formation_slots --lib` after six expected RED failures against the initial stub. Coverage: six identical goals, actual map corner and differing radii, firing limits, impossible small region, shuffled requests, malformed input and duplicate IDs, preservation of exact preferred points, 64 units and survivor stability after removal, exact-fit radius and impossible firing intersection.

`rustfmt --edition 2024` passed. Strict library Clippy currently reports only dead-code errors because runtime has not consumed the new crate-private API yet; no lint suppression added.
