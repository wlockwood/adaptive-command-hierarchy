# Aggregate loss caps (ACH-1024)

Aggregate caps fix the feasibility problem but not the learning problem. With a total-loss cap, up to 20% of ES candidates become feasible (0% to 2.5% with per-case caps), and the safe incumbent moves. But every incumbent's timing gain disappears on fresh seeds, and on a new reserved set none beats the warm start. Around this warm start, at this step size, the real timing headroom is about 0.5% or less. The numbers are in [ach-1024-aggregate-loss-cap-2026-10-23.json](experiments/ach-1024-aggregate-loss-cap-2026-10-23.json); scripts are archived in [experiments/ach-1024](experiments/ach-1024) and the pre-registration is [PREREGISTRATION.md](experiments/ach-1024/PREREGISTRATION.md).

## What changed

`aggregate_loss_cap` is an opt-in safe-tempo config field (absent by default, so existing configs and fingerprints are unchanged). `Some(t)` replaces the per-case loss caps with one cap: total losses may exceed the reference total by at most `t` units. Goal, actor, clock and error gates stay per-case, so a failed cell is never forgiven. The key ordering is unchanged (violations, excess losses, capped cases, timing), the field survives resume, and a native test covers trades within tolerance, the over-cap case, and gate failures.

Validation was done in an isolated snapshot of `HEAD` plus the ACH-1018 and ACH-1024 trainer changes, because the working tree currently holds another agent's uncommitted `safe_search` and v2-feature work that does not yet compile. In the snapshot all `ach-train` tests pass (52 library tests and the safe-tempo integration tests), as do `cargo fmt` and strict Clippy. The ES runs used that snapshot's trainer (hash in the JSON). The same edits are in the working tree; nothing in the other agent's files was changed or reverted.

## Rule design (no reserved data)

512 unselected σ = 0.01 perturbations of the warm start W, evaluated on 14 scenarios at four selection seeds and four separate validation seeds, none of which W was selected on:

| Rule | Feasible draws | Validation losses vs W for feasible draws |
|---|---:|---|
| Per-case caps | 0 | n/a |
| Per scenario (4 seeds pooled) | 0 | n/a |
| Per partition total | 3 (0.6%) | −6.3 |
| Global total + 0 / +2 / +4 | 16 / 27 / 41 (3% / 5% / 8%) | −6.6 / −4.6 / −2.9 (share not worse than W: 100% / 89% / 73%, against 9% for all draws) |

Correction to ACH-1018: the infeasibility is not mainly a winner's curse. On fresh seeds a random perturbation of W adds a mean +15.9 losses (sd 12.2) over 56 cells, about 13%, and is 948 ticks slower; W really is a local optimum for casualties. Aggregate caps pass the draws that are actually safe.

## Experiment (pre-registered before any arm ran)

Warm start W, recipe unchanged (population 16, σ = 0.01, learning rate 0.003, 32 generations, optimizer seeds 83 and 89), 28 optimization cells on **fresh seeds** (train 501, 502; development 503, 504), so W's reference losses are unbiased. Arms: A0 per-case, A1 aggregate +0, A2 aggregate +2. About 91,600 ES episodes (6 runs × 15,260), plus 14,364 for the unselected null (512 draws on the same cells).

| Arm, seed | Feasible candidates | Safe gain (ticks of 33,612) | Null pick gain |
|---|---:|---:|---:|
| A0 per-case, 83 / 89 | 2.5% / 0.0% | 479 / 0 | 450 |
| A1 aggregate +0, 83 / 89 | 3.9% / 15.4% | 1,037 / 424 | 450 |
| A2 aggregate +2, 83 / 89 | 9.6% / 20.1% | 1,037 / 521 | 499 |

Feasible centers appear for the first time (A1 seed 89: 7 generations; A2 seed 89: 6; A2 seed 83: 1), which never happened with per-case caps.

**Reserved set R3** ([examples/bar-headroom-platoons-r3](../examples/bar-headroom-platoons-r3/README.md); 6 scenarios, seeds 701 and 709; scripted controls confirmed each cell is achievable; executed once). Raid ticks over cells both arms complete; unselected perturbations of W move R3 by +2.3% ± 2.8% ticks and +2.3 ± 3.0 raid losses. Positive means slower than W.

| Arm | Ticks vs W | Raid losses (W 35) | Gate failures (W 1) |
|---|---:|---:|---:|
| A0, 83 / 89 | +3.3% / 0.0% | 38 / 35 | 2 / 1 |
| A1, 83 / 89 | +4.5% / +2.1% | 39 / 39 | 2 / 3 |
| A2, 83 / 89 | +4.5% / +2.3% | 39 / 34 | 2 / 1 |
| Null picks (+0 / +2) | +1.6% / +1.8% | 39 / 36 | 2 / 1 |
| S (ACH-1015 selected) | +3.4% | 36 | 3 |

S's reserved-set advantage in ACH-1018 therefore did not replicate; treat it as noise.

## Why the gains vanish

- **Same scenarios, fresh seeds (601 to 604).** ES picks are −0.4% to +0.6% in ticks and −2 to +7 raid losses against W, indistinguishable from W. The in-sample gains of 1.5% to 3.1% were selection noise.
- **Upper bound from the 512 draws.** The best draw feasible on both seed sets gains 0.5% in validation ticks; top-selected feasible draws gain 0.25% to 0.4%.

## Verdict against the pre-registered criteria

| Criterion | Result |
|---|---|
| C1 at least 5% feasible in both seeds | A2 yes (9.6%, 20.1%); A1 no (3.9% in seed 83). |
| C2 safe gain at least 2× the null pick's in both seeds | **No.** Seed 83 only (1,037 against 998 needed); seed 89 gains 521. |
| C3 R3 gain of at least 1% with no added losses | **No** for every arm; all are slower than W or equal. |
| C4 checks | Not applicable (nothing improved). |

**Do not run a day-scale campaign.** More evaluation will not turn a σ = 0.01 neighborhood of this policy into a better one. The remaining levers are structural:

1. **Confirm incumbents on fresh seeds.** Before accepting a candidate as the safe incumbent, re-evaluate it on seeds it was not selected on. Selection with 2 seeds per cell is dominated by noise.
2. **Richer inputs and actions.** The audit's list (target-relative geometry, witness slack, enemy strength, lag and spacing) is unchanged. The other agent's v2 features and Pincer-bias search are the natural next test, using the same protocol with a new reserved set per claim.
3. **Treat R2 and R3 as spent.**

## Limits

R3 has 10 Raid cells; its noise band is wide (about ±2.8% ticks), so it can only detect gains of several percent. C4 was skipped because no arm improved. The null picks and ES share the same 28 cells and reference, so they are comparable to each other, not to ACH-1018 numbers.
