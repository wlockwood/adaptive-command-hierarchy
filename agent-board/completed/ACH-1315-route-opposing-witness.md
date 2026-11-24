# ACH-1315: Prepare an opposing route-utility witness

Status: DONE. Owner: Claude board_1315. Priority: P1.

## Root review, November 18

Accepted as a negative source investigation. Five tests and frozen pin preflight pass; candidate is not admissible for a native proposal. Only about one tick of nominal margin remains after acceleration and a 15-tick command checkpoint, and the actual route shortcut/crossing time is unknown. The prospective realized-time bounds and a formula-frozen deadline or different route mechanism belong to ACH-1257. No budget spent or new native attempt approved.

Blocking dependency: none for review; any native collection needs fresh Root authorization.

Delivered 2026-11-17 (see [report](ACH-1315-report.md)): a NEGATIVE result. From retained source evidence the
existing TRAIN02 source-only candidate cannot distinguish Shortest from Safer as designed, and no credible
replacement was found from source alone. Files: `agent-board/ACH-1315-report.md` and, under `runs/ach-1315/`,
`preflight.py`, `test_preflight.py`, `preflight-output.json`, `test-output.log`. Coordinator reran
`python -B runs/ach-1315/test_preflight.py` (5 tests OK) and `python -B runs/ach-1315/preflight.py --root .`
(exit 0; `admissible_for_native_proposal` = false). Not run: Cargo, native/World, training, executor simulation.
Observations (retained evidence): Shortest path 5760 vs Safer 6709.02 (54 points, 630 degrees turning); frozen
deadline 4906 ticks is only 113.84 above Safer's distance/speed ETA and 15.94 above ETA plus acceleration; the
route mask ignores turning and acceleration (`terrain_route_policy.rs:275`); zero starting energy means no
survival gap, so a 100 raw gap needs Safer to time out while Shortest completes (a knife edge under 1%).
Hypothesis, not measured: the executor shortcuts up to 16 waypoints ahead, so Safer's realized path may be much
shorter than 6709. No threshold was relaxed and the deadline was not moved.
Next action: Root reviews; the concrete next source change is realized-time lower/upper bounds for both arms
(covering executor shortcutting), then a formula-frozen deadline only if Safer lower bound > deadline, the
Safer mask stays legal and Shortest upper bound < deadline; otherwise a new family with an observable
consequence. The proposed native protocol (at most 4 calls, separate held-out family) is unauthorized.

Next action: claim this ticket and prepare a fresh, reviewable development
comparison that could show Shortest outperforming Safer in real execution.
Read [ACH-1257](ACH-1257-contextual-route-manifest.md) and its source-only
TRAIN02 evidence first. The existing actual Safer-favored outcome does not by
itself provide contextual learning headroom.

Own only new files under `agent-board/ACH-1315-*` and a new workspace scratch
directory; declare exact paths before implementation. Evaluate whether the
existing source-only candidate can actually distinguish the routes before its
deadline; its stated Safer ETA is below that deadline. Propose a physically
plausible, source-grounded opposing mechanism with legal masks, stable goal,
matched controls, observationally honest unknowns and explicit falsification
criteria. Provide a bounded fresh native protocol, identity pins, independent
development/held-out separation and executable pure preflight/refusal checks.
If no credible candidate exists, report the limiting physics and next concrete
source change rather than inventing an outcome or relaxing thresholds.

Do not change canonical Rust, old packets, budgets or exposed final panels; no
Cargo, native execution, training or optimizer in this ticket. Root reviews any
fresh finite collection separately. Parents ACH-1092 and ACH-1054 remain
blocked until their actual evidence gates are met.
