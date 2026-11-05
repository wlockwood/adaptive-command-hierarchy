# ACH-1116: Opening Operations coordinator

Implemented only new `crates/ach-minibar/src/opening/operations.rs` and pure tests in `crates/ach-minibar/tests/opening_operations.rs`. Root owns exports and the OpeningHost hook. No native calls, Cargo invocations or other source edits were performed by this task.

## Policy contract

`OpeningOperationsConfig` declares global authority, public enemy-start survey prior, finite deadline, explicit scout definitions, desired defense/raid values and seed. `OpeningOperations::new` validates those inputs and receives public construction capabilities. `update(team, snapshot)` runs after the team's observation step and before native command emission. The host must reauthorize any commands returned before an explicit handoff changed their ownership epochs.

Active own factories and source-capability metal extractors create persistent exact-asset Defend contexts; unfinished or nonexistent assets do not. At most one active Raid is created, using only current legal actor contacts. Identified factories rank before extractors, then other legal contacts with stable ID tie breaking. A faded or remembered contact cannot create a mission or prove a kill. Existing raids retain their target and identity when contact disappears.

Terminal managed objectives retire through the team's authoritative API. Failure reasons and membership reset behavior remain in its archives. New objective IDs advance monotonically and skip active/retired IDs. At most 32 contexts remain active, including contexts outside this coordinator. The coordinator never silently changes another parent's context or steals its members.

Policy settings match the existing disclosed ACH-1097 coordinated baseline: coordinated platoon/combat execution, execution cadence 15, initial squad size four, separated surround transit, supported station recovery, shortest terrain navigation and witnessed destruction evidence. Child budgets are zero and reinforcement production remains parent-owned. Defend priority is 100 and Raid priority 180. Desired source values and horizon are configuration inputs, not outcome-selected constants.

Objective circles are at most 350 units and shrink to fit global authority. Assembly searches public directions toward the declared survey prior, with a nominal 300-unit or larger displacement and up to 256-unit radius. It uses disclosed footprint half diagonals (16-unit build blocks) and known body radii to keep the entire assembly outside the base building. Smaller circles/different public directions are tried near boundaries. These are public geometric candidates; route qualification and native traffic establish actual accessibility separately.

## Explicit reconnaissance

Only a configured scout definition receives an evasive Reconnaissance job over the public survey region. An available reserve joins a managed Defend context through the normal epoch/reset pipeline. A scout already assigned to one of the coordinator's contexts receives the job in that same context, preserving all members, owners and epochs. Existing active objectives are never drained to obtain a scout.

The opening-only blocked-handoff guard previously qualified by ACH-1111 prevents scout detachment until native movement/fire reset acknowledgments arrive. This module does not bypass it. Dead/unassigned scout jobs are removed before revisions; empty member lists delegate actual membership retention to TeamRuntime, including its loss accounting. Repeated pending-handoff blockers are deduplicated.

Core parent revisions require an exact Raid target to remain in current legal contacts. When that contact has faded, the coordinator defers reconnaissance changes/cleanup rather than synthesizing a contact or treating the objective as dead. An owned Defend context supplies the normal blind-survey bootstrap.

## Verification

Four initial tests were written before implementation. Root observed the missing-module RED failure and authorized implementation. Six pure tests are now provided:

- Actual active own economic assets produce persistent defense; repeated updates do not duplicate/revise them.
- Hidden/remembered contacts create no Raid; current factory contacts outrank extractors, and lost contact retains its mission.
- A produced explicitly configured scout receives reconnaissance through reserve reset acknowledgments, then emits a legal scout-owner move at the frozen execution cadence. An ordinary fighting unit remains unmodified.
- Asset destruction retires the objective with `TargetLost` evidence, preserves the full opening horizon and uses a new ID for the next asset.
- An already assigned scout keeps its epoch, and dead scout jobs are reconciled while another squad member survives.
- Invalid policy values reject explicitly and 32 active contexts remain the bound.

Direct rustfmt passed on both owned Rust files. Root owns focused GREEN validation and all native Stage C qualification; those results are pending at handoff. No competitive or native effectiveness claim follows from these pure tests alone.
