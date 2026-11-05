# Compare batch and pipeline training

From the repository root, check the prepared experiment:

```powershell
pwsh -NoProfile -File tools/Start-HybridTraining.ps1 -CheckOnly
```

Start a new experiment with 16 batch worker slots and 16 pipeline worker slots:

```powershell
pwsh -NoProfile -File tools/Start-HybridTraining.ps1 -Hours 24
```

Both branches begin with the same actor (the neural network that chooses platoon behavior), with the same initial critic (the network that estimates future reward). Each branch maintains its own model, optimizer and random state. A pipeline match freezes its model at launch, submits its experience when finished, and frees its slot for another job. Once 32 completed experiences from the current model are available, one pipeline slot learns the next model. Other matches keep running. Experiences arriving from an older model are counted and excluded from learning. They remain on disk for inspection.

The batch branch uses the existing grouped PPO procedure. Its whole training job reserves 16 slots. The pipeline branch's matches, learner and evaluations collectively occupy at most 16 slots. A slot reservation is a concurrency limit; it does not prove a CPU is busy throughout a job. In particular, the batch branch still has phase tails.

The two branches publish candidate actors into a common registry. Independent evaluations use the same fixed 16-case panel, generated separately from training. Only a candidate with all panel results can be ranked. Failed panels remain recorded and excluded. Newer unstarted candidates may replace older queued candidates so evaluation cannot create an unlimited queue. These results compare candidates within this experiment; they do not promote a production policy or prove performance on unseen maps and opponents. The latest training/development score is not the common evaluation score.

The launcher prints the experiment output path. It contains:

- `status.json`: branch updates, concurrency reservations, batch phase activity, queued/discarded experience, measured native CPU seconds, deadline and best complete-panel scores per branch. Slot occupancy and measured CPU use are separate fields. Native process wall-time totals sum individual jobs; they are not the elapsed duration of the experiment. Hard-crashed jobs with no final receipt are explicitly counted as unmeasured.
- `registry.json` and `candidates/`: immutable actors, checkpoint provenance, full-panel scores and failure evidence.
- `batch/`: the batch branch's familiar checkpoints and procedural scenarios.
- `pipeline/` and `jobs/`: initial pipeline state, fresh scenarios, match experiences, learned snapshots, process logs and exit receipts.
- `plan.json` and `frozen/`: the executable, code, data bindings and absolute deadline for this experiment.

Ctrl+C stops owned work. Resume an interrupted experiment using its existing path:

```powershell
python -B tools/run-hybrid-training.py --resume runs/hybrid-training-TIMESTAMP
```

Resume retains the original deadline and frozen files. It reconciles successful jobs and candidate publications before scheduling replacements. If a hard crash leaves process ownership ambiguous, recovery refuses duplicate work and names the job directory to inspect. It never kills a process merely because a saved PID exists. A new launch refuses while a trainer or earlier launched controller is active.

New experiments prepared from the October 27 registry fix retry Windows access/sharing errors during atomic candidate-file replacement for up to 10 seconds, with increasing delays capped at half a second. The controller logs the first retry and recovery or exhaustion. The previous registry remains valid until replacement succeeds; a persistent failure stops the controller. Resuming an older experiment uses its original frozen scripts and does not acquire this fix.

To use the batch approach alone with the same total 32-slot budget:

```powershell
pwsh -NoProfile -File tools/Start-HybridTraining.ps1 -Mode batch -Hours 24
```

The previous `runs/long-run-ready-2026-10-25/Start-Training.ps1` launcher remains available with its existing frozen trainer. Switching modes starts a new experiment; it does not merge weights or optimizer state. The prepared comparison's default source is the latest committed actor from the previous long-run launcher, not an automatic selection from short verification experiments.

The current implementation trains the existing single-platoon policy on whole matches. It does not yet stream training segments from a continuing 90-minute simulated game or resume a partially played native game. Pipeline matches use an explicit 1,800-second wall-time resource budget; that is independent of simulated game duration. The lower-level preparation CLI exposes `--job-seconds`, `--update-episodes`, `--panel-cases`, and smaller branch budgets for experiments. The normal 10 GiB minimum free-space and 12 GiB artifact limits apply.

Judge the approaches by evaluated playing strength gained per elapsed hour and CPU time, alongside scenario coverage and discarded experience. More model updates or higher CPU use alone cannot establish better learning. The comparison is experimental and may be removed if it does not help.

Qualification and limitations are recorded in [the results](ACH-Hybrid-Training-Results.md).
