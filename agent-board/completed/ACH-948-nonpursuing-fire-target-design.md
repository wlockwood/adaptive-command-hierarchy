# ACH-948: non-pursuing fire-target capability

Status: **read-only design research for root review**. No implementation, build, native episode, sibling write or change to rejected ACH-934/941/946 evidence. A shared target-selection capability is missing at MiniBAR's World action layer; this does not establish that adding it would reduce casualties.

## Existing capability and the precise gap

`src/engine.rs:298` already has independent `CombatCommand { target, destination, throttle }`. `CombatStepper::set_command` translates the external target key and stores those three values independently (`engine.rs:1777`). Movement consumes destination/throttle (`engine.rs:2639`); weapon resolution consumes target and the side's current target observations (`engine.rs:3009`). A caller of the low-level stepper can already request fire at a disclosed entity without a chase destination. No new native movement/weapon physics or CombatStepper field is inherently necessary.

That separation is not exposed as a World strategy action. `StrategyAction` has Move and Attack, but no priority/fire-only target (`strategy.rs:70`). World Attack/Replace removes movement queues; Attack/Append retains them initially, but stores the same durable `attack_orders` entry (`world.rs:2517`). At every tactical update World resolves that target and, once the movement queue is empty, synthesizes a destination and throttle1 when beyond the unit's maximum weapon range (`world.rs:4152-4249`). The existing `combat_attack_order_closes_to_weapon_range` test explicitly expects chase (`world.rs:6402`). Appending Attack after Move therefore does not provide a durable no-chase contract.

World automatic acquisition considers current LOS/radar/sonar, enemy ownership, own weapon range and categories, then chooses nearest distance with EntityId tie-break (`world.rs:4258`). Thus assigning a common CombatPositioner focus/station does not assign that native fire target. ACH UnitExecutor currently emits targetNone, and `PendingActions::emit` rejects a non-pursuing explicit target before translating it into MiniBAR Attack (`crates/ach-minibar/src/commands.rs:30`). Removing that adapter rejection alone would authorize chase after a move completes.

**Recommendation:** add one optional entity-only World action with independent persistent state. Keep low-level CombatStepper unchanged and do not change automatic/default targeting, the existing Attack contract or movement synthesis.

## Proposed minimum contract

Suggested action shape:

```rust
StrategyAction::SetFireTarget {
    entities: Vec<EntityId>,
    target: Option<EntityId>, // None clears this preference only
}
```

No Append/Replace mode, ground position, throttle, destination, manual salvo or target list in the first capability. One unit-wide priority is consistent with the current single CombatCommand target; per-weapon allocation would be a separate extension.

Store a BTreeMap keyed by shooter with `(issuing_side, target_id)` on World, initialized empty. Set/Clear changes only this map. It must not insert/remove/rebuild movement_orders, movement_goals or movement_route_epochs, clear a caller's Move, add Attack, or modify throttle. Move/Replace preserves the independent preference. Existing Cancel/Orders should clear it along with other orders; SetFireTarget/None permits clearing fire preference while keeping movement. Explicit Attack retains precedence and its old semantics. Do not silently reinterpret Attack as no-chase.

Recommended **soft-priority** selection: when there is no overriding explicit Attack, prefer the requested target while it is a current enemy contact and a candidate for an ordinary automatic weapon at the disclosed position; otherwise retain normal automatic selection. In particular an out-of-range priority must not suppress a nearer shootable contact or create movement. Keep the preference while the current target is out of range so independent movement can later bring it into range; clear it on loss of current contact. Reuse the existing candidate predicate/order for fallback rather than changing default acquisition. Do not add aim-angle hysteresis or new timing constants.

Range/category eligibility here means the existing ordinary acquisition precheck, not full fire readiness. All actual per-mount category, damage class, range, fixed cone, script yaw/pitch, reload, stockpile/resources, friendly obstruction and projectile gates remain in the stepper. Do not use hidden target HP, reload, range, velocity or identity to choose/fallback at controller level. Current radar/sonar may be legal without identification; estimates must continue through `set_target_observations`, not authoritative target coordinates. Unknown target compatibility and physical firing limits retain existing native handling; this action does not promise every weapon can use the preference.

The exact precedence/fallback is a reviewable design choice: hard focus that idles every mount while its priority is out of range is smaller to write, but is unsuitable as an unannounced meaning of "priority". The recommended soft preference preserves fallback fire and makes shared focus a per-unit feasible choice, not an all-unit firing guarantee. Do not simultaneously introduce a new focus-allocation policy in the capability patch.

### Keep locomotion and aiming separate

The important implementation seam is **after** deriving ordinary movement from the old Attack/automatic target. Preserve separate `locomotion_target` and `fire_target` values. Replace only the target submitted to CombatCommand and `combat.targets` evidence. Replacing `target_entity` before the current no-destination block would feed the preference back into chase and violate this design, even if no movement queue was written.

For this first strict capability, the preference must not manufacture even a zero-throttle hull-pointing destination. That can change hull heading and the path of a still-braking unit. A free turret can aim toward the new preference under existing native limits. Fixed/front-limited/script-limited weapons may fail to fire until the independently commanded heading permits it. In particular do not bypass armrock/armart cones or assume all six role types can rotate toward any priority while stationary. A later explicit stationary hull-aim contract would need separate source/native evidence. Existing default target-derived hull alignment stays as before; the new priority itself supplies no locomotion input.

Movement equivalence must be assessed with neutral/inert targets so changed kills, retaliation or collision do not indirectly alter later motion. Active-combat whole-world hashes will intentionally differ when target selection changes; identical full hashes are not the no-chase criterion.

## Validation, clearing and persistence

Reuse deterministic entity-selection validation: nonempty, no duplicates, sorted query/rejection order, living owned shooters with attack capability; target is live enemy and currently observed by the issuing side (`strategy.rs:344`, `485`, `528`). None requires valid owned shooters but no enemy query. A non-combat-capable shooter or a mount unable to use the target must not gain a new manual-fire/shield/interceptor capability. Existing Attack's broad attack capability and the ordinary-weapon runtime predicate can be retained without adding an ActionCapabilities field; acceptance is not a launch promise.

Execute via the existing inbox `(side,sequence)` order and validator; consume sequence numbers under the same rejection rules. Set/Clear must not be an out-of-band setter bypassing that envelope. Current team/shared observations apply, including LOS/radar/sonar, never Ghost/Remembered. ActionWorld's `is_observed` uses the configured native sensor policy (`world.rs:4719`); experiments must declare filtered observations. Deliberately omniscient test worlds are not evidence of fog-of-war legality. Preserve ACH's existing `target_unavailable` redaction for rejected hidden/invalid targets.

Before **each tactical tick**, prune preferences whose source is removed, dead, no longer owned by the issuing side, or whose target is removed/dead/friendly/no longer in that side's current disclosed set. World already refreshes sensor memory and prepares commands on every internal tactical tick (`world.rs:3928`), even when one World step covers several ticks. Contact loss clears the preference immediately; no unseen grace, last-position chase, ghost ground fire or automatic re-acquisition of the old preference when contact returns. A fresh legal action may establish it again. Source/target destruction cleanup should remove matching map entries, and prepare-time checks provide defense against stale entries.

MiniBAR ownership here is native team ownership. World has no ACH controller/mission epoch. A future ACH adapter must explicitly clear/reissue on controller transfer, mission/revision change, terminal authority or disabled targeting mode; it cannot delegate those semantics to a native field that cannot see them. Future native capture/transfer APIs must clear at the ownership event so away-and-back transitions cannot preserve an old issuer's preference. No claim of a complete capture API was found in this review.

World reissues CombatCommand each tactical tick, so storing a target only in CombatStepper would be overwritten. Persistence belongs in World and in recorded Set/Clear actions for replay. `World` is not currently a general serialized save-state API; do not claim snapshot save/restore support from action JSON alone. If such an API is added, include this map explicitly.

`CombatStepper::deterministic_state_hash` already hashes target/destination/throttle and weapon/contact state (`engine.rs:2071`), but a newly accepted preference can affect future state before the next tactical command is built. Therefore hash the durable World preference map, in key order, including issuer and target. Use an explicit domain marker only when nonempty so an unused capability leaves default hashes unchanged. Current World state_hash does not itself hash durable movement/attack-order maps (`world.rs:2781`); this proposal does not silently broaden that pre-existing hash contract. Tests must show different nonempty preferences produce different immediate hashes and old empty-state hashes remain exact.

`combat.targets` already feeds filtered observed fire-intent evidence (`world.rs:1754`); updating it with the actual chosen fire target should preserve viewer disclosure boundaries. Add a read-only requested-priority getter for tests/evidence if needed, clearly distinct from selected target and actual launch. Do not expose hidden target state through actor observations. Existing wall-friendly-obstruction accounting iterates Attack orders (`world.rs:3773`), so it will not automatically measure this new action. Do not interpret that old counter as proof of clear fire lanes; a later extension must count only new priority activity without changing default metrics or double-counting Attack.

## Smallest patch surface and tests

Later implementation should use a fresh source snapshot inside ACH, with a standalone portable native patch layered after the currently qualified patches. **No direct sibling edit is authorized by this design.** Expected native product surface: `minibar/src/strategy.rs` for action/validation and focused tests; `minibar/src/world.rs` for map/default, action execution, prune/selection seam, hash, clearing and World tests. `engine.rs` should need tests at most, not new physics or a second targeting implementation. Check exhaustive StrategyAction matches, schema consumers and replay tooling when adding the variant. A separate later ACH opt-in adapter/core-target contract and backend capability/identity disclosure are required before learned/coordinated execution emits it; default UnitExecutor and adapter behavior stay untouched in the native capability patch.

Required RED/GREEN source/native tests, without fitted fight parameters:

1. Accepted preference to the farther of two current in-range inert enemies changes native selected target and launch/impact evidence. Repeated World steps retain it. Clear restores the exact nearest/ID fallback; insertion-order ties remain deterministic.
2. Stationary ground shooter with out-of-range priority and empty Move queue: destination/throttle/queues unchanged, no chase displacement from rest across many ticks. Existing Attack on the same target is the positive chase control. Test ground braking separately: unchanged physical coast is allowed, not a teleport/forced stop.
3. Move queue with multiple waypoints: set/replace/clear preference without changing queue, route epoch or throttle at every tick; after the last waypoint completes it must not start pursuit. Compare neutral target controls with identical initial movement, including reverse and blocked routing. Add aircraft control so a no-chase claim is not mistaken for stopping an aircraft's existing minimum-speed flight.
4. Turret, script-limited turret and fixed weapon cases: selection alone must not grant an illegal yaw/cone shot, firing while moving, ammo/resources or line of fire. Verify heading/movement inputs remain independent, and use actual native launches rather than range alone.
5. Filtered LOS/radar/sonar, unknown identity, Ghost/Remembered, contact loss between action validation and the next tactical tick, contact return, source/target death and ownership change. Loss clears even when no new action arrives. Hidden actual position changes must not change aim/lead beyond the disclosed estimate.
6. Validation envelope: wrong-side, duplicate/empty sources, friendly/dead/unobserved target, stale/replayed sequences, explicit Attack precedence, Move/Replace persistence and independent clear versus Cancel/Orders. Verify rejected actions leave preference and movement untouched.
7. Immediate hash distinguishes pending preferences; record/replay reproduces every native hash and persistence/clearing transition. All old action serialization, ordinary qualification vectors and default no-action native hashes remain exact. No default empty-map hash marker.

First meaningful native **zero-chase probe** should contain inert durable targets, a turreted shooter and a genuine multi-waypoint route whose terminal point is outside priority range. It must run past queue exhaustion and include Set/Clear/contact loss. Report selected target, raw CombatCommand destination/throttle, queue/route state, heading, physical velocity/displacement, rejected actions and native launches. A one-frame target setter or a moving target never reaching queue exhaustion would not falsify the observed Attack-Append failure.

A separate **focus-allocation probe** should hold the movement policy and stations fixed while two friendly shooters have different ranges and different nearest enemies. Assign a legal common priority, measure per-unit selected target, actual launch/impact and fallback when that priority is infeasible. Then compare an explicitly declared per-unit allocation using the same primitive if desired. Shared targeting may increase overkill, waste reload cycles, select an obstructed target or reduce useful fire; the capability must not encode a claim that "all shoot the same target" is always better. No automatic campaign/native casualty re-test or wider policy change is justified before capability and movement controls pass.

## Local BAR/Recoil future contract

Local BAR already has a relevant implementation, `luarules/gadgets/unit_target_on_the_move.lua`: it advertises priority targeting, defines UNIT_SET_TARGET / UNIT_SET_TARGET_NO_GROUND / UNIT_CANCEL_TARGET, calls `Spring.SetUnitTarget` (`:318`), tests targeting under `CallAsTeam` (`:228`), tracks visibility (`:386`) and clears on UnitGiven/UnitTaken/UnitDestroyed (`:666`). Its AllowCommand consumes the custom command rather than placing it into the ordinary queue (`:896`). Local Recoil `LuaSyncedCtrl::SetUnitTarget` calls `CUnit::AttackUnit` or a weapon's Attack directly (`rts/Lua/LuaSyncedCtrl.cpp:3613`); `CUnit::AttackUnit` sets current weapon target/death dependence without inserting a movement order (`rts/Sim/Units/Unit.cpp:1739`). These are local source facts, not proof of a deployed AI command path.

That gadget is richer than this proposed MiniBAR contract: target lists, ground targets, command restoration/interaction, weapon TryTarget and an existing1.5-second unseen grace. Do not claim parity or copy its grace/list behavior into this immediate-current experiment. A future full-BAR adapter must discover the active runtime's supported custom command IDs/capabilities, issue through authorized own-unit/team control, maintain its own strict current-contact/mission/ownership clearing, and verify the actual command queue stays unchanged. Test moving/parked fixed and script-limited units in the real engine; weapon target APIs alone do not establish no pursuit by other CAI/gadget code. No full-BAR integration or source change was done here.

## Inspected source identity

Sibling Git HEAD is `12c6356013df8399c8c18c62e982b2d2e6486f43`, with qualified portable patches in its working source; HEAD alone does not identify those files. Read-only SHA256 values:

| File | SHA256 |
|---|---|
| MiniBAR `src/strategy.rs` |`398bc7c706cad232b606a216fc8d0d27365731a1f780023585cedbc219a074f2` |
| MiniBAR `src/world.rs` |`0f30ebdb2a70f6a64409b93c56638fc3221d952eda0d4e7e03867f74393d1611` |
| MiniBAR `src/engine.rs` |`15bd8500814b050321667e9a52dd5010812589f854865cb1af8c5637374452e3` |
| BAR `unit_target_on_the_move.lua` |`154aaa4060a9ab430fee956b7339377995abb47f5e4eead9ff53c365bf2555e2` |
| Recoil `LuaSyncedCtrl.cpp` |`2cc142c8d453a14bd145c0914caa96d3f1905c6878c6d76be7a83741894a6450` |

Only this report was written. All test/probe items above are proposed, not executed. Both recent paced/search casualty failures remain preserved and rejected; this capability is an independently testable prerequisite for controlled shooting, not a presumed repair for them.
