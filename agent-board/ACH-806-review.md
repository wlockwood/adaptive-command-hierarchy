# ACH-806 coordinated engagement review

Review scope: `ACH-805-engagement-diagnosis.md`, the unstaged planner/runtime/navigation changes, and `crates/ach-core/tests/coordinated_engagement.rs`. Read-only review; I did not run tests.

## Findings

1. **A lost engagement falls straight back to the region center when the named structure is no longer a current contact.** `resolve_target` returns no objective contact for a hidden ordered target, and `geometry` then uses `goal_center()` (the mission region center). In the raid replay that is x=1536 while the factory's legal last-known position is x=2560. This recreates the observed wrong-way waypoint as soon as the scout dies and the factory becomes a ghost. Carry the last-known position only as a geometric search waypoint, while keeping target state Hidden and issuing no entity target/attack command. Never infer current health, presence, or death from the remembered location.

2. **Engagement membership is a one-tick range gate, not a stable platoon combat phase.** `select_engagement` retains the chosen contact only while some member remains within max(own range, enemy range)+96, then clears it and resets the stage to Commit. The platoon immediately resumes its named-objective behavior, and a later contact can re-enter it. A moving contact or a short visibility/range fluctuation can therefore switch all squads between combat and factory attack. Add explicit release conditions (contact no longer current/eligible, lifecycle/authority change, or a bounded disengagement condition), with a short grace/hysteresis policy; preserve the shared focus while valid. Test loss and reacquisition across multiple updates.

3. **The runtime integration test proves planner output and proposed destinations, but not the delivered combat contract across time.** It checks one synthetic snapshot, all units receive movement, goals land within each unit's range, and assault detours are absent. It does not establish that all available units actually get firing opportunities/contribute under repeated snapshots, that the strategic factory attack resumes after contact loss, or that a destroyed/stale focus cannot be chased. Extend this into a deterministic multi-step regression and record per-unit time-to-first-fire / shots against combat versus structure for the replay qualification. The current static tests do check remembered-target release and lifecycle at the planner level.

4. **The new tests do not preserve the historical narrow RAID baseline explicitly.** Add a paired regression showing the prior behavior remains for missions outside the new engagement authority/eligibility (for example no Reposition permission, non-identified or out-of-region contact, non-RAID, or non-Direct/Pincer), while updating only the old assertion that the clarified coordinated-engagement requirement intentionally supersedes. Keep the mission's named objective stable and verify `target: None`/bounded automatic fire in emitted commands so the shared focus is not turned into a target lock.

## Positive checks

The change correctly derives candidates from `Facts::contacts` (current contacts only) and requires a known combat profile, a contact distinct from the named objective, region containment, bounded position error, and Reposition permission. It updates every squad directive to the shared contact while preserving `order.target`; the unit executor still emits automatic-fire movement with `target: None`. `ExecutionIntent::Engage` also bypasses the assault detour, which addresses the diagnosed global-range avoidance path.

## Recommendation

Keep the shared-focus approach, add the remembered stationary-location search waypoint with strictly positional semantics, stabilize engagement transitions, and strengthen the replay/multi-tick evidence. Preserve old behavior outside the new eligibility contract; treat only directly conflicting RAID expectations as intentionally revised.
