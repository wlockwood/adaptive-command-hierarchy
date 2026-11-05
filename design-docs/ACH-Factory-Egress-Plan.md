# Factory Egress Implementation Plan

> **For agentic workers:** Use superpowers:subagent-driven-development or superpowers:executing-plans task by task.

**Goal:** Keep land-factory release aprons and a short usable route beyond the local base clear of our new construction, for bot and vehicle labs.
**Architecture:** Extend the user-approved construction-safety placement reservations with a public-geometry, bounded, cached egress planner. Entry points include compact bootstrap planning, defensive siting and final Build admission, so a late fixed queue cannot bypass the rule. Existing frozen runs/executables/contracts are untouched.
**Tech Stack:** Rust, existing MiniBAR source factory geometry, compiled movement masks, grid routing; pure map/geometry tests and measured release microbenchmarks.
**Spec:** This document records the user's additional factory-front/short-outside-route requirement and the implementation choices below. It extends ACH-Protected-Expansion-Plan placement safeguards; no new approval flow or training launch.

## Design and approaches

User requires a clear factory front and ideally a clear, not-too-long route outside the base; asks about computational expense. Short exit-only reservations already exist but end at release boundary. Permanent large straight strips are cheap but fail around terrain and waste space. Full pathfinding for every candidate/frame is unnecessary. Chosen implementation: source-sized apron plus one bounded route for each distinct produced ground movement profile, cached by relevant public layout; proposed footprints usually need only intersect the cached swept corridor. Rerouting/layout invalidation is bounded. This is a construction guarantee over known geometry, not a promise against temporary traffic/enemy obstruction or globally optimal road planning.

Use actual own disclosed heading or caller-known planned facing, never an enemy prior to guess front. Unknown facing stays explicitly conservative and cannot be presented as a proved particular front. Determine produced LAND classes/radii from the factory's public source menu, excluding aircraft/ships/immobile products. Respect bot/tank class slope masks and the largest collision radius in each class; missing masks fail closed for a new factory.

Reserve at least a 128-unit apron beyond native release with margin 16 on each side of the widest product. Route beyond the bounds of nearby connected base structures and pending plots, including a 64-unit exterior clearance; exclude remote outposts from the local cluster. Maximum route length 1024 world units, maximum detour ratio 2 relative to chosen exit/exterior goal, 4096 expanded nodes per profile/search, deterministic bounded goal choices. Coarse search followed by continuous body/terrain clearance proof; no straight/partial-path fallback. A cache holds at most 64 layouts/results; changed geometry/terrain/profile/facing invalidates. Cached clear footprints do not invoke A*. Reject a placement that blocks the apron/corridor or makes the exterior goal interior without a bounded valid replacement. Explicitly diagnose inherited blocked/unknown states; never fabricate an exit. Reservations block building, not unit transit or fire.

## Tasks and ownership

- [x] Pure egress module/tests (GPT helper): new opening/factory_egress.rs and tests/factory_egress.rs only, return public results and counters. No source sibling edits or World/native episodes. Coordinate interface before implementation. Include a release ignored microbenchmark with no World.
- [x] Root integration: DefenseSiting owns shared bounded cache; compact power/LLT and defense candidates reject blocking layouts; final runner Build admission covers scripted as well as adaptive orders. Handle prospective factory placement before surrounding power cluster. Preserve actor-only knowledge and stable rejections/diagnostics.
- [x] Root validation: straight and bent exits; all facings; vehicle versus bot masks; larger products; ring/wall closure beyond old short lane; multiple factories; adjacent layouts/cross-side cache identity; pending plots; unknown facing; deterministic over-budget and maximum-length behavior; lifetime cache invalidation. Verify prior source-backed opening placement/energy/security regressions.
- [x] Read-only review after integration; measure cold planning and cached checks separately in release. If needed, freeze a new finite max2-call/max1-capture contract before any physical episode; don't reuse exhausted ledgers. No extended training.
- [x] Record exact measured costs, replay if captured, limits and board handoff.

## Review focus

Factory-front dimensions must include the widest actual product; tanks cannot inherit bot routes. Own heading is already disclosed in ActorSnapshot. Future reserved plots must not become actual movement obstructions for builders outside this prospective-layout planner. Unit movement must remain free to cross reserved corridors. Base cluster must exclude remote units/outposts and cannot span two sides. Inherited obstruction must be diagnosed rather than claimed fixed. Maximum-work/caches must include hostile dense/unknown layouts.

Completion evidence: [results](ACH-Factory-Egress-Results.md). Two original native calls plus one separately preregistered compact follow-up after the pad-passability review finding; original budgets/results preserved.
