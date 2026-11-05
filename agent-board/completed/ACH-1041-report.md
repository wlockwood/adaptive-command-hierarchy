# ACH-1041 report: withdrawal families with a tactical purpose

Owner: Claude, 2026-10-23. Status: **curriculum bundle, tests, declared baseline comparison and acceptance criteria delivered; two of five families fail their own control and need a stronger opponent before any training.** No edits to consumed or frozen cases, no E3, no training, no learned model. Orderly withdrawal ([ACH-1040](ACH-1040-orderly-withdrawal.md)) is not in the comparison yet.

## What was built

- Bundle [examples/bar-withdrawal-purpose](../../examples/bar-withdrawal-purpose/manifest.json): 5 families x 2 variants (a = exposed training seed 601, b = exposed development seed 607, mirrored in z with shifted geometry), each with two declared alternatives as separate files: **withdraw** (existing Withdraw order to the rally) and **hold** (Hold at the map centre). Catalog re-exported through MiniBAR's exporter with three static defenses added (Sentry, Overwatch, Beamer); the seven frozen unit entries and the map are byte-identical to ACH-1022. Generator [prepare-withdrawal-purpose.py](../../tools/prepare-withdrawal-purpose.py), [6 tests](../../tools/test_prepare_withdrawal_purpose.py). Every number in a reason is computed from catalog facts and enforced by a per-family invariant (my hand-written first-draft reasons disagreed with the computed tables in two families, so the reasons are now generated from the tables and the rosters corrected).

| Family | Reason for the order (computed) | Destination advantage |
| --- | --- | --- |
| supported-fallback | pursuers 1.30x hp, 1.43x dps in the open; with the rally defenses the side is 1.44x hp, 1.75x dps | Overwatch + 2 Sentries, native fixed fire |
| outmatched-escape | pursuers 2.04x hp, 3.28x dps, but every pursuer (max speed 54) is slower than the all-fast force (min 87) | none; survival by speed |
| damaged-valuable-regroup | pursuers 3.27x hp, 3.41x dps against a force at 40-50% health on its artillery, Rocketeer and Blitz; pursuers no faster than the slowest of the force; with 2 Beamers the side reaches 0.83x hp, 1.19x dps | 2 Beamers |
| overrun-fast-escape | pursuers 1.87x hp, 1.59x dps; their fastest (54) catches the 45-speed Warrior but not the fast subgroup (min 87) | none; release of the fast subgroup is the question |
| parity-hold-control | mirror forces, 3,780 hp and 315 dps each, no support | none; retreat should not be favoured |

- **Pursuit.** The pursuers run a Raid on a named home base (an armlab) at the rally, with a pursuer-side Flea only to disclose that target at tick 0; base health is reported separately and the Flea is outside the strength tables. The historical untargeted legacy raid bot is not a pursuer (below).
- **Armed static defenses are Structures.** Widening the ACH-1038 rule: any immobile, non-factory, non-builder unit is `UnitRole::Structure` whether armed or not. Rally defenses are therefore not platoon members, get no orders, are not arrival obligations and not mobile losses; they fire on their own (2 to 4 launches per run). No existing catalog contains such a unit; default parity stays exact on the 68 exposed cases (98,060 hashes).
- **Actor-visible support contract (specified, not new code).** Own units, including own Structures with range, health and position, are already in the legal own-unit list; the order's rally and arrival circle are parent intent; nothing about enemy composition beyond ordinary contacts. Support at a destination is therefore derivable from legal own facts, with no hidden enemy truth. **Not available yet:** mobile covering forces with explicit separate ownership (needs a spawn-level ownership/garrison field in the adapter) and map advantages (barriers, elevation); neither was faked.

## Declared comparison (existing executor, coordinated heuristic policy, one capture per cell, 20 cells)

Mobile figures exclude the base and defenses. Metal and energy are kept separate. Pursuer losses include their scout.

| Case | Alternative | Mobile lost / survivors | Metal / energy lost | Mobile hp left | Pursuers lost | Defense launches |
| --- | --- | --- | --- | --- | --- | --- |
| supported-fallback a / b | withdraw | 0 / 6 and 1 / 5 | 0 / 0 and 54 / 900 | 0.99 and 0.90 | 3 / 3 | 2 / 2 |
| | hold | 6 / 0 and 6 / 0 | 743 / 9,000 | 0.00 | 4 / 3 | 2 / 2 |
| outmatched-escape a / b | withdraw | 2 / 3 | 220 / 1,800 | 0.42 and 0.41 | 1 / 1 | 0 |
| | hold | 5 / 0 | 382 / 4,500 | 0.00 | 1 / 0 | 0 |
| damaged-valuable-regroup a / b | withdraw | 1 / 4 | 120 / 1,000 | 0.47 | 1 / 1 | 4 |
| | **hold** | **0 / 5** | **0 / 0** | **0.60** | 1 / 1 | 4 |
| overrun-fast-escape a / b | withdraw | 0 / 4 and 2 / 2 | 0 / 0 and 164 / 1,800 | 0.91 and 0.64 | 1 / 1 | 0 |
| | hold | 4 / 0 | 488 / 5,800 | 0.00 | 3 / 2 | 0 |
| parity-hold-control a / b | **withdraw** | **1 / 4 and 0 / 5** | 54 / 900 and 0 / 0 | 0.87 and 0.86 | 4 / 4 | 0 |
| | hold | 4 / 1 | 338 / 3,700 and 488 / 5,800 | 0.02 and 0.09 | 5 / 5 | 0 |

Base survives (full health) in all 20 runs. Launches prove firing, not hits.

What this does and does not show:

1. **Three families behave as designed under this executor:** supported fallback, outmatched escape and overrun all lose far less by withdrawing than by holding. Outmatched and overrun still lose 2 mobile units in several withdraw cells even though the fast units can outrun every pursuer; that is an execution weakness for ACH-1040, not evidence about the order.
2. **Two cells fail their own purpose, so they cannot teach the order yet.** In damaged-valuable-regroup the hold arm loses nothing: the pursuers' objective is the base, which two Beamers defend, so they never need to fight the force. In **parity-hold-control the withdraw arm beats hold** (0 to 1 loss against 4); the retreat strings the pursuit out and defeats it in detail, so a learner would be rewarded for fleeing at parity. The control as built does not control. Reasons are the scripted opponent (it follows an objective, not the force) and a passive Hold arm (it did not counterfight; it stood at the map centre). Fixes, not done: an opponent whose objective is the force, and a stronger counterfight arm; a parity case where the destination is worse than the fight position.
3. **The historical untargeted raid bot is not a pursuer.** My first pass used it: the pursuers walked to the region centre and then back to their own rally, so neither arm was pursued. That pass was discarded as invalid, not tuned; the roster and positions were not changed afterwards, only the opponent objective and a Hold-order validity rule (external catalogs need whole-map authority and the rally inside the region). Because the withdraw cells of that first pass were seen before the objective was added, this bundle is "authored before outcomes" only for rosters, reasons and invariants, not for the opponent model.
4. Withdraw missions often fail by deadline even with survivors (7 of 10 cells, `arrive` empty): some unit, typically the artillery, does not finish inside the arrival circle. Evidence for ACH-1040, not for the curriculum.

## Question 1 versus question 2

Separated in the manifest: every case's `operations_decision` is authored; forced-order execution above is not evidence of any learned decision to withdraw. Today Operations forwards configured missions (with a scripted Hold-at-risk fallback) and no learned selector exists.

**Proposed Operations contract (not implemented):** a recommendation record `{mission_id, option: hold|withdraw|counterattack, destination, reason_facts, estimated_loss_risk, destination_utility, confidence, valid_until}` emitted by Operations from legal facts (own units and structures, destination support, observed contacts with their uncertainty), logged, and accepted or refused by the parent under the existing authority rules; a platoon never overrides its current order, and the recommendation is evaluated against the realized outcomes above, never used as a reward.

## Proposed acceptance criteria before any training on this bundle

1. Every family's own control holds with the stronger opponent and counterfight arm: hold is not worse than withdraw in parity, and withdraw is clearly better only where the invariants say so (supported, outmatched, overrun) by a stated margin in surviving health and in metal and energy separately, on both variants.
2. Rally defenses fire in at least the supported family; no run has rejected orders or actor/referee disagreement.
3. Declared alternatives include orderly withdrawal once [ACH-1040](ACH-1040-orderly-withdrawal.md) is qualified; the existing executor stays the baseline, and the historical Withdraw case stays a commanded-movement control with its own guard.
4. The opponent in each family demonstrably engages the force (non-zero opposing launches in every arm) so the alternatives face the same threat.
5. No day-scale training until criteria 1 to 4 pass; evaluation sets stay separate from variants a and b.

## Verification

763 workspace tests pass (the two untracked Codex targets whose modules are not wired in yet, `active_defense` and `orderly_withdrawal`, were excluded because they do not compile in the shared tree), `cargo fmt` clean, strict Clippy on every other target. Default parity exact on 68 cases. Receipt [ach-1041-pairs-summary.json](../../design-docs/experiments/ach-1041-pairs-summary.json); frozen runner `runs/ach-1041/frozen/ach-runner.exe`.
