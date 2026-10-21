# Explicit rally arrival areas (ACH-814)

Withdrawal orders can now declare `arrival_radius` in each bot configuration. It defaults to 24 world units and is omitted when serializing that default. Operations uses the requested value for both initial Withdraw and a Hold-to-Withdraw revision. The value must be finite and positive; an applicable arrival area must fit inside travel authority. The actor and referee still evaluate the existing `Reach { region }` contract. No evaluator, survival threshold, model input, plan mask, deadline or unit statistic changed.

This separates a requested objective from formation tolerance. No automatic enlargement occurs after crowding, casualties or timeout. The old radius-24 failures remain failures; a separately authored radius-64 objective is not a win on an original goal.

## Native evidence

The [three new development probes](../examples/rally-probes/README.md) use the unchanged BAR catalog and map, explicit Coordinated execution, and six mixed-speed combatants. Initial authored runs show real contact and damage in both pressure cases. The opposing Raid advances into the engagement area; it does not track the force along its entire withdrawal. The remote-opponent clear control is deliberately unopposed and is not a competitive victory.

The clear control was also run with separately declared radii 24 and 64 on identical geometry. Both retain all six combatants with zero rejections. At 24 neither actor nor referee completes; at 64 both complete, and the hash-verified native replay contains all six unit centers inside the requested area simultaneously.

Direct and ThreatAware routing were compared on each new probe with seeds 7, 19, 31 and 43. These are descriptive repeated development controls, not independent encounter families or held-out evaluation. Results for the withdrawing side:

| Probe | Direct qualified goals | ThreatAware qualified goals | Direct losses | ThreatAware losses |
| --- | ---: | ---: | ---: | ---: |
| Clear six-unit control | 4/4 | 4/4 | 0 | 0 |
| Westbound rear pressure | 4/4 | 4/4 | 4 | 4 |
| Southbound oblique pressure | 0/4 | 0/4 | 19 | 8 |

All 24 runs had zero rejected actions. Both controls qualify on 8/12 runs. Direct reports raw Reach success in all four southbound runs, but fails the unchanged training survival floor: at least 75% of the initial combatants must survive. For example seed 7 ends with one of six survivors despite raw objective completion. ThreatAware preserves more units there but never completes Reach. Neither result establishes useful learned decision headroom; Withdraw remains masked to Regroup and no model is promoted.

## Playback and compatibility

The inspector draws and describes the actual Reach arrival area separately from the travel region. At the final tick, referee outcomes say whether the raw objective was met and annotate withdrawal's training survival floor using the initial combat force. Actor perspectives continue to hide the final referee summary. This annotation is not full training or model qualification.

Nine ordinary native controls reproduce `actions.jsonl`, `decisions.jsonl`, `referee.json` and `summary.json` byte for byte: three historical/current combat controls and all six selected-model development episodes, including the original radius-24 withdrawal failures. Default serialization remains unchanged.

Validation: 375 Rust tests, 18 JavaScript model tests, formatting, strict workspace Clippy and release builds pass. A fresh helper review reported no substantive findings. Headless Chrome rendered the arrival circle and the misleading-success example; zero JavaScript exceptions, and the outcome panel stayed hidden in actor mode even at the final tick. See the [qualification receipt](qualification/2026-10-20-rally-arrival.json), [fixture handoff](../agent-board/completed/ACH-814-fixture-report.md) and [review](../agent-board/completed/ACH-814-review.md).

Local evidence: `runs/ach-814/`, including `routes/report.json`, `default-parity.json`, `browser/check.json` and screenshots. Open `runs/ach-814/review-survival.html`, select Referee and jump to tick 1320 to see raw Reach success alongside the failed 1/6 survival floor. Existing frozen training artifacts are unchanged.
