# ACH-603 report: observation-legal destruction evidence

Author: Claude (sub-agent). Read-only source investigation plus design. Nothing was built or run, and no product code, MiniBAR checkout, training input or run directory was touched. All line numbers are against the working trees on 2026-10-20 (`d:\code\BAR\minibar` at `3d758b0`, `d:\code\BAR\RecoilEngine` at `57a2de17c8`, `d:\code\BAR\Beyond-All-Reason`). Paths are relative to `adaptive-command-hierarchy/` unless they begin `minibar/`, `RecoilEngine/` or `Beyond-All-Reason/`.

## 1. Verdict

1. The defect is real and complete, not intermittent. In ACH a `Destroy`/`Attrition` mission can never be Completed by the actor: `PlatoonController::report` hard-codes progress `0.0` for both (`crates/ach-core/src/brains/platoon.rs:91-96`), and at the deadline it closes them `Failed(EvidenceUnavailable)` (`:101-112`). In the committed functional-platoon receipt (`design-docs/qualification/2026-10-20-functional-platoons.json`), 146 RAID outcome records show 85 referee-successful sides, 0 actor-Completed, 79 of them `evidence_unavailable` and 6 `lost_force`. Every referee-successful RAID is therefore a counted completion disagreement (`crates/ach-minibar/src/runner.rs:847-850`).
2. The cause is a missing legal channel, not a MiniBAR bug. MiniBAR already decides, per observing side and at the instant of death, whether the death was observed (`forget_observed_removal`, `minibar/src/world.rs:1212-1242`), but it throws the answer away and only drops contact memory. The ACH adapter additionally drops every Feature observation (`crates/ach-minibar/src/observation.rs:20-22`). So the actor sees only "contact vanished", which is correctly not proof of death.
3. The right fix has two evidence tiers.
   - **P1, witnessed destruction.** The victim was detected by line of sight when it died. Computed inside MiniBAR at event time, delivered through a side-scoped queue, retained in an ACH evidence book.
   - **P2, wreck and ghost association.** Wrecks are globally visible in BAR (`featureVisibility = 3`), so a positively associated new wreck is legal evidence even for an unseen death. This is actor-side inference over legal inputs with a uniqueness rule.
4. Radar-only vanishing is not enough. In real BAR there is no visible explosion outside LOS, so radar-vanish alone must not complete a mission. It becomes provisional evidence and counts only together with a P2 wreck association.
5. Recommended after the overnight run, gated by a new `BotConfig` flag defaulting to Off so frozen campaigns stay byte-identical. It changes behaviour once on, because terminal Completed flips squads to the Withdraw fallback (section 7). It therefore needs its own campaign identity and requalification.

## 2. Source facts: what exists today

### 2.1 MiniBAR removal and event pipeline

| Fact | Evidence |
| --- | --- |
| `WorldEvent` has `WreckCreated{source,wreck}`, `Reclaimed{entity,side}`, `EntityDestroyed{entity}`. Raw, unredacted, both sides, no role, no cause. | `minibar/src/world.rs:373-383` |
| `world.events` is cleared at the start of every `step_seconds`. An event not read after that step is gone. | `world.rs:2239` |
| One `step()` is one 30 Hz tactical tick (`DT = 1/SIM_HZ`). `advance_combat` runs `sync -> update_sensor_memory -> prepare orders -> stepper.step -> apply_combat_state -> update_sensor_memory`. `step_seconds(>DT)` runs several ticks in one call. | `minibar/src/model.rs:6-7`, `world.rs:3789-3855` |
| Combat deaths: `apply_combat_state` copies positions back, builds `resolved` as the sorted, deduplicated dead set, then calls `destroy_entity` one at a time, each removing its entity immediately. | `world.rs:4229-4247` |
| `destroy_entity` calls `forget_observed_removal` first (entity still present), removes the entity, pushes `EntityDestroyed`, then pushes `WreckCreated{source: entity, wreck}` only if the entity was complete and its definition has a registered corpse. | `world.rs:1244-1344` (guards `:1265-1279`, events `:1303`, `:1338`) |
| `forget_observed_removal` runs at exactly three removal sites: `cancel_project` (`:1199`), `destroy_entity` (`:1245`) and feature reclaim (`:4443`). For each side with a recorded filtered policy it evaluates `sensors::detect(side, victim, all-sensors)` and, if detected by LOS, radar or sonar, deletes the contact memory. The Detection kind is collapsed to a bool. | `world.rs:1212-1242` |
| Nanoframe `cancel_project` removes the entity and emits no event. | `world.rs:1186-1210` |
| `Reclaimed` is only emitted for features. MiniBAR builders cannot reclaim units. | `world.rs:4410-4463` |
| Wreck features have `owner = u8::MAX`. A wreck destroyed by damage emits `EntityDestroyed{wreck}` and `WreckCreated{source: wreck, wreck: heap}`. | `world.rs:765`, test `:6452-6515` |
| Sensors: `detect` returns `Los`, `Sonar` or `Radar`. Cloaked targets are excluded from LOS. | `minibar/src/sensors.rs:126-174` |

### 2.2 MiniBAR observation filter

- Features are always disclosed, as `LineOfSight`, "BAR modrules featureVisibility=3: rocks and wrecks are globally disclosed" (`world.rs:1842-1852`). A feature's `definition` is its feature name (for the BAR-backed catalog, `armpw_dead`, `armpw_heap`, ...).
- Own entities are exact (`:1853-1860`). LOS contacts are exact (`:1867-1868`). Radar contacts carry `definition` only if memory already held it, with `health_fraction: None`, a drifting blip position and `position_error = error` (`:1869-1895`). Building ghosts pin position exactly (`:1896-1902`).
- Memory persists non-current contacts as `Remembered`/`Ghost` and drops them silently when a side sensor re-covers the remembered position (`:1920-1964`). The existing test `unseen_destruction_does_not_clear_memory_until_the_position_is_observed` (`:5812-5850`) pins this: an unseen death leaves a Remembered ghost, and re-sighting empty ground removes it with no death signal. That behaviour is correct and must be preserved.
- `observation()` mutates `RefCell` memory and memory is in `state_hash` (`:481`, `:2644-2658`). Any new state added to World for this feature must stay out of the hash and out of `observation()` side effects.
- Entity IDs are generational, so a dead victim's id is never reused (`minibar/src/entity.rs:11-14`, `:87-92`). Equality on `UnitId(raw)` is a sound identity key.

### 2.3 ACH side

- `crates/ach-minibar/src/runner.rs` loop, per tick: `w.observation(side)` -> `from_observation` -> `controller.poll` -> `enqueue_actions` (`:643-682`), then `losses.before_step(&w)`, `w.step()`, `losses.after_step(&w)` (`:684-686`), then per-side feedback (`:712-739`), then a final legal observation through `finish` (`:753-763`). All controllers use `StrategyCadence::EVERY_TICK` (`:604-609`).
- `MiniBarStrategy::supply_feedback` replaces the stored feedback (`crates/ach-minibar/src/lib.rs:53-55`) and `update` takes it (`:83`). Anything not consumed at the very next poll is overwritten.
- `from_observation` skips every `StrategyEntityKind::Feature` (`observation.rs:19-22`). Contacts keep `id`, `identity`, `visibility`, `age_seconds`, `position_error` (`:48-67`). `ActorSnapshot` has no feature or event field (`crates/ach-core/src/observation.rs:64-75`). `AdapterFeedback` has `commands` and `production` only (`crates/ach-core/src/contracts.rs:557-561`).
- Referee: `LossLedger` is `pub(crate)` in a private module, documented "Referee-only outcomes. Nothing in this module is fed to the acting core" (`crates/ach-minibar/src/evaluation.rs:1`, `crates/ach-minibar/src/lib.rs:3`). It records, per `EntityDestroyed`, only entities that were active and in the pre-step map, at tick `w.tick` after the step (`evaluation.rs:21-53`). `Destroy` succeeds when the exact id is in the ledger with `issued <= tick <= deadline` (`:113-115`, `:78-82`). `Attrition` counts combat-role victims whose pre-step position is inside the region (`:116-122`, `:60-77`).
- The bot reports only on the platoon cadence (6 ticks by default, `crates/ach-core/src/runtime.rs:19`, `:511-513`) or at the deadline (`:445-449`). Bot `step` itself is called every tick. So an event can arrive up to 5 bot-ticks before the report that must consume it.
- `MissionBook::report` defaults a terminal non-Completed closure's reason to `EvidenceUnavailable` (`crates/ach-core/src/missions.rs:122-127`). A named target must be a current contact inside the region when the order is applied (`:12-19`, `:42-51`), so the target `UnitId` is already a legally known id.
- On a terminal mission the squads fall back to `Withdraw` (RAID/Delay/Withdraw) or `Hold` and the scheduler drops the mission (`runtime.rs:676-716`). The runner ends early when both controllers are terminal (`runner.rs:743-749`).

## 3. BAR / Recoil evidence contract

Recoil source facts (RecoilEngine, no Lua run):

| Contract point | Evidence |
| --- | --- |
| `UnitDestroyed` fires from `ForcedKillUnit` before the death script, with the attacker and a `weaponDefID`. | `RecoilEngine/rts/Sim/Units/Unit.cpp:478-491` |
| Delivery is per unit allyteam: only clients with `CanReadAllyTeam(unit->allyteam)` (own allyteam, or full-read spectators) receive it. An ordinary player's Lua never receives an enemy `UnitDestroyed`. The attacker fields are documented "Subject to visibility rules". | `rts/System/EventHandler.h:414-435`, `rts/System/EventClient.h:80-83`, `rts/Lua/LuaHandle.cpp:1213-1248` |
| So enemy-death evidence for a player is: the unit leaving the visible set, a visible death explosion, and the wreck. | derived |
| Explosions are visible only inside LOS (or air-LOS) unless `alwaysVisible`. Radar alone shows no explosion. | `rts/Sim/Projectiles/ExplosionGenerator.cpp:393-436` |
| The death explosion is created only on the non-reclaimed, non-nanoframe path: `deathScriptFinished = reclaimed || beingBuilt; if (deathScriptFinished) return;` precedes the `deathExpWeaponDef` explosion. A reclaimed or cancelled-frame removal produces no death explosion. | `Unit.cpp:496-520` |
| Death causes are encoded in negative `weaponDefID`: `DAMAGE_RECLAIMED = 12`, `DAMAGE_FACTORY_CANCEL = 16`, `DAMAGE_CONSTRUCTION_DECAY = 19`, `DAMAGE_TURNED_INTO_FEATURE = 20`, and others. | `rts/Sim/Objects/SolidObject.h:95-124` |
| BAR sets `featureVisibility = 3`: all features are visible to everyone, and `IsInLosForAllyTeam` is true for any feature. | `Beyond-All-Reason/gamedata/modrules.lua:89`, `RecoilEngine/rts/Sim/Features/Feature.cpp:128-147` |
| A feature's `FeatureCreated` goes to all clients when its allyteam is `< 0`. The unit wreck path passes `-1`. `Spring.GetFeatureResurrect` returns the source unit definition name for a visible feature. | `rts/System/EventHandler.h:628-640`, `Unit.cpp:155-158`, `rts/Lua/LuaSyncedRead.cpp:7236-7258` |
| The real wreck is created late (`delayedWreckLevel` in the destructor, after the death script), so BAR association needs a small time window. MiniBAR creates it in the same call. | `Unit.cpp:100-118` vs `world.rs:1334-1341` |
| `UnitDrawerData` ghosts: a ghost is drawn only for a dead-unseen building (`canSeeGhost`). A death observed in LOS or radar clears it. | `rts/Rendering/Units/UnitDrawerData.cpp:644-646`, comment at `world.rs:1213-1214` |

Consequences for the contract:

- **Witnessed (LOS)** is strong evidence: explosion plus disappearance.
- **Radar vanish** is weak: the blip disappears, no explosion. Cause is indistinguishable from stealth or jam-out. MiniBAR's current "radar death is known" rule (`world.rs:1213-1242`) is right for the engine's own order bookkeeping but should not be promoted to mission proof.
- **Wreck association** is legal because wrecks are global, but it is inference (type, place, time, uniqueness), not engine certainty.
- **Reclaim and cancel versus kill** are distinguishable only in LOS (by the missing explosion), so the cause field must be redacted to `Unknown` for radar and sonar tiers.
- **Decoys** (`LuaUtils::EffectiveUnitDef`, Recoil `decoyDef`) are not modelled in MiniBAR (no `decoy` in `catalog.rs` or `sensors.rs`). Identity under radar is exact in MiniBAR but would not be in BAR. Listed as a limitation.

## 4. Proposed design

### 4.1 Layering and the leakage rule

Two independent channels, never mixed:

- **Referee.** `LossLedger` and `objective_met` stay exactly as they are (`evaluation.rs`). They read raw `world.events`. They are never consulted by the new path.
- **Actor.** A new redacted queue computed inside MiniBAR from sensor state at the moment of removal, plus actor-side inference over disclosed snapshots.

Acceptance of the separation: the actor's inputs may be empty for a referee-successful kill. That is the intended outcome for an unseen kill and is pinned as a test (T-I2).

### 4.2 Event-time filtering inside MiniBAR (the patch)

Why it must be inside MiniBAR:

- After `w.step()` the victim is gone, so its sensor geometry cannot be recomputed. The killer or observers may be dead too.
- A single `forget_observed_removal` already has the right inputs (pre-removal entity, sensor snapshots, side policies) at all three removal sites.
- The adapter cannot reproduce this from end-of-step state without a leak. A memory-differential heuristic ("was a current contact, is now absent from memory, and `EntityDestroyed` fired") would also pass when the contact left sensing and its memory was cleared the same tick as an unseen death. That is a one-tick edge leak of referee truth.

Patch shape (additive, as `patches/minibar-observed-removal.patch` in the same convention as `patches/minibar-route-start.patch`, owned by root):

```rust
// minibar/src/world.rs  (new, public, serde)
pub enum RemovalSensor { LineOfSight, Radar, Sonar }
pub enum RemovalCause  { Destroyed, Dismantled /* reclaimed or cancelled frame */, Unknown }

pub struct ObservedRemoval {
    pub side: u8,                    // the observing side
    pub tick_after: u64,             // self.tick + 1: the tick the next observation reports; same clock as LossLedger
    pub entity: EntityId,
    pub sensor: RemovalSensor,       // strongest detection at the instant of removal
    pub kind: StrategyEntityKind,    // Unknown for anonymous radar contacts
    pub definition: Option<String>,  // exact only for LineOfSight; for Radar only what memory already disclosed
    pub position: Vec2,              // LOS: exact; Radar: the blip position the side was shown
    pub position_error: f32,         // 0 for LOS, radar error otherwise
    pub was_complete: bool,          // role != Nanoframe
    pub cause: RemovalCause,         // Destroyed/Dismantled only for LineOfSight; Unknown otherwise
    pub observers_lost_same_batch: bool, // an observing sensor died in this resolved set
}
// World:
//   observed_removals: [VecDeque<ObservedRemoval>; 2]   // bounded (e.g. 1024); drop-oldest with an overflow counter
//   pub fn take_observed_removals(&mut self, side: u8) -> Vec<ObservedRemoval>
```

Changes:

1. Rename `forget_observed_removal` to `observe_removal(entity, cause_hint, batch_sensors: Option<&[SensorUnit]>)`. Keep the existing memory-drop behaviour byte for byte. In addition, for each side where the victim is owned by the other side and detected, push an `ObservedRemoval`. Skip own-side victims (own deaths are already visible through the own roster) and skip `Feature` victims (`owner == u8::MAX`). A wreck decaying to a heap is not a unit kill.
2. The three call sites pass a cause hint: combat or direct `destroy_entity` -> `Destroyed`; `cancel_project` -> `Dismantled`; feature reclaim -> not queued (feature).
3. **Simultaneous deaths.** In `apply_combat_state` build `sensor_snapshots` once before the `for id in resolved` loop (`world.rs:4241`) and pass it to every `destroy_entity` of that batch. Today each later victim is evaluated after earlier ids were removed (`:4241-4247`, removal at `:1246`), so whether an observer "witnessed" a victim depends on entity id order. With a pre-batch snapshot all same-batch observers witness all same-batch victims, the closest analogue of Recoil, where a dying unit object persists through its death script and is deleted later (`UnitHandler.cpp:262-292`). Whether a dying unit still contributes LOS during that interval was not verified. Set `observers_lost_same_batch` when an observing sensor is in `resolved`.
4. Redaction by tier: `cause` is `Unknown` unless the sensor is `LineOfSight`; `definition` and `kind` come from the same disclosure logic as `filtered_entities` (extract the radar/LOS branch at `world.rs:1867-1895` into a helper rather than duplicating it).
5. Not added to `WorldEvent` (it is serialized into viewer frames and is deliberately unredacted, `completed/ACH-003-report.md` H5). Not in `state_hash` (`:2646`). Draining does not touch memory.

Why a persistent bounded queue and not a per-step event: it removes the dependence on the host polling every step (the `events.clear()` at `world.rs:2239` is the hazard), supports `step_seconds` of several ticks, and is drained exactly once.

### 4.3 ACH typed events

In `ach-core/src/contracts.rs`, added to `AdapterFeedback` with `#[serde(default, skip_serializing_if = "Vec::is_empty")]` so every existing serialized trace and golden stays byte-identical when empty:

```rust
pub struct AdapterFeedback { commands, production,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub observations: Vec<ObservationEvent> }

#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObservationEvent {
    Destruction(ObservedDestruction),   // P1
    FeatureAppeared(FeatureSighting),   // P2
    GhostCleared(GhostClearance),       // P2
}

pub struct ObservedDestruction {
    pub victim: UnitId,                 // same raw id as the Contact the order targeted
    pub tick: Tick,                     // = tick_after, the LossLedger clock
    pub sensor: DestructionSensor,      // LineOfSight | Radar | Sonar
    pub cause: DestructionCause,        // Destroyed | Dismantled | Unknown (Unknown for radar and sonar)
    pub kind: Option<ContactKind>,      // Mobile/Structure/Factory/Nanoframe/Wall
    pub identity: Option<String>,       // None for anonymous radar contacts
    pub position: Point2,
    pub position_error: f32,
    pub observers_lost_same_tick: bool,
}
pub struct FeatureSighting { pub id: UnitId, pub definition: String, pub position: Point2, pub tick: Tick }  // P2
pub struct GhostClearance  { pub id: UnitId, pub position: Point2, pub tick: Tick }                          // P2
```

The adapter maps the MiniBAR struct to this in a new `crates/ach-minibar/src/evidence.rs`. `ach-core` never imports `minibar`.

### 4.4 Host plumbing

- `runner.rs`, after `w.step()` (`:685`): for each side, `take_observed_removals(side)`, convert, and append to a per-host `VecDeque` on `MiniBarStrategy`.
- `supply_feedback` (`lib.rs:53-55`) must accumulate observations rather than replace them. Commands and production keep their current replace semantics. The pending observations are moved into the `AdapterFeedback` built at `runner.rs:721`.
- `finish` and `observe_final` consume the remainder (`lib.rs:58-67`, `runtime.rs:259-341`), so a kill on the last tick is delivered.

### 4.5 Retention and lifecycle (ACH core)

New `EvidenceBook` in `ach-core/src/evidence.rs`, owned by `HierarchyBot`, serde-visible for the inspector.

- **Ingest** at the top of `step` and `observe_final`, immediately after command acknowledgments (`runtime.rs:410-412`, `:270-272`) and before `reconcile_members` and any `evaluate_report`, so a same-tick kill is visible to the deadline report at `:445-449`.
- **Key** by `victim: UnitId`. Idempotent: keep the strongest sensor tier, then the earliest tick. Duplicate delivery is harmless.
- **Window.** Evidence is usable for a mission only if `order.issued <= tick <= order.deadline`. This is the same inclusive window as the referee (`evaluation.rs:78-82`), so equivalence tests can assert actor and referee agree at the boundaries.
- **Lifetime.** Kept across revisions of the same mission id and cleared when the mission id changes (`MissionBook::apply`). Hard cap (256 entries, drop-oldest). A `Destruction` for a victim never replaces an earlier one with a stronger tier. Feature sightings age out after a short horizon (about 150 ticks) because they are only needed for association.
- **Contradiction.** A victim id reappearing as a current contact after any non-LOS evidence invalidates that evidence. Witnessed LOS evidence cannot be contradicted, since ids are generational.
- **Not evidence:** contact vanishing, Remembered/Ghost aging, memory dropped by re-sighting empty ground (existing behaviour at `world.rs:1920-1964`), and any event with `cause = Dismantled`.

### 4.6 Mission-report semantics

`PlatoonController::report` (`platoon.rs:11`) gains a read-only `&EvidenceView`. Replace the hard-coded `0.0` at `:91-96`:

- **`Destroy{target}`.** Complete (`progress = 1.0`, `ObjectiveMet`) iff `EvidenceBook` holds an accepted destruction of exactly `target` within the window. Accepted means `sensor == LineOfSight`, `cause == Destroyed` and `kind != Nanoframe`; or P2 `AssociatedWreck` (4.7); or a `Radar` event that has a P2 wreck association. `Dismantled`, `Unknown` or a radar vanish without association give `Feasibility::Unknown` and a `Blocker`, not success. The existing deadline path (`:101-112`) is unchanged and still returns `EvidenceUnavailable`.
- **`Attrition{region,min}`.** Count distinct victims with accepted evidence, `kind` combat-role by profile (the referee counts `crate::observation::role == Combat` over active entities, `evaluation.rs:21-38`), position inside the region with the whole `position_error` disc contained, within the window. Radar-only or role-unknown victims are not counted. `progress = min(count/min, 1)`.
- **Precedence.** Evaluate accepted `Destroy`/`Attrition` evidence before the `own.is_empty() -> LostForce` branch (`platoon.rs:27-31`), because the objective was met at the event tick. The committed receipt has 6 referee-success `lost_force` RAIDs where this matters.

### 4.7 P2: wreck and ghost association (actor inference over legal inputs)

Preconditions: `ActorSnapshot` gains `features: Vec<FeatureSighting>`, bounded, only features first seen after the initial observation (id absent at tick 0), so static map rocks are excluded. Units' profiles gain `wreck: Option<String>` (the corpse name from the same exported catalog, public knowledge for BAR players: `armpw -> armpw_dead`, chain to `armpw_heap`).

A new wreck `W` (first appearing at tick `t_w`) is positively associated with a contact `C` only if all hold:

1. `C` was current (LOS or radar) in the previous snapshot and is not current at `t_w`. No time gap; with skipped polls, bound by age.
2. `W.definition` is the wreck of `C`'s identity, or `C` has no identity and `W` is one of the wrecks of the identities consistent with the blip. A `_heap` never associates.
3. `dist(W, C) <= C.position_error + wreck radius + speed_bound * age`. For ghost structures `position_error = 0`.
4. Uniqueness: exactly one departed contact satisfies 1-3 for `W`, and exactly one new wreck satisfies 1-3 for `C`, after discounting wrecks explained by the actor's own units dying the same tick (own roster drops, known definitions). Otherwise the association is ambiguous and does not complete.
5. Not contradicted: `C` is never re-observed alive afterwards.

`GhostCleared` (a structure ghost removed by an actual sensor re-covering its footprint) plus a unique matching wreck at the exact ghost position is the strongest unseen-structure case (a RAID target factory destroyed by out-of-sight fire) and needs the same uniqueness rule. A bare `GhostCleared` is `Dismantled`-equivalent: the structure is gone, but the cause is unknown.

Window: default 0 ticks for MiniBAR (`world.rs:1334-1341`); configurable to about 2 ticks for a future BAR-hosted adapter given the delayed wreck (`Unit.cpp:100-118`).

### 4.8 Policy gate

`BotConfig.destruction_evidence: EvidencePolicy { Off (default), Witnessed, WitnessedAndWreck }`. With `Off`, ingest is a no-op and the report path is byte-identical. Scenario and campaign JSON are unchanged. This keeps frozen overnight inputs valid and lets the next campaign opt in. Do not add evidence to the learned policy feature vector (`platoon_policy.rs`), so model schemas stay compatible. Whether to feed it later is a separate qualification.

## 5. Case matrix

| Case | What MiniBAR/BAR does | Required actor outcome |
| --- | --- | --- |
| Kill witnessed in LOS, unit has a wreck | `observe_removal` queues LOS/Destroyed; wreck appears (global). | `Destroy` Completed `ObjectiveMet` at the event tick. |
| Kill witnessed in LOS, no wreck (catalog has no corpse, or frame incomplete, `world.rs:1265-1279`) | Queue entry with `kind`. No `WreckCreated`. | Completed via the event alone. This is why witnessed does not depend on a wreck. |
| Death unseen (no sensor detects the victim) | Memory keeps Remembered/Ghost (`:5812-5850`); no queue entry; global wreck exists. | No event. Mission stays unresolved -> `EvidenceUnavailable` at the deadline unless P2 association succeeds. Do not infer death from vanishing. |
| Radar-only contact dies | Queue entry with `sensor = Radar`, `cause = Unknown`, `definition` None unless memory knew it. | Provisional only. Completes only with a unique associated wreck (P2). |
| Radar identity uncertain, two same-type targets near each other | Blip positions differ by drift/error. | Ambiguous association -> no completion. |
| Nearby unrelated wreck (old, own, or a third unit's) | Old wrecks and static features exist in `entities` (global). | Old wrecks excluded (not new); own-death wrecks discounted; mismatched type or distance rejected; a unique-candidate rule remains. |
| Wreck decays to a heap | `EntityDestroyed{wreck}` + `WreckCreated{source: wreck}` (`:6499`). | Feature victims never queue; `_heap` never associates. The referee ledger already ignores it (pre-step map is active units). |
| Reclaim / cancel versus kill | Cancelled nanoframe: no event and no wreck (`:1186-1210`). Feature reclaim: `Reclaimed` (`:4460`). Unit reclaim is not modelled. | `cause = Dismantled` in LOS (no explosion in BAR, `Unit.cpp:496-499`), `Unknown` otherwise. Never counts as destroyed. |
| Simultaneous observer and victim death | Today order-dependent by id (`:4241-4247`). | With the pre-batch snapshot, witnessed regardless of id order; `observers_lost_same_tick` recorded; evidence precedes the `LostForce` branch. |
| Death between controller polls (platoon cadence 6, or `step_seconds` of several ticks) | `events.clear()` would drop it (`:2239`). | Persistent MiniBAR queue + accumulating host buffer + `EvidenceBook` retention, so the report at tick 18 still sees a tick-13 kill. |
| Victim killed by third party or friendly fire | Referee counts any destruction of the target. | Same: accepted if witnessed; the event carries no attacker. |
| Victim seen and killed in the same tick, never previously a contact | Not in `legal_targets`, so no order can name it. | Attrition may count it (witnessed combat-role, in region, in window). |

## 6. Tests

All new tests are additive. Names are proposals.

### MiniBAR patch (`minibar/src/world.rs` tests, same module style as `:5812`)

- `witnessed_los_death_queues_for_observer_only`: queue on the observing side; none on the victim's own side; features excluded.
- `unseen_death_queues_nothing_and_memory_behaviour_unchanged`: reuse the `:5812` fixture; also assert the queue is empty.
- `radar_only_death_discloses_no_definition_and_unknown_cause`.
- `death_is_evaluated_at_event_time_not_at_drain_time`: observer moves away or dies after the kill, queue still holds the entry; the reverse (observer arrives after) gives no entry.
- `simultaneous_deaths_are_witness_order_independent`: run twice with swapped entity-id order; identical queues.
- `nanoframe_cancel_is_dismantled_and_wreck_decay_is_not_a_unit_kill`.
- `no_corpse_unit_still_queues_death`.
- `queue_is_excluded_from_state_hash_and_bounded`: hash equal before/after drains; overflow drops oldest and increments the counter.

### ach-core (`crates/ach-core/tests/evidence.rs`)

- `destroy_completes_only_for_the_exact_target_inside_issued_to_deadline` (before issue, at deadline, after deadline; same-definition decoy id).
- `vanished_contact_alone_is_still_evidence_unavailable` (regression for current behaviour).
- `evidence_retained_until_the_platoon_cadence_report` (event at tick 13, report at 18).
- `accepted_evidence_precedes_lost_force`.
- `dismantled_or_unknown_cause_never_completes`.
- `radar_vanish_alone_does_not_complete`; with P2: `radar_vanish_plus_unique_wreck_completes`, `ambiguous_wreck_does_not_complete`, `old_or_own_wreck_does_not_associate`, `heap_never_associates`, `reappearing_contact_revokes_non_los_evidence`.
- `attrition_counts_distinct_witnessed_combat_losses_in_region` (error disc fully inside; radar and role-unknown not counted).
- `evidence_book_is_idempotent_and_bounded`.
- `legacy_feedback_json_without_observations_deserializes` and `empty_observations_are_not_serialized` (byte-identity of existing traces).
- `policy_off_is_byte_identical_to_baseline`.

### ach-minibar integration (`crates/ach-minibar/tests/destruction_evidence.rs`)

- `named_raid_in_los_completes_and_agrees_with_referee`: `completion_disagreements == 0`, `actor_reason == ObjectiveMet`. Use the `raid_progress.rs` fixture (`named_raid`).
- `unobserved_kill_keeps_evidence_unavailable_while_referee_succeeds`: pins the intended asymmetry (needs a fixture where weapon range exceeds sensor range; verify availability before relying on it, or use a manual world with `destroy_entity`).
- `observation_events_do_not_depend_on_the_referee_ledger`: leak canary. Perturb or disable `LossLedger` in a test seam and assert identical actor `DecisionRecord`s; the module stays private (`lib.rs:3`).
- `host_accumulates_observations_across_skipped_polls` (`supply_feedback` accumulation).
- `replay_actions_hashes_unchanged` (`replay_actions`, `runner.rs:353-377`, equals the live `state_hashes`).
- `final_tick_kill_is_delivered_through_finish`.
- `terminal_completed_switches_squads_to_withdraw_fallback` (documents the behaviour change in 7).

## 7. Recommended bounded implementation (after the overnight run)

Do not touch anything until root freezes ACH-601 inputs: the campaign checkpoints reject changed source identities, and Completed changes dynamics.

**Phase 1 (witnessed LOS, one agent, about one day):**

1. Root-owned `patches/minibar-observed-removal.patch` (about 120 lines plus tests): `ObservedRemoval`, bounded queue, `take_observed_removals`, pre-batch witness snapshot, cause and definition redaction, no change to existing memory behaviour.
2. `ach-core`: `ObservationEvent`/`ObservedDestruction`, `EvidenceBook`, `EvidencePolicy`, `Destroy`/`Attrition` report logic, precedence over `LostForce`.
3. `ach-minibar`: `evidence.rs` mapping, runner drain, accumulating `supply_feedback`, final-tick delivery.
4. Add all MiniBAR, core and integration tests above for P1.

**Phase 2 (wreck/ghost association, separate task):** features in the snapshot (new wrecks only), `wreck` in `UnitProfile`, `GhostCleared`, association rules and tests. Do it only if the post-P1 measurement shows enough unseen kills.

**Gate and re-qualification:**

- Default `EvidencePolicy::Off`; qualify equivalence first (all existing receipts byte-identical with Off).
- Then run `Witnessed` as a new campaign identity. Expected, and to be reported rather than hidden: `completion_disagreements` falls; RAID squads withdraw after the kill and the episode ends early (`runner.rs:743-749`), so survival/loss and tick metrics shift (this is a behaviour change, not a measurement fix); the learned-policy inputs are unchanged.
- Report the unseen-kill share explicitly. The referee-success versus actor-Completed gap that remains after P1 is the honest "needs P2" number.

**Risks:**

- Event-time snapshot cost: one `sensor_snapshots` per batch (not per victim) is cheaper than today.
- Sibling checkout drift: the patch must be re-based on whichever `minibar` commit the next campaign pins.
- Behaviour coupling: terminal Completed changes squad behaviour, so the Off default is essential.
- Radar identity in real BAR is weaker than in MiniBAR (decoys).
- BAR hosting needs a window and does not provide enemy `UnitDestroyed` (section 3), so the same redaction logic must be reimplemented from LOS plus explosion events there.

## 8. Notes for ACH-604 (BAR role execution audit)

ACH-604 should not duplicate:

- RAID/Destroy evidence semantics, `evidence_unavailable` interpretation, the `LossLedger` versus actor distinction, or wreck-based kill confirmation. Cite this report instead.
- Re-deriving that wrecks are globally visible or how MiniBAR filters features.

ACH-604 may reuse, and should check only for export fidelity:

- The exported corpse data in `examples/bar-platoon-curriculum/inputs/catalog.json`: all seven units carry `corpse`, `corpse_heap`, `corpse_heap_definition`, `corpse_radius`, `corpse_blocks_*` and `leaves_ghost` (structures True, mobiles False). If radius/blocking values are wrong, that affects fire obstruction and wreck association radius, so a fidelity finding there is in scope. The semantics of association are not.
- When sampling replays, record whether each RAID kill happened with the target in LOS or not. That frequency is useful input to the Phase 2 decision, but do not interpret it as a mission-outcome verdict.
- Read-only discipline: if replays show `evidence_unavailable`, that is the known cause in section 1, not a role-execution defect.

## 9. Limits and assumptions

- Nothing was executed (no tests, builds or runs). The 146-record count comes from reading the committed receipt JSON, and records can repeat across its sections (release smoke, replay parity, assessment, transfer). Use the ratio, not the absolute number.
- Recoil statements are from source reading only; no Lua or engine run. The exact `allyTeamID` resolution for wreck `FeatureCreated` (`Unit.cpp:157` passes `-1`; `Feature.cpp:165` takes `params.allyTeamID`) was not traced through `LoadFeature`.
- Fixture availability for a range-greater-than-sight unseen-kill integration test was not checked.
- Evidence thresholds (feature horizon ~150 ticks, cap 256, queue cap 1024, wreck window 0) are proposals to be tuned in Phase 1/2 qualification.
