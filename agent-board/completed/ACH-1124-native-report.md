# ACH-1124 native builder utility source audit

Status: PATCH PREPARED; not applied or compiled by helper. No Cargo, native execution, evidence call, sibling edits or frozen-input changes. Root owns integration and qualification.

`patches/minibar-builder-utility.patch`: 9,088 bytes; SHA256 `5aeb5575cf3cb53724d0c886594af07e8beee80e3bf3e70a8dc82b4e082489a0`. All 105 context/removal lines checked against exact current native source without applying. Patch modifies only native src/world.rs, src/strategy.rs, src/economy.rs and preserves action/event variant ordering and rejection numbers.

## Confirmed repair correction and API

Current BAR repair is **zero metal and zero energy**, rather than energy-only. gamedata/modrules.lua:34 sets repair.energyCostFactor=0. Recoil rts/Sim/Misc/ModInfo.cpp:85 initializes repair factors to0; :294 reads only the energy override, preserving metal0. rts/Sim/Units/Unit.cpp:2052 computes min(work/buildTime,missingHealthFraction), then construction cost * fraction * repairCostFactor. Native world.rs:5024 instead charged full proportional metal AND energy.

Patch adds `WorldConfig.repair_cost_factor: Resources`, default `Resources::new(1.0,1.0)` to preserve legacy behavior. Opening runner must explicitly set `Resources::ZERO` for current BAR. Demand multiplies each cost by its respective nonnegative factor. Prepared native unit test `source_bar_zero_cost_repair_restores_health_without_resources` begins with zero bank/income, requests real repair, checks actual HP50→100, health_repaired50, zero spent/stored M/E and unchanged generic default1/1. This test is code only; root must register/execute it. Native still uses build_speed rather than distinct repairSpeed/maxRepairSpeed; simultaneous repair requests can overreport health_repaired due to independent missing-health budgets. Those are remaining fidelity limits, not qualified fixes.

## Legal feature metadata

BAR modrules.lua:89 featureVisibility=3 makes all features globally visible. Native world.rs:2118 already emits exact feature observations and :5235 regards features as observed. No new oracle is needed. Previously ObservedEntity disclosed position/definition/health but no runtime reclaim values.

Patch adds `ObservedEntity.reclaim_resources:Option<Resources>` and `reclaim_time:Option<f64>` with serde(default,skip_serializing_if=None). Resources receives serde derives. Only exact Feature observation paths populate them; nonfeatures/radar/sonar remain None. Resources are the actual native terminal payout (current native reclaim pays all at completion); time is **remaining work** = total reclaim_time*(1-progress), to divide by builder build_speed, not wall-clock seconds by itself. Existing serialized nonfeature records remain unchanged. Native strategy fixture literals updated; ACH/external Rust literals need two None fields. No authoritative host World metadata lookup is required for actor decisions.

## Order/routing integration constraints

- Assist executes `World::assist` (world.rs:1327), routes through route_task and inserts builder_task. Strategy validates friendly observed target. Accepting an Assist action does not prove the target maps to an unfinished project; parent should require matching owned live frame/project evidence.
- Repair/Reclaim execution only inserts repair_orders/reclaim_orders (world.rs:2710/:2733); no automatic route. Their advancement requires target within build range. Reclaim supports feature rewards, not a faithful general live-unit reclaim implementation.
- Assist/Repair/Reclaim ignore OrderMode and do not clear competing builder/utility/movement orders. A Move cannot advance while builder_tasks contains the unit; utilities can coexist and contribute in the same physical step. Adapter must explicitly CancelTarget::Orders before replacing work, obtain a legal known-only approach route/Move to range for repair/reclaim, then issue utility. For moving repair targets, re-evaluate range/route from observations.
- CancelTarget::Orders removes movement_orders/goals/epochs, attack/fire orders, repair_orders, reclaim_orders and builder_tasks (world.rs:2740). It does not cancel the physical project: project ownership/lifecycle stays separate.
- Repair orders are not removed when target reaches full health or disappears; reclaim missing-target orders likewise persist. record_idle_time treats either map membership as busy even without useful work. Adapter needs observation-driven terminal/invalid/timeout cancellation to avoid fake useful activity; source audit does not qualify current native idle metric for utility efficiency.
- Area reclaim selects first entity-ID feature inside public area, not nearest/useful value. All features are globally legal under current policy, but selection/routing must stay actor-owned and deterministic.

Suggested focused root checks: 0/0 no-bank real HP repair; legacy1/1 spend unchanged; out-of-range Repair/Reclaim produce no work until legal movement; CancelOrders prevents old build/repair/reclaim simultaneous work; known feature metadata equals later physical terminal reward and remaining work; nonfeature/radar metadata absent and old JSON deserializes; completed/missing target orders canceled so controller usefulness/idle accounting is honest. Do not claim full Spring/Recoil build queue/repair/reclaim parity from this patch.

## Source receipts

Native baseline SHA256:

- src/world.rs f9e0d8a8464d216712b7827985d26aa2e7302f6a354bcd0a454a186ee7138f38
- src/strategy.rs 461fa83feb3009ba8cdf56bd6a18c996c006374373fff1942a97efb7a163b10a
- src/economy.rs f6a1430824ea726b2829f2577fcb8d6f4558d4640037ba67000a8928e6617c24

Primary source SHA256:

- BAR gamedata/modrules.lua 08f0ddeb21fcee8483ef98d4190053c43ebd5dc39a844ed6d8e83b45ec8da9b1
- Recoil rts/Sim/Misc/ModInfo.cpp 66f042fabcfb10651690150be44838e3d0039121ae3fc744d46e5c9086cb602e
- Recoil rts/Sim/Units/Unit.cpp 4e86c97e3cf71f2248846a307d62cc89ce5b626f4835df239aedea5d86cb37e2
- Recoil rts/Sim/Units/UnitTypes/Builder.cpp 6d99429ce12f56c0c7e934c0d821d78fa73c5e8ee3e3334b58fbee71330ebf39
