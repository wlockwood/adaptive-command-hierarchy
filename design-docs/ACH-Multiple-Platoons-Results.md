# Multiple-platoon milestone results

Implemented: simultaneous Raid and Defend platoons, explicit reserves, deterministic Operations allocation, separate objective clocks/outcomes and grouped replay inspection. Each native side has one command host and authoritative roster; platoons retain their existing tactical brains. Supplied forces remain the scope. Economy, construction execution and learned Operations are future work.

## Review playbacks

These self-contained HTML files contain the frozen V1 simulation and the corrected objective-label viewer. The original captures are preserved. Selecting a platoon changes the decision context while retaining legal team contacts.

- [Adaptive flat battle](../runs/ach-1097/result-capture-A-m1-s1-adaptive/review.html): first transfer660, reset ready661, first recipient order675, first observed assembly arrival1454.
- [Matched fixed reserve](../runs/ach-1097/result-capture-A-m1-s1-fixed/review.html).
- [Adaptive choke battle](../runs/ach-1097/result-capture-B-m1-s1-adaptive/review.html).
- [Early Raid / continuing Defend](../runs/ach-1097/result-capture-N4-early-raid/review.html): Defend continues to6600.

Continuous native playback and exact checkpoints were exercised in Edge, including both sides, platoon selection, retained contacts and final referee outcomes. Four captures had no browser errors or network requests. Screenshots are under `runs/ach-1097/screenshots/`. Mission labels now mark the legally known target site rather than the broad whole-map command-authority center.

## Finite qualification

The preregistered32-call ceiling was fully used:8 legacy old/new controls,16 team comparisons,4 negative/diagnostic cases and4 full captures. There were no retries. Zero-tick construction checks and automated tests are recorded separately.

- Every call completed with zero rejected native actions.
- All four legacy pairs matched every native state hash, action and legal decision.
- Every capture reconstructed all native ticks exactly and matched its compact final hash.
- Platoon losses plus reserve losses equal each side total in every team result. Whole-side economy is counted once.
- Captures recorded18 reserve transfers; all18 obtained reset acknowledgments before any receiving tactical command. Allocation, reset readiness and observed assembly arrival are separate events.
- The blocked-reserve case admitted no reserve to either platoon; the shortened-Defend case admitted none to Defend. Exact blocker events are not retained by compact metrics, so the conditional negative triggers are not fully qualified by these native records. Unit tests cover their reasons.

Frozen executable SHA256: `4421e9c523ff334f26b197ca83b7bd0b5d5fc478e4666aa9826be56cbfe50bde`. The exact source/input/binary hashes, acceptance and call list are in [qualification-freeze.json](../runs/ach-1097/qualification-freeze.json); individual receipts, parity comparisons and capture checks remain beside it.

## Tactical result

This pilot validates the mechanics, not general strategic superiority. Across eight matched pairs, adaptive met the preregistered improvement rule in three, lost an objective fixed retained in one, spent more lost resource value for the same objectives in three, and fell below the loss-improvement threshold in one. One defense was saved and another worsened. No side0 Raid succeeded. Two side1 physical Raid successes retained failed actor status; compact records do not establish why. These distinctions remain visible.

| Pair | Fixed lost value | Adaptive lost value | Assessment |
| --- | ---: | ---: | --- |
| A-m1-s1 | 1058.3 | 1779.0 | same objectives, higher losses |
| A-m1-s2 | 2379.0 | 1037.3 | same objectives, at least10percent lower losses |
| A-m2-s1 | 5828.7 | 2427.0 | better objective result |
| A-m2-s2 | 2142.5 | 3364.5 | same objectives, higher losses |
| B-m1-s1 | 2642.5 | 2392.5 | same objectives, loss difference below threshold |
| B-m1-s2 | 2240.8 | 955.0 | same objectives, at least10percent lower losses |
| B-m2-s1 | 1329.0 | 2437.3 | worse objective result |
| B-m2-s2 | 1035.0 | 1731.7 | same objectives, higher losses |

Values use source metal + energy/60. The allocator reacts to health-adjusted value shortfalls, not a learned threat forecast. It can spend the reserve on the first damaged Raid and have nothing available for later defensive pressure. Public route ETA also overestimated delivery quality: only a minority of allocated units were observed inside their assembly regions. Some died en route; others fought or remained outside. None is credited as arrived without an owned observation.

## Corrections and verification

Independent review produced fixes for missing controller bindings, unused legacy settings affecting team sides, loss of a platoon scout from its own legal view, off-map staging, dropped sibling-body reservations after routing, disclosed hostile buildings absent from route qualification, old mission timestamps used as request age, allocating before current mission closure and excluding pending-reset units from living-force statistics. Regressions were observed failing before the fixes.

After the frozen pilot, one numerical defect was found: six-decimal desired values could create a 0.000000333 resource shortfall and allocate a whole unit at tick0. Current source ignores serialization/summation dust (absolute1e-6 plus relative1e-9). The focused regression passes, as does zero-tick execution of all40 initial teams across the20 fixtures with no artificial request or transfer. The32-call budget was not exceeded: this final numerical guard has automated coverage, but no second manual campaign was collected. V1 playbacks preserve the original behavior, including that initial choke-case transfer.

Workspace tests pass; strict workspace Clippy and final focused checks are recorded under `runs/ach-1097`. Viewer model tests,25 fixture tests, synthetic desktop/mobile browser checks and native browser playback pass. Final numerical/label fixes have their own receipts. The approved first milestone is implemented; broader Operations training and telemetry qualification remain follow-up work.

## Existing training campaign

The separate frozen single-platoon campaign stopped after14 committed batches on an optional telemetry permission race. Root and independent review verified46 recovery/telemetry tests,12 preflight checks, all frozen/pending hashes and full optimizer lineage. Audited recovery preserves the original failed receipt, retries only uncommitted batch14 in attempt1, keeps the frozen v7 trainer and retains the October26 07:00Pacific cutoff. The campaign is running again; see its live `status.json`. This campaign trains the existing platoon policy. Team mode remains explicitly rejected by the current PPO trainer.
