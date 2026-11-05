# ACH-1040: Cohesive withdrawal with an escort and screen

Status: ACTIVE. Owner: GPT-6.1 Sol Medium `/root/orderly_withdrawal` (2026-10-23). User explicitly requested agents for unclaimed tasks. Own new `brains/orderly_withdrawal.rs`, dedicated tests, report and bounded `runs/ach-1040` analysis. Root owns module registration, shared config/runtime integration and Cargo/native verification. Preserve Claude's edits and the separate ACH-1039 module; existing withdrawal navigator remains root-owned for integration.

The existing Withdraw order sends members toward a rally, with per-unit threat detours and post-Reach escape handling. `WithdrawalNavigator` does not coordinate escorts or pace a column. A completed arrival with zero deaths can still expose artillery unnecessarily. In the reviewed recording all five survive, but artillery drops to 362.49/620 HP while fast units leave it behind.

Implement an opt-in orderly withdrawal executor under the existing parent mission/authority. Assign an explicit protected group, durable escort/rearguard and fast screen from legal own capabilities. In the reviewed composition the Warrior covers the artillery while fast units screen those two; place the Rocketeer where it can contribute without abandoning the protected group. Keep separate, spaced stations and a bounded formation envelope while progressing toward the authorized rally. Pace/release the screen relative to the protected group and useful support range, not every unit's own maximum speed. Retain real native movement and firing gates, route safety, casualty-stable assignments and post-arrival spacing.

Avoid a permanent slowest-unit tether. Use legal observed combat power, remaining health, range, speed/escape feasibility, mission urgency, resource value and uncertainty to report when continued escort is untenable. Metal and energy remain separate unless an explicit valuation is declared. Unknown radar force is uncertain, not zero. Do not implement sacrifice decisions from a simple headcount or HP ratio. Do not silently abandon a named protected unit or override the parent order: escalation/emergency-release rules and their authority must be explicit and logged. Preserve faster survivors when the authorized emergency mode makes rescue infeasible.

Test viable escort, imminent overrun, disabled/immobile protected unit, contact loss, mixed speeds, casualties, narrow routes, spacing, expiry and completion. Compare orderly and existing execution under identical orders in the old exposed case as a mechanism/control check; this does not endorse that case's retreat decision. Qualification cases come from [ACH-1041](ACH-1041-withdrawal-purpose.md), including both useful group escape and only-fast-units-can-escape situations. Report arrival, survivors and separate resource losses, protected-unit health, separation/exposure and actual fire participation; launches are not hit/victim attribution.

Preserve old inputs/objectives and default executor. No reward changes, E3 access, promotion or extended training in this task. Deliver compact paired results and a small review replay.

## Tracking summary (2026-10-24)

Status: INTEGRATED / DEFAULT OFF. Owner: GPT-6.1 Sol Medium /root/orderly_withdrawal + root.

[Orderly withdrawal](ACH-1040-report.md); explicit roles and final formation, native improvements and regressions; resource-risk release policy remains open.
