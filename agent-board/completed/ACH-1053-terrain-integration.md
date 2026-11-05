# ACH-1053: terrain, resource sites and outpost measurement integration

Terrain is now part of native diagnostic environments, legal actor knowledge and replay presentation. Eight exposed terrain cases run; their current controller meets 5/8 objectives. This is a measured baseline, not trained hill-taking, choke-surrounding, route selection or outpost construction. Existing model weights and the 64-input policy shape remain unchanged.

[Machine-readable results](../../design-docs/experiments/ach-1053-results.json), [implementation/training sequence](../../design-docs/ACH-Terrain-Outpost-Plan.md), [fixture/provenance report](ACH-1049-terrain-battles.md), [terrain replay verification](ACH-1050-terrain-replay.md), [tactical service contract](ACH-1051-terrain-service.md), [outpost construction task for Claude](ACH-1052-outpost-training.md).

## Delivered behavior and boundaries

- Actor snapshots optionally carry shared immutable public `TerrainKnowledge` and actual owned-unit movement classes. The native adapter converts and validates a prepared map once, shares it through `Arc` between sides/polls/repeated prepared runs, and retains it for final observation. Static elevation, masks and metal sites contain no hidden enemy entities or dynamic occupancy. Unknown terrain/classes remain unknown. Detached scouts' movement-class entries are filtered with the roster. No full-map copies or validation scans occur in the 30 Hz actor path.
- The core service provides actual-coordinate height queries, class/body clearance, cardinal route alternatives without corner cutting, legal-contact threat costs, local high-point candidates and choke cross-section/exit facts. These are candidate facts; current controllers do not yet select them. Static paths exclude unit/structure occupancy and do not prove native reachability. Core grid limits and bounded search errors are explicit.
- Replays retain native quantized heights, named movement masks and public metal nodes once per recording. Height shading/contours, class selection and raw node-yield labels are visible in both actor and referee modes. Referee-only features remain separate, old captures remain readable, and red health-loss/gold launch rings remain available. Colors do not invent combat bonuses or line-of-fire eligibility.
- `SideOutcome.economy` reports native generated metal/energy, spending, overflow, stored stock, aggregate idle-builder time and stalled build-power time. It is whole-side outcome evidence, not extractor-only income or new actor/learned inputs. Initial stock is excluded from generated income, and full storage does not erase production. Existing reward code does not use or reinterpret the new optional field.

The independent review caught malformed compiled-mask headers that could index private native bits before validation. A regression reproduced the panic. Header/cell-count preflight and one checked native-cache validation now run during preparation, before sampling/allocation. The same case returns `AdapterError`; focused tests pass. No sibling MiniBAR source was changed.

## Frozen native evidence

Final runner SHA256 `abcba652497ed28d3ec845e49855d1a6e74c3ab958cb9c2498ea62b692af5785`; build ACH `818fe55f95b45b46`, MiniBAR `c66ab00f98ca2d39`. Final input manifest SHA256 `96e5d6455fbf2780fd1274759000895dfedd4782e92c66dd90dff4d73c0df7be`.

The first [plan](../../runs/ach-1053/plan.json) ran only eight two-tick construction checks. Six started; both mex variants failed native placement because three nearby extractors selected the same FIRST eligible resource node. No full battle outcomes were collected from that revision. Its exact inputs are preserved under `runs/ach-1053/construction-failed-inputs`, manifest `7b60d11d685cf58d9030975e01ca07430fc2a1c6ac6b668d44870455d3a33bbb`; error receipts are retained. A test that merely allowed overlapping node income was insufficient to establish construction legality.

The construction repair moved only the two auxiliary extractor/node Z coordinates to 928/2144 (and mirrors), keeping unit data, radius, yields, terrain, armies, other structures and orders unchanged. The new guard reproduces footprint snapping and ordered FIRST-node reservations, including rejection rather than skipping a reserved first node. The corrected [revision 2 plan](../../runs/ach-1053/revision2/plan.json) checked those two cases, then ran eight full-horizon compact terrain cases, four predeclared flat controls and two preselected full captures. These 16 calls all exit 0. **Total: 24 standalone native calls, including two preserved construction failures; no full-episode retry or outcome-driven goal tuning.** Final measured episodes have zero rejected commands and zero actor/referee disagreements. Sources, manifest and executable hashes were checked before/after; E3 is untouched.

Four flat controls preserve legacy summary fields, objective clocks and final native hashes exactly against ACH-1046. The new optional economy evidence is deliberately excluded from old-summary equality. Both new full captures match their compact raw summary and final native hash; replay reconstruction verifies all 4200/4500 recorded world hashes. Compact evidence does not retain intermediate hashes.

## Current terrain outcomes

Initial mobile counts are exact. Fixed radar, armed supports and economic assets are additional, separately reported units. Each cell is exposed measurement material, not a held-out evaluation.

| Cell | Own objective | Own mobile lost / initial | Opponent mobile lost | Protected target HP |
| --- | --- | --- | --- | --- |
| High-ground Raid a | failed | 18 / 20 | 17 | Enemy factory 100% |
| High-ground Raid b | failed | 17 / 20 | 17 | Enemy factory 40.7% |
| Choke-exit Defend a | met | 0 / 20 | 2 | 100% |
| Choke-exit Defend b | met | 0 / 20 | 0 | 100% |
| Supported bypass Withdraw a | failed | 7 / 10 | 0 | Not applicable |
| Supported bypass Withdraw b | met | 7 / 10 | 2 | Not applicable |
| Mex outpost Defend a | met | 2 / 20 | 8 | 100% |
| Mex outpost Defend b | met | 2 / 20 | 10 | 100% |

Both high-ground raids fail; one withdrawal succeeds with only three survivors. Quiet choke defenses need pressure/participation qualification before teaching labels. Compact evidence alone does not expose opposing launch participation or per-unit resource losses. The captured failures remain visible and no positive training label is assigned.

## Review replays and economics

- [Extractor-outpost defense](../../runs/ach-1053/revision2/native/mex-outpost-defend-a-full/replay.html): three real source-exported extractors and two solars on authored public sites, plus two HLTs, radar and a 20-unit mobile defense against 20 raiders. All economic/support assets survive; 18 defenders survive. Mobile loss costs 255 metal / 3200 energy. Own mobile launches 38, fixed defenses 9, opposing mobile launches 137 from only 5/20 raiders. This is actual fire, with limited participation; it does not demonstrate optimal defense spending. Banked stock is not income: 840.000084 metal is generated across 140 seconds, 690.000084 overflows, none is spent on construction. Native energy generated is 5600.000292, spent 1935.000066; units were already built at start.
- [High-ground raid failure](../../runs/ach-1053/revision2/native/high-ground-raid-a-full/replay.html): a real 160-unit plateau/ramp/cliff environment. Both forces fire (348 versus 345 mobile launches), yet attackers lose 18/20 and never damage the named target. The existing flat controller is inadequate here; this is not evidence of learned uphill movement or a universally advantageous hill.

Both full captures have stride three world ticks and together occupy 297.10 MiB. Source node yield 2000 is a raw authored value, not 2000 metal/s: actual exported `extracts_metal=0.001` multiplies native MAX eligible yield to produce nominal 2 metal/s per powered active extractor. The native 500 extraction radius is an exporter fallback absent from inspected BAR Lua, not proven BAR parity. Corrected initial placement is qualified; issuing builder Build orders, ownership, approach, progress/completion/cancellation and site reservation/income correspondence still need the construction bridge. Prebuilt extractors receive no construction-learning credit.

## Verification and next step

Fresh verification: **810 Rust tests pass, one existing ignored; 39 Node viewer tests and seven terrain-fixture Python tests pass.** Strict workspace all-target Clippy, formatting, release build and scoped whitespace checks pass. The initial replay CLI key-list assertion was updated for the new optional battlefield field after it correctly exposed the contract change. The native replay unit test separately needed whole-map authority for its external-map fixture. New map/private-bit and economy regressions were observed failing before their fixes.

The existing Cargo cache `runs/ach-809/target` was reused. No new multi-GB target, long training campaign, reward change or model promotion occurred. Browser receipts/screenshots and independent wiring review are in linked reports.

Next connect legal terrain candidates to versioned decision inputs/actions, while preserving old model semantics and flat/large-force controls. Separately implement constructor/placement/budget/feedback ownership, then train the site-choice, build-order/footprint, productive-defense, reinforcement/abandonment and held-out-map batches in ACH-1052. These gates remain open; a terrain picture or prebuilt-outpost victory is not a trained outpost builder.

## Tracking summary (2026-10-24)

Status: INTEGRATED / NATIVE AND BROWSER VERIFIED. Owner: Codex + GPT-6.1 Sol Medium helpers.

[Terrain/native/economy results](ACH-1053-terrain-integration.md); 810 Rust/39 Node/seven Python pass, current terrain baseline 5/8 goals, two replays, four flat controls exact. Not trained terrain or construction behavior.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**Terrain/outpost integration complete (2026-10-23):** [ACH-1053 results](ACH-1053-terrain-integration.md) deliver eight terrain cases, public actor terrain/actual movement classes, route/high-point/choke services, visible terrain/metal replays and native generated/spent/overflow accounting. Current baseline meets 5/8 goals; learned terrain selection and builder construction are not implemented. 810 Rust tests pass (one ignored), 39 Node and seven fixture Python tests pass; strict Clippy/fmt/release pass. Two browser playbacks complete without errors. Total 24 native calls include two preserved setup failures; corrected cases all run with zero rejects/disagreements. No Cargo/native process remains; shared source/build window released, announce before taking it. **Claude: please claim ACH-1052** for the construction bridge/curriculum; root's next terrain task is ACH-1054. Existing 1048 findings and E3 remain unchanged.
