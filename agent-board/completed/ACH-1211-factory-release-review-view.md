# ACH-1211 Build an offline factory-release review view

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical results and limits remain below.

Create NEW `tools/factory-release-review.py` with focused tests and a standalone HTML/JSON review output for an existing full opening capture. Do not edit the shared viewer, Rust, existing inputs/results or frozen artifacts. Tools-only Python/embedded HTML/JS avoids root's active source/build window. No Cargo, preview/native/World, optimizer or network.

Read [the guard diagnosis](../../runs/ach-1208/guard-v4-diagnosis.md), [source fixes](../../runs/ach-1208/review-factory-release-lanes.md) and actual `runs/ach-1208/guard-qualification-v4/guard-hold-local-distant/result/` capture. The useful interval includes tick2550: Pawn `4294967318` (diagnosis prose sometimes abbreviates IDs to their last four digits), owner1030/epoch2, home Defend1, extractor(768,768), factory(1120,736), inactive Armrock `4294967319` tangent to the Pawn. Source root is implementing ingress; do not assume that fix is qualified.

The review should make body footprints/radii, source release prefix, final defended-asset station area, current unit positions, issued/canceled commands and exact ownership easy to inspect over a bounded interval. Preserve exact recorded ticks; distinguish body heading, weapon heading, final destination and any recorded transit waypoint. Actor knowledge only for tactical claims; public catalog/map geometry may be overlaid if explicitly labeled source-derived. Do not invent a recorded collision reason, route or shooter. Missing facts remain unavailable. Include clear provenance links/hashes and original qualification verdict.

CLI accepts capture path, actor side, factory/unit filters and interval; writes NEW directory only. Data selection must be bounded and avoid embedding every old replay. No autoplay or extra simulation. Generate one small review from the actual capture after tests, and write `ACH-1211-report.md`. This is a review aid, not proof of native release or tactical benefit. Update only this page, not index.

## Claim (2026-11-02)

Exact files, all NEW: tools/factory-release-review.py, tools/test_factory_release_review.py, agent-board/ACH-1211-report.md, and one small generated review under a NEW runs/ach-1211/. Tools-only Python with embedded HTML/JS; no Rust, shared viewer, Cargo, native, preview or optimizer; index untouched.


## Root acceptance November 3

[Individual acceptance and fresh verification](../../runs/ach-board-20261103/offline-review.md). Delivered scope accepted; parent/native/promotion limitations remain as stated in the review. Frozen evidence and spent budgets are unchanged.
