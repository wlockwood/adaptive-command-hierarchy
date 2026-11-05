# Land-factory apron and egress safeguards

Implemented ACH-1130 as a construction-placement safeguard. Bot and vehicle products use their own source movement masks and collision radii. The new planner reserves a 128-world-unit apron past the native factory release line, with 16 units of side margin beyond the widest product, and a short route outside the nearby base. The entire source construction-pad-to-release segment is also qualified per movement class at its actual body radius. It does not apply the exterior side margin inside the factory itself.

The local base includes own/planned static footprints within 384 units of the factory footprint, followed by 128-unit adjacency closure. Exterior endpoints require 64 units plus body clearance from all known geometry. Routes include the release prefix, have length at most 1024 units and detour at most twice direct pad-to-goal distance. Actual owned cardinal heading or planned facing identifies the front; unknown heading conservatively checks all four fronts. Air-only factories need no ground road. Missing required movement masks fail closed.

All construction paths pass the safeguard before authorizing resources: ordinary scripted orders, adaptive offers, compact bootstrap power/LLT layouts and defensive candidate selection. Bootstrap factory relocation tests egress before surrounding power placement. Cumulative power layouts are checked after ranking, with at most 64 checks per beam depth and 64 final defense checks. Source release reservations no longer become artificial walls for builder transit. Finished/canceled/lost factory proposals are not retained forever; current real factories come from owned observations.

## Measured computational cost

Optimized release build on this workstation; these are geometry microbenchmarks, no World construction or physical simulation. The representative fixture has the real opening source catalog, 252 owned actors: one factory, one commander, 200 mobile combat units and 50 other structures.

| Work | First run | Final prefix-qualified run |
| --- | ---: | ---: |
| New immutable context + first check, mean of 40 | 2.026 ms | 1.322 ms |
| Cached check, mean of 1000 | 30.642 microseconds | 30.522 microseconds |
| Cached check, 95th percentile | 41.700 microseconds | 58.500 microseconds |
| Cached path searches, all 1000 checks | 0 | 0 |

The small synthetic fixture measured about 0.93 microseconds per cached check in the final run; it is not the representative 252-actor result. Cold and warm work are deliberately separate. Immutable map/catalog Arcs avoid full terrain hashing per candidate; mobile traffic and tick changes do not invalidate static layout caches. Changed static/planned geometry and facing do. The cache holds 64 layouts. Hard limits are 4096 expanded search nodes and 64 native search calls per check, eight ground factories, 32 profile/facing corridors and 128 static layout bodies. The current bounded opening stays within these limits; a larger base needs an explicit larger or spatially partitioned policy. These are measured checks, not an end-to-end training throughput promise.

## Physical and pure verification

The original prospective contract allowed two 9000-tick episodes/one capture. Open protected and no-wind ridge protected both finished with zero rejected actions and zero unresolved jobs. Factories released constructors and continued combat production. Open side0 canceled initial construction under pressure, so its initial-plan outcome remains incomplete; this is the existing risk-policy issue, not relabeled success.

Independent review then found that exterior-only proof did not cover product-class passability inside the yard. A pure test first reproduced a new tank factory being incorrectly accepted with only its pad cell impassable. The fix checks the complete release prefix. A separately registered single compact ridge follow-up on the final source also completed both initial plans, with zero rejected actions and unresolved jobs, and records an explicit release prefix/radius for every class. Earlier binaries/results and both original and follow-up budgets remain unchanged. Total: three physical episodes, one capture; no training or promotion.

Final runner: `runs/ach-1130/ach-opening-egress-prefix.exe`, SHA256 `a8b0385249080329aa6c26c6f5ea690fe2733391e0f981d74cfb0f26ebd8cf9e`. Final owned-layout evidence covers bot2, bot3 and sbot2 on both sides, with complete pad-to-exterior path lengths about 411–435 units. Native scenarios use the current bot-factory opening. Tank movement-class/radius/yard rejection and mixed geometry are independently covered by pure tests; this does not claim a full vehicle-opening or native BAR qualification.

All-target workspace compilation passes. Fifty-three focused pure checks pass: eleven egress tests, three integrated source-layout tests, four private host/lifecycle tests, and thirty-five compact/energy/expansion/defense/security regressions. Both ignored release microbenchmarks were explicitly run and passed separately. No repository-wide test run was performed.

Artifacts:

- [Recorded factory corridors](../runs/ach-1130/factory-egress.png), with [source SVG](../runs/ach-1130/factory-egress.svg). These are schematic static footprints, not replacement game icons. Rendered and visually inspected in headless Chrome.
- [Open protected replay](../runs/ach-1130/open-protected/replay.html), from the initial exterior-qualified revision.
- [Final prefix-qualified audit](../runs/ach-1130/final-audit.json), [final results](../runs/ach-1130/ridge-protected-prefix/result.json) and [performance](../runs/ach-1130/performance-prefix.json).

## Limits

This prevents our planned buildings from sealing known factory roads. It does not turn reserved roads into impassable movement masks, promise traffic-free space during combat, model vehicle turning envelopes, or guarantee routes through hidden enemy structures. Existing movement and builder exit-clearing manage temporary traffic. Public immutable map features remain conservative obstacles; recognizing a subsequently cleared feature requires a new/disclosed map context. Risk-priced cancellation remains ACH-1129; this change does not claim improved self-play win rate.

No sibling MiniBAR source changes were needed in this step. No commit, push or extended training was started.
