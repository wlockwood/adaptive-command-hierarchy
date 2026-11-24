# Pausing and continuing fixed PPO training

New packages prepared with `tools/overnight_fixed_training.py` support live
pause/resume during initial calibration, PPO training, and parallel final
evaluation. Run these commands from the repository root, replacing `RUN` with
the package directory:

```powershell
python -B tools/overnight_fixed_training.py pause --root RUN
python -B tools/overnight_fixed_training.py resume --root RUN
```

Wait for `"acknowledged": true` before starting a benchmark. The supervisor
suspends every owned trainer process, including its native worker threads,
and prevents additional final evaluation jobs from launching. It retains memory,
optimizer state, and RNG state. Repeated pause/resume requests are safe. The
small supervisor continues checking resource limits and absolute deadlines.

Explicit pauses do not consume the 300 awake-second stall limit or a final
job's awake-second allowance. The stall age accumulated before pausing is
preserved. Absolute train and final cutoffs keep advancing. If the train cutoff
arrives while paused, the campaign stops without starting final evaluations;
if the final cutoff arrives while paused, all remaining final jobs stop.
`control-state.json`, `progress.json`, and the ledger record control state.

Live resume requires the original supervisor and its processes to remain alive.
Closing the supervisor ends its owned process tree. Old frozen runtimes, including
`runs/platoon-ready-20261111-v2`, do not gain pause support from edits to the
canonical tools. Their `START.ps1` remains unchanged and cannot replay a spent
ledger.

Ctrl+C and fatal final-evaluation errors cancel queued final work and terminate
registered owned processes before waiting for worker threads. Paused workers are
terminated directly; cancellation does not resume their computation.

To continue a stopped checkpoint, first prepare a new bounded package. This
example authorizes preparation of 100 additional full iterations and launches
nothing:

```powershell
python -B tools/overnight_fixed_training.py prepare-continuation `
  --source runs/platoon-ready-20261111-v2 `
  --out runs/platoon-continuation-NEW --iterations 100
```

The original absolute cutoffs are inherited. If they have expired, supply
explicit replacement `--train-cutoff` and `--final-cutoff` values with timezone
offsets, ordered within the next seven days. For example, add
`--train-cutoff '2026-11-13T06:30:00-08:00' --final-cutoff '2026-11-13T07:00:00-08:00'`
when those dates are future and are the intended new limits.

Inspect the new manifest and `continuation-contract.json`. When ready to spend
that finite allowance, start the new package yourself:

```powershell
pwsh -NoProfile -File runs/platoon-continuation-NEW/START.ps1
```

The new package copies the complete committed checkpoint byte for byte, with
actor, critic, both Adam states, sampler RNG, initial-reference table, and
counters intact. It also preserves history and actor archives. Rust resume
reconciles any uncommitted history tail in the new mutable copy. An interrupted
iteration after the last checkpoint must be repeated using the new allowance.
The original run's charges remain spent; they are recorded as source lineage
and are never refunded or reused. New charging covers only the requested
additional train/development iterations plus the finite paired final panel.

Preparation requires a stopped source, matching frozen inputs, a passed
headroom gate, consistent spent accounting, and no prior final exposure.
Original frozen inputs remain referenced and must stay available. Final cases
remain isolated from optimization and development selection. Resuming does not
establish improvement, qualification, or promotion.
