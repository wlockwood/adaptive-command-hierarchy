# ACH-1215 Carry true static footprints into generic route/station facts

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical limits and results remain below.

Design and prepare a reviewable PATCH against immutable `runs/ach-1208/frozen-source-v5/ach/`. Do not apply Rust, run Cargo/preview/native/World/optimizer, mutate frozen evidence or consume an old budget. Deliver `ACH-1215-footprints.patch` and `ACH-1215-report.md` with base hashes and unexecuted test status.

The factory-ingress work proved a general geometry distinction: armlab's exported movement/collision radius42 does not enclose its6x6 footprint (half-extents48, corner radius about67.9). New opening-specific release-lane context carries actual rectangles. Generic `terrain_choice_facts.rs`, terrain station admission and route obstacle facts still use nominal disclosed circles from `UnitProfile`; those measurements must not be called complete physical static-footprint clearance. Parent [ACH-1054](../ACH-1054-terrain-choice-learning.md) and [ACH-1092](../ACH-1092-route-learning-readiness.md) remain unqualified.

Propose a minimal optional, source-backed public static-footprint fact in the generic observation/profile boundary, populated by the MiniBAR adapter only for known definitions. Distinguish physical static rectangles from mobile circles; preserve legacy missing/omitted fields as unknown. Respect actual owned cardinal orientation or a conservative union when orientation is unknown; identified contact uncertainty expands bounds, never reveals hidden units. Do not infer a universal footprint scale from radius or substitute convenient inflated radii for catalog facts.

Thread truthful whole-path/static-shape predicates and provenance into generic route/station diagnostics and admission. Include public static map blockers when the terrain mask does not contain them, or explicitly report that proof unavailable. No width-as-group-capacity inference. Unknown shape cannot become a positive physical-clearance label. Keep Default/Off control and serialized compatibility explicit; preserve mission/token/guard/refusal authority. Do not silently enable terrain interventions or learners.

Tests in the patch should cover the actual armlab corner counterexample, all cardinal facings/non-square footprints, current-contact uncertainty, missing legacy facts, inactive frames, full multi-segment path and endpoint clearance, public blockers with passable mask cells, budget exhaustion and unchanged unrelated/default behavior. Reuse existing exact rectangle helpers or propose their general extraction rather than maintaining conflicting formulas. Root will separately review/apply/compile and register any future native budget; no current physical qualification is claimed.

## Claim (2026-11-02)

NEW files only: agent-board/ACH-1215-footprints.patch (unified diff against runs/ach-1208/frozen-source-v5/ach, base hashes in the report) and agent-board/ACH-1215-report.md. No Cargo/preview/native/World. Pure geometry is compiled and tested in a standalone rustc build (not Cargo, not the real crate); adapter and integration edits are unexecuted. Index untouched.


## Codex terrain review, November 3, 2026

Reviewed patch against actual current source; catalog shape facts and actual diagnostic station admission are already live. Found and corrected direct public API validity holes: invalid deserialized zero-cell footprints, malformed bodies and invalid/overflow public inventories cannot yield positive shape/admission results. Added permanent direct-API regressions. Exact segment/rectangle geometry, closed tangency and conservative orientation were retained. Nominal legacy catalogs retain unavailable footprints and no full-world physical or tactical qualification is claimed. Root owns final crate verification/archive decision. See [per-ticket review and evidence](../../runs/ach-board-20261103/terrain-review.md). Frozen inputs, executables, old evidence and budgets are unchanged.


## Root acceptance November3

[Individual current-source acceptance](../../runs/ach-board-20261103/integration-acceptance.md). Own delivery accepted with exact limits; unfinished parent/native/tactical gates stay open. No policy promotion or old allowance reuse.
