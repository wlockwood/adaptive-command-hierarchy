# ACH-1017 report: decision coverage before extended training

Analysis only. No native episode, build, training, source edit or evaluation-set execution was run. The held-out scenario files and outcomes were not opened beyond the aggregates already in the [broader study](../../design-docs/ACH-Diverse-Training-Results-2026-10-22.md). Scripts and outputs are local under `runs/ach-1017/` (git-ignored like other run folders).

**Follow-up (ACH-1018):** the proposed experiment was run in [ACH-1018](ACH-1018-headroom-experiment.md). It confirmed the search limitation and the stop recommendation, and added a cause this audit missed: per-case loss caps inherited from an over-selected incumbent (a winner's curse) make nearly every candidate infeasible, and the warm start itself fails one fresh cell. See the [results](../../design-docs/ACH-Headroom-Experiment-Results-2026-10-22.md).

## Answer in brief

1. **What the policy actually decided.** In the six full Raid replays (three paired comparisons) the shared policy chose only Direct or Screen: 968 unmasked decisions, Pincer or Regroup never top-ranked. Every improvement traces to moving a 60-tick Screen window or Screen exit by 6 to 60 ticks. Each shifted decision sat within 0.000 to 0.06 logits of a tie. Everything else is scripted.
2. **What it cannot see.** None of the 43 inputs expose target visibility or witness slack, per-unit lag, arrival spacing, contact bearing or age, or enemy strength. The exposed scenarios also do not vary those facts. Every Raid is favourable (own/enemy nominal HP ratio 1.33 to 3.10), and 8 of the 28 optimisation cells cannot respond to the policy at all.
3. **Diagnosis.** The measured evidence points mainly to a thin policy interface (inputs and actions) and a weak search, not to too little compute. Of 1,024 sampled ES candidates, 6 (0.6%) were feasible, and the ES centre was feasible in 0 of 64 centre evaluations. The largest single gain was already present in generation 1. Curriculum narrowness is a secondary, measured contributor. The execution failures in the replays (lagging Centurion, close passes, witness by survivor luck) are separate and unresolved.
4. **Next step.** A bounded experiment with a random-search null, a hindsight-headroom map and a newly reserved set (below), with pre-registered thresholds for a day-scale campaign. The current recipe should not simply be run longer.

## 1. Evidence base and method

Used: the paired full replays in `runs/ach-1015/replays` (westbound rocket-screen seed 31, initializer vs selected) and `runs/ach-1012/replay-review` (moderate crossfire seeds 7 and 19, baseline vs seed-67 generation-64 "g64"; the seed-7 baseline is the `runs/ach-1006/participation1008/moderate7` capture that ACH-1012 reuses). Also used: `models/platoon/safe-tempo-review-2026-10-21.json` (initializer, SHA `9ac634…`), `diverse-review-2026-10-22.json` (selected, `e450be…`), `runs/ach-1007/snapshots/seed67-g064/safe-policy.json` (g64, `a20743…`), the tracked feature definition `crates/ach-core/src/platoon_policy.rs`, the planner `brains/platoon_plan.rs`, the frozen exposed scenarios, and the ACH-1015 trainer history and `safe_tempo.rs`.

The replays do not serialise policy inputs or logits. I rebuilt them offline from the recorded actor frames (own units, current contacts), the logged plan/stage context, the logged squad quality, and catalog ranges and speeds, then ran the saved network. **Validation:** with the logged plan context, the reconstruction reproduces the logged choice at all 968 unmasked decisions and all 28 plan switches with 0 mismatches. Three negative controls (wrong model on the same replay) mismatch at exactly the first divergent decision: ticks 624 and 630, 624, and 648 (`runs/ach-1017/validation.json`). This is an offline reconstruction, not a native trace. Confirming it natively would need a policy-trace run, which this task does not authorise.

## 2. Learned transitions vs scripted execution

**Learned.** One of four plan kinds every 6 ticks, with a 60-tick minimum dwell. Withdraw forces Regroup through the mask, so the six exposed Withdraw cells contain no learned decision (`action_mask`). In the Raid captures the policy never ranked Pincer or Regroup first.

**Observed behaviour.** All six arms share an identical Screen window at ticks 60 to 120 (screen−direct logit gap +0.15 to +0.32 at tick 60). The mid-run decisions are marginal:

| Pair | Learned difference | Reconstructed margin | Measured outcome |
|---|---|---|---|
| Westbound rocket-screen 31, initializer vs **selected** | Mid-run Screen window 666–726 vs 624–684 (42 ticks earlier). Nothing else differs; states are identical through tick 630. | Gap on the identical tick-624 state: −0.013 (initializer) vs +0.003 (selected). The initializer's own entry is then masked at 636–660 by squad quality 0.17 to 0.33 (gap −0.40 to −0.83) and fires at 666 when quality returns to 0 (gap +0.006). | First success 1344 → 1237, losses 3 → 2 |
| Moderate crossfire 7, baseline vs g64 (not the selected policy) | Windows shifted by +6 and +12 ticks (288→294, 660→672). | Entry gaps +0.031/+0.001 (baseline), +0.013/+0.000 (g64) | 1234 → 1196, losses 1 → 1 |
| Moderate crossfire 19, baseline vs g64 | Screen exit at 708 vs 648 | At 648 the gap is +0.060 (initializer model) vs −0.001 (g64) on the same state, when quality reaches 0.38. The baseline exits only at 708, when quality reaches 0.50. | 1323 → 1260, losses 1 → 1 |

All eight mid-run Direct→Screen entries across the six arms have a gap between 0.000 and 0.031. The decomposition of the rocket-screen entry (tick 504 → 624, one input changed at a time) is stage age +0.097, remaining-deadline fraction −0.062, centroid-to-rally +0.018, centroid-to-objective −0.017, health +0.009. These account for +0.044 of the +0.047 rise that carries the gap across zero. The policy is therefore a clock-plus-squad-quality threshold, and the executor's settle fraction (`mean_squad_quality`, the model's largest-weight input) feeds back into plan timing.

The selected-vs-initializer weight difference is diffuse: L2 0.319 against a norm of 7.10, per-weight RMS 0.016, and relative first-layer changes of 2% to 16% on every input with no concentration. That is consistent with a random perturbation, not a targeted re-weighting.

**Of the 36 comparable exposed cells, 6 changed.** Only rocket-screen 31 has a selected-policy capture, so the changed transition behind the others is unknown.

| Cell | Warm start → selected |
|---|---|
| rocket-screen 31 | 1344 → 1237, losses 3 → 2 |
| crossfire 7 and 19 | 1234 → 1196 and 1323 → 1253 |
| oblique-infantry 43 | 1296 → 1287 |
| rocket-pair 103 (diagnostic) | 1127 → 1103 |
| south-flank-guard 31 | 1130 → 1159 (slower, same losses) |

None of the 8 newly authored training cells changed, and none of the 8 held-out cells changed. Defend cells (4 of 28 optimisation cells) all end at 0 losses with no time credit, so they carry no signal. Of the 20 Raid optimisation cells, 5 changed.

**Scripted (outside the policy's reach).** Stage advancement (Approach→Commit, Screen↔Engaged, shared engagement), squad roles and slots, anchors, formation modes, station placement and spacing, navigation, target focus, firing, and lifecycle overrides. Plan selection only selects among these. The Screen plan disables shared engagement for the platoon (`select_engagement` accepts only Direct or Pincer), so for a Raid it works as a timed switch away from engagement, not a separate tactic.

## 3. What the exposed scenarios and inputs fail to distinguish

Of the 43 inputs, 19 are constant in the Raid captures (mission and intent one-hots, Defend asset terms, unused plan/stage flags, and `unknown_contact_fraction`, which is always 0 because every contact is identified). The varying ones are mostly clocks and plan/stage state. About 14 describe the scenario.

| Situation | Input coverage | What the exposed scenarios vary |
|---|---|---|
| Legal witness retention | None. No target visibility, witness slack or sight range; weapon range is exposed (Rocketeer 475) and sight (380) is not. | Only rocket-screen 31 is a measured witness risk (ACH-1014). The selected policy passes because a Pawn survives at 147.8 from the factory while the rockets stand at 389 to 393, so the witness is incidental. |
| Lagging units | Weak. `support_cohesion` counts units within the maximum weapon range of the centroid. With artillery that is 710, so a Centurion 229 to 468 from the centroid still scores 1.0; the minimum over the moderate captures is 0.86. | Nominal arrival-time spread is 9.9 to 21.2 s across the 13 exposed Raids, and only the artillery/guard rosters lag. |
| Mixed ranges | Coarse. Min/max range are saturated at 512 (artillery 710), and the minimum is set by the 140-range scout until it dies (ticks 155 to 437). | Two range ceilings (475, 710); no per-role composition, no sight. |
| Arrival spacing | None, apart from the squad-quality settle fraction. | Spacing varies (minimum 27 to 103) with no policy input. |
| Surprise contact | Weak. Only the count of current contacts (0 to 4 observed); no bearing, distance or age, and remembered or ghost contacts are invisible. | Every enemy starts outside all friendly sight (margins +99 to +896), and there is no radar or unidentified contact. Hidden-flank contact appears in at least three families, with first LOS 146 ticks into a roughly 1,000-tick episode (ACH-1014). |
| Competing force strength | Weak. Own count, health fraction, contact count, enemy max range and mean speed; no enemy HP or DPS and no ratio. | Every Raid has own/enemy nominal HP ratio 1.33 to 3.10 and DPS ratio 1.32 to 2.42 (Withdraw 1.09 to 1.18). There is no even or unfavourable Raid. |
| Target-relative geometry | `centroid_to_objective` measures distance to the mission region centre, not the target. | The asset sits 834 to 985 from the region centre in every Raid, so west and east approaches give nearly identical inputs. |

## 4. Diagnosis: measured facts and hypotheses

| Candidate cause | Measured | Hypothesis or untested |
|---|---|---|
| **Insufficient inputs/actions** (strongest) | Only Direct and Screen are chosen; shifted decisions are within 0.06 logits of a tie; timing is driven by stage age, deadline and executor quality; the witness, lag and spacing facts are absent from the inputs. The seed-73 g64 policy reached stagger 1289 → 1063 and 1288 → 974 (losses 4 → 2 in seed 19) but failed the rocket-screen legal-evidence gate, while the selected policy did the reverse. | Whether any single policy in this input set achieves both is untested. |
| **Optimizer/search** | 6 of 1,024 candidates feasible (4 seed 83, 2 seed 89). Centre feasible in 0 of 64 evaluations. Population mean excess loss units 9.0 → 7.8 (seed 83) and 8.4 → 7.8 (seed 89), generations 1–8 against 25–32, with no real trend. The first-generation feasible candidate already held rocket-screen −107 and crossfire-19 −63. Fitness is an ordinal lexicographic rank (violations first), so timing is only a tiebreak in a 99%-infeasible population. | The result is best-of-N random search on a tie-flip landscape. No random-search null arm exists to confirm this. |
| **Curriculum** (secondary) | Favourable-only strength, mirror-image geometry, one map, everything hidden at t0, 8 of 28 cells unresponsive, 0 of 8 new training cells changed. | Whether richer cases would produce transferable behaviour depends on the interface above. |
| **Execution** (separate, unresolved) | Lagging Centurion with 0 shots and a closest enemy at 369.9 against a 325 weapon range (ACH-1012); close passes (minimum spacing 27.2 in baseline19); witness by survivor luck. | Whether any plan choice can fix these is untested; the policy has no input for them. |

Held-out outcomes (all eight identical) are consistent with the above and were not used to shape it.

## 5. Proposed next experiment (not implemented)

**Goal.** Measure usable headroom in the existing interface, separate learning from noise, and decide whether a day-scale campaign is justified.

**Sets.** Author and hash-freeze two new sets before any run. Neither may reuse seeds 7, 19, 31, 43, 101, 103, 211, 223 or any exposed or consumed geometry. Real unit statistics, mission definitions and loss caps are unchanged. Per-case loss caps come from the common baseline's own observed losses.

- **D2** (16 cells): training and guard cells.
- **R2** (12 cells): reserved, executed once at the end.

Both sets vary the facts the exposed cases do not: even and moderately unfavourable strength (HP ratio about 0.9 to 1.3); rocket-dominant rosters with few short-range escorts; arrival-time spread of at least 25 s; three range classes; unequal start distances; and hidden contact ahead of and lateral to the line of travel. Radar variants are out of scope because no catalog unit with radar is in the roster.

**Common baseline.** The qualified warm start `9ac634…` (W), with the selected `e450be…` as a second reference. Same runtime, reward and executors as ACH-1015.

**Phases (about 60,000 episodes in total, roughly 5 minutes at the measured 190 episodes/s, under 0.5% of a day-scale budget of roughly 16 million).**

1. **Headroom map on D2 plus the 36 exposed cells (no training, about 15,000 episodes).** Evaluate 256 random σ=0.01 perturbations of W with no selection, the four fixed plans, W and S. Record per-case spread of first-success tick and losses, and how often draws improve several cases jointly without exceeding any cap. **Gate to continue:** the hindsight-best (fixed plans ∪ draws within caps) beats W by at least 3% on D2 tick-sum, and at least 2 draws improve at least 3 cases together. Otherwise stop: the interface has no usable headroom, and the next work is inputs/actions, not compute.
2. **Equal-budget comparison (about 45,000 episodes).** Training and selection cells are D2 plus the 12 original guard cells (28 cells, as before). ES with the previous recipe (2 seeds × 32 generations × population 16) against a **random-search null** with the same number of evaluations (512 draws of W, best feasible kept). Both use the identical selection rule.
3. **Reserved evaluation on R2, once (about 100 episodes plus at most 12 full captures).** W, S, the ES pick and the null pick. Run 8 weight jitters at σ=0.001 on the changed cells to test robustness.

**Checks on every arm.**
- **Witness:** actor-reported completion with `objective_met`, zero disagreement, and at least one own unit within its sight of the target at death.
- **Participation:** no unit with a living enemy in weapon range and zero shots. Replay frames only, no projectile-victim attribution.
- **Spacing:** minimum live centre spacing and pair-frames below 48 and 96, no worse than W.
- **Plan histogram:** share of decisions with |screen−direct| < 0.05.

**A day-scale campaign is worthwhile only if all hold:**
1. ES beats the random-search null on D2 by at least 2× the null's gain, in both optimizer seeds.
2. On R2, ES improves the tick-sum by at least 2% (about 3× the 0.73% seen on exposed cells) with at least 4 of 12 cells improved, no added losses against W in any cell, and no new witness, participation or spacing regressions.
3. The ES centre is feasible in at least half of the last 8 generations, and mean excess-loss units fall by at least 50% from generation 1 to the last 8.
4. At least 6 of 8 weight jitters keep the sign of every R2 gain.

If the null matches ES, R2 is again identical to W, or the Phase-1 gate fails, do not extend this recipe. The evidence then supports interface work (target-relative and witness-slack inputs, enemy strength, lag and spacing measures, actions beyond four plans), which is outside this task.

## 6. Missing artifacts and limits

- No full replays exist for the selected policy on crossfire 7 and 19, oblique-infantry 43, rocket-pair 103 or south-flank-guard 31, so their changed transitions are unknown. I did not regenerate them.
- Policy inputs and logits are reconstructed, not natively traced. The reconstruction uses the logged squad quality and assumes static squad membership from the tick-0 ownership record.
- The replay set covers three scenario families, so "Pincer and Regroup never chosen" is shown for those only.
- g64 (ACH-1012), not the selected policy, is the candidate in the crossfire pairs.
- ES statistics come from the last-generation population keys in each history row, which cover all 32 generations of both seeds; per-candidate case-level results for infeasible draws were not stored.

Local evidence: `runs/ach-1017/{reconstruct_policy.py, validate.py, validation.json, transitions.py, transitions.txt, scenario_coverage.py, scenario-coverage.txt}`.
