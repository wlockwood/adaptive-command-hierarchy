# ACH-1032: Integrate the existing evasive scout controller

Status: IMPLEMENTED / DEFAULT OFF. Owner: Codex scout helper; root owns Cargo and native qualification.

The guarded search is testing retained competence separately. The native diagnosis also identified early loss of short-range observers as an execution bottleneck. Claude's completed ACH-1011 implementation remains an isolated patch. Port that existing opt-in controller to current source, keeping the default off, explicit parent-issued reconnaissance/chaff jobs, named-spawn binding, mission/epoch authority and scheduler enforcement.

Use the current actor's effective `own_sight_ranges` for scout sight. Do not add the patch's duplicate static `CombatProfile.sight_range`. Preserve its independent ballistic flight-time fact, but verify its derivation against the current native catalog. Retain the jitter-off experimental control; previous evidence does not establish a benefit from jitter. No role, cost or unit-ID heuristic may designate scouts or expendable chaff. Missing sensor facts stay unknown. No terrain knowledge may be invented.

Helper owns only the scouting port in ach-core, ach-minibar observation/runner, ach-runner disclosure and focused existing/new scouting tests. Preserve current v2, witness, recovery and source-data changes. No Cargo, native episodes, trainer changes, production defaults or E3 access. Root reviews and runs focused/full verification before any native comparison.

Qualification will separately bind a small matched native comparison before execution, including ordinary no-job parity, a current difficult Raid and a retained historical Raid. Measure survival together with goal/casualty retention, legal contact freshness and command burden. Earlier ACH-1011 runs use older source/catalog conditions and do not qualify the current port. No automatic broad rollout or promotion.

## Checkpoint result

The port uses effective own sight, keeps detached scouts out of formation/planner geometry, and preserves their legal contribution to the v2 neural observer features. Review fixed cancellation on Hold, sensor-loss invalidation of observation legs, stale waypoint state across ownership/mission changes, and first-Hold cancellation of an inherited squad move. Tests cover explicit named jobs, epoch-authorized cancellation, stopped motion, missing/zero sensors, emergency escape and sensor-driven neural choices. The cancellation fixture explicitly runs execution every tick; ordinary production cadence remains three ticks.

All 744 workspace Rust tests pass (one ignored), strict Clippy and formatting pass. The new frozen runtime is ACH `048df901e0af2dcd` / MiniBAR `c66ab00f98ca2d39`. All 80 legacy/migrated historical comparisons and all 68 retained-candidate comparisons reproduce prior summaries, final state hashes and objective clocks exactly with the option off.

The declared nine-cell compact screen uses the retained model on Even, Low-sight and historical Ringed with ordinary behavior, jittering recon and fixed-orbit recon. All native processes/transport checks pass with zero rejected orders, but the behavior is not qualified: jitter loses Even's previously successful Raid, and Ringed adds casualties under jitter or fails under fixed orbit. Fixed orbit improves Even's completion from tick 1632 to 1448, and reduces Low-sight's losses from three to two without solving it. These mixed results do not support broad use or a jitter benefit. Compact outcomes do not establish individual scout survival or LOS freshness; no extra full captures were taken for this screen. See [summary](../../design-docs/experiments/ach-1019/scout-screen-summary.json).

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / DEFAULT OFF. Owner: Codex scout helper.

[Integrate evasive scouting](ACH-1032-integrate-evasive-scouting.md); port Claude's opt-in explicit-job controller using effective own sight, root qualifies.
