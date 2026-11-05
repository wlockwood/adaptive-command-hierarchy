# ACH-1056 report: high-ground Raid completion evidence

Author: Claude, 2026-10-25. Analysis only: source reading plus two small read-only scripts. No Cargo build of the ach workspace, no native call, no shared-source edit, nothing written under `runs/`. The original 86-cell attempt, the retired cases and every failed row are untouched. Labels: **proven** (read from a recording or computed from frozen inputs), **source-verified** (read from code), **unproven** (needs a replay that does not exist).

Reproduce: `python -I agent-board/ACH-1056-witness-geometry.py` (witness region) and `python -I agent-board/ACH-1056-witness-geometry.py --validate runs/ach-1053/revision2/native/high-ground-raid-a-full/replay.json` (rule check), both from the repository root.

## 1. Answer in brief

The row (`first_success_tick 4276`, violations `actor_referee_disagreements` and `actor_not_completed`, 14 losses) is **exactly what the current evidence design produces when the target is killed with no own unit in sight of it**, and the frozen geometry makes that a structural property of this family, not a rare accident. What I can establish and what I cannot:

- **Ruled out (proven):** a late kill. The actor's mission window is 0 to 4500 (expires 4530) and 4276 is inside it.
- **Not found (source-verified):** an accounting error. The referee is omniscient by design (`objective_met` over the true world) and the actor accepts only `WitnessedDestruction` events built from side-scoped line of sight at the death tick; `completion_disagreements` counts any outcome where `success != actor_completed`.
- **Geometry (computed, validated):** the target is an `armlab` at (4700, 1536) on a plateau at ground height 160. **Every position from which any own unit type could see it is on the plateau top, within 364 to 430 units of the target; none is on low ground.** Artillery (range 710, sight 364) and Rocketeers (range 475, sight 380) can destroy it from beyond their own sight.
- **Unproven:** that this happened at tick 4276 in the learned run. Where each surviving unit stood at that tick, and which units delivered the killing damage, are not in the compact trainer rows, and no capture of the learned policy on this case exists. Section 5 specifies the single replay that would settle it.
- **A legal-information gap (source-verified):** the engine discloses wrecks globally, but the ACH adapter drops every Feature entity, so the target's wreck can never reach the actor. That is a design choice, not a bug, and it is the only legal channel I found that does not depend on a witness. Section 6 treats it as a proposal, not a fix.

## 2. What the frozen evidence says

| Item | Value | Source |
| --- | --- | --- |
| Row 30 (train `high-ground-raid-a`, seed 751) | success tick 4276, episode 4500, 14 losses, violations `actor_referee_disagreements`, `actor_not_completed` | `runs/ach-1055/campaign/runs/seed127/safe-tempo-reference.json` |
| Row 77 (development `high-ground-raid-b`, seed 757) | never succeeds: `requested_goal_failed`, `actor_not_completed`, `missing_or_invalid_first_success_clock`, 16 losses | same file |
| Mission window | deadline 4500, expires 4530, `destruction_evidence: witnessed`, `mission_targets: protected-asset` | scenario JSON |
| Preserved baseline capture of the same case | actor `failed` with reason `evidence_unavailable`, `raid_target_damage_fraction 0.0`, 18 losses, 2 survivors, `completion_disagreements 0` | `runs/ach-1050/high-ground-raid-a-full-audit.json`, `runs/ach-1053/revision2/native/high-ground-raid-a-full` |

The baseline capture never damages the target, so it cannot show a kill. It does show the target and the plateau for validation (section 4).

## 3. How completion is decided (source-verified)

- **Referee:** `crates/ach-minibar/src/runner.rs`: `success = objective_success[side] || evaluation::objective_met(&w, side, order, ..)`, evaluated on the authoritative world. The success tick is the first tick that holds.
- **Actor:** `crates/ach-core/src/brains/platoon.rs` `evidence_progress`: for `Destroy{target}` it completes only if a `WitnessedDestruction` with `victim == target` and `order.issued <= event.tick <= min(deadline, expires)` has been received. Without it the report stays `Unknown` feasibility and, at the deadline, fails with `TerminalReason::EvidenceUnavailable`. A missing contact is deliberately not treated as death.
- **Where the event comes from:** `minibar/src/world.rs` `capture_witnessed_destructions`, at the combat step that kills the victim. For each observing side it builds one pre-removal sensor snapshot and queues an event only if `sensors::detect(..) == Detection::Los` for that victim. Radar, remembered contacts and ghosts never count. `crates/ach-minibar/src/evidence.rs` forwards only those events; its header states referee events and the loss ledger are never inputs.
- **Visibility rule** (`sensors::visual_coverage` and `world::sampled_terrain_line_of_sight`): the observer must be within its sight distance and the straight line from its eye (ground + collision mid-height + sight-emit height) to the target's **ground height + 0.5** must clear the sampled ground (every 32 units here, blocked when ground >= line height). For a target standing on a flat plateau top, that line passes just above the plateau surface in its final samples, so an observer below the plateau edge is blocked and an observer on the plateau top is not.
- **Violation flags:** `crates/ach-train/src/safe_tempo.rs` `case_violations` adds `actor_referee_disagreements` when the episode summary reports any disagreement and `actor_not_completed` when the controlled side's actor did not complete. A referee success with no witness therefore trips both, by construction.

## 4. Geometry of the family (computed from frozen inputs, validated against recorded visibility)

Target `armlab` "protected-asset" at (4700, 1536); ground height 160.0. Ground along z = 1536: 0 at x = 2000, 87 at 3000, 124.5 at 3300, 149.5 at 3500, 160 from about x = 3700 to the target. Own units spawn on low ground (x 1516 to 3300); the defenders start on the slope and plateau (x 3616 to 4700) with a radar at (4500, 600).

Witness region per own unit type, on a 16-unit ground lattice using the exact engine rule:

| Unit | Sight | Weapon range | Witness positions | Ground height there | On low ground |
| --- | --- | --- | --- | --- | --- |
| armart | 364 | 710 | 1,622 (distance 6 to 364) | 160 only | 0 |
| armflash | 350 | 180 | 1,495 (3 to 350) | 160 only | 0 |
| armpw | 429 | 180 | 2,252 (4 to 429) | 160 only | 0 |
| armrock | 380 | 475 | 1,770 (6 to 380) | 160 only | 0 |
| armwar | 380 | 325 | 1,770 (6 to 380) | 160 only | 0 |
| armrad | 680 | 0 | 5,664 (11 to 680) | 145 to 160 | 0 |

Consequences:

- **A witness must be on the plateau top within sight.** The plateau begins near x = 3700, about 1,000 units from the target, so the whole approach up the ramp cannot witness the kill.
- **Artillery can deliver the kill unseen.** Armart fires from 364 to 710 away, Rocketeers from 380 to 475 away, both beyond their own sight. Any shooter on the plateau at those ranges needs another unit closer in to supply the witness.
- **Low-ground fire cannot reach the target at all** (710 from x = 4700 is x = 3990, already on the plateau), so every damaging unit is already on the plateau.

**Validation of the offline rule.** Over all 1,501 frames of the preserved baseline capture, the rule's "some own unit sees the target" matched the actor's recorded `line_of_sight` contact in 1,497: 71 frames visible in both, 1,426 visible in neither, **0 frames where the engine saw the target and the rule did not**, and 4 frames where the rule was more permissive. All four are at the sight boundary (margin 0.5 to 3.2 units of a 380 disk, an armwar), consistent with a one-tick ordering difference between replay positions and the pre-step snapshot. So the region above is, if anything, slightly generous.

## 5. What cannot be determined from the preserved evidence

- Positions, health and sight status of the surviving own units at tick 4276 (the trainer rows hold only counts and ticks).
- Which units delivered the last damage and from what distance.
- Whether any own unit was on the plateau within sight at the death tick, or whether a witness event was queued and lost (queue overflow at 1,024, or arrival outside the window). Nothing suggests either, but nothing excludes them.
- Whether the 14 losses and the success tick are reproducible: the learned run is not captured. I did not assume the baseline capture is representative; its target never takes damage.

### Proposed single replay (needs root's native window; not requested here)

One full capture of `high-ground-raid-a` seed 751 with the ACH-1055 frozen learned initializer and frozen runner, same configuration, no retries, no extra arms. The baseline full capture of this case has an 80 MB `replay.json`, so disk is modest. The existing replay format already holds what is needed: per frame the referee units with positions and `shots_fired`, and the actor's contacts. Analysis, which I can run immediately on arrival with the validated script extended to a death-tick report:

1. The tick the target's health reaches zero and the `neutral_features` wreck `first_tick` for `armlab_dead`.
2. At that tick, every own active unit's distance to the target, ground height, sight, and whether the validated rule gives it line of sight.
3. The shooters whose `shots_fired` counters rose in the preceding second and their ranges.
4. Whether the actor's contact for the target was ever `line_of_sight` in the last second, and whether the platoon received a `WitnessedDestruction` for it.
5. The classification: *witnessed and reported* (then the disagreement is an accounting defect to chase), *unwitnessed* (then the outcome is by design), or *witnessed and not reported* (an evidence-channel defect).

## 6. If the replay confirms an unwitnessed kill: options (proposals, none implemented)

All of these are new declared arms; none edits the existing cases, the `witnessed` mode, or the retired results.

1. **Keep `witnessed`; make the family honest.** Treat plateau raids as needing a spotter. The safe-tempo case checks already record both `actor_referee_disagreements` and `actor_not_completed` as violations on such a row (I did not trace how the reward path weighs them), so the two mirrors should stay excluded from search as revision 2 does. This is the zero-risk default.
2. **Terrain-and-sight-aware positioning** so that one unit takes a witness position on the plateau top within sight of the target before or while the shooters engage. ACH-1027 (default-off stable witness allocation) is the existing line of work; per the ACH-1023 page its first two sight prototypes failed the old per-case casualty caps and are not qualified (I did not re-check that). Any use needs a declared arm, and the witness region above is the exact legal geometry such a policy must reason over, from public map heights only.
3. **A separate wreck-based evidence mode.** The engine discloses wrecks globally (world.rs notes BAR's `featureVisibility = 3`), and the replay's `neutral_features` shows a wreck with `first_tick`, definition (`armlab_dead`) and position the moment a unit dies. `crates/ach-minibar/src/observation.rs` skips every Feature, so the actor never sees it. A new `destruction_evidence` value could accept "a wreck of the target's class appears within a declared radius of the target's last known position inside the window". Caveats to settle before building it: several buildings of one class make a class-and-position wreck ambiguous, identity versus class, the meaning of "witnessed" must not change, timing relative to the death tick, and it is information the actor would otherwise not have, so it changes what the family measures. Not a fix to apply silently.

I do not recommend granting the actor the referee's success or any global enemy state, and none of the options above does.

## 7. Status

The question "legitimate unwitnessed kill, missing evidence, delayed reporting, or wrong accounting" is narrowed as far as the preserved evidence allows: wrong accounting and a late kill are not supported; an unwitnessed kill is the structurally expected outcome and is consistent with the row; delayed or dropped reporting is not excluded but not indicated; and the engine does disclose a wreck that the adapter does not forward. Confirmation needs the single replay in section 5.
