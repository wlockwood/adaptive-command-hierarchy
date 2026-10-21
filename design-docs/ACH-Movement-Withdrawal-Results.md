# Movement stability and withdrawal controls

The raid's large route changes are reduced, and the next withdrawal control experiment is implemented. No new learned policy is claimed: the previous weights are unchanged and remain unpromoted. Withdrawal approach selection provides no demonstrated goal headroom on the current matched training/development cases.

## Movement finding and correction

The assault helper recomputed the shorter side of an enemy weapon envelope at every execution tick. Small changes in the starting position could make the opposite side marginally shorter. In the ordinary two-lane raid, this repeatedly moved a unit's destination roughly 1,090 world units across the same threat at 15-tick intervals.

The runtime now maintains a per-unit detour preference for the same mission, authority, target, threatening contact and nearby goal. It recomputes geometry using each current legal snapshot, but retains the nearby candidate unless the other route saves more than 64 world units. That margin is two existing 32-unit navigation insets; it was not selected by an assessment sweep. A different threat, significant goal change, mission revision, owner/epoch or non-assault intent revokes the preference. Planner intent updates revoke preferences even on ticks with no execution proposal. Other squads keep their state. Final candidates must preserve the existing envelope clearance after map/region projection.

The stateless helper remains available as a reproducible control. Legacy execution is unchanged. This is local route persistence, not terrain cover, general path planning or a guarantee of safety against multiple enemies.

For the fixed selected model on `raid-two-lane-breach`, seed 53:

| Side 0 measurement | Before | After |
| --- | ---: | ---: |
| Issued destination changes |215|168|
| Destination bearing flips above 90 degrees |31|8|
| Issued native actions |223|176|
| Friendly combat losses |1|1|
| Retained raid goal |Pass|Pass|
| Rejected engine orders |0|0|

Large bearing flips fall 74%, and issued actions fall 21%. These are command metrics; they do not prove additional firing time. Sampled eight-tick movement windows detect no qualifying 120-degree reversals in either recording; finer turns can occur between samples or below the displacement threshold. The analyzer counts all issued destinations, labels preceding-frame bearing estimates, separates per-unit stop/move alternation from side-global transitions and preserves entity generations. Its synthetic checks include a known physical reversal and a reused entity slot.

The [new ordinary replay](../runs/movement-final-raid/replay.html) is hash-verified through 2,160 ticks. Chromium inspection at tick 1095 confirmed the Direct plan and structured threat redirects, with no browser errors or network requests.

## Native regression comparison

The frozen weights were evaluated against all six scripted controls on the same six-family assessment and transfer partitions, seeds 53/67/79/97. All 336 new native comparison episodes have zero engine rejections. Every control retains its previous number of completed goals. These are exposed regression suites; they did not select a new model or a route margin.

| Policy | Assessment goals before/after | Losses before/after | Transfer goals before/after | Losses before/after |
| --- | ---: | ---: | ---: | ---: |
| Legacy |9/24 ->9/24|46 ->46|12/24 ->12/24|62 ->62|
| Coordinated |20/24 ->20/24|34 ->38|19/24 ->19/24|21 ->23|
| Direct / selected learned |20/24 ->20/24|24 ->23|19/24 ->19/24|25 ->17|
| Screen |12/24 ->12/24|26 ->26|15/24 ->15/24|29 ->29|
| Pincer |20/24 ->20/24|35 ->38|19/24 ->19/24|18 ->23|
| Regroup |12/24 ->12/24|14 ->14|11/24 ->11/24|21 ->21|

The selected model preserves all tested raid and defense goals and reduces casualties here, while Coordinated and Pincer incur more casualties. Persistence is not a universal combat improvement. All remaining learned failures are withdrawals, as before.

## Next step: withdrawal approach controls

`WithdrawalApproach::{ThreatAware,Direct}` is implemented in core and exposed as the runner's `--withdrawal-approach threat_aware|direct` override. Direct bypasses only pre-arrival detouring. The same post-Reach escape/stop latch applies to both. It is explicit, scoped to the selected side, recorded in the manifest and rejected for unsupported Legacy execution. The old default and its serialized configuration remain compatible. See [runnable commands](../docs/WITHDRAWAL-CONTROLS.md).

Twelve matched native runs compare the approaches over two training withdrawal families at seeds 7/19 and one development family at 31/43. Each approach succeeds on 2/6 cases: both west-rally cases pass; north-flank and southwest-column fail with either approach. Losses match within each pair. West-rally seed 7 has 222 total episode actions with threat-aware routing versus 235 direct; the other pairs have identical action totals. Route controls exist, but this experiment does not justify unmasking learned withdrawal actions or running more PPO.

The known eight-unit failed replay has 48 per-unit move/cancel alternations and zero issued destination changes. All survivors reach the rally neighborhood, but some remain outside the 24-unit circle. Current units share the same destination despite different physical radii. The next prerequisite is a footprint-aware arrival/mission feasibility review. Numerical packing attempts or changed-radius probes are diagnostics, not proof of mathematical impossibility and not comparable successes on the original mission. Original arrival, deadline, source-unit and 75% survival requirements remain unchanged.

## Verification and review

All 327 Rust workspace tests pass; formatting, strict workspace Clippy and analyzer end-to-end checks pass. Tests cover near-tie persistence, switching for a substantially shorter route, new threats/revisions/owners/epochs/goals, interleaved squads, cancellation, intent updates without proposals, approach behavior, shared post-Reach safety, old defaults and the selected-side CLI override. The new flag was tested against unsupported mixed modes. MiniBAR remains at the previously qualified `12c6356`; no engine or catalog changes were made in this step.

One [fresh review](../agent-board/completed/ACH-803-stability-review.md) found two P2 issues. Root corrected intent invalidation without proposals; the helper corrected generation-aware metrics. Both have regressions. No second external review is implied. The [qualification receipt](qualification/2026-10-20-movement-withdrawal.json) retains source/build identities, fixed model hash, detailed before/after metrics, all control aggregates, withdrawal rows and the browser check. Previous gradient and overnight evidence was preserved.
