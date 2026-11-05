# ACH-916: ACH-913 stationary-turn candidate review

## Scope and provenance

Read-only source review of `runs/ach-913/turn-checked.patch`, `runs/ach-913/candidate-source.json`, and the isolated `runs/ach-913/wt` tree. The candidate receipt is based on `619163c`; all eight listed isolated source-file SHA-256 values match the receipt, and the patch hash matches `be1cd0c1063540f5d43f6b887c39616d2fa45ad15ccaf46108b2e9830192a7a0`. The receipt reports zero native executions and zero release builds, so this review makes no native-behavior claim.

## Findings

I found no source blocker for the bounded stationary-peer check.

The check is opt-in through `travel_prediction: turn_checked`; default `Nominal` serialization and execution stay on the existing path, and historical execution rejects the nondefault mode. Runtime configuration explicitly enables the check only for that enum value. The report disclosure names its limited scope and requirements. The candidate does not enable global physical prediction or alter focused transit behavior.

The outgoing reservation map is derived after nominal steering and waypoint extension. For each travel request it uses the command that the final proposal rewrite will emit: `CancelOrders` or a move to the final travel waypoint, falling back to the allocated station. Its settled test mirrors the later proposal rewrite. The checker returns the original waypoint map if any reservation has unknown outgoing intent or invalid/missing motion, if IDs duplicate, or if cadence and geometry inputs fail validation. A stop command with nonzero realized velocity is forecast as braking/coasting and does not qualify as a parked peer.

The physical comparison includes every request with a known legal ground-motion forecast and the actual outgoing goal. A candidate is considered only when its emitted nominal chord is clear but its physical turn conflicts with a zero-velocity peer commanded to stop. Candidate ranking uses the full peer score. The additional per-peer constraint prevents worsening an existing peer clearance deficit or introducing a new one. The search retains the same bounded angle set and does not move station allocations.

The check runs after the nominal detour has been extended, then bounds a selected candidate by its closest projection toward the same allocated station. The focused regression asserts that the final emitted command improves the captured `79.2945`-unit close-pass clearance, still moves closer to its original station, preserves all peer clearances up to their prior deficits, and leaves station assignments and proposal ownership/epoch/mission unchanged.

The guards match the described cadence and observation contract: execution cadence must be positive and fit within the existing 1.25-second forecast (`ticks / 30`); 37 ticks are accepted and 38 are rejected. Every reservation needs finite legal own kinematics and ground movement facts. The code also requires nonterminal authorized reposition/formation behavior with no selected focus. Tests compare enabled and disabled output for missing motion, a moving stop, a moving outgoing goal, unknown outgoing intent, zero/unsupported cadence, terminal state, and absent authority.

## Qualification boundary

These source assertions support taking the first paired C1 ringed-43 native gate. They do not establish native turn fidelity: the in-memory forecast omits terrain and collision impulses, and the receipt explicitly has no native execution evidence. Keep qualification limited to the paired native case root is building; use that result to decide whether broader native coverage is warranted.
