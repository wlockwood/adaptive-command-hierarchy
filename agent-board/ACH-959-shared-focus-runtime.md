# ACH-959: shared current-focus runtime implementation

Implement the approved [ACH-954 policy](ACH-954-shared-focus-runtime.md) over committed ACH-953 transport, using the separately qualified pure selector. Root authorized main-source ownership after transport commit `ef4f336` and owns adapter preflight, metadata, integration and native qualification.

Owned source: `crates/ach-core/src/runtime.rs`, new `runtime_shared_fire_lifecycle.rs`, new `runtime_shared_fire_target_tests.rs`. The only additional selector edits remove its two temporary dead-code attributes. No scheduler/native/planner/station/pacer change is authorized here.

The public `SharedFireTarget::{Off, CurrentCombatFocus}` option defaults to omitted Off; enabled configuration requires non-Legacy platoon policy plus exactly Coordinated execution. Run focus selection on execution decisions after all movement rewrites. An existing positioning report owns its focus, including explicit None; otherwise query the stationary-capable pure selector. Validate scope on every step. Current ownership, individual range, engagement membership, approach holds and front-limited profile exclusions govern fire requests.

Track actual Scheduler output and receipts separately from suppressed proposals. Coalesce outstanding valid Clears, retry rejections, and order state transitions by proposal ID. Never revive forgotten Sets through old ACKs. Contact-loss cleanup relies on native prune; owned scope exits send standalone Clear with current authority and mission context. This is delivery authorization, not a native lease or crash-recovery mechanism.

Acceptance: behavioral RED, focused runtime/lifecycle tests, unchanged Off config/decision bytes and primary command values, full core tests, strict core Clippy, owned-source formatting, portable reconstruction. Root separately qualifies native action/movement/launch evidence. See [report](ACH-959-shared-focus-runtime-report.md).
