# ACH-1046: larger-force native qualification

The ten new scaled cells run successfully, but the experimental patrol/escort combination is not qualified. Both arms meet 7/10 objectives; experimental mobile losses rise from 89 to 133. New withdrawal destinations have actual armed support, yet movement recovery and sustained pursuit remain problems. No model, controller, reward, E3, old input or production default changed.

[Machine-readable results](../../design-docs/experiments/ach-1046-results.json), [fixture construction](ACH-1046-scale-battles.md), [actual replay review](ACH-1046-replay-review.md), [reproduction commands](../../examples/bar-scale-battles/README.md).

## Frozen comparison

Runner SHA256 `e688da8af4137e847ab9ad3eae00dc324adb64cf3dc7a94456f52decd32a3af2`; build ACH `7b9f87784dee3449`, MiniBAR `c66ab00f98ca2d39`. Manifest SHA256 `e7e1ca342881887fc857df663a08af02216790bb0f0adcb70399c30e71cb0686`. The ACH identity includes the new viewer assets; no native combat/controller code changed in this batch.

[Plan](../../runs/ach-1046/native-plan.json) was written before execution: ten exposed physical cells, seeds 701/709, default and relevant experimental option, then two preselected full default captures. Defend enables `active_defense: patrol`; Withdraw enables `orderly_withdrawal: escorted`; Raid duplicate arms are unchanged parity controls. All cases use the coordinated heuristic, no learned model; the opponent remains the declared legacy policy. Exactly 22 child calls, no retries, all exit 0, zero rejected orders and zero actor/referee disagreements. Inputs and runner were hash-checked before/after. Compact calls ran with two workers, full captures sequentially.

Both full captures match their corresponding compact **raw summary and final native hash**. Four unchanged Raid pairs also match summary, objective clocks and final hash. Replay reconstruction checks all 2485/3600 recorded world hashes respectively; compact evidence does not expose intermediate hashes. An initial analysis compared the viewer's stringified identifiers/seed against raw metrics and falsely reported unequal summaries. Corrected canonical comparisons are in `runs/ach-1046/analysis-index-v2.json`; the initial index remains historical analysis error evidence, not a simulation discrepancy.

## Compact outcomes

Cells count initial mobile armies exactly; four friendly armed HLTs and three radar towers in Withdraw are additional fixed units. Each entry below is objective success / mobile losses. Final losses count the full episode, not only the first success clock.

| Cell | Default | Experimental |
| --- | --- | --- |
| 20v20 Raid a | yes / 12 | yes / 12 |
| 20v20 Raid b | yes / 13 | yes / 13 |
| 20v20 Defend a | no / 14 | no / 15 |
| 20v20 Defend b | no / 16 | yes / 13 |
| 10v40 Withdraw a | no / 1 | no / 5 |
| 10v40 Withdraw b | yes / 0 | yes / 8 |
| 20v40 Withdraw a | yes / 0 | yes / 19 |
| 20v40 Withdraw b | yes / 0 | no / 15 |
| 40v10 Raid a | yes / 16 | yes / 16 |
| 40v10 Raid b | yes / 17 | yes / 17 |

Among the six actually changed Defend/Withdraw cells, both arms meet 3/6 goals but losses rise from 31 to 75. The 20v40 experimental a case succeeds with just one survivor. Goal completion therefore cannot serve as a preservation label. Options remain off; these cases do not justify a day-scale campaign or promotion.

## Full captures and actual browser review

- [20v20 Raid replay](../../runs/ach-1046/native/20v20-raid-a-default-full/replay.html): objective destroyed at tick 2484, episode ends 2485; 8/20 attackers survive, 19/20 enemy combat units lost. Attacker mobile losses cost 1436 metal / 15400 energy; enemy mobile losses cost 2636 / 31400, with enemy factory/radar losses separate. All eight fast attackers die. Native mobile launches total 448 versus 329. Support fires, but the win is expensive.
- [10v40 supported Withdraw replay](../../runs/ach-1046/native/10v40-supported-withdraw-a-default-full/replay.html): 9/10 survive, but one Rocketeer remains 663.8 from the rally, outside radius 420 at deadline 3600. Mobile loss is one artillery, 135 metal / 2200 energy; a separate radar costs 60 / 630. All four HLTs survive. Own mobile launches 17, static support 3, enemy mobile 64 from only 6/40 units. Pursuers stop advancing late, so preservation is not qualified under sustained 40-unit pressure.

Both were played to completion in the browser with zero JavaScript/log errors, and screenshots were visually inspected. Both include the new red damage pulse. Sampling stride is two world ticks; launches are cumulative native launch events, not victim/hit attribution. Health-drop pulses report net observed decrease, with legal LOS fraction evidence for enemy contacts.

The stranded Rocketeer receives exactly one issued destination at tick 0, toward `(1422.0281,1536)`. By tick 1200 it is stationary at `(1863.36,1560.96)`, about 30 from an own HLT at `(1880,1536)`, and stays there until 3600. Actor reports execution drift without a replacement command. Own-structure blockage is a hypothesis requiring movement tracing, not a proven cause. Arrival capacity has an explicit whole-force witness; it is not proof of route reachability. Other surviving units wait near the rally at minimum final centre spacing about 107; the witness's 192 spacing is an authored capacity check, not an enforced executor spacing promise.

## Verification and next work

Fresh checks: 36 Node model tests, 18 armed-support Python tests, four scaled-construction Python tests, and 45 runner Rust tests pass (one existing Rust test ignored). Release build and scoped diff checks pass. The two full captures use 374.50 MiB together; browser review adds about 15.83 MiB. Existing Cargo cache reused, no new multi-GB target directory.

The actual larger battles now expose movement recovery around own defenses, weak moving-target pursuit, scale-dependent defensive deployment and excessive escort losses. [ACH-1048](../ACH-1048-scale-review.md) gives Claude the concrete evidence and bounded review task. Operations still uses an authored rally; automatically selecting among armed friendlies and separately owned mobile relief forces remain runtime work. The generator/validator do not claim to implement those decisions. No positive teaching label is assigned from these runs.
