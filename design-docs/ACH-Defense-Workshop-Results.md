# Defense workshop results

Implemented November 2, 2026 in this checkout. The workshop provides a local browser editor, source-backed challenges, finite native attack testing, sampled replay and immutable demonstration storage. [Run it](../examples/bar-defense-templates/WORKSHOP.md).

## Delivered behavior

- Supreme Isthmus and All That Glitters, each with extractor-protection and region-denial scenarios. Original map height/metal/movement layers are preserved byte-for-byte in a new workshop bundle.
- Armada and Cortex palettes with LLT, MLT, HLT, MRPC, teeth, walls and stationed T1 mobile artillery. Separate aliases preserve the original mobile attacker definitions.
- Native-grid placement, move/rotate/delete/undo, footprint/terrain/budget checks, target/region editing, nominal range display, zoom/pan, library save/reload and JSON import/export.
- Fresh-world attack levels at 50%,60%,70%... of full installed M+E/60; independent work budget; affordable integer packets; default ceiling300%, maximum500%; paired controls; conservative unknowns and optional stop at first qualified break.
- Asynchronous single-job evaluation, progress/wave summaries, cancellation and sampled replay. Source input, executable and layout snapshots bind results to the demonstrated design. Editing geometry or changing source inputs prevents stale evaluation attachment.
- Human examples are immutable JSON with designer notes, source/evaluator hashes and matching measured outcomes. This delivers example collection; no learning model or in-game policy is promoted.

## Validation

Fresh checks passed: 27 workshop Python tests plus 19 existing source/archive/physics regression tests. UI helper checks, native acceptance and real browser interaction checks are recorded below. These focused checks do not claim the unrelated repository-wide suite passed.

The domain acceptance used **18 preregistered native calls**, all with durable results and execution claims. It covered all four map/mission scenarios, both factions, three consecutive percentage levels, original mobile artillery movement and actual execution from a private binary snapshot.

Both defensive aliases fired while remaining stationary across sampled frames: Shellshocker up to3shots and Wolverine up to2shots on the Supreme scenarios. Original mobile `armart`/`corwolv` attackers moved and retained source weapons. This proves the workshop's stationary conversion and request wiring within the simulator; it does not establish general defensive effectiveness.

The 50/60/70% native probe targeted604.1667 /725 /845.8333 resource value and fielded actual costs552 /690 /828. Those protection outcomes remained unknown because their controls had not lost by the short900-tick acceptance horizon. Qualified breaks and resistance in the other scenarios were retained separately.

Real headless Chromium tests exercised all eight map/mission/faction combinations, snapped placement, selection/drag/rotation/deletion/undo, immutable save/reload, actual file download/import, zoom, movement mask, responsive390px layout, native async evaluation, replay controls and owned cancellation. Browser tests found and corrected slope-preview disagreement with native preflight, cross-map/stale replay context and off-grid import normalization. Final detailed browser evidence is in the UI report.

Independent review additionally found extreme JSON integer overflow at the domain boundary; a regression now rejects it without aborting the HTTP connection. HTTP tests also cover cross-origin requests, nonfinite/oversized numbers, source-change/stale-evaluation binding, immutable saves and single-job cancellation.

## Evidence

- [Source/export report](../runs/defense-workshop-data-report.md), [domain report](../runs/defense-workshop-domain-report.md), [UI report](../runs/defense-workshop-ui-report.md), [independent review](../runs/defense-workshop-independent-review.md).
- [Source bundle](../runs/defense-workshop-inputs-v1/bundle.json), [native acceptance](../runs/defense-workshop-domain-probes-v1/acceptance-report.json), [mobile-artillery probe](../runs/defense-workshop-domain-artillery-probes-v1/report.json).
- [Desktop screenshot](../runs/defense-workshop-ui.png), [mobile screenshot](../runs/defense-workshop-ui-mobile.png).

The Cortex MRPC exporter needed a workshop-only adapter for its source-shared Gauntlet smart-trajectory script. The adapter checks actual script bytes, source checker/priority/backup roles and shared cooldown; its input receipts remain separate and explicit. No frozen campaign, BAR/Recoil source, sibling MiniBAR source, existing exporter, executable or catalog was modified.

Remaining scope: source-archive movement and geometry approximations, nominal rather than guaranteed clear-shot range preview, finite seed/horizon outcomes, no live BAR integration, no repair/endurance/construction-order learning, and no QRF/bomber simulation. All recorded examples and outcome qualification remain visible rather than becoming automatic training labels or promotions.
