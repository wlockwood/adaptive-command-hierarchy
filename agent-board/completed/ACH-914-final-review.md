# ACH-914 final merged source review

No material correctness blocker found in the reviewed changes. Read-only review of v3 production transit against `runs/ach-895/ach-source.zip`, and actor archiving against commit `7727020aa1c07f97a66e9f5b6b8d335d0cd97df2`. No tests, builds, native episodes, training mutations, or source edits were performed by this review.

## Transit v3

- Focus and threat information still comes from current legal contacts and identity-backed catalog profiles. Motion uses own observed heading/realized velocity plus catalog movement facts; no enemy private state or future native result enters decisions.
- Transit remains opt-in, focused, nonterminal, nonsuperior Raid behavior. Existing reposition/formation, deadline, engagement, pacing hold, region, movement, forward and exclusion guards remain. Rewritten proposals retain owner, epoch, mission and expiry; scheduler roster authorization, mission matching and strict expiry checks still apply before emission.
- Protected moving reservations retain their outgoing station Move; actual stopped/cancelled reservations are distinct. Firing holds require a live mission proposal, useful in-range mobile combat capability without a front-limited weapon, known motion, a progressing passing peer, and a safe complete braking curve. No timer bypasses fresh revalidation. Missing moving-peer kinematics fails closed.
- Reaction prediction covers the original 1.25-second horizon plus the configured execution interval passed from the actual execution branch. Unsupported intervals above 1.25 seconds reject instead of clamping. The ordinary forecast refactor preserves its former arithmetic and fixed sampling horizon.
- Holds become actual `CancelOrders`, mapped to native `CancelTarget::Orders`; automatic firing is not disabled. Identical commands are suppressed by the existing scheduler, while a changed Move can release a hold. Native Cancel removes orders rather than resetting weapon reload state. Fresh hold computation does not latch a station as stopped. Mission/focus/lifecycle caches and parent controller authority remain intact.
- Unarmed factory focus alone cannot authorize broad detours: the additional permission requires a physically forecast crossing with a useful firing ally. Candidate and extended bearings stop at their closest station projection and still pass original legality checks. This bounds commanded station progress; it does not prove every collision-affected native frame advances.
- Off does not enter new transit physical prediction, yield selection, station projection or factory-peer logic. The existing ACH-905 ordinary and hard Off closure records exact summary, final-state hash and configuration fingerprint parity; this review did not rerun them.

## Actor archive

- Default interval zero is omitted from serialized configuration and bypasses archive creation/reconciliation/report additions. The patch adds no sampler, optimizer or selection changes and consumes no training RNG. Enabled output intentionally incurs serialization and I/O overhead.
- Snapshots use the current raw actor after committed updates, not `best_actor`. Iteration zero, interval boundaries and final nonmultiple updates are covered. Metadata binds policy bytes, iteration/reason, input fingerprint, complete input manifest and build identity.
- The previously reported self-roundtrip defect is closed: latest committed archive bytes are compared directly with `checkpoint.actor.to_json()` at `gradient_training.rs:888`, independently of parsing/model validation and metadata SHA validation. A different valid policy plus recomputed metadata hash cannot satisfy that check.
- Resume validates existing complete pairs before training. Only a missing/incomplete current committed boundary can be repaired from the checkpoint; existing conflicting files fail without replacement, and missing earlier required boundaries fail. Earlier nonmultiple final snapshots remain valid through continuation. History reconciliation precedes archive validation, so the guarantee is rejection before checkpoint/training mutation, not a universal no-write transaction over history.
- Archive model and metadata writes are individually atomic, with reconciliation handling an interrupted latest pair; the two-file pair is not one filesystem transaction. Checkpoint is saved before snapshot/report advancement, making the supported latest-pair repair coherent.
- Report count/latest/schema/interval are bounded, checked against actual files on resume, and tolerate exactly one unreported current snapshot after interruption. Expected boundaries are built once outside the validation loops, closing the identified quadratic expected-set reconstruction. Routine per-iteration reporting does not rescan the archive directory.
- Inspected the six archive tests, including omitted/zero behavior, enabled/disabled actor/critic/optimizer/RNG/history parity, interval/final coverage, split resume, wrong valid latest actor rejection and partial latest repair. Parent-provided receipt records 562 workspace passes, one existing ignored test, and passing format/strict Clippy/release build; these were not rerun here.

## Provenance and limits

All **141** current files in `runs/ach-912/source-receipt.json` independently rehashed equal to the qualified receipt. Receipt SHA256: `c3b9d15ffa6e6941f1387d683e9f9ae7b770a1a65a22f7c0d0867828f0260e0a`. Qualified source archive SHA256: `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`.

| Reviewed file | Current SHA256 |
| --- | --- |
| `crates/ach-core/src/combat_positioning.rs` | `a91c95fa35cd2a007d202f4a194ed6e1ed15c1a76d48410c0361d93bacbe8564` |
| `crates/ach-core/src/travel_separation.rs` | `ce4b22bb31f6e62e956afbdcd62f390b945e40133c323ce9964163907cab9cd4` |
| `crates/ach-core/src/ground_forecast.rs` | `91a0f2c1a8ebeddbe826fb68c66ad58ca6fe53816634eb5484c14b7429f64342` |
| `crates/ach-core/src/runtime.rs` | `142e712052371576475cceaf155c23ffad7bd67c246d4721f9a0981faa166d96` |
| `crates/ach-train/src/gradient_training.rs` | `258b9e9e64fab200561aba9daaff8c223a93fd9a9d16e51a648c1ae0ced2e0e3` |
| `crates/ach-train/tests/actor_archive.rs` | `cbb58782b12e4873f3409fb0a22793752e5cd8087a2ab4065ae9418535061b26` |

Receipt-qualified train executable: `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`; runner: `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa` (receipt identities, not newly executed).

This source review does not widen ACH-905's measured qualification: local forecasts omit routing, terrain and collision impulses; early ringed close pairs and some within-model time regressions remain visible. It establishes neither universal spacing nor uniform tactical improvement, and performs no promotion.
