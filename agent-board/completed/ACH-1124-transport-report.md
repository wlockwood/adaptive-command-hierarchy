# ACH-1124 builder utility command transport

Status: implementation delivered after root independently observed RED for missing BuilderWorkKind/CoreCommand variants. Root owns focused Cargo and native verification. This worker ran no Cargo/native command and changed no runner/host or sibling source.

Owned production changes: `ach-core/src/contracts.rs`, `ach-core/src/roster.rs`, and `ach-minibar/src/commands.rs`. New tests: `ach-core/tests/builder_work.rs` and `ach-minibar/tests/builder_work_transport.rs`. No unrelated source files were changed.

The exact core API is `BuilderWorkKind::{Assist { target: UnitId }, Repair { target: UnitId }, Reclaim { target: UnitId }}` and `CoreCommand::BuilderWork { builder: UnitId, work: BuilderWorkKind }`. `command.unit()` returns the builder. The work enum serializes as a tagged snake-case enum and rejects unknown fields. Roster authorization requires ControllerId 3, actual Builder role and current ownership token/epoch, matching Build authority. Existing project cancellation authority is unchanged.

`PendingActions::set_builder_work_capabilities(BTreeMap<UnitId, minibar::strategy::ActionCapabilities>)` replaces the currently trusted owned capability set. It defaults empty. ActorSnapshot does not expose native `can_assist`; the host must derive these facts only from source catalog/owned active units, without private target queries or a learned-schema change. A missing builder entry, disabled requested capability or missing native cancellation capability refuses transport before any action is emitted.

`PendingActions::set_legal_reclaim_targets(BTreeSet<UnitId>)` replaces currently disclosed reclaim IDs and defaults empty. The set can carry legally observed wreck identities even though ActorSnapshot has no separate wreck DTO. The host owns freshness and disclosure; the transport never probes a World for a private target. Replacing either set revokes previous entries.

All work requires an owned active living Builder and Quartermaster owner. Assist targets must be own inactive living entities; actual native project availability remains authoritative. Repair targets must be own active living damaged nonself entities. Reclaim targets must be in the explicit disclosed set and cannot be the builder itself. Transport uses one generic unavailable error rather than leaking target existence/type through private lookups.

After complete validation, transport emits native `CancelTarget::Orders` for the builder followed by the exact native Assist/Repair/Reclaim action in Replace mode. Both native sequences belong to the same proposal, so existing aggregate acknowledgment machinery waits for both and retains any rejection. It never issues FactoryCurrent cancellation or changes factory queues. Host builder leases must prevent utility work from silently detaching an active construction job. Repair/Reclaim movement remains root's host responsibility; these utility actions do not acquire a route here.

Focused tests cover all three kinds' core ownership/role/epoch and serde contracts, exact Cancel-before-work translation, default-empty/replaced reclaim disclosure, missing/disabled native capability, wrong owner, inactive/nonbuilder source, foreign/missing/wrong-lifecycle/self/healthy targets, and zero emission on refusal. The adapter tests use StrategyController solely to obtain a transport emitter; they construct or step no World and consume no native qualification calls.

Verification here: tests and modified source formatted with Rust 2024 rustfmt. Root's compiler/test receipt remains necessary before claiming GREEN. The frozen core enum and setter signatures were sent to the independent builder-policy reviewer for host integration.

## Replay utility and temporal visibility

Root additionally delegated only `viewer/opening.js` and its Node tests. The selected-time panel now derives the latest recorded utility assignment per builder from final artifact history, filters records to the selected tick, and applies the existing own-side/referee perspective gate. It works between sparse economy samples or without a sample. Rows distinguish travel assigned, work assigned and no utility assignment, show target kind/ID, destination and recorded reason, and identify assignment evidence rather than claiming productive progress. All recorded strings use safe DOM text.

Final temporal integrals and measured commander travel are projected only at the opening horizon, alongside final builder productive/travel/unassigned/nonproductive time, repaired health and reclaimed resources when recorded. Resource integrals are labeled metal-/energy-seconds and mobile combat proxies DPS-/HP-seconds; none are shown as selected-tick totals or a scalar score. Older records display unavailable metrics honestly. No native feature rendering was added.

Verification: the original 12 opening-panel tests passed while four new regressions independently failed before implementation; after the change all **16 opening Node tests pass**. New checks cover latest-per-builder selection, future/enemy exclusion, same-tick replacement, missing/sparse samples, safe recorded text, assigned travel/work/release state, and strictly horizon-only temporal/actual-travel fields. No Cargo or native call was used. Browser appearance remains root's visual validation responsibility.
