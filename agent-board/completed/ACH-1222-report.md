# ACH-1222 report: explicit own-unit destruction feedback as a patch

Status: delivered for review. Patch: [ACH-1222-own-lifecycle.patch](ACH-1222-own-lifecycle.patch) against the immutable `runs/ach-1217/frozen-source/ach` (apply with `git apply -p1` from that root; engine `frozen-source/minibar` read only and unchanged; build receipt [ACH-1217](../../runs/ach-1217/build-receipt.json) sha256 `bc6d72fb63ec7c67e4a33ece2d5ed3850d886c9fa350fb0db376116f61f17e03`). Nothing was applied to the repository or the frozen source. No Cargo, preview, native episode, optimizer, training or budget was used. The adapter tests build in-memory engine `World`s and step them once or twice (the same kind of in-process unit test as `evidence.rs`), not an episode of any prepared bundle. Old frozen delivery evidence is not relabeled and no hidden/referee feature is read.

## What the native API actually states
Read from `frozen-source/minibar/src/world.rs`:
- `WorldEvent::EntityDestroyed { entity }` carries **no side and no cause**, and the entity is already gone from `world.entities` when it is read, so ownership cannot be taken from the world. `world.events` is cleared at the start of every `step_seconds`.
- `WorldEvent::Reclaimed { entity, side }` names the RECLAIMER's side and a target that was removed without `EntityDestroyed`.
- No transfer or capture event exists. A unit that vanishes for any other reason has no event at all.
- The only other destruction channel (`take_witnessed_destructions`) is hostile and LOS-filtered by design (`target.owner != side`), so it can never certify an own loss. It is untouched.

So the adapter certifies ownership from the caller's OWN legal pre-step roster, and the field records only what the engine states.

## What it delivers
| Requirement | Where / how |
|---|---|
| Distinct typed field, not enemy destruction | NEW `ach-core/src/own_lifecycle.rs`: `OwnLifecycleEvent { unit (full generational id), side, tick, kind }`, `OwnLifecycleKind::{Destroyed, Reclaimed}`. Carried in NEW `AdapterFeedback.own_lifecycle` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`, so empty/off serializes byte-identically; `deny_unknown_fields` on the event, so an invented `cause` is refused). |
| Adapter: current legal pre-step own roster plus an actual native lifecycle event | NEW `ach-minibar/src/own_lifecycle.rs`. `OwnRosterFrame` is built in `supply_snapshot` (legacy and team hosts) from `units` with positive health, INCLUDING inactive products. `own_lifecycle_feedback` reads this step's `world.events`, keeps an `EntityDestroyed`/`Reclaimed` only if the id was in that frame, the frame is for this side, and `frame.tick + 1 == world.tick` (a delayed or missing poll certifies nothing). Wired in `runner.rs` next to the existing destruction feedback; `supply_feedback` accumulates across delayed polls with the same 1024 bound as witnessed destructions. |
| Distinguish explicit destruction from unknown disappearance, transfer/reclaim, unsupported causes | `Destroyed` is the only kind that becomes a loss. `Reclaimed` is recorded and stays `Unavailable`. Silent disappearance has no event and stays `Unavailable`. No cause or transfer is representable because the engine states none. |
| Consume it in reserve delivery before generic absence/authority refusal | `reserve_runtime.rs` `delivery_frame`: `None if delivery.own_losses.is_destroyed(unit) => OwnDeliveryFact::Destroyed` ahead of `Unavailable`. The own fact is already computed before `authority()` (which fails `OwnObservationUnavailable` for an absent unit), and the ledger's existing terminal precedence closes `LostBeforeJoin` before any deadline/authority abort. `execute` ingests the feedback against the SAME snapshot before `delivery_step`, so the loss is certified in the step the unit first goes missing. |
| Validation, replay safety, bounds | NEW `OwnLossLedger` (inside `DeliveryRuntime`): refuses wrong side, a future tick, an event older than `MAX_EVENT_AGE_TICKS` (3600, a proposal), and an id the snapshot lists alive (this covers a live inactive product); duplicates are idempotent; a conflicting tick or a destroy-after-reclaim keeps the first fact; at most 1024 facts, then refusals (`Full`), never eviction. A receipt `own_lifecycle` operation event records counts. |
| Default/legacy | Unchanged when empty. Other allocation modes never read the field (`delivery` is `None`); the 9 `AdapterFeedback` literal sites that listed every field (2 in source, 7 in tests) gain `..Default::default()` or the field. |

## Limits
1. **Opening runner not wired.** `opening/runner.rs` builds feedback through a different host; reserve delivery refuses opening teams, so nothing consumes it there. Four lines would mirror `runner.rs` if wanted.
2. **A closed outcome is never relabeled.** If the unit's first missing observation closed the episode `FailedBeforeJoin(own_observation_unavailable)` and the event arrives later, the earlier truth stays (tested). In the intended path the event travels with the first snapshot that lacks the unit.
3. **Cause is unknown.** `Destroyed` means the engine removed the entity via `destroy_entity`; it does not say combat, self-destruct or other. J (demand) accounting is unchanged: only delivery episodes consume the fact.
4. The team host's edits mirror the legacy host's and are compile-checked; behavior is exercised through the shared function and the legacy host, not a separate team-host test. Two existing adapter tests (`paired_hidden_worlds_tests`) fail identically on the UNPATCHED baseline in the scratch tree because they read fixture files that tree lacks; they are unrelated.
5. `MAX_EVENT_AGE_TICKS` and the 1024 bound are unmeasured proposals.

## Verification, and exactly what it is
Scratch copies, **plain `rustc` 1.95 edition 2024, not Cargo**. `ach-core` against the prebuilt `serde`/`serde_json` rlibs (read only). `ach-minibar` against the frozen engine compiled from `frozen-source/minibar` with the same toolchain (the two engine files that `include_str!` viewer HTML were supplied from the live viewer directory; compile-only). `git apply --check` and an actual apply onto a fresh copy of the frozen bytes succeed and are byte-identical to the verified tree (CRLF preserved).
- NEW `ach-core/tests/own_lifecycle.rs`: 12 tests, pass, through the real `TeamRuntime::step`: an explicit event makes a missing unit a loss in the same step with no command and a receipt; absence without an event stays unavailable and a hostile witness of the same id cannot certify; wrong side, future, reclaimed, another generation of the index and another unit do not certify; a stale event is refused; a live unit (active or an inactive product) is never lost by an event and the contradiction is reported; duplicate and conflicting events change nothing; a closed unavailable outcome is not relabeled; loss plus a passed deadline closes `LostBeforeJoin`; empty field omitted from the wire and old JSON loads; other modes ignore the field; the pure ledger's side/time/liveness/replay and bound rules.
- NEW `ach-minibar` unit tests (9, pass) against a real engine `World`: a native `destroy_entity` of an own roster unit yields exactly one event with the engine tick; wrong side, missing or gapped frames certify nothing; an enemy unit destroyed in the same step is never reported as own; no event without a native destruction; another generation of an index is not certified; a live inactive product is in the roster; an injected native `Reclaimed` is reported as a reclaim; the legacy host keeps events across delayed polls and bounds them; an invalid snapshot clears the roster.
- Existing `ach-core` lib unit tests (278) and the `hierarchy` (10), `production_planner` (37), `reserve_delivery_runtime` (10), `reserve_delivery_integration` (4), `team_runtime` (11), `witnessed_runtime` (2) and `witnessed_destruction` (6) targets pass on the patched crate; the named adapter tests `witnessed_host_tests`, `own_motion_tests`, `evidence::` and `own_lifecycle` pass.
- Mutation check on the new code (core consult, ledger rules, ingestion, receipt, adapter frame/side/tick/membership/kind/roster): 17 breakages, 16 killed in the first run; the one survivor (a reclaim reported as a destruction) had no test, so the reclaim test above was added and that mutant re-run (result in the task page).
- **Not executed:** Cargo of any kind; any native or World run beyond the adapter's in-memory `World` unit tests; `ach-runner` and `ach-train` were not compiled. No tactical or physical benefit is claimed.

## Files and base hashes
| Path | Change | Base sha256 (first 8) |
|---|---|---|
| `ach-core/src/own_lifecycle.rs` | NEW, 166 lines (`2ab1d9f0`) | n/a |
| `ach-core/tests/own_lifecycle.rs` | NEW, 12 tests | n/a |
| `ach-minibar/src/own_lifecycle.rs` | NEW, adapter and 9 tests | n/a |
| `ach-core/src/contracts.rs` | `AdapterFeedback.own_lifecycle` | `3ec84094` |
| `ach-core/src/lib.rs` | module and re-export | `8fb438a6` |
| `ach-core/src/team/runtime.rs` | ingest before `delivery_step`; local feedback literal | `9495892e` |
| `ach-core/src/team/reserve_runtime.rs` | ledger field and the consult | `53efe464` |
| `ach-core/tests/hierarchy.rs`, `tests/production_planner.rs` | literals gain `..Default::default()` | `91d5530e`, `09504b4e` |
| `ach-minibar/src/lib.rs`, `team_host.rs`, `side_host.rs`, `runner.rs` | roster frame, accumulation, dispatch, wiring | `79611a55`, `eb9765cb`, `9d837b47`, `9367fd68` |

Patch sha256 is recorded in the task page.

## Overlap to watch
`contracts.rs` and `lib.rs` are shared with other patches that add fields or modules (ACH-1219 adds a snapshot field in `observation.rs` and a module line in `lib.rs`), and `ach-minibar/src/runner.rs` is also edited by ACH-1219 and ACH-1220 at different hunks. All six patch files apply in sequence with `git apply -p1` onto one fresh copy of the frozen trees (ACH-1221, 1222, 1219, 1220 and 1218's readiness patch onto `frozen-source/ach`, 1218's engine patch onto `frozen-source/minibar`), and that combined tree compiles (plain rustc) with every new suite passing together: ach-core lib 278, rescue_parent 26 and 5, own_lifecycle 12, public_static_blockers 14, public_blockers_refuge 1, armed_refuge_budget 5, armed_refuge 8, armed_refuge_adapter 5, hierarchy 10, reserve_delivery_runtime 10, and 36 named ach-minibar unit tests (38 after the last two tests were added).


## November 3 reviewer disposition: bounded delivery accepted

Accepted the own-lifecycle/reserve-delivery source scope after reading current core and adapter and running actual-core direct-rustc own_lifecycle12 plus reserve delivery10+4 within421 passing checks. This review ran no Cargo or World/native episode; historical adapter World tests above are separate author evidence. Current root-owned opening roster/loss plumbing supersedes the original missing-opening statement, but that extension is not behaviorally qualified by this acceptance. No cause, transfer, original-outcome relabel or tactical benefit is inferred. [Canonical acceptance and actual-source receipt](../../runs/ach-board-20261103/rescue-freshness/live-integration/README.md).
