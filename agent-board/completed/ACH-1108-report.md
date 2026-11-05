# ACH-1108: Pure construction lifecycle

Implemented independent Stage A construction contracts and job evidence in:

- `crates/ach-core/src/opening.rs`
- `crates/ach-core/tests/opening_construction.rs`

Root owns module registration, command contracts and command consumers. No existing source files, sibling files, native worlds or Cargo invocations were touched by this task.

## Contract

`ConstructionId` is a transparent serialized integer. `BuildFacing` has snake-case wire names. `ConstructionEvent` carries job/tick identity, with the agreed event variants. `ConstructionState` distinguishes command acceptance, project creation, placement, progress, completion, cancellation, rejection, loss and unresolved evidence. `ConstructionJob` exposes read-only identity, deadline, state, project/frame, cumulative spending/progress and activation/production getters.

All validation precedes mutation. Events must preserve job/project/frame identity, nondecreasing ticks and progress, and separate nondecreasing finite metal/energy spending. Exact duplicate evidence is idempotent even after newer evidence arrives. The tick-indexed duplicate history avoids scanning the entire lifetime for each event.

Expiry records unresolved state without fabricating cancellation, releasing spend or issuing a retry. A genuine late project receipt can reconcile the same dispatched job. Completion permits subsequent activation/income; activation alone does not imply productivity. Positive actual production sets a historical productivity flag. Completed assets can later become lost, retaining that history and sunk spending. Canceled/lost/rejected jobs reject new lifecycle evidence; exact recorded duplicates remain harmless.

`Lost` represents terminal project/asset loss, not mere builder detachment. A native bridge must retain the project when a dead builder leaves a valuable frame. Known project identities cannot be replaced by `None` on loss.

## Verification

- Tests were written first. Root observed the expected focused-test compile failure for missing `opening.rs`, then authorized implementation.
- Nine pure public-API regression tests cover missing execution receipts/deadlines, late identity reconciliation, cumulative spend, old duplicate evidence, atomic rejection, numeric/order/identity regressions, cancellation before placement, loss before receipt, terminal guards, completion/activation/income separation, asset loss and facing serialization.
- Direct `rustfmt --edition 2021` completed successfully on the two owned Rust files.
- Focused Cargo validation is reserved for root; result pending at this handoff. No native qualification calls were used.

## Integration considerations

Drain/sort buffered physical-tick evidence before applying deadline expiry. New nonduplicate evidence older than the last accepted tick is rejected by contract. Unknown receipts remain unresolved and cannot authorize a duplicate command. Lifecycle IDs do not implement controller ownership or builder leases; those remain responsibilities of the authoritative bridge/Quartermaster.
