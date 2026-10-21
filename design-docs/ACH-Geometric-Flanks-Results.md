# Geometry-aware flanks and narrow station overlaps

The current executor assigns new flank sides from the whole platoon's observed lateral positions, preserving natural sides and cached survivor slots. This removes the recorded UnitId-driven side inversion without changing missions, unit values, legal observations, engagement travel steering or the stronger-wall exclusion. Coordinated/Synchronized artifact identities advance to geometric-flanks v10/v11.

The changed preferences exposed a narrow legal overlap missed by the finite station search. After its existing469 candidates fail, the allocator now tries at most three circle-pair interior witnesses. Every candidate passes the unchanged firing annulus, asset leash, authority, map, exclusions and pair spacing checks. A red/green regression covers the exact missed legal lens and an impossible disjoint case. This remains bounded search, not a complete global path solver. [Prototype and reviewed allocator details](../agent-board/completed/ACH-838-geometry-aware-flanks.md).

## Ordinary qualification

Twenty matched selected-policy cases from the previous matrix plus four new positive Raid controls run on the release build. All24 finish with zero rejected orders; mission-result disagreements remain zero. Goals are unchanged: ringed-nest raids4/4, defense2/2 and formation128 withdrawals6/6 succeed; hard raids0/8 remain failures. New positive training raids4/4 succeed. No weights are changed or promoted.

Compared with v8, the selected Coordinated original raids have23 cumulative losses versus22; Synchronized21 versus20. Thus there is no broad tactical-win claim. All four positive cases now lose one unit each (four cumulative versus nine under v8), while Defend/Withdraw remain zero-loss. The bounded fixture gain is encouraging but does not establish transfer robustness.

For default ringed-nest31, the same initial model wins at1501ticks versus1441, with three losses in both. On matched ticks0..1441:

| Physical measure | v8 | v10 |
|---|---:|---:|
| Time with two centers in one radius37.5 AoE disk | 12.93s | 10.00s |
| Maximum centers in that disk | 2 | 2 |
| Minimum center separation | 26.50 | 42.99 |
| Median per-frame minimum pair separation | 96.47 | 99.06 |
| Recorded native launch events | 128 | 171 |
| Own units with recorded launches | 7/7 | 7/7 |
| Shellshocker physical yaw violations | 0 | 0 |

Root captured continuous4x playback before and after and inspected the approach/engagement sequence. At the former opposing-diagonal crossing, units now retain their north/south sides and arrive in a wider spread. Remaining early close passes predate combat: the nominal travel predictor can alternate avoidance bearings faster than slow artillery can turn. [ACH-837 audit](../agent-board/completed/ACH-837-transient-spacing-audit.md) identifies the exact paths; ACH-839 separately prototypes brief detour-side retention. Do not interpret these gains as a guarantee of zero AoE exposure.

The full suite revealed a public native defense test requiring red to win while both attacker and defender changed. A four-way debug control confirms current defense wins with zero losses against the fixed Historical attacker, while Historical defense loses five units and its asset against that same attacker. Current-vs-current is now an attacker win with five attacker/four defender losses. The defense test now holds the attacker Historical, retaining its actual-protection, zero-rejection and every-destination256-leash assertions; no product behavior was tuned against this already-exposed assessment-named fixture. It is excluded from model selection and the24 ordinary training/development qualification count.

All443 workspace tests, strict workspace Clippy, formatting and release build pass. Native mechanics are unchanged from the qualified seven-patch dependency. [Machine receipt](qualification/2026-10-20-geometric-flanks.json) retains the24 summaries, exact matched audit, build hashes and corrected test-control rationale.
