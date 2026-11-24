# ACH-1301: Expand deterministic terrain-route contract coverage

Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1301. Priority: P2.

## Root fixture repair, November 13

The two reviewed cases now assert their required premises. With those assertions
added to the original geometry, isolated pure Rust tests fail exactly the two
identified cases: the 800-height candidate is missing, and the claimed clear goal
is blocked. Root then enlarged the passable island inside the moat and reduced
the final-connector obstacle radius from 3 to 2. All five tests pass against the
SHA256-verified current frozen Core library; there is no World or episode.

The high-ground case now requires an enumerated 800-height candidate, rejects
it through routing, and retains nonempty reachable lower candidates. The final
connector case separately proves the goal body clear and the connector blocked.
Passability layers are supplied fixture facts; no slope-to-mask conversion or
route learning headroom is established.

[RED receipt](../../.review/unblock-20261113-v1/terrain-contract-source-review/red/receipt.json),
[GREEN receipt](../../.review/unblock-20261113-v1/terrain-contract-source-review/green/receipt.json).
Root accepted the fixture repairs and five pure source contracts. Actual route learning qualification and adapter mask conversion remain outside this completed test delivery.

## Earlier delivery and review

Claimed paths (new files only): `crates/ach-core/tests/terrain_route_contracts.rs`, `agent-board/ACH-1301-gap-report.md`. Existing source, manifest, and frozen cases remain untouched.

Delivered:
- Added 5 source-only contract tests in [`crates/ach-core/tests/terrain_route_contracts.rs`](../../crates/ach-core/tests/terrain_route_contracts.rs) covering slope vs absolute height, post-legality high-ground filtering, `ALLTERRAIN`/`KBOT`/`TANK` layer separation, same-cell chord and goal-cell vs goal-point minimized counterexamples, asymmetric `64x32` grids/choke tangency/obstructed final segments, unknown classes/unprofiled contacts, and deterministic threat avoidance.
- Documented contract gaps and narrow repair proposals in [`agent-board/ACH-1301-gap-report.md`](ACH-1301-gap-report.md).
- Verified with `cargo test -j 8 -p ach-core --test terrain_route_contracts`: `5 passed; 0 failed; 0 ignored`.

Next action: Root review of `ACH-1301-gap-report.md` narrow repair proposals; route-learning readiness (`ACH-1092`/`ACH-1054`) stays `BLOCKED`.

Next action: map the public route/footprint contracts and author portable
adversarial geometry cases, without touching the route-learning campaign.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new route-contract test modules/fixtures and a gap report. Read
[terrain diagnostics](../../crates/ach-core/src/terrain_route_diagnostics.rs),
[ground forecast](../../crates/ach-core/src/ground_forecast.rs),
[route parent](ACH-1092-route-learning-readiness.md), and
[current manifest work](ACH-1257-contextual-route-manifest.md). Coordinate actual
route-source changes with its owner; do not replace its candidate or frozen cases.

Exercise slope versus absolute height, goal-cell versus goal-point reach,
same-cell chords, asymmetric footprints, narrow exits, obstructed final segments,
unknown inventories, all-terrain versus bot/tank access and observed dynamic
blockers. Use existing source-exposed geometry contracts; no native World is
constructed just to generate expected answers.

Acceptance: explicit safe/refused/unknown expectations, deterministic generation
and minimized counterexamples. Test height preference only after route legality;
high elevation is not automatically inaccessible or reachable. Record missing
adapter facts instead of relaxing guards. Deliver source evidence and narrow
repair proposals, without claiming route-selector learning headroom or freeing
the blocked ACH-1092/1054 parents.


## Independent source review (Codex review_queue_20261113, November 13)

Keep REVIEW for two fixture corrections. No Rust edits or Cargo invocation were made by this reviewer;
the delivering agent's five passing tests were not independently rerun.

1. The claimed post-legality 800-elevation filtering is vacuous: high_ground_candidates samples the
peak at (256,256), whose radius-8 body touches blocked moat cells. Local segment_clear excludes it
before enumeration. The test never asserts any 800-elevation candidate is enumerated, and all(<800)
passes even for an empty vector. Enlarge the passable island (for example moat perimeter at rows/cols
6 and 9, enclosing cells7..8), assert an800 candidate exists before route filtering, then assert it
is removed and a reachable lower candidate remains. Passability layers are supplied manually here;
this does not test conversion from slope values into movement-class passability.

2. The alleged final-segment-only blocker also blocks the goal itself: goal(236,96), obstacle(229,96),
obstacle radius3 plus body radius4 gives exact tangency distance7. The production <= test rejects
at initial endpoint validation. Terrain-only passable ignores obstacles. Use radius2 instead, assert
segment_with_obstacles_passable(goal,goal,4,obstacles)==Ok(Some(true)), then explicitly assert the
cell-center-to-goal segment is blocked before checking the route refusal.

The strict route_with_obstacles API explicitly documents conservative required-cell-center routing;
the two neighbor-fallback proposals are capability changes requiring separate source-owner review,
not established violations of its present contract. Candidate equality is structural determinism;
no serialized byte equality is asserted. Existing unknown-class, missing contact identity, movement
layer separation and tangency checks otherwise match inspected source. Route-learning parents remain
BLOCKED; this review adds no Native or learning evidence.


## Final independent acceptance after fixture repair (Codex review_queue_20261113, November 13)

Accepted for archival at source-contract scope. Canonical test SHA256
`0dfc2b96c910dc67d46a9c716c21b2d420e8adba9f3f859f4a08d07626ef41f6`
exactly matches the green source copy and contract pin. Independently verified the frozen build receipt
SHA256 `98dae62dd6791759eabe10771188a7d02e7c75c7b7765274cb56e5f412f87992`, all735 source
pins and46 dependency pins, including the exact ach_core rlib used by isolated rustc. The canonical
terrain/guard/policy source files match the tested frozen copies.

The pinned red logs show precisely the missing800-candidate and goal-obstacle-clearance assertions
failing (3passed/2failed). The red-to-green source delta is only the moat perimeter6/9 enclosing
passable cells7..8 and obstacle radius3->2. Green compiled successfully and its retained pure-geometry
log reports5passed/0failed. The800candidate is now explicitly enumerated then removed by route
filtering, with reachable lower ground remaining. Goal-body clearance and blocked final connector
are separately asserted. This reviewer validated source/pins/receipts without rerunning the already
bounded geometry binary; no additional compilation, Cargo, World, Native episode or training occurred.

The gap report now explicitly says supplied movement-class passability, not slope conversion, and
structural equality rather than serialized byte equality. Conservative strict-route endpoint behavior
is a documented capability limit; proposed fallback changes need separate source-owner review.
Circular footprint adapter safety and dynamic Native occupancy remain unqualified. Route-learning
parents ACH1092/1054 remainBLOCKED. This acceptance grants no Native allowance or training authority.

Root verification: all five pure Rust geometry tests pass against pinned current Core libraries. This archives the
source-contract delivery; no future Native collection is authorized by completion.
