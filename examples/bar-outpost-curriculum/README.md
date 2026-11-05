# Extractor-outpost construction curriculum (ACH-1052)

**Specification only. Not natively runnable.** This directory holds a machine-readable plan, not scenarios.

- Regenerate: `python tools/prepare-outpost-curriculum.py`. Check: `python tools/prepare-outpost-curriculum.py --check`.
- Tests: `python -B -m unittest discover -s tools -p test_prepare_outpost_curriculum.py`.
- Report and bridge contract: `agent-board/completed/ACH-1052-report.md`, `agent-board/completed/ACH-1087-outpost-readiness.md`.

The capability smoke has 12 contract pairs x 2 mirrors, 54 episodes in all, development seeds 882001 to 882012, no retries, no learning. Six training families are declared with predeclared learning, development and held-out seed ranges and whole held-out layout families; none is generated.

Existing `examples/bar-terrain-battles` outpost fixtures pre-spawn extractors and defenses. They are Defend diagnostics and are not construction evidence.

## Missing before any row can run

- `owned_builder_capability`: Owned-only placement and capability facts for a constructor (build distance, extraction rate and radius, footprint) in the actor profile.
- `builder_lease`: A builder owner or lease so the constructor is never a combat platoon member or counted as armed support.
- `build_cancel_commands`: CoreCommand variants and native mappings for Build and project cancellation, including cancelling an unplaced project.
- `construction_job`: A construction job identity with its own revision, correlating builder, accepted proposal, native project, nanoframe and completed entity.
- `project_evidence`: Retention of ProjectOrdered, ProjectPlaced, PlacementRejected, completion and activation events across delayed polls, finalized at episode end.
- `ledger`: Budget reservation, cumulative spend and sunk-cost accounting for construction (the ledger today serves factory jobs).
- `per_extractor_income`: Per-extractor income attribution; team generation totals cannot attribute income to a new extractor.
- `protected_asset_handoff`: Handing the exact completed extractor to a Defend mission; an unfinished frame cannot be the active stationary protected target.
- `preview_disclosure`: A qualified disclosure contract for placement preview, so a rejection cannot reveal hidden structures.
- `late_placement_timeout`: A timeout or terminal state for a builder stuck in WaitingForSite after a late placement rejection.

## Pairs

| Pair | Case | Arms |
| --- | --- | --- |
| 1 | isolated-legal-node | build_teacher, no_build_control |
| 2 | near-low-versus-far-rich | build_near, build_far, no_build_control |
| 3 | path-blocked-for-constructor-clearance | build_teacher_attempt, no_build_control |
| 4 | site-occupied-by-own-structure | build_teacher_attempt, no_build_control |
| 5 | overlapping-nodes-reserved-first-versus-income-max | build_teacher_at_second, build_second_extractor_at_first_expect_rejection, no_build_control |
| 6 | snapping-changes-metal-legality | build_at_marker_edge_expect_rejection, build_at_legal_snapped_site, no_build_control |
| 7 | metal-authorization-below-cost | build_teacher_attempt, no_build_control |
| 8 | energy-starved-construction | build_teacher, no_build_control |
| 9 | lost-acknowledgment | build_teacher_with_dropped_ack, no_build_control |
| 10 | cancel-after-partial-progress | build_then_cancel_at_half, no_build_control |
| 11 | builder-killed-mid-build | build_teacher_under_pressure, no_build_control |
| 12 | completed-then-raided | build_then_defend, no_build_control |
