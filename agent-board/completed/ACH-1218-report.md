# ACH-1218 report: actor-owned weapon readiness intake for the armed-refuge selector, as two patches

Status: delivered for review. Two patches against the immutable ACH-1217 frozen source: [ACH-1218-engine.patch](ACH-1218-engine.patch) against `runs/ach-1217/frozen-source/minibar` (a read-only accessor; apply with `git apply -p1` from that root) and [ACH-1218-readiness.patch](ACH-1218-readiness.patch) against `runs/ach-1217/frozen-source/ach` (core validation/budget, adapter module). Build receipt [ACH-1217](../../runs/ach-1217/build-receipt.json) sha256 `bc6d72fb63ec7c67e4a33ece2d5ed3850d886c9fa350fb0db376116f61f17e03`. Nothing was applied to the repository or the frozen sources. No Cargo, preview, native process, optimizer, training or budget was used. No automatic rally revision, combat priority or order change exists in either patch, and nothing calls the selector at runtime (none did before).

## What the engine actually gates, and what the adapter asserts
The selector (`ach_core::armed_refuge`) accepts only a typed `ReadinessFact` from an adapter and refuses to infer readiness from DPS, role or health. Read from `minibar/src/engine.rs` and `world.rs`, a mount fires only when:

| Gate | Source | Adapter rule |
|---|---|---|
| The unit is alive and not stunned (paralyzed) | the weapon update skips dead/stunned units (`engine.rs` ~3050, 3519, 4328) | `NotAlive` / `Stunned` |
| The entity can act: active, enabled, powered, no builder task | `world.rs` ~4530: `can_act = owner<2 && is_active && enabled && powered && !builder_tasks.contains_key(id)` | `NotActive` / `Disabled` / `Unpowered` / `Building` |
| The mount has reloaded and is not mid-burst | `time + 1e-6 >= reload_until`, `shots_left == 0` (~3316) | `Reloading` / `MidBurst` |
| The owning team's pool covers the per-shot `energy_cost` and `metal_cost` | `try_consume_weapon_resources` (~3420, 3566) | `NoEnergy` / `NoMetal`, from the snapshot's own stored resources |
| Ordinary ground mount | the table already excludes manual-fire and stockpile mounts; the adapter re-checks the ENGINE mount: not `manual_fire`, not `stockpile`, not shield, not interceptor | otherwise `MountMismatch`, no fact |

A fact is emitted only when every gate's input is known; if the engine returns no own-side facts the unit produces nothing, so the selector reports `ReadinessUnknown` instead of a guess. `ready: false` is an explicit known-not-ready answer.

## What it delivers
| Requirement | Where / how |
|---|---|
| Engine patch: read-only own readiness facts | `world.rs`: `World::own_weapon_facts(side, entity) -> Option<OwnWeaponFacts>` with `MountFacts` per mount (index, name, range, manual/stockpile/shield/interceptor, per-shot costs, `reload_remaining` seconds, `shots_left`, stockpiled rounds) and entity facts (`active`, `enabled`, `powered`, `building`, `alive`, `stunned`, combat clock). Returns `None` (unknown) when combat is off, the entity is absent or not tracked, or **the entity is not owned by `side`**: it cannot describe an enemy entity. No judgement is made in the engine. Exported from `lib.rs`. |
| Adapter patch: current OWN readiness | NEW `ach-minibar/src/weapon_readiness.rs`: `own_weapon_readiness(world, side, &ReadinessInputs)` over the actor snapshot's own static structures that the pinned table arms, plus the pure `not_ready(facts, mount, resources)` gate. |
| Caller side owns the full generational id; never hidden enemy state | Only ids listed in the caller's own snapshot are considered, and the engine accessor refuses any entity the side does not own (tested: a snapshot that claims an enemy entity as own gets `EngineFactsUnavailable`). |
| Recorded tick only; no guarantee of the future, bearing, LOS or fire | Facts are valid from `observed_at = snapshot.tick` for `validity_ticks` (1..=30, caller-chosen); a stale snapshot (`snapshot.tick != world.tick`) or a snapshot for another side produces nothing. The module doc and field docs state it guarantees no future readiness, bearing, line of fire or target. |
| Match consumed catalog hash and weapon indices to the existing armed-definition table | `ReadinessInputs.consumed_catalog_sha256` (the hash of the catalog bytes the caller built the world from) must equal the table's pin (`CatalogMismatch` otherwise). Each table weapon index must exist on the engine definition, equal its range within 1e-3, and be an ordinary mount; the engine's definition name must equal the snapshot's (`DefinitionMismatch`). |
| Validate malformed refuge requests BEFORE any route work | `armed_refuge::validate_request` (pure; everything `assess_refuges` already refused, including per-site arrival/entry/station checks) is now called first by `assess_actor_refuges` and by `assess_refuges`. |
| Aggregate per-assessment route-query budget | `assess_actor_refuges_budgeted(.., budget: &mut usize)` with `MAX_ROUTE_QUERIES_PER_ASSESSMENT = 256` (a proposal): one `route_with_constraints` search per station spends one unit. 64 sites x 128 stations is capped at 256 searches, not 8192. The caller's budget is spent in place, so a request refused by validation leaves it untouched, which proves no search ran. `RouteBudgetReport { budget, queries, deferred_sites }` says what was done. |
| A deferred/unknown route stays unknown | A site whose stations cannot all be searched keeps `RefugeRoute::Unknown` (the selector reports `FactsMissing`); it is never blocked and never clear. `RefugeRouteEvidence.route_budget_deferred` marks it. The legacy `measure_site_route` is unbudgeted and unchanged. |

## Limits and design consequences
1. **A just-spawned entity has no combat state until the next native step**, so the accessor returns unknown for it (the first tests failed exactly this way). Readiness for a unit created this tick is therefore unavailable, not "ready".
2. **Fact validity is capped at 30 ticks.** The selector requires a fact to outlive the request's `evidence_expires`, so a request window longer than 30 ticks can never be satisfied from adapter facts; either shorten the window or refresh the facts.
3. The resource gate uses the snapshot's stored resources at the recorded tick. The engine spends from the team pool during the step, so it does not guarantee the pool still covers the cost one step later.
4. `stunned`, `alive` and `building` come straight from the engine and are tested directly at the gate level; the in-memory engine tests exercise cooling, disabled, unpowered and inactive end to end.
5. The catalog hash is caller-supplied, not computed here.
6. `ReadinessFact` has no reason field; the not-ready reasons travel in `ReadinessReport.not_ready` and skips in `ReadinessReport.skipped`.
7. **World usage, flagged.** The adapter tests build in-memory engine `World`s and step them: the cooling test steps up to 180 ticks and the selector test up to 90 on a flat 1024x512 map with one or two units. This is the same kind of in-process unit test the crate already has (`own_motion_tests`), not a native episode of any prepared bundle, but say so if root counts it against the diagnostic window.

## Verification, and exactly what it is
Scratch copies, **plain `rustc` 1.95 edition 2024, not Cargo**: the patched engine compiled from `frozen-source/minibar` (two files that `include_str!` viewer HTML were supplied from the live viewer directory; compile-only), `ach-core` against the prebuilt `serde`/`serde_json` rlibs (read only), `ach-minibar` against both. `git apply --check` and an actual apply onto a fresh copy of each frozen tree succeed and are byte-identical to the verified trees (CRLF preserved).
- NEW `ach-core/tests/armed_refuge_budget.rs` (5, pass): a 64x128 request is capped at the 256-search budget, the budget is spent in place and some sites are deferred; deferred routes are Unknown, flagged and unsearched, an exact budget completes a site and one short leaves it Unknown, the legacy entry point is unbudgeted; ten malformed requests (stale observation, expired evidence, duplicate/zero ids, empty roster, 65 sites, non-finite spacing/arrival, zero station radius, 129 stations) and a wrong roster revision are refused with the budget untouched, even though the first site is valid; `validate_request` is pure and `assess_refuges` still enforces it; the default entry point IS the 256 budget and visibly limits what is searched.
- NEW `ach-minibar` `weapon_readiness` tests (11, pass) against a real engine `World` and the real `assess_refuges`: a ready ordinary mount yields one fact valid only at its tick; wrong owner/enemy entity/destroyed entity/no combat state certify nothing; inactive, disabled and unpowered are known-not-ready; cooling is not ready and becomes ready after the reload; missing energy is not ready and enough is ready; manual, stockpile, nonexistent and range-mismatched mounts never produce a fact; stale snapshot, other side, catalog and definition mismatch, unarmed/absent definitions and validity bounds produce nothing; only static own structures are described, including a mobile unit whose definition the table lists; every firing gate directly with exact resource thresholds and first-failure ordering; real facts recommend a site and a cooling mount is not support (`ReadinessUnknown`).
- Existing `ach-core` lib unit tests (278) and `armed_refuge` (8), `armed_refuge_adapter` (5), `progress_recovery` (4) and `progress_recovery_runtime` (7) pass on the patched crate.
- Mutation check (38 breakages across `validate_request`, the budget, deferral flag, legacy entry point, catalog pin, side, stale tick, definition, manual/stockpile/range, every firing gate and its threshold, validity, expiry, mobile units, not-ready-as-ready, and the engine accessor's owner check, reload, enabled): **36 killed**. Two survive and are real gaps, not equivalents: the engine accessor's `building` and `stunned` fields are mapped from `builder_tasks` and `UnitState.stunned`, and no adapter test can put a unit in either state, so a wrong mapping there would not be caught (the gate logic that consumes them is tested directly). One survivor found mid-way (a mobile unit whose definition is in the table) got its test and was re-run: killed.
- **Not executed:** Cargo of any kind; the engine's own test suite (the engine change is additive and was only compiled); any native episode; `ach-runner`/`ach-train` (not compiled).

## Files and base hashes
| Path | Change | Base sha256 (first 8) |
|---|---|---|
| `minibar/src/world.rs` | `MountFacts`, `OwnWeaponFacts`, `World::own_weapon_facts` | `cda0c6fe` |
| `minibar/src/lib.rs` | export | `9876e174` |
| `ach-core/src/armed_refuge.rs` | `validate_request` extracted, called first | `5835594a` |
| `ach-core/src/armed_refuge_adapter.rs` | budget, report, budgeted entry points, deferral flag | `e8fbff56` |
| `ach-core/tests/armed_refuge_budget.rs` | NEW, 5 tests | n/a |
| `ach-minibar/src/weapon_readiness.rs` | NEW, adapter and 11 tests | n/a |
| `ach-minibar/src/lib.rs` | `pub mod weapon_readiness;` | `79611a55` |

Engine patch: 5,710 bytes, sha256 `6db8134320d32a8f603db670e43f491ab6d53e3878cdc8746bc15f0f4e693462`. Readiness patch: 50,211 bytes, sha256 `242fb5a807576b3e675b9821df4e3fb3498f881c2bad4a8fd6cecd3609211a0b` (minimal diff context, so it composes with the others).

## Overlap to watch
`armed_refuge_adapter.rs` is also edited by ACH-1219 (two one-line consumer changes in other functions) and `ach-minibar/src/lib.rs` gets a module line from several patches; the anchors are distinct and the patches use minimal context. All six patch files apply in sequence with `git apply -p1` onto one fresh copy of the frozen trees (ACH-1221, 1222, 1219, 1220 and 1218's readiness patch onto `frozen-source/ach`, 1218's engine patch onto `frozen-source/minibar`), and that combined tree compiles (plain rustc) with every new suite passing together: ach-core lib 278, rescue_parent 26 and 5, own_lifecycle 12, public_static_blockers 14, public_blockers_refuge 1, armed_refuge_budget 5, armed_refuge 8, armed_refuge_adapter 5, hierarchy 10, reserve_delivery_runtime 10, and 36 named ach-minibar unit tests (38 after the last two tests were added).
