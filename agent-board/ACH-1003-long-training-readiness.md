# ACH-1003: longer constrained ES readiness

**Do not start a day-long995 campaign now.** The two short constrained runs justify a finite longer experiment after the executor participation issue is resolved; they do not show that many more hours on995 will be useful. The known zero-shot/unallocated pawn remains an exploitable limitation, and1000 shows that improving search coverage can materially change casualty outcomes. Root's1001/1002 executor work is the immediate dependency, not another training hyperparameter sweep.

Read-only analysis of actual993 and996-retry1 safe-tempo histories/checkpoints and owned process receipts; no launches, builds, source edits, assessment or transfer reads.

## What the actual runs establish

| Optimizer seed | Strict safe improvements (generation:12-case tick sum) | Last27-gen center | Last safe gain | Owned training seconds |
|---|---|---:|---:|---:|
|67 /993|8:10969;14:10729, from11206|11161|13 generations before end|299.29,1worker alongside legacy arm|
|73 /996-retry1|1:10969;23:10729, from11206|11209|4 generations before end|171.97,2workers alone|

Both saved safe policies have the same original-ten loss/clock pairs: six-Raid6819 vs7077, six losses vs eight. Broader12-case timing is10729 vs11206. Their parameter bytes differ; this is optimizer-seed replication on familiar cases, not generalization. Both raw development-best artifacts come from generation9 and are unsafe on the original crossfire caps. Continue to evaluate `safe-policy.json`, never silently substitute the ES center or raw diagnostic best.

Neither run demonstrates convergence. In generations19..27, seed67 has74 distinct candidate constraint tuples across144 candidates,29/144 feasible; seed73 has73 distinct tuples,43/144 feasible. No generation has all16 candidate keys tied. Late centers are feasible9/9 in each run but are still432/480 ticks worse than the saved incumbent. Thus exploration persists while incumbent progress is sparse; “late stagnation” is13/4 generations, not evidence of a long exhausted search.

Sigma stays0.01, learning rate0.003, population16, decay/L1 zero; no annealing occurred. There are388 parameters. Final center-to-safe RMS parameter differences are0.01197/0.01050, comparable to coordinate sigma. We do not retain all historical candidate vectors or policy-decision traces, so distinct constraint keys prove outcome diversity, not independent strategic behavior or parameter diversity of every candidate.

Measured safe-mode throughput is18.44 episodes/s for993's one worker sharing the machine and32.10 episodes/s for the two-worker996 run. A full day at the latter rate would be about2.77million episodes /13.6thousand generations total, an extrapolation over roughly172seconds, not a reliable day forecast or per-seed entitlement. These27-gen probes lasted minutes; a day would be an enormous unvalidated jump.

## Finite next experiment

Once the corrected executor passes the strict same-policy original-ten matrix and the diagnosed full replay, run **two fresh independent optimizer seeds67 and73** on that one qualified executor, sequentially with2workers each. Keep P16/sigma0.01/LR0.003, original missions/rewards/deadlines, casualty goals and masks fixed. Save the feasible incumbent at every32-generation pause; review at64 and128. Independent RNG seeds provide replication; repeated segments of one seed do not.

For the existing12 native optimization cases, total episodes per seed are12+204G. The following are cumulative ceilings across both seeds, excluding separately counted compact qualification:

| Total generations per seed | Combined optimization episodes | Approximate total time at observed two-worker throughput |
|---:|---:|---:|
|64|26136|14min|
|128|52248|27min|
|256|104472|54min|
|512 hard ceiling|208920|108min|

These are workload estimates, not launch authorization. Use actual throughput after each stage; new executor behavior can change costs. At each32-gen boundary inspect safe tick sum, feasible fraction, distinct key count, center-to-safe gap and model changes. Compact-qualify a changed safe incumbent on the original ten cells, and retain failures. Do not repeatedly qualify identical policy bytes or spend cells on unchanged raw diagnostics.

Stop a seed after128 consecutive generations without a strict feasible incumbent gain. Stop the experiment at the128-gen review if neither seed improves the original external result beyond the already achieved6819 (a lower broader12-case sum from translated cases alone is insufficient). Stop immediately on goal/casualty/participation regression, input/source inconsistency or budget limit. Advance to256, and at most512, only after a changed incumbent has an actual external gain with the same safety/participation gates. No automatic day extension, sigma change or restart from raw/center. A useful first decision costs roughly half an hour, not a day.

## Warm start and exact resume are different experiments

A new run's initial_policy is also its per-case reference. Starting from the saved safe policy therefore **tightens** internal loss budgets and rebases clocks: translated Ringed seeds7/19 change losses3/3 to2/1; original Ringed31/43 change2/2 to1/1. Base timing becomes10729 rather than11206 on995. Other cases keep their measured budgets. These are actual fresh initializer evaluations, not copied assumptions after an executor change. Reference clocks are observations and an aggregate starting objective, not per-case speed caps; valid-clock windows still come from mission issue/deadline/expiry/episode bounds.

For the larger stage I prefer a single commonly chosen, externally qualified safe model as the warm start for both optimizer seeds, after it passes the corrected executor's native reference. This preserves its casualty improvements internally. Keep the **original** formation232/C1 per-case external caps unchanged and additionally retain the safe model's stricter same-policy caps where applicable. Do not relabel the new warm-start reference as the original initializer. Report progress beyond6819 separately from the already demonstrated7077 improvement.

An exact resume restores theta, Adam moments, generation-derived ES noise stream, immutable reference, feasible incumbent/raw best and work counts. `--generations` means additional generations; reference episodes are not rerun. It does not reset theta to the supplied initial_policy. Build identity and all fingerprinted controls/inputs must match: seed, sigma, LR, population, **workers**, architecture, initializer bytes/path, scenario/resource bytes and reference/evidence. Only target generation count is excluded from the experiment fingerprint. A995 checkpoint cannot be resumed with the corrected executor binary, different workers or a different warm-start policy. Create a fresh experiment for those changes; never edit checkpoint identities to force continuation. Existing deterministic split/state tests validate this contract, not new native mechanics.

## Smallest readiness gaps

1. A corrected executor must pass native casualty/goal/timing gates;1000 failed despite passing pure/source checks. The diagnosed pawn needs an actual station and useful firing/motion without introducing unsafe close passes or casualty trades. This is the remaining execution dependency.
2. On that qualified executor, validate the chosen common warm start and its actual12-case reference, retaining original external caps and clear cold-initializer versus safe-baseline labels. Then the finite two-seed stage can use the existing trainer; no new optimizer feature is required.
3. Avoid optimizing only the idling artifact: use the repaired executor and inspect the participation trace of each meaningfully improved incumbent. Predeclare two translated/mirrored allocation-stress variants with unchanged missions/rewards/casualty rules as four additional compact regression cells per selected model (two existing environment seeds each). Treat repeatedly inspected variants as regression data, not held-out or transfer evidence. They add diagnosis/qualification work, not a new reward or an uncounted increase to12-case training. If these expose idling or a casualty trade, repair/evaluate the executor rather than train around it. The already observed translation is useful but is not independent evidence that the coverage defect is gone.

Evidence: `runs/ach-993/training/safe_tempo/{safe-tempo-history.jsonl,safe-tempo-checkpoint.json}`, matching996-retry1 artifacts and owned start/final process receipts;997 participation review,998 geometric diagnosis and1000's failed20-cell matrix. No new provenance framework or campaign tooling is needed for this decision.
