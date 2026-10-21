# ACH-801: Movement stability measurements

The new dependency-free [movement analyzer](../../tools/analyze-movement.py) measures sampled unit motion separately from issued command churn. It reads `replay.json`, `decisions.jsonl`, and `actions.jsonl`; `--side` scopes a run and `--out` writes a new JSON file while refusing to overwrite an existing one. Synthetic assertions cover displacement filtering, angular reversals, destination changes, bearing flips, move/cancel alternation, and plan switches.

## Definitions

- Motion uses non-overlapping 8-tick windows anchored at each unit's first sampled tick. A window qualifies at 8 world units of displacement. A reversal is two adjacent qualifying windows whose direction differs by at least 120 degrees; low-displacement and missing-position windows break the comparison so the count cannot jump across those gaps.
- An issued destination change is a `combat_intent` destination for a unit that moves more than 1 world unit from that unit's prior issued destination. Changes count even when the issue tick is unsampled. Bearing flips compare changed destinations using the exact issue-tick position or nearest preceding replay sample within one stride; coverage and comparisons are reported separately.
- A plan switch is a change between consecutive `platoon_plan` event values. A move/cancel alternation is an adjacent pair of side actions in apply-tick/sequence order with types `move` and `cancel`.

## Side 0 baseline results

| Run | Replay sampling | Observed movement reversals | Issued destination changes | Bearing flips >90° | Plan events / switches | Move / cancel actions | Adjacent move-cancel alternations |
|---|---:|---:|---:|---:|---:|---:|---:|
| `bar-gradient-selected-raid` | 1,081 frames, stride 2 | 0 / 876 qualifying windows | 215 | 31 / 215 comparisons | 4 / 0 | 222 / 1 | 2 side-global; 2 per-unit |
| `bar-gradient-failed-withdrawal` | 1,441 frames, stride 1 | 0 / 730 qualifying windows | 0 | 0 / 0 comparisons | 9 / 0 | 31 / 25 | 35 side-global; 48 per-unit |

The failed withdrawal has no sampled reversal under the contiguous-window definition and no issued combat-intent destination changes for side 0. Its action stream still contains 35 adjacent side-global move/cancel transitions and 48 per-unit transitions, concentrated on the units with repeated individual cancel/move actions. This shows command lifecycle churn, but does not establish that those actions caused a physical turn. The selected raid has 215 issued destination changes, including 31 bearing flips, while the sampled motion windows show no reversal above the 120-degree threshold. For its 222 issued destinations, 121 use an exact-tick position and 101 use the preceding sample (at most two ticks old); all 215 bearing comparisons had position data. This separates command churn from observed body turns and gives a concrete movement-stability baseline for the withdrawal headroom step.

## Limits and artifacts

Replay motion is sampled and can alias turns between frames; fixed 8-tick windows make thresholds comparable across these replay strides but cannot recover unobserved paths. Zero detected reversals means no adjacent qualifying sampled windows crossed 120 degrees, not that no finer turn happened. End-to-end synthetic fixtures assert a known reversal, destination change and bearing flip, plan switch, and per-unit and side-global move/cancel alternations. Per-unit action attribution matches both entity slot and generation, so slot reuse does not merge different units. Issued destinations describe command intent, not the route actually followed. The analyzer does not infer firing or shooting from body or weapon heading. Side 0 is the withdrawal side in `bar-gradient-failed-withdrawal` and the raiding side in `bar-gradient-selected-raid`.

Machine-readable results are in `runs/ach-801/movement-failed-withdrawal.json` and `runs/ach-801/movement-selected-raid.json`.
