# ACH-860: Line can override valid Pincer staging anchors

Status: read-only source review complete; root subsequently fixed the issue. Only this report was added by this helper. This helper performed no builds, tests, or implementation edits.

Finding in the reviewed M1 snapshot: the cap, `spacing * cohort_count`, does not protect parent Pincer flank destinations. Line can keep valid staging squads outside their assigned arrival areas. Staging still has timeout/urgency escape paths, so this is a lost arrival-driven transition and bounded delay, not an unconditional permanent deadlock.

Root resolution, reported after this review: the public-runtime regression `advancing_line_preserves_explicit_pincer_flank_jobs` reproduced the failure with four units at center z=1000. Root then disabled the whole-platoon Line override for both Pincer (plan 2) and Regroup (plan 3). Root reports the paired regression GREEN and core checks 61/61 passing. This helper did not rerun those checks. The source chain and geometry below document the pre-fix finding; root owns subsequent rebuilding and native qualification.

## Exact source chain

1. `runtime.rs:1123` enables Line whenever the configuration requests it and `plan_context.plan != Some(3)`. Pincer is plan 2 and therefore remains enabled during Staging. `runtime.rs:874` also marks Pincer jobs as Assault outside Engaged/lifecycle stages, so these units are not excluded as held or Regroup jobs.
2. `platoon_plan.rs:1017` generates genuine Pincer flank destinations: lateral `+/-l`, where `l = clamp(clamp(1.5 * reach, 90, 220), 80, 200)`, and forward `-0.4*d` from the objective. Staging uses Hold formation (`platoon_plan.rs:1126` and default branch). `formations.rs:173` adds small 32-unit local offsets to each squad anchor; two-unit squads have no lateral offset on the second slot.
3. `combat_positioning.rs:259` activates line staging for any allowed Raid before its first combat engagement. `:287` builds one whole-cohort lateral line, independent of parent squad roles. `:423` replaces each eligible proposal's lateral coordinate with the retained lane whenever its shift is at most `spacing * self.lanes.len()` (`:447`). It neither checks Pincer stage nor constrains the resulting squad centroid to its parent's arrival area.
4. `platoon_plan.rs:1056` considers a staging squad arrived only when its centroid lies within `ARRIVED_DISTANCE = 80` of its held parent anchor. Those anchors remain independent of the modified execution stations. `runtime.rs:1135` rewrites squad execution quality against the execution stations, but it does not change the planner's own anchor/centroid predicate.

## Concrete geometry demonstrating the gap

Use an unobstructed 2000 by 2000 snapshot, mission region center `(1000,1000)`, radius 950, rally `(200,1000)`, and a healthy four-unit force initially on `z=1000`, with no current contacts. Each unit has range 180, speed 50, and no enemy splash information, so minimum spacing is 96. Set fixed Pincer, coordinated execution, Line, and a generous deadline 1000/expiry 1200 to avoid urgency.

The runtime creates two consecutive two-unit squads. Equal squad strengths preserve squad ID ordering, giving units 1/2 FlankLeft and units 3/4 FlankRight. With no contact the objective is the mission center. Parent Pincer staging anchors are `(912,1200)` and `(912,800)` because `d=220`, `l=200`.

The whole-cohort Line reserves the following lateral coordinates:

| Unit | Parent lateral destination | Line lateral destination | Absolute shift |
|---|---:|---:|---:|
| 1 | 1200 | 855.97 | 344.03 |
| 2 | 1200 | 951.99 | 248.01 |
| 3 | 800 | 1048.01 | 248.01 |
| 4 | 800 | 1144.03 | 344.03 |

Every shift passes M1's cap of `96 * 4 = 384`. The modified destinations remain inside authority/map bounds and are at least 96.02 apart, so this example does not require an allocator conflict. Their squad lateral centroids become 903.98 and 1096.02, each **296.02 units laterally away** from its parent anchor. Even perfect execution of the reported stations cannot satisfy the 80-unit arrival predicate. The units can also reverse the intended left/right flank ownership despite retaining individual lateral order.

At unchanged contacts and positions, the lane cache retains the same owner/epoch lanes and the planner holds the same anchors. Nothing in the M1 distance cap recovers the parent destinations. Pincer eventually commits at age 240 or when deadline proximity is at most 150 (`platoon_plan.rs:1075`), or can switch to Engaged on a legal combat encounter. Those exits do not establish correct staging completion.

## Suggested minimal public-core regression

Adapt the existing public `HierarchyBot::step` Line/Screen fixture in `combat_positioning.rs:840` into a four-unit fixed-Pincer scenario with the geometry above. Use `PlatoonPolicy::Pincer`, `TravelFormation::Line`, the default coordinated executor, `deadline=1000`, `expires=1200`, and all cadences 1 to make the test short. Use healthy units with distinct x positions and equal z=1000, a matching combat profile, and no contacts.

From the first output, parse the public `platoon_plan` event to obtain each squad's parent anchor and the `combat_positioning` event to obtain issued stations. Assert Staging. Feed the reported stations back as the next legal own positions at tick 1, then step again. A regression should require that executing the lower tier's destinations can satisfy the higher tier's staging intent: either stations must keep each squad within the parent's 80-unit arrival area or the next planner stage should be Commit. Current source predicts both squad centroids remain over 296 away and Staging persists. This suggestion was not executed during the read-only review.

A focused repair can exclude Pincer Staging from the whole-platoon Line override, or otherwise preserve its explicit per-squad staging areas while applying local spacing. Merely adjusting the cohort-scaled M1 threshold cannot reliably distinguish incidental squad-slot reshaping from an intentional flank job. Root owns that design and any implementation/tests.
