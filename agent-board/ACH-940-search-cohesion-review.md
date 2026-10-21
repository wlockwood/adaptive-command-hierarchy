# ACH-940: existing approach pacing and blind Screen search

Status: **read-only review complete; no implementation or native qualification**. ACH-934 remains isolated and ACH-935 phase1 rejected (goal1218, six main launchers, four losses against budget3); no phase2 or integration. Reviewed existing source, its recorded qualification and tests, and the already captured ACH-935 replay/analysis. No source edits, builds, cache use or native episodes were performed. ACH-939 owns death attribution.

## Finding

The existing ApproachPacer is a plausible mechanism to test **before contact**, because it directly addresses different member travel times while retaining their original destinations. It cannot currently be composed with ACH-934 by configuration alone. Merely changing ACH-934's exact Coordinated comparisons would still leave blind Screen unpaced. Enabling pacing only when an armed contact returns is already too late to restrain the recorded leading units under the pacer's own exposure exemption; it may instead delay support.

This is a bounded hypothesis, not a recommendation to promote Synchronized or copy ACH-934 into main. Existing native qualification showed arrival/participation benefits with costs and no general goal gain. Reusing unchanged pacing for this new Screen job needs its own source and native falsification.

## Why Synchronized is inert here

`CombatExecution::coordinates_engagement()` returns true for both Coordinated and Synchronized (`crates/ach-core/src/runtime.rs:98`). That shared capability already selects the common planner engagement/positioner paths; Synchronized is not an independent formation or new role policy.

There are three separate activation boundaries:

1. Frozen ACH-934 `blind_screen_search` and `coordinate_raid_screen` require exact `CombatExecution::Coordinated` (`runs/ach-934/wt/crates/ach-core/src/brains/platoon_plan.rs:1018`, `src/runtime.rs:172`). Therefore `synchronized + raid_screen_search=coordinated` supplies neither the new blind anchor nor the new Screen/Engaged membership handoff. These comparisons implement ACH-934's explicitly accepted scope and have negative controls; they are not an accidental enum typo.
2. Existing runtime pacing requires Synchronized, a nonlegacy live matching-target Raid/Destroy with Reposition, and **Direct or Pincer** (`plan_context.plan`0/2; main `runtime.rs:1128`). Screen and Regroup were deliberately excluded and covered by native inertness controls.
3. Runtime `approach_goals` is populated only for squads with Assault, Engage or Support intent (`runtime.rs:1112`). A blind Screen squad retains Hold intent even while its formation destination advances; it contributes no pacing goal. Screen/Engaged would contribute goals after ACH-934's handoff, but the Direct/Pincer gate still rejects it.

The disabled pacer clears holds, release latches, progress and stall history (`brains/sync_approach.rs:89`). A normal Synchronized Direct prefix can pace before tick60, then the Screen choice disables and clears it. Thus selecting Synchronized also changes the observation prefix that ACH-935 deliberately preserved, without providing the wanted blind-search pacing. The factory might be observed at a different time or not retained at all. A result from this compound change would not isolate Screen-search cohesion.

## What can be reused, and what it actually guarantees

`ApproachPacer::pace` (`brains/sync_approach.rs:76`) consumes legal own units, current contacts, the order, the formation goals and staged command proposals. It does not read referee positions, retained unseen armed threats or projectiles. Its cohort contains live, active, mobile armed Combat members with goals within1000 of the median mover. Membership is not selected by unit name, frontline/support label, squad range average or learned action.

For an identified current armed Combat contact with error<=48, member ETA is `(distance_to_nearest_contact - own_range).max(0) / own_speed`. With no such contact, it is `(distance_to_own_formation_goal - 24).max(0) / own_speed` (`sync_approach.rs:147-167`). Thus the blind estimate preserves role-specific destinations but does **not** subtract own weapon range or know where unseen defenders will engage. It estimates straight-line nominal-speed travel, without acceleration, heading, terrain, avoidance or braking. Current runtime goals come from `output.formation.intents`, before navigators/positioner can change the actual outgoing waypoint; this is an existing approximation, especially relevant to long cover routes and collisions.

The pacer holds an ahead member at its latched legal current position while a slower nonstalled cohort member progresses. It preserves proposal ID, owner, epoch, mission, validity and non-held destination. It never holds the slowest. It releases units already inside **any current contact's own-range circle**, inside a precise identified armed contact's range+40, no longer ahead, detached, capped, or facing the deadline reserve. The own-range condition is geometric and does not establish a legal focus, weapon orientation, line of fire or launch. Unknown or imprecise contacts do not acquire an invented armed range. Therefore no blind hold is guaranteed safe against unobserved enemies.

All existing scheduling constants are fixed:1.5-second ETA slack,24-unit arrival slack,15-second deadline reserve,45-second maximum hold,6-second free-mover stall timeout with0.5-second ETA improvement,1000-unit cohort,48-unit contact-error bound and40-unit threat margin (`sync_approach.rs:41`). This review proposes no new timer or changed value. The existing hold cap and stall escape can release a still-spread force; their existence is not a cohesion guarantee.

A released member cannot be re-held during an enabled schedule. Leaving/rejoining or a temporarily missing peer does not restart its hold. Disabling pacing clears the whole schedule, so a new Screen-only gate that toggled off/on with contact flicker would discard that protection. A composition must specify continuity across Screen/Screen and Screen/Engaged versus true mission/lifecycle/authority exit, rather than silently using a stage/contact toggle as a reset.

The runtime seam is already suitable for preserving held membership: pace staged commands once across squads, then pass `held_units` separately to CombatPositioner (`runtime.rs:1135-1182`). Held units retain their job but are excluded from combat flanks, range stations, line advancement and v3 active transit detours. Allocation gives their request a forward limit; it may still make a bounded spacing adjustment, so final native Move/Cancel and displacement must be checked rather than equating the pacer's raw hold substitution with exact final immobility. `synchronized_wait_is_not_replaced_by_artillery_triggered_charge` (`combat_positioning.rs:1757`) checks that an artillery-triggered shared focus does not charge a held member forward. Held units are distinct from engagement membership; adding blind Screen goals need not grant Engage or manufacture a current target.

Authority/lifecycle defenses exist at both runtime and module boundaries: matching named Raid/Destroy, Reposition, nonterminal and deadline/expiry. Protected orders, withdrawal, changed authority and current mission keys retain priority. Current runtime tests establish a real hold before removing Reposition, revising to Withdraw or expiring (`runtime_pacing_tests.rs:103`). Any composition must preserve those controls plus ChangeFormation for ACH-934's separate live-contact handoff.

## Recorded timing falsifies a contact-only cure

ACH-935 Coordinated and Advance positions are identical through405; their first native difference is406. The first returning armed contact is the enemy Shellshocker at391, the planner reports it at396, and the first coordinated positioner handoff occurs405. The artillery has710 range. At405, the three fast units are already inside its known range+40. Existing exposure logic would release them, even though all three remain outside their own180 range.

The following is read-only arithmetic from the captured legal tick405 actor state and frozen source catalog, using the existing pacer formula. It describes a **fresh pacer on that recorded state**, not a native counterfactual or an assertion that the current runtime calls it for Screen. The contact is identified and precise; all six main units are within the existing median cohort radius.

| Member | Speed / own range | Distance to current artillery | Range ETA, seconds | Existing exposure rule |
|---|---:|---:|---:|---|
| Pawn7296 |87 /180 |438.35 |2.97 |release |
| Blitz7297 |101 /180 |340.85 |1.59 |release |
| Rocketeer7298 |50.7 /475 |935.50 |9.08 |safe to consider holding |
| Centurion7299 |45 /325 |870.81 |12.13 |slowest, advances |
| Pawn7300 |87 /180 |494.36 |3.61 |release |
| Shellshocker7301 |54 /710 |872.52 |3.01 |ahead of slowest, could hold |

IDs are suffixes of native IDs4294967296..7301. In particular `3.01+1.5 < 12.13` makes the useful long-range Shellshocker a fresh scheduling hold candidate while exposed short-range members proceed. This is the pacer's intended safety behavior, not a defect to bypass by suppressing exposure. It shows why a first-contact-only activation is not the proposed answer.

Before contact, separation is already substantial: Blitz x1159.21 versus Rocketeer x866.47 at155; x1929.83 versus1262.76 at390. On the actual Coordinated path Blitz first takes damage446, launches485 and dies538. Pawn7296 launches557/dies614; Pawn7300 launches564/dies654. Shellshocker first launches581, Rocketeer859 and Centurion925. These measured launch/death clocks support testing early cohesion; they do not attribute every death to speed separation. ACH-939 separately examines the all-cohort handoff, enemy power and station choices. Aggregate power ratios below the positioner's2x guard do not establish that the front is locally supported.

Evidence: `runs/ach-935/evidence/probe-coordinated/replay.json`, `decisions.jsonl`, `runs/ach-935/phase1-analysis.json`, and the native outcome/provenance report `ACH-935-screen-search-native.md`. Shellshocker's nominal three-second range ETA at405 is not its actual shot time; physical routing and the full native firing gate remain relevant.

## Qualified controls and the smallest meaningful next falsification

Existing ACH-811/812 qualification remains evidence for the mechanism, not for this composition:16 paired development cases had10/16 goals in each mode and total blue losses56→46, while one medium case gained a win and one artillery case lost a win. Ringed31 first fire shifted453→729. All16 Coordinated controls and earlier full Historical/shared-engagement controls retained their recorded hashes/actions/decisions. Screen, Regroup, defense, withdrawal and Legacy were deliberately inert. See `completed/ACH-811-report.md`, `completed/ACH-812-resolution.md` and `design-docs/ACH-Synchronized-Approach-Results.md`. Those older native/physics/policy qualifications do not establish compatibility with new learned Screen search and v3 transit. Tests were inspected here, not rerun.

A principled **source experiment**, if separately authorized, could reuse the unchanged ApproachPacer through an explicit, narrow Screen-search activation seam. Keep blind movement cohort membership separate from Engage; use all actual role-specific advancing proposals rather than relabeling Screen as Direct or forcing every unit to the shortest/longest-range goal. Preserve original planner geometry, live-contact handoff, per-unit ranges, all existing pacing values, mission authority and held-unit propagation. Keep the old Synchronized mode and its Screen-inert controls unchanged; silently widening its contract would lose a qualified comparison. This requires intentional integration work, not just substituting `coordinates_engagement()` in two predicates.

The first falsification should use the exact legal155/165 precontact transition and current391/405 continuation: establish that the fast members are actually held **before** exposure while slow members keep their original destinations; then prove final commands/spacing, handoff and authority release at the runtime/positioner seam. Also test role-specific support already in current range, unknown/imprecise contacts, held membership, current-contact flicker without artificial resets, stalled/detached/dead support, expiry, revision and no-Reposition. Check existing Off/ordinary Synchronized bytes. If this merely holds Shellshocker after405 or changes the initial observation prefix, it has failed the proposed causal test.

Only a passing source mechanism should reach a separately approved matched native probe. Preserve the analytic Direct-initial/Screen-after-existing-dwell policy, factory goal, stats, resources, seed, opponent and deadline. Isolate the new Screen pacing seam; do not activate the old Direct pacer before60 and call that the same physical prefix. Require recorded early holds/releases, final native commands and legal positions, actual support launches closer to frontline exposure, original goal by1980, all six main launchers and losses<=3. Report delay against the rejected candidate's1218 as a cost even if the original deadline is met. If fast deaths remain before support despite earlier legal holds, or the apparent gain comes from a changed prefix/goal/authority or stalled-force release, reject the mechanism rather than fit another slack, hold duration or range threshold. Real C1 qualification remains a later gate; it was not run in935.

No present evidence justifies lowering exposure safeguards, holding a unit already under visible fire, inventing an unseen defender line, forcing an unobserved factory target or changing learned Screen availability. Cohesion may reduce unsupported entry; it cannot itself establish engagement viability or solve every casualty caused by the live-contact station handoff.
