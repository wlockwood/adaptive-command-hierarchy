# MiniBAR bridge qualification

Source baseline: `8994234ef8ec954c729a3d4fb72664337949964b`, local sibling checkout. The adapter uses the public library; no MiniBAR files were changed by ACH. Existing unrelated MiniBAR changes remain in place. The manifest separates embedded build-time source fingerprints, executable identity and current worktree fingerprints/revision/dirty state.

## Executed probes

`cargo test -p ach-minibar --test command_semantics --locked` passes five tests:

1. Move replacement clears attack intent; attack replacement clears movement.
2. A completed move followed by a lingering explicit attack produces pursuit.
3. A completed move with no explicit attack remains bounded for 90 native ticks.
4. Idle automatic acquisition fires at an enemy already in range and stays stationary.
5. An extra filtered observation call does not change checked world hashes in the tested 90-tick fixture.

The safe baseline uses Move(Replace) and MiniBAR automatic acquisition. It does not leave persistent explicit attack orders on HOLD/KITE/ORBIT units. Explicit focus fire without pursuit authority is rejected by the bridge. This keeps firing while avoiding the route-completion chase, with sparse orders and no backend patch. CHARGE still moves toward a disclosed target through the deterministic executor.

The observation-call result is a tested fixture property, not proof for every sensor/history configuration. The runner obtains each actor observation once per native tick, advances `World::step` once, and immediately collects action results and authorized production events. One `StrategyController` per side owns all engine sequences; internal core clocks govern the hierarchy. The host injects the current legal snapshot and redacted feedback into `MiniBarStrategy` before polling.

## Legality and production boundary

Unknown radar identity and health remain absent. Enemy catalog lookup is allowed only through a legally disclosed type name; raw entity storage is used only for the own-unit supplement after checking ownership. Remembered contacts are not current entity targets. Globally visible feature entities are excluded from this initial combat-only contact abstraction; reclaim is not advertised.

MiniBAR's InvalidTarget and TargetNotObserved errors can reveal hidden liveness if passed through unchanged. The bridge returns the same target_unavailable reason for both. Core actor observations and referee evaluation use distinct APIs and types.

Factories receive one append request at a time. Queue acceptance, construction progress, release, rally arrival and command-ownership handoff remain distinct. Factory events correlate through the known owned factory and job; raw cross-side damage/death/release events are not actor feedback. Resource reservations live in ACH; actual spending follows MiniBAR construction progress and is tracked separately from commitment.

## Evidence and limits

Adapter tests cover radar redaction, hidden-world twins, generation-aware IDs, rejection redaction, native-tick stepping, deterministic traces and real reinforcement handoff. A separate controller-free replay test reproduces original world hashes from the initial scenario and recorded engine actions.

All mechanics probes use illustrative ground fixtures. They do not establish full Recoil pathfinding, weapon control, aircraft, arbitrary unit scripts, tactical formation superiority, or BAR installation compatibility. Actual BAR encounter validation remains later work.

The real-movement regression replays issued actions and checks every friendly position through the HOLD episode. MiniBAR's synthetic ground movers do not brake before reaching waypoints: at speed 50 and turn rate 360 degrees/second their turning diameter is about 16 units. The executor reserves 32 units inside the primary circle for turning plus a routing cell. This qualifies the tested flat fixtures, not a general route leash. Imported terrain or catalogs therefore require mission circles covering the entire map. Off-map rallies are rejected before world construction.

At episode end the host consumes a final filtered observation and feedback without dispatching another engine action. Actor status comes from the actual mission report; referee success uses the same typed objective with authoritative evidence. Casualties are counted by destroyed entity identity, so a replacement cannot erase a loss. Regional attrition uses the last pre-step position because MiniBAR's destruction event has no position; one-tick boundary ambiguity remains an evaluation limitation.
