# ACH-824–829: movement, formations and credible combat execution

User authorization: resolve all ACH-823 defects, maintain formations at destinations/while waiting, avoid AoE clumps, validate turret range/arc against source (especially armart), spread and surround enemies unless approaching a vastly superior wall, take over Claude's unfinished ACH-818, continue implementation and training for sustained progress. No further design/implementation permission is pending.

Ruling: continue in the existing shared ACH checkout and preserve the pinned sibling path used by ordinary runs and build identity capture. Native helpers work on isolated source copies; root alone applies reviewed portable patches to the sibling. Existing unrelated native staged deletions remain untouched. No source/model identity is rewritten for old campaigns.

## Execution and ownership

- **ACH-818 closure:** root owns the missing report/board handoff. Its velocity fix is already integrated and qualified under ACH-819; Claude is out of credits, not active.
- **ACH-824 native arrival:** helper `arrival_fix`, scratch `runs/ach-824/`, source-backed endpoint speed/braking and physical deceleration; no teleporting, widened objective or aircraft behavior change. Root applies portable patch and combined verification.
- **ACH-825 turret limits:** helper `turret_limits`, scratch `runs/ach-825/`, primary DB/BAR script/engine audit, source-specific yaw limits carried as generic weapon data, actual constrained turret state and firing verification. No visual-only concealment of invalid aim.
- **ACH-826 legal tactical facts:** helper `combat_facts`, core/adapter observation profiles, backwards-compatible radius/nominal DPS/splash/movement/mount facts. No learned feature/schema changes; per-hit damage stays distinct from DPS.
- **ACH-827 formation and engagement:** root, persistent per-unit slots across the platoon at destinations and during waits; engagement slots spread around enemy contacts with range-appropriate stations, physical/AoE clearance and a conservative superior-force guard. Do not collapse slots by projecting every unit to one boundary point. Stable stop/resume avoids micro-goal chase and facing-away artillery. Preserve mission/roster/expiry constraints and legal shared observations.
- **ACH-828 qualification:** one fresh integration review, focused regressions and native/ordinary parity, visible playback and actual firing observations. Evaluate training/development, retaining original goals, losses and failures; no assessment/transfer tuning.
- **ACH-829 training/next steps:** frozen pre-repair control runs while implementation proceeds; freeze new executable/catalog/config once repairs qualify. Train shared selector under corrected execution, retain models unpromoted unless evidence supports promotion. Continue the remaining functional-platoon work after these changes.

## Acceptance evidence

1. Recorded Rocketeer constant-point case arrives and settles with bounded rotation; free movement/reverse/obstacles retain physical constraints.
2. Shellshocker actual turret heading and shot direction obey its source script bounds as the hull turns; unrestricted turrets keep their freedom. Weapon ranges match DB/export/source values.
3. Units retain separated stable stations on approach, arrival, wait and engagement; same-range units get different positions. Show minimum pair spacing and actual cluster counts in replay, not just requested endpoints.
4. Encirclement uses legal contacts, maintains firing range, avoids a compact blob and avoids routing the platoon through an overwhelming defended line. Report uncertainty and force-estimate limitations.
5. Ordinary user-visible playback looks coherent, not merely a successful referee result. Report attack participation/aim uptime, heading churn, movement/cancellations, target progress and casualties.

## Progress

- Started 2026-10-20 21:46 Pacific. Native arrival/turret helpers and legal-facts helper active. Root owns formation integration.
- Frozen pre-repair control launched at `runs/repair-baseline-training-2026-10-20`, fresh seed31, 1024 PPO iterations, two workers. This is explicitly old physics/execution evidence, never a substitute for validating the repaired build.

- Native arrival/turret composed and verified (546 library + 2 binary); read-only per-mount launch telemetry added (547 library), all seven portable layers applied to the actual sibling after strict scratch preflight. Unrelated staged/untracked sibling changes preserved.
- ACH-818 report taken over and closed. The original velocity fix remains unchanged; it did not repair endpoint locomotion.
- Global endpoint allocator and role-aware engagement integrated. Fresh review identified regroup/pacing override, wall path cut, casualty slot reshuffle, cancel reservations and separate formation permission; root corrected these with caller-level regressions (31 library tests before travel module).
- Ruling: simultaneous radius24 Reach and minimum80 spacing are geometrically incompatible (diameter48). Preserve original goals and explicitly report `arrival_area_smaller_than_required_pair_spacing`; no false completion or hidden widening. Separately authored radius128 training/development probes live in `examples/bar-formation-arrival`. Their results do not count as retained-goal improvement. The retained compact-goal evaluator controls explicitly choose Historical executor; repaired native arrival also fixes the formerly circling legacy control.
- Probe1 playback personally watched. Ringed-nest31 finishes1339 vs1903 ticks, but losses worsen4 vs1. Matched horizon median nearest spacing40.66->98.98, max37.5-radius disk occupancy4->3, multi-unit AoE exposure35->26.47s; no remaining armart yaw violation, all7 units launch. These are measured geometry/physics improvements, not an overall tactical win. Reports retain population/attrition and near-goal-motion comparison limits.
- Fresh frozen combat-only PPO launched22:23 Pacific at `runs/formation-combat-ppo-probe1-2026-10-20`,8192iterations,2workers, PID78776. Raid/defense training seeds7/19 and development31/43; no assessment/transfer tuning. Probe1 mechanics stay immutable while root develops travel-spacing; candidate weights remain unpromoted.
- ACH-830 follow-on: bounded deterministic predictive travel separation (pure seven-test module), preserving final stations and current navigation clearance. Root integrates and qualifies against actual native movement/playback; steering math alone is not evidence of physical spacing.
