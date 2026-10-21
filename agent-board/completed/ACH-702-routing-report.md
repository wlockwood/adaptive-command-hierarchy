# ACH-702 explicit navigation intent and redirect diagnostics

`AssaultNavigator` now accepts an explicit `ExecutionIntent`. Only `Assault` can invoke its authorized RAID detour geometry; `Regroup`, `Withdraw`, `Hold`, and `Support` preserve their input proposals. The existing `redirect` API remains source-compatible and delegates with `Assault` intent.

`redirect_reported` returns a structured record for each changed proposal: proposal and unit IDs, intent, threat ID and weapon range, original and actual destinations, and `avoid_enemy_weapon_range` reason. Proposal metadata and combat targeting fields remain intact. The detour still uses the existing LOS/profile/capability and map/region bounds; this change does not establish retreat safety or improve the underlying route geometry.

Added integration coverage for regroup/withdraw pass-through on an otherwise eligible RAID, and for an Assault detour with exact report fields, preserved proposal metadata, and legal bounded destination.

**Validation:** `cargo test -p ach-core --test navigation_intent --test assault_navigation --locked` passed: 7 tests, 0 failures. `git diff --check` passed for the owned navigation files. No native engine run was performed.
