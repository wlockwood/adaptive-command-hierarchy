# ACH-1024 pre-registration (written before any ES arm or R3 episode)

Question: does an aggregate loss cap (opt-in `aggregate_loss_cap`) make the safe-tempo ES from the warm start
W (9ac634...) produce feasible candidates and a safe incumbent that generalises to the new reserved set R3?

Reserved: examples/bar-headroom-platoons-r3 (6 scenarios, seeds 701/709, 12 cells), frozen 2026-10-22; executed once.
R2 is spent and is not used for any claim. Scripted controls were run on R3 for feasibility only.

Optimisation cells: the 28-cell shape of ACH-1015/1018 (3+4 train scenarios at train seeds, 3+4 dev scenarios at dev seeds)
but on FRESH seeds: train [501,502], dev [503,504], so the reference losses of W are not selection-biased.
ES recipe unchanged: hidden 8, population 16, sigma 0.01, lr 0.003, 32 generations, workers 8, seeds 83 and 89,
reward success_time_v1, allow_infeasible_reference = true (W fails some fresh cells).
Arms: A0 per-case caps (control); A1 aggregate tolerance 0; A2 aggregate tolerance 2.
Null: 512 unselected sigma=0.01 draws of W on the same 28 cells; null pick = lowest-timing draw that is feasible
under the same rule as the arm (A1 and A2 each get their own null pick).
Arm picks (frozen before R3): the trainer's safe-policy.json for each arm and seed.

Success criteria (all required for a day-scale recommendation):
 C1 feasibility: >= 5% of the 512 candidates of each A1/A2 seed are feasible (A0 expected ~0).
 C2 learning vs null: the safe incumbent's timing gain on the optimisation cells is >= 2x the null pick's gain, in both seeds.
 C3 R3: both seeds of an arm improve R3 raid ticks by >= 1% vs W over cells both pass, with total raid losses <= W's total + 2,
    no more gate failures than W, and a tick gain better than 90% of 256 unselected draws of W evaluated on R3.
 C4 checks on <= 12 full captures of the changed R3 cells: no participation, witness or spacing regression vs W.
If any criterion fails: do not recommend a day-scale run; report what failed.
