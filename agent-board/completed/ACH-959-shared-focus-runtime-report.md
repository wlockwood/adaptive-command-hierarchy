# ACH-959: runtime shared-current-focus handoff

Status: **core implementation complete; source and debug-cache ownership returned to root**. Root owns adapter scenario validation, artifact disclosure, combined checks, release and native qualification. No native source, scheduler, movement policy, station allocator, plans, pacing, model or training changes were made by this task.

The implementation follows [ACH-954](ACH-954-shared-focus-runtime.md). The public config is `shared_fire_target: SharedFireTarget::{Off, CurrentCombatFocus}`, serialized as `off`/`current_combat_focus`. Omitted and explicit Off serialize identically. Enabled configurations reject Legacy and every execution mode except Coordinated.

## Runtime behavior

Aim requests are appended after the existing execution movement rewrites and positioner, before Scheduler drain. An actual positioning report determines focus even if its focus is None. The pure ACH-954 selector is used only when a report is absent, including stationary cohorts. Selection changes only on execution cadence. Every step validates the retained focus against current observation, region, error, target health, current mission, permissions, terminal/deadline state and existing engagement membership. It never chooses a replacement target on an intervening step.

Only currently owned, alive Combat members of Assault/Engage/Support cohorts receive Sets. The pure shooter filter retains individual conservative range/error checks and excludes approach-held or front-limited units and unknown profile facts. CombatPositioner travel holds do not themselves exclude shooters. Screen/Regroup and other non-engagement intents do not enter the cohort. A Hold mission can still use legal engagement focus.

The desired Set is submitted on every execution decision. Scheduler performs all duplicate suppression, including resending after an actually emitted Cancel and retaining suppression after a duplicate Cancel. The runtime does not add an independent delivered-target dedupe cache. Direct replacement uses Set(B), with no intermediate Clear or locomotion command.

On owned scope exit, cleanup runs immediately, even off execution cadence, with the current roster token, current nonterminal mission or terminal None, and standalone SetFireTarget(None). Terminal Clear uses the existing 30-tick delivery-validity convention; this is not a native target lease. Contact loss removes the managed possibility for that target without redundant Clear because native pruning already owns that case. Death/removal/lost membership similarly removes managed history without an old-authority command. A still-owned member whose epoch changed uses its fresh token for cleanup.

Opted-in execution decisions emit `shared_fire_selection`, including current focus and per-unit request/skip reasons. Each actual fire proposal emits `shared_fire_target` with Set/Clear, issued/suppressed status and legal own range plus current-contact distance/error evidence where applicable. No event or fire proposal is added by default Off.

## Actual delivery and asynchronous receipts

The private lifecycle module records Sets **only after Scheduler drain**. It keeps potentially applied Sets by unit and issued proposal ID, outstanding actual Fire proposals, and the latest accepted ID. A suppressed Set never becomes managed. A rejected initial Set removes only its own possibility and does not create a permanent cleanup obligation.

Accepted Set/Clear receipts remove superseded possibilities without inserting a Set back into state. Accepted Clear removes only Sets at or below its ID, so an older Clear ACK cannot forget a newer issued Set. An old Set ACK cannot revive state already cleared or pruned for contact/authority loss. Pending valid Clears coalesce cleanup; rejected Clears leave the possibility for retry. A pending Clear older than a later Set cannot coalesce the later Set's cleanup. Successful Clear ends repeated cleanup until a later actual Set.

This models receipts for actions already dispatched; a delayed old receipt is not a second native application. An already accepted newer Clear therefore does not trigger a redundant corrective Clear on an older Set ACK. If the Clear was rejected, cleanup retries. No crash recovery or control of transferred units is claimed.

## Verification

Initial failing behavior was captured in `runs/ach-959/red.log`: the approved opt-in fixture could not deserialize because the old config rejected `shared_fire_target`. After implementation the same fixture emits exactly two Sets for two individually in-range shooters while the third short-range unit gets none; Off config/decision bytes and enabled-vs-Off primary command values match.

Final checks:

- `cargo test -p ach-core --tests`: **376 passed**, zero failures, 35 test targets (`runs/ach-959/core-tests.log`). This includes the six separately owned pure-selector tests and **13 new runtime tests**.
- `cargo clippy -p ach-core --lib --tests -- -D warnings`: passed (`runs/ach-959/clippy.log`).
- Edition-2024 rustfmt check on owned runtime/lifecycle/test sources and `git diff --check` for runtime: passed.
- Portable patch reconstruction from committed transport runtime plus the frozen ACH-954 selector: explicit root-relative apply/check, normalized source equality and reverse-check passed.

Runtime checks cover Off decision/config identity and primary command equality, per-unit range, unsupported config rejection, stationary fallback/Hold, actual-report None and replacement precedence, current-token cleanup versus lost membership, immediate contact loss/reacquisition, dead current targets/shooters, front-limited exclusion, terminal/permission exit, actual/suppressed Cancel, rejected initial Sets and suppressed-proposal nontracking, A-to-B-to-Clear, pending Clear/new Set/another exit, accepted/rejected/reordered feedback and late ACK nonrevival. The separate helper tests exercise approach holds, legal observations, error/region/permission limits and cohort focus selection.

Core checks used shared `runs/ach-809/target` with test/dev debug info disabled and incremental compilation disabled. No adapter/workspace/native/release build was run by this task. Root's native movement and launch probes remain necessary; accepting a preference does not prove launch, coordinated damage or casualty improvement.

## Source and portable artifact

The candidate modifies:

- `crates/ach-core/src/runtime.rs`: config/guards, cadence selection, every-step lifecycle integration and opt-in evidence. SHA256 `8ed2c4f8577b3ded9dbce74952f9c736cb1a667cc850bf6a4a6dc3488f9b47d0`.
- New `crates/ach-core/src/runtime_shared_fire_lifecycle.rs`: actual-issued/receipt bookkeeping. SHA256 `ffd3145448161151c42f3df8ce1ddd1cdce8f0ccc09a76590ca0a58365ca46e8`.
- New `crates/ach-core/src/runtime_shared_fire_target_tests.rs`: 13 runtime checks. SHA256 `a0f2cf293d5e041cee9a5ede0eac71b0d18fd60a56cb5d72eebd468839c249cf`.
- `crates/ach-core/src/shared_fire_target.rs`: only the two authorized temporary dead-code attributes removed; exact helper logic preserved. SHA256 `83cd6a74057072babba83710a3d71a0946d9e1d7697d1fe0c57fec039b59cf5c`.

Portable incremental patch: `runs/ach-959/shared-fire-runtime.patch`, SHA256 **`ef660a7339bb3a9fe8f3bd224b03103c076dd2f1f1c680bce38fda421b232c64`**. Baseline is transport `ef4f336` plus frozen ACH-954 pure selector; it does not contain the root-owned pure-module declaration, adapter preflight or metadata changes. Before bytes, file hashes and reconstruction receipt are in `runs/ach-959/before` and `runs/ach-959/candidate-source.json`. Source/cache ownership is returned; subsequent source changes require a new reviewed receipt.
