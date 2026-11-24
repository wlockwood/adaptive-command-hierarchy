# Headroom experiment and plan-selection fix (ACH-1018)

> **Update (ACH-1024):** two conclusions below were refined by the [aggregate-cap study](ACH-Aggregate-Loss-Cap-Results-2026-10-23.md). S's reserved-set advantage did not replicate on the fresh reserved set R3 (S was 3.4% slower than W there), so treat it as noise. And the infeasibility is not mainly a winner's curse: on fresh seeds random perturbations of W add a mean 13% more losses, so W is a genuine local optimum for casualties. The aggregate-cap recommendation was implemented and tested; it restores feasibility but not generalization.

This runs the experiment proposed in the [decision coverage audit](../agent-board/completed/2026-10.md#ach-1017), and answers why Pincer and the other plans were never used. The short version: **do not run the current recipe for a day.** Plan selection has real but noisy headroom, the old training signal cannot reach it, and a fix that makes Pincer selectable does not yet help on unseen cases. The machine-readable record is [ach-1018-headroom-2026-10-22.json](experiments/ach-1018-headroom-2026-10-22.json); the driver scripts are archived beside it in [experiments/ach-1018](experiments/ach-1018) (they expect the local `runs/ach-1018` layout).

## Why Pincer (and the other plans) never ran

| Question | Measured answer |
|---|---|
| Is Pincer blocked? | No. The Raid mask is all-true, and scripted Pincer completes 23 of 26 exposed Raids. It is the best of {warm start, Coordinated, Direct, Pincer} in 6 of 26 cells, and a per-cell hindsight choice among them would save 6.7% of Raid ticks within the warm start's loss caps (the warm start wins 13 cells, Coordinated 4, Direct 3). |
| Why does the policy never pick it? | The warm start descends from a Direct-teacher imitation (`design-docs/ACH-Gradient-Training-Results.md`: "deliberately teaches Direct"). Its Pincer logit sits 0.95 to 5.97 below Direct (mean −2.34) on all 501 sampled Raid decisions. |
| Could training have found it? | No. The trainer perturbs weights with σ = 0.01. In 512 random draws Pincer was never the top choice at σ = 0.01 or 0.03, and only 3 of 512 draws reached it at σ = 0.1 and 99 of 512 at σ = 0.3, where behavior is already chaotic. |
| What about Screen and Regroup? | Scripted Screen or Regroup alone complete no Raid (0 of 26); they are modifiers, not attack plans. |
| What about Withdraw and Defend? | Withdraw forces Regroup through the mask, so the six exposed Withdraw cells contain no learned decision. Defend cells all end with zero losses and no time credit, so they carry no training signal. Only Raid decisions can be learned. |

## What was changed

1. **Trainer (opt-in).** `allow_infeasible_reference` in the safe-tempo config lets a run start from a policy that fails some case gates. The trainer used to refuse it. The lexicographic key already ranks violation reduction first, so the machinery needed no other change. Default configs never serialize the field, resume honors it, and a native test covers refusal, acceptance and resume. All `ach-train` tests, `cargo fmt` and strict Clippy pass. This revealed that the warm start fails one new cell (`raid-rocket-picket-visible-7`).
2. **Headroom curriculum.** [`examples/bar-headroom-platoons`](../examples/bar-headroom-platoons/README.md) (generator `tools/prepare-headroom-curriculum.py`, four static tests): 8 development scenarios (D2) and 6 reserved scenarios (R2, 12 cells), frozen 2026-10-22T20:44:30Z before any learned-policy episode. They vary what the exposed set did not: own/enemy HP ratio 1.19 to 2.0 for Raids (exposed Raid minimum 1.33), arrival spread up to 27 s, an enemy visible at tick 0, hidden contact ahead of and lateral to the line of travel, rocket-dominant rosters, three range classes, and one Defend. Scripted controls confirmed each cell is achievable by at least one plan before freezing; no learned policy saw R2 until the end.
3. **Plan-selection fix (tooling, not a promoted model).** A DAgger distillation fits the same 43-input, hidden-8 network to per-scenario hindsight labels from the training partition only, with W-regularisation, and picks by development cells. It makes Pincer selectable: on development rollouts Pincer is the top choice in 29.4% of unmasked decisions (0% before).

## Results

**Phase 1, headroom map (7,308 + 7,168 episodes, no training).**

| Measure | Result |
|---|---|
| Warm start competence on D2 | Fails 1 of 16 D2 cells; the old trainer would have refused to start. |
| Hindsight best per D2 Raid cell | Fixed plans only 10.5%; 256 unselected σ = 0.01 draws 13.6%; a random pool of three draws 6.3% (range 3.4 to 9.5). So the gap between fixed plans and noise is modest. |
| Draws within W's caps | 1 of 256 (0.4%) passes every W-passing cell within cap; it improves 5 cells (−327 ticks). The gate asked for at least 2, so the pre-registered gate **fails** (hindsight ≥ 3% passes, inflated by best-of-N selection). Phases 2 and 3 were run anyway at your direction. |
| Why almost every draw is infeasible | The caps are a winner's curse. On the 12 original guard cells W has 8 losses (it was selected on them), and random draws add a mean +9.1; on the fresh D2 cells W has 47 losses and draws add +2.7. |

**Phase 2, equal budget (about 61,000 ES episodes).**

| Arm | Candidates | Feasible | Safe incumbent | Best key (violations, excess losses, cases, ticks) |
|---|---:|---:|---|---|
| Random-search null from W (512 draws) | 512 | 2 within caps of W's passing cells | draw 451 by best key | (0, 1, 1, 33880) |
| ES from W, seeds 83 and 89 (32 generations each) | 1,024 | **0** | W unchanged (byte-identical) | (0, 1, 1, 33300) and (0, 3, 3, 35806) |
| ES from distilled P, seeds 83 and 89 | 1,024 | 56 and 10 | seed 83 improved through generation 32 (P's own caps), 34308 → 32424 ticks | (0, 0, 0, 32424) and (0, 0, 0, 32596) |

ES from W matches the random null (best key equal) and never had a feasible center in 64 evaluations. From the plan-diverse start the same recipe finds feasible candidates 2% to 11% of the time, consistent with the winner's-curse explanation.

**Phase 3, reserved R2, executed once (frozen 2026-10-22; 12 cells, 10 Raid).** Raid tick change is over cells both arms complete.

| Arm | Gates | Raid ticks vs W | Raid losses (W 33) | Share of 256 unselected W-perturbations at least as good on both |
|---|---:|---:|---:|---:|
| W (warm start) | 12/12 | 0.0% | 33 | — |
| **S** (ACH-1015 selected) | **12/12** | **−4.1%** | **29** | **0.000** |
| N (null pick) | 11/12 | −1.6% | 32 | 0.074 |
| ES from W, raw development best (83 / 89) | 11 / 10 of 12 | −0.7% / +7.1% | 33 / 33 | 0.23 / 0.47 |
| P (distilled) | 9/12 | +3.0% | 43 | 0.81 |
| ES from P, safe (83 / 89) | 10 / 11 of 12 | −1.3% / +5.8% | 42 / 41 | 0.28 / 0.95 |
| Scripted Coordinated / Direct / Pincer | 12 / 10 / 9 of 12 | +4.6% / +1.4% / +1.7% | 40 / 42 / 41 | 0.84 / 0.63 / 0.66 |

Unselected perturbations of W move R2 by +0.5% ± 2.6% ticks and +1.6 ± 3.3 raid losses, so differences of a few percent are noise-sized. Only S stands out (better than 98% of draws on both ticks and losses, and none on both together). That advantage is robust to tiny weight jitter (σ = 0.001, 8 draws: losses fall in 8 of 8, ticks in 7 of 8). It does **not** reproduce on D2 (ticks 0.0%, losses +2), where S is indistinguishable from noise. It concentrates on the rocket-lateral and artillery-visible-start families, and the artillery-visible win comes with tighter formations (minimum spacing 51.7 against 92.9; 81 pair-frames below 96 against 6).

**Checks on 12 full captures (W, S, P on four R2 cells).** Every unit with a living enemy in weapon range fired; none stayed out of range. S never loses a legal witness. P's artillery-visible-start win cannot be confirmed: its actor fails and no unit is within sight of the factory at its death, which is the witness failure the audit identified.

## Verdict against the pre-registered rule

| Day-scale requirement | Result |
|---|---|
| ES beats the random null by 2× on D2 in both seeds | **No.** ES from W has no safe incumbent; its best key equals the null's. |
| R2 gain ≥ 2%, ≥ 4 of 12 cells improved, no added losses vs W | **No** for every trained arm. S improves 4.1% but adds losses in one cell, and it is a prior-study model. |
| Feasible center in ≥ 50% of the last 8 generations, excess losses halved | **No.** Centers were feasible in 0 of 128 evaluations across all four ES runs; population excess barely moved. |
| Jitter robustness (≥ 6 of 8) | Passes for S; not applicable to arms that failed earlier criteria. |

**Do not extend this recipe.** The one trained candidate that helps on fresh cells (S) did so with only 28 cases and 32 generations, and its gain is family-specific. ES from the plan-diverse start is the only arm that still improves at generation 32, but its caps are P's and its R2 losses are worse than W's.

## Recommended next steps

1. **Fix the constraint, not the budget.** Per-case loss caps inherited from an over-selected incumbent make 99% of candidates infeasible. Use aggregate caps per partition or caps from several seeds, and keep per-case caps only for cells the incumbent was not selected on.
2. **Interface work, since distillation does not generalize.** Robust 8-seed labels (v2) also fail to produce a development-dominant student, so the 43 inputs cannot tell when Pincer or Direct beats the warm start. Add the inputs the audit named (target-relative geometry, witness slack, enemy strength, lag and spacing) before more search.
3. **Seed robustness.** The warm start's own pass rate on fresh seeds is 0.75 to 0.88 on two D2 families; competence screens should use several seeds.

## Limits

D2 uses the shared trainer seed lists (7, 19 and 31, 43); its geometry and rosters are new. The R2 noise calibration ran after freezing and changes no arm result. The distilled arms use labels from in-sample best-of-four hindsight (v1) and 8 fresh seeds (v2, evaluated on development cells only; R2 was not reopened). The ES runs used the patched trainer (hash in the JSON); the evaluation instrument was the frozen runner. About 82,000 native episodes were run in total, 61,040 of them in the four ES runs.
