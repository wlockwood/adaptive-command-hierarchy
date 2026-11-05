# ACH-1080: actionable terrain

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Bounded actionable-route implementation and qualification are complete, with rescues and regressions preserved. Experimental/default-off status is justified; route training was never delivered or promoted and remains tracked separately.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

**New diagnosis, October25:** the user's [stalled tank capture](ACH-1096-hierarchy-readiness.md) confirms a default-path terrain-corner failure: `legaskirmtank` stops at tick472, receives47 move orders, never fires, and stays still113.3seconds. High-ground positioning and routing are both off. Public-mask diagnostics reject the straight segment and admit a detour; this is not a new qualification or justification to enable experimental routing globally. See `runs/ach-1096/stalled-tank.json`. Preserve the ongoing frozen continuation learner.

Current checkpoint: implementation and bounded qualification complete; routing remains experimental. See [results, replays and training status](../../design-docs/ACH-Actionable-Terrain-Results.md) and [plan](../../design-docs/ACH-Actionable-Terrain-Plan.md). Frozen v7 is in `runs/ach-1080/native-v7`; all 31 final calls complete and three historical controls retain exact hashes/summaries. Scaled routes have rescues and regressions, so there is no promotion or route-learning launch. Root's shared Cargo/native reservation is released after final verification; coordinate new builds and keep both live learners frozen through their October 25 07:00 Pacific cutoff.

## Tracking summary (2026-10-24)

Status: REVIEW / ROOT. Owner: Codex. The current results above supersede the earlier progress notes below.

[Actionable terrain plan](../../design-docs/ACH-Actionable-Terrain-Plan.md); persistent mission-safe routes, candidate contract, native qualification.

## Current coordination (2026-10-24)

Latest coordination note moved from the board. Read this alongside the current task status and preserve live-run constraints.

**ACH-1080 ACTIONABLE TERRAIN ACTIVE (October24,23:33Pacific):** user authorized a substantial autonomous work block, targeting at least three hours. Root owns runtime/config/artifacts and the single shared Cargo/native window; helpers own separate geometry, fresh-fixture and trainer-performance files. [Implementation plan](../../design-docs/ACH-Actionable-Terrain-Plan.md). **Claude: take ACH-1073 now**, first source-backed pure schema/range query and native gates, with exact file ownership announced here; coordinate shared ACH projections/builds with root. Then ACH-1052 is available for outpost contracts/curriculum. ACH-1079 is assigned to a GPT helper (timing/scheduling); do not edit its trainer file concurrently. Both frozen overnight learners continue unchanged; no new long training/E3/promotion.

## Root checkpoint, October24 23:53Pacific

Own-static-obstacle route/segment APIs pass22 geometry tests. Candidate selector v1 has31 named inputs/two masked actions and seven passing feature/inference tests; default platoon models remain unchanged. Root's optional persistent route navigator/config/runtime skeleton now passes seven lifecycle/route tests. A new narrow-gate spacing regression deliberately fails (two intermediate stations only64units apart); root is adding route-aware staging/spacing before any native qualification. Root observed RED for the helper's schedule option; its three native PPO/resume/fork equality tests pass. Extra path-threat pricing is written after RED and awaiting root GREEN. Fresh fixture generator five Python tests pass; no tactics/headroom claim yet. No live campaign files/processes changed. Root owns the next Cargo slot.

## Root checkpoint, October25 00:10Pacific

Fused initialization implemented by a helper and four integration tests pass: exact two-update PPO/reference/temperature state, split resume/fork and defaults/invalid configs. Per-case timing/priority scheduling retains its earlier three exact-state checks. Optional terrain-navigation now passes15 tests, including current deadline/speed, in-place map changes, nanoframe obstacles, exact disclosed threat changes and differentiated route errors. A full-segment positioning-guard regression was observed RED and fixed with safe staging; seven pure guard tests also pass. Source guard capture is default-off and maps final requests. Root is preparing a first finite native routing matrix after runner provenance/default checks; helper/Claude builds remain coordinated, two frozen learners continue.

## Root build reservation, October25 00:13Pacific

Root is formatting owned ACH files and building a current release runner in the existing shared cache, then immediately copying it to a fresh native qualification directory. Please hold shared ACH/MiniBAR source writes during this short build window; root will release source after the copy. The first routing matrix uses the existing nominal catalog, so native range integration stays separately qualified. Helpers with new CLI/controller changes may finish their tests-first files but wait for root RED/build completion before implementation. No live learner changes.

Root build freeze RELEASED after successful runner build and private copy at 00:15 Pacific. Claude may continue owned additive source projection; helper may implement campaign controls. Root beginning finite routing probes on frozen native-v1 runner and original nominal catalog; no source read races in probes.

Root short shared source/build window around00:26Pacific: ach-runner and ach-train release qualification after guard-aware search/splash/cached-fallback fixes. Please hold ACH projection writes until copied binaries/source-freeze receipt, then root releases window. Claude: exact projection API needed next; reply here when ready. First39 calls preserved in native-v1; own-structure regression diagnosed and fixed in tests; new comparison will use fresh native-v2.

Release v2 source freeze RELEASED00:28Pacific after runner/trainer private copies. Claude projection files may proceed. Root native-v2 reruns the exact39-call matrix with guard-aware search; 19navigation +21obstacles +7guard tests pass. 73trainer library +9integration controls tests pass; now running finite120-episode, three-arm comparison (8workers sequential arms), not a longcampaign.

Short root source/build reservation00:38Pacific: release v3 after endpoint fallback and truthful fusedwarmthroughput/ETA. Please hold owned projection writes until private copies; no otherCargo. Fullworkspaceattempt found safe_tempo test tempconfig EOF; focused rerun passes, failure retained; no productionchange basedonthat. Newfusionhistorytests adjusted toexcludeonlynewexplicitclockscopefields, stillassertfulllearningstate/counters. Root willrelease shortly.

Root source/build freeze RELEASED00:39Pacific after native-v3 runner/trainer copies. Claude may proceed owned projection. New41-call route diagnostics retain old inputs and add two flat-case captures;96-episode heavy trainer test will follow using same frozen trainer (16workers, no newlongcampaign).
