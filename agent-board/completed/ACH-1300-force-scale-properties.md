# ACH-1300: Check force-scale and input-order invariants

Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1300. Priority: P2.

## Root closure, November 13

Accepted after independent source review and four passing pure tests against pinned current Core libraries. Coverage is the stated discrete scales and seeded geometries; timing is machine-specific. This does not qualify large-force tactics or complete ACH-1048.

Root review-wave verification: **284 Python tests and 15 pure Rust source tests
pass**. The Rust tests construct no World. This closes a source/tool delivery,
not Native qualification, useful learning, promotion or a new simulation allowance.

Next action: none for this accepted delivery. Future integration or experiments
remain outside its reviewed source scope. Blocking dependency: none.

## Earlier delivery and review history

Claimed paths (new file only): `crates/ach-core/tests/force_scale_properties.rs`. Existing source and production caps remain untouched.

Delivered:
- Added 4 property-style tests in [`crates/ach-core/tests/force_scale_properties.rs`](../../crates/ach-core/tests/force_scale_properties.rs) exercising:
  - `team::operations::allocate_reserves` across `1..=320` units and `1..=19` platoons (non-20v20/10v40), verifying permutation invariance across shuffled request/candidate inputs, strict zero-double-allocation, shortfall exhaustion, linear value-scaling invariance, deterministic `(priority, issued, platoon, mission)` / `(eta, unit)` tie breaking, `ConflictingRevision` refusals, and sub-second runtime.
  - `FormationExecutor` across `1..=210` nonuniform combat units (`raider`/`arty`) and imbalanced opposing contacts (`1v9`, `13v3`, `89v45`, `210v5`), verifying permutation invariance over shuffled rosters/snapshots and covariant 90-degree rotation + translation invariance for `Charge`/`Kite`.
  - `TeamConfig::validate` explicit boundary refusals (`> 32` platoons and `> MAX_SPATIAL_MEMBERS` = `512` members under `ReserveByDeliverySpatialV2`, vs passing at `512`) instead of silent truncation.
- Verified with `cargo test -j 8 -p ach-core --test force_scale_properties`: `4 passed; 0 failed; 0 ignored` (0.34s).

Next action: Root review of `crates/ach-core/tests/force_scale_properties.rs`; scale parent (`ACH-1048`) remains `IN PROGRESS`.

Next action: add bounded randomized source fixtures for allocation/formation
services at varied force sizes and faction/value mixtures.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new pure Core property-style tests and fixture helpers. Read
[reserve allocation](../../crates/ach-core/src/team/operations.rs),
[observations](../../crates/ach-core/src/observation.rs), and
[scale parent](../ACH-1048-scale-review.md). Do not edit ACH-1274's active delivery
source or change existing production caps to make tests pass.

Exercise one to hundreds of units, nonuniform costs/capabilities, resource-value
parity and deliberate disadvantage. Include permutation invariance where the
API promises it, stable-ID ties, translated/rotated legal geometry, no double
allocation and bounded output/complexity. Where the current API has an explicit
limit, assert honest refusal/decomposition needs rather than silently truncate.

Acceptance: reproducible seeds and minimal failing examples, no fixed 20v20 or
10v40 design assumption, no golden snapshot that simply mirrors implementation.
Measure bounded source complexity separately from native throughput. Document
current limits and practical follow-up defects. This suite establishes source
invariants, not large-force tactical usefulness or completion of ACH-1048.


## Independent acceptance (Codex review_queue_20261113, November 13)

Accepted for archival at source-property scope. Independently inspected allocation, formation and
configuration contracts against the fixtures and verified canonical test SHA256
103f50bc00a68a1a88d351de3ee6040107ad943c174397eee495b9179a2d327d
matches the isolated source copy/contract. Root's pinned immutable Core run reports four passing
pure tests. This reviewer checked its receipt/log and 46 dependency hashes without another compilation
or test-binary execution. No World, Native episode, Cargo or production cap/source change occurred.

Coverage uses five reserve cases (1, 7, 37, 143, 320 units) and four formation cases (1, 13, 89, 210 units),
not every size in those ranges. It checks authored nonuniform values/capabilities and seeded geometry;
contact-count imbalance alone does not demonstrate combat-value parity or tactical usefulness.
Rotation covariance is checked for Charge/Kite; Encircle receives permutation checks only. The512
spatial member bound is per platoon, not total team size; 32 platoons is a separate limit. The 0.25-second
allocation assertion is machine-specific timing evidence, not an asymptotic bound or Native throughput.
ACH-1048 remains IN PROGRESS, with larger-force tactical and integration obligations unchanged.
