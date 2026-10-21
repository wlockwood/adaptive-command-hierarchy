# ACH-953: independent typed fire-target transport

Status: **source implementation and bounded review correction complete in isolation; source/cache ownership returned to root for freeze**. No main/native source edit, release build, broad campaign, policy/config/default change or model promotion. Frozen ACH-949 supplies the native capability through a read-only junction.

## Implemented contract

Added `CoreCommand::SetFireTarget { unit, target: Option<UnitId> }`. Existing proposal owner, epoch, mission and validity fields remain unchanged. Some requires a current contact at the translator boundary; None independently clears the preference. Both produce exactly one native SetFireTarget action and one ordinary proposal receipt. Immediate stale-contact and native invalid/unobserved-target failures retain `target_unavailable` redaction.

Old CombatIntent behavior is unchanged: target-bearing non-pursuing commands reject in the adapter; pursuit rejects at Scheduler. No Attack translation was repurposed and no Move/Cancel is synthesized for fire transport. UnitExecutor and existing policies produce no new fire command. Future policy must choose authority/target scope and append authorized fire proposals after actual movement using increasing IDs.

Scheduler caches are privately keyed by `(UnitId, Primary|FireTarget)`. Every old command stays Primary. Fire ACK/rejection cannot overwrite the movement cache. Primary retains its qualified acknowledged-or-any-inflight equivalence rule. FireTarget suppression compares **only the latest noninvalidated delivery by ProposalId** among its acknowledged cache and same-unit inflight entries, so SetA/Clear/SetA emits all three transitions.

`invalidate_fire_targets(snapshot, roster)` runs before feedback on every legal `HierarchyBot::step` and `observe_final`, including off-execution-cadence ticks. Source removal/death/deactivation, lost owner/epoch or mission authority, expiry and lost current target invalidate only fire delivery. Mission-context changes invalidate mismatched fire deliveries. Invalidated inflight entries remain for real receipt accounting; tombstones prevent late Set/Clear ACKs from reviving stale delivery or removing newer cache. An older fire ACK cannot overwrite a newer acknowledged delivery.

An actually emitted Primary Cancel, including an empty CombatIntent that translates to native Cancel/Orders, invalidates that unit's fire delivery before the later Set is checked. Native Cancel clears preference, so the same Set must resend. A suppressed duplicate Cancel does not invalidate and does not cause fire reissue. Move preserves the fire cache. Primary command validation, duplicate semantics, ordering and outputs remain unchanged.

## RED/GREEN and review correction

- `red-scheduler.log`: the five initial behavioral regressions fail before channel/invalidation implementation: independent caches, loss/reacquisition with old inflight delivery, actual Cancel plus same Set, late Clear and snapshot invalidation.
- `red-transport.log`: three initial native transport tests fail before implementation: standalone Set, Move/Cancel then Set and route-plus-preference feedback. The GREEN harness uses the real strategy emitter/controller and native World.
- Root review then found that an older SetA could still suppress a new SetA after an intervening inflight Clear. `red-transition.log` records two failing regressions. `green-transition.log` verifies the latest-delivery correction across acknowledged and entirely inflight SetA/Clear/SetA, one/separate drains, accepted/rejected middle receipts in reverse ACK order, and a rejected newest Set followed by an accepted Clear and older Set receipt. Primary duplicate behavior and existing invalidation/Cancel tests stay green.

The superseded first patch and receipt are preserved as `runs/ach-953/fire-target-transport-before-transition-fix.patch` and `candidate-source-before-transition-fix.json`. Their97d8... patch hash is not the final candidate.

## Final verification

| Check | Result | Evidence under `runs/ach-953` |
|---|---:|---|
| All core library/public tests |357 passed,35 targets |`core-tests.log` |
| Focused adapter/native controls |46 passed,9 targets |`adapter-tests.log` |
| Existing runner identity/default tests |3 passed |`identity-tests.log` |
| Strict core+adapter library/test Clippy |passed |`clippy.log` |
| All seven Rust files, edition2024 rustfmt |passed |direct check |
| Portable reconstruction and whitespace-error reverse check |passed |`candidate-source.json` |

**406 total passing tests**, including15 new checks: nine public scheduler tests, one private runtime test and five public transport tests. Full core and focused adapter checks and Clippy were rerun after the transition correction. Runner identity tests passed before that fire-only correction; runner/config source remains unchanged.

New core tests cover acknowledged/inflight channel independence, ProposalId ordering, latest-transition suppression, late accepted/rejected receipts, standalone Clear, actual versus suppressed Cancel, current/Ghost/Remembered, health/activity/removal, expiry, epoch/mission authority and revision, old Move bytes and unchanged six-field proposal schema. The private runtime test establishes a fire delivery, loses contact at tick1 with late ACK, reacquires at tick2 and verifies resend; final observation at tick3 also invalidates before ACK.

Native transport tests establish that a standalone Set selects and damages the farther feasible factory, increments actual shot count and leaves the nearer factory untouched. Clear restores nearest fallback without moving the shooter. Move/Cancel then Set emits in exact order with one receipt per proposal. A genuine Move to230 followed by an out-of-range preference remains at the completed destination after240 native ticks, with empty route, retained preference and no Attack order. Ghost/Remembered rejects before emission; destruction between snapshot capture and native validation yields the same redacted failure exactly once. Standalone Clear remains valid and old target-bearing non-pursuing CombatIntent still rejects.

Focused adapter targets: library, adapter, command_semantics, fire_target_transport, own_kinematics, replay, synchronized_execution, platoon_boundaries and witnessed_destruction. Old authority, production, movement, pursuit, formation, v3, lifecycle and evidence controls pass. This is not a claim that every adapter test or a new campaign matrix ran. Source/native capability tests do not prove better target allocation or fewer casualties.

Builds used dev/test debug info0, `CARGO_INCREMENTAL=0` and `runs/ach-809/target`; source mtimes were refreshed before cache reuse. The root release cache was not used.

## Portable handoff

Worktree base: `1250dd0a1387c3ccbc41e71bd3ba6095dd0a91f2`. All141 source files compared equal after newline normalization before exact restoration from ACH-912 archive SHA256 `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`. `baseline-source.json` records restoration and source hashes. All unowned baseline bytes remain exact.

Final patch: `runs/ach-953/fire-target-transport.patch`, SHA256 **`949d56aa9d07c3fddb3a845ddfbecbe4291aab0beff9b1fc4f36b2345adc284a`**. Before/after hashes: `candidate-source.json`. Explicit root-relative `git apply --directory` reconstructs all seven normalized contents in `runs/ach-953/patch-check-transition-fix`; whitespace-error reverse check passes.

Owned paths relative to `runs/ach-953/wt`:

- `crates/ach-core/src/contracts.rs`
- `crates/ach-core/src/scheduler.rs`
- `crates/ach-core/src/runtime.rs`
- `crates/ach-core/src/runtime_fire_target_tests.rs` (**new**)
- `crates/ach-core/tests/fire_target_scheduler.rs` (**new**)
- `crates/ach-minibar/src/commands.rs`
- `crates/ach-minibar/tests/fire_target_transport.rs` (**new**)

Freeze therefore needs144 files rather than141. Final scheduler SHA256 is `1babd2bd32c62f753255b23d33c1fd66b535e397b1aa69c105f0125b8da78189`; scheduler-test SHA256 is `04fec7ed611b515796a04fa77ce92b123ed51c46a8031a0a364287161d89327f`. All other candidate source hashes are unchanged from the first handoff.

`runs/ach-953/minibar` links read-only to frozen `runs/ach-949/minibar`. Native strategy/world and engine hashes were rechecked against ACH-949; no native source or dependency manifest changed. No Git commit/integration was performed.

## Boundary retained for future policy

Cache invalidation tracks delivery knowledge and emits no native Clear. It does not synthesize a command under stale controller authority or invent a timeout/crash lease. Native ACH-949 clears on current-contact/death/team loss; future policy must clear/reissue for its own controller/mission lifecycle. Inflight receipts remain until actual feedback arrives.

Scheduler authority does not independently establish visibility of a newly submitted Some; translator/native validation supplies that boundary. Native soft fallback covers existing range/category acquisition; mount/reload/resources/obstruction may still prevent fire without choosing another target. No shared-focus policy, runtime mode or default identity change is included. Root owns release/default parity, review and any later integration or policy experiment.
