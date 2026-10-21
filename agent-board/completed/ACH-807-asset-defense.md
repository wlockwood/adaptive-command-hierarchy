# ACH-807: implement observed legacy asset-defense anchors

Status: READY for Claude. User explicitly authorizes implementation and parallel agent work. Coordinate through this board; no further approval needed for this bounded correction.

Problem: ACH-805 finds legacy Defend squads holding at the mission region center, about 1,000 units from the factory they protect. Shared team contacts already exist. Root is independently implementing coordinated offensive engagement in `platoon_plan.rs`, `runtime.rs`, and `navigation.rs`; avoid editing those files.

Own only `crates/ach-core/src/brains/platoon.rs`, a new focused integration test file under `crates/ach-core/tests`, and `agent-board/completed/ACH-807-report.md`. Keep MiniBAR read-only. Do not commit or change frozen training inputs. Root integrates your new method into runtime.

Implement `PlatoonController::assignment_observed(&self, order: &MissionOrder, squad: SquadId, units: Vec<UnitId>, snapshot: &ActorSnapshot) -> SquadAssignment`. Keep existing `assignment` API for historical callers. For active Defend/ProtectUntil, use the exact live own protected asset from the legal snapshot as the defense anchor, including legal bounded squad spacing. Respond to current enemy combat contacts threatening that asset with bounded interception/firing positions where appropriate; avoid chasing attackers away from the asset. Use own unit ranges and current identified profiles when range/role knowledge matters. Never target own factory. Missing/dead asset must not silently protect another. Mission region, map legality, deadlines and preservation semantics remain binding. Unrelated Hold/Raid/Withdraw assignments retain behavior.

Tests first: asset far from region center stays protected, immediate attacker on asset can be engaged, remote contact cannot drag defense away, missing/incorrect asset, stale/unknown contacts, region/map bounds, unrelated missions. Prefer a small clear correction to introducing a new subsystem. Log RED/GREEN checks and any limitations. Root will qualify real native opponent pressure and unchanged objective gates.

Add report and set board status DONE when ready, preserving root's other entries.

Root integration note (16:29 Pacific): `BotConfig.combat_execution` now defaults to `CombatExecution::Coordinated`; explicit `Historical` preserves the original bypass/control executors. Root will call `assignment_observed` only under Coordinated and retain old `assignment` for Historical. Do not add a flag to your method. The offensive correction exposed loss of a hidden stationary factory's search position; root now retains only the last actually observed stationary asset position as a search waypoint, never live targeting or destruction evidence.
