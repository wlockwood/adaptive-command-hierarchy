# Independent attack capacity — October 27, 2026

Implemented the approved independent-wave extension: [run guide](../examples/bar-defense-templates/ATTACK-LADDERS.md), [plan and execution record](ACH-Defense-Attack-Ladders-Plan.md). New `tools/evaluate-defense-ladders.py` evaluates fixed defenses against increasing attack packets, reusing the native evaluator without simulator changes. It preserves the full curve, separate costs, matched controls, individual seeds, mission outcomes, economic fitness and unknown results. Continuous waves and actual repair units remain deferred.

Every trial starts a new native process with a fresh world: intact original defenses/extractors, full health, initial weapons and the same starting economy. There is no carry-over, repair delay, accumulated damage or reinforcement of surviving attackers. Extra spawn rows extend behind the case's original row, preserving a nested attacker list. Source catalog/map bytes are checked once and frozen exactly for the run. All native attempts are preregistered and single-use, including unqualified attempts. Call budgets are rejected before execution if the full configured ladder cannot fit.

## Measured capacities

These are five-minute completed-layout experiments with seeds 31 and 47, the frozen `public-terrain-itinerary-v5` attacker and the previously prepared source-backed terrain crops. Passing means all protected extractors survive, or no attacker enters the region. The economic score remains separate. These observations apply to the declared layout and approach, not all LLTs/HLTs or competitive BAR play.

| Terrain and mission | Layout | Largest observed resisted Pawn force | Cheapest observed breaking Pawn force |
| --- | --- | --- | --- |
| All That Glitters, plateau, extractor protection | One LLT | 15 | 16 |
| All That Glitters, uphill, extractor protection | One LLT | 24 | 32 |
| Supreme Isthmus, neck, region denial | One HLT | 15 | 16 |
| All That Glitters, both approaches, extractor protection | One HLT | 32 | Not observed through 32 |

The 15-Pawn successes and 16-Pawn failures above occurred on both seeds; counts 13, 14 and 15 were explicitly checked after the coarse 12-to-16 transition. A Pawn costs 54 metal and 900 energy in this source snapshot. Fifteen Pawns therefore cost 810 metal plus 13,500 energy (1,080 metal equivalents at the declared 0.02 conversion), and sixteen cost 864 metal plus 14,400 energy (1,152 equivalents). Build work remains separate. These are adjacent observed outcomes, not a claim of universal or monotonic capacity.

Composition also matters. In the initial plateau extractor-protection study, the LLT resisted one Stumpy but failed against two; it resisted two artillery vehicles but failed against four. A single Pawn/Rocketeer pair already caused an extractor loss against the LLT. The HLT resisted one such pair but failed against two pairs. A successful defense against the same-cost raider force cannot substitute for testing the other composition. Long-range attackers use the existing conservative controller, rather than specialized siege micro.

Several larger vehicle and mixed waves remain unqualified because of detected navigation stalls. Supreme's Pawn protection controls still stall, so successful protected layouts receive no resistance credit there. The uphill denial controls also stall at some larger Pawn counts. A qualified defense loss is retained as an observed break even when its control is unavailable; its economic comparison remains unavailable. Missing controls and unknown seeds remain visible in `incomplete` and per-trial results. No unknown result is converted into a successful defense.

## Evidence and validation

Eight fresh run directories contain **780 registered native battles**, 598 native results qualified and 182 unqualified; no native process failures occurred. Qualification of a native result does not itself establish a usable paired comparison. The three v1 broad studies retain the initial conservative aggregation; their source copy is preserved in `runs/defense-ladder-source-v1`. The v2 refinements implement the reviewed mission/control separation. The two v3 boundary checks use final source, with all 24 native results qualified. Existing earlier experiments were not overwritten.

| Run directory under `runs/` | Calls | Qualified native results | Unqualified |
| --- | ---: | ---: | ---: |
| `defense-ladder-glitters-open-v1` | 192 | 162 | 30 |
| `defense-ladder-glitters-uphill-v1` | 192 | 106 | 86 |
| `defense-ladder-supreme-v1` | 192 | 148 | 44 |
| `defense-ladder-glitters-open-refine-v2` | 60 | 58 | 2 |
| `defense-ladder-glitters-uphill-refine-v2` | 60 | 52 | 8 |
| `defense-ladder-supreme-refine-v2` | 60 | 48 | 12 |
| `defense-ladder-glitters-boundary-v3` | 12 | 12 | 0 |
| `defense-ladder-supreme-boundary-v3` | 12 | 12 | 0 |

Frozen native executable: `runs/defense-template-native-v5/ach-defense-template.exe`, SHA256 `1377e409cecc9eebee1deaf8aa47a9c65859b590349547e85b2b2910ce2363cd`. No Rust rebuild or native source edit was needed. The current Python sources are copied to `runs/defense-ladder-source-final`.

Validation:

- All 51 focused defense-template Python tests pass, including ten ladder tests. New tests were observed failing before implementation/fixes. Fake subprocess tests verify that controls are shared, every force/seed gets fresh inputs, failures consume slots, illegal configurations launch nothing, unknown results cannot earn resistance credit, and qualified losses survive failed controls.
- Fresh independent review found and reproduced malformed-output crashes, a snapshot race, derived numeric overflows and suppression of qualified losses when controls failed. Regression tests now cover those cases, including nonfinite JSON exponents and missing controls. Economic fitness and mission capacity use separate availability rules.
- `runs/check-defense-ladders.py` audits every registration, input SHA256/FNV, single-use native claim, stored artifact digest, fixed native executable and frozen source inputs in these eight directories. It checks full-health friendly units at tick zero for all 780 battles and exact repeat final-state hashes for the 36 count-eight trials repeated across v1/v2. Its receipt is `runs/defense-ladder-verification.json`.

The source-slope movement masks and omitted map features remain the same declared approximations as the [real-map workflow](../examples/bar-defense-templates/REAL-MAPS.md). No model was trained/promoted and no ACH in-game controller changed. Future endurance tests must price repair infrastructure, actual repair resources, recovery time and repair-unit survival; a fresh-world reset is not a repair simulation.
