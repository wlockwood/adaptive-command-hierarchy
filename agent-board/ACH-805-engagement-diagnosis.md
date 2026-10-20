# ACH-805: raid engagement diagnosis

Request: explain the blue units passing red combat units with their turrets pointed away in the delivered `runs/movement-final-raid` replay. This investigation changes no production behavior.

## Evidence

Run: `raid-two-lane-breach`, seed 53, 2,160 ticks, model `bar-gradient-imitation-2026-10-20.json`. The native diagnostic harness replays the recorded engine actions and verifies every recorded world-state hash. See [native firing report](ACH-805-firing-report.md) for instrumentation and its limits.

Around tick 270, five of the six main blue units have no acquired target, zero cumulative shots, and a turret heading of zero. Only the Shellshocker has fired among the main force; the detached Tick is firing at the factory. This supports the user's visual observation.

| Blue unit | ID suffix | First recorded shot tick | Recorded shots at combat units | Recorded shots at factory |
| --- | --- | ---: | ---: | ---: |
| Blitz | 7296 | 639 | 0 | 95 |
| Northern Pawn | 7297 | none before removal | 0 | 0 |
| Rocketeer | 7298 | 343 | 5 | 0 |
| Centurion | 7299 | 421 | 19 | 0 |
| Southern Pawn | 7300 | 684 | 0 | 81 |
| Shellshocker | 7301 | 242 | 4 | 1 |
| Tick | 7308 | 120 | 0 | 38 |

Counters count emitted projectiles, not hits, volleys, damage, or kills. Attribution here uses the selected target on a tick when a mount's shot sequence increments. Live-state capture can miss a unit's final shot if it fires and is removed in the same tick; the zero for the northern Pawn is specifically zero in captured states before removal. The other blue units survive.

Actor-view replay samples are spaced two ticks apart. Across those samples the Blitz, southern Pawn, and Tick never have a current enemy combat contact within their own range. Contacts are already shared across the team: these units are aware of the enemy force. The northern Pawn has only three sampled frames with one in range and is removed on native tick 285. This is a failure to establish coordinated firing opportunities, rather than a general failure of visibility or automatic firing.

At tick 270 the selected northern Pawn's nearest red combat unit is about 198 units away, outside its 180 range. Other main-force distances to the nearest defender are approximately Blitz 350/180 range, Rocketeer 574/475, Centurion 499/325, southern Pawn 275/180, and Shellshocker 540/710. The Tick is about 96 from the factory, within its 140 range.

## Causal chain

1. The learned platoon head selects `direct` at tick 0. The plan moves from Approach to Commit at tick 240. Every squad retains the factory as its named target; all are in Charge at Commit. This is a factory raid, with no explicit allocation to suppress or defeat its defenders.
2. `FormationExecutor` prefers a current named target over nearby combat contacts. Charge calculates positions within each unit's range of that named target. `UnitExecutor` emits movement with no explicit focus target or pursuit authority.
3. `PersistentAssaultNavigator` then redirects those movements around intervening enemy weapon envelopes. Its threat cap is the maximum friendly combat range, 710 from the Shellshocker, rather than the moving unit's individual reach. It does not require the short-range units to obtain firing opportunities against the defenders.
4. The tick-270 `assault_navigation` events explicitly say `avoid_enemy_weapon_range`. For example, the Blitz's factory approach `(2446.78, 738.50)` becomes `(1678.89, 342.15)` to avoid the red Centurion's 325 range. The northern Pawn is redirected to `(1569.09, 578.43)` around the red Blitz's 180 range. These orders explain the paths visible in the screenshot.
5. MiniBAR's automatic acquisition requires a currently detected, eligible enemy already inside the firing unit's own weapon range. Movement permits automatic firing, but it does not cause pursuit of an enemy outside that range. Consequently most of these units have nothing to aim at while bypassing the defending force.

Relevant production source: `crates/ach-core/src/brains/platoon_plan.rs` (`geometry`, `candidates`, `mode`), `crates/ach-core/src/formations.rs` (contact priority and Charge), `crates/ach-core/src/brains/unit.rs` (`propose`), `crates/ach-core/src/brains/assault.rs` (global cap and lateral detours), and MiniBAR `src/world.rs` (`prepare_combat_commands`, `automatic_target`).

## Why the run still wins

The referee goal is destruction of the factory, rather than engagement by every unit or a force-on-force victory. Blitz, southern Pawn, Tick, and eventually artillery shoot the factory. Rocketeer, Centurion, and artillery fight the defending units. Four red combat units are gone by sampled tick 630, the factory dies on native tick 953 (absent in sampled frame 954), and the last red combat unit is absent by sampled tick 1134. A win is consistent with those events; it does not demonstrate coordinated use of the whole blue force.

The opposing bot also supplies weak evidence of defensive competence: it uses the legacy platoon controller, whose Hold anchors come from the mission region center `(1536, 768)`, rather than the protected factory `(2560, 768)`. The first defender orders explicitly move to `(1536, 768)`, `(1568, 768)`, and nearby offsets. That places the defense roughly 1,000 units from its asset and leaves the detached Tick unopposed there. The defender is not independently reacting to pressure on the asset.

The actor-side `evidence_unavailable` completion result remains a separate known destruction-evidence issue; it does not explain the missing engagement or invalidate the referee's observed factory loss.

## Recommended next implementation

User clarification: once the platoon is engaged, available members should engage together using the team's shared contacts. Concentrating fire in a common engagement window is the requirement; an independent factory route is not an adequate explanation for leaving platoon mates fighting alone.

Make engagement a shared platoon decision. Choose a common enemy threat or group, give available members firing positions appropriate to their own ranges, and coordinate approach so short-range members can contribute alongside longer-range members. Ensure routing respects the platoon's engagement intent instead of independently avoiding the fight. The current behavior has no such shared transition from factory approach to fighting the defending force.

Correct the legacy opponent's asset-defense anchor/reaction and evaluate against an opponent that actually contests the factory. Add qualification evidence for time to first fire, combat-versus-structure firing, concurrent participation by available platoon members, and protected-asset response. A factory kill alone cannot qualify this correction.

The current trainable head chooses among four complete plans. The problematic target priority, per-unit movement, and avoidance are deterministic executors below it. Additional backpropagation through that existing head cannot directly change those rules. Establish the execution contract and a credible opponent before treating more objective wins as evidence that combat behavior improved.
