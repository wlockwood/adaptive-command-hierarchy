# Longer training with bounded storage

From the repository directory, check readiness and start a 24-hour session:

```powershell
.\tools\Start-HybridTraining.ps1 -CheckOnly -Hours 24
.\tools\Start-HybridTraining.ps1 -Hours 24
```

Use `-Hours 48` for two days. The default prepared profile is
`runs/hybrid-ready-retention-v1`. It uses 32 native slots, split between batch
and pipeline training. These remain single-platoon, whole-match PPO experiments;
they do not train construction or full-game self-play.

The readiness report identifies the source campaign, branch, version and actor
hash. New sessions choose the best available fully evaluated actor from the
latest compatible completed session in this profile's lineage. The first launch
uses the October 28 pipeline version 45. Actor weights carry forward; the critic
and Adam optimizer start fresh in both branches. `-SourceModel C:\path\actor.json`
selects explicit weights; `-Baseline` deliberately restarts the original baseline.
Neither command promotes a production model.

Consumed or stale rollout experience is removed only after a durable learner
commit and recorded native process exit. Ready and active inputs stay available.
Retired generated map/scenario bundles are compressed losslessly with hashes.
Console progress and each run's `status.json` report retained and reclaimed bytes.

The defaults are a 4 GiB working threshold, 12 GiB session ceiling, 20 GiB managed
history ceiling and 10 GiB minimum actual free disk. The working threshold slows
new rollouts while the learner drains its queue. Hard limits stop training with
a recorded reason. Pins and preserved evidence can prevent safe reclamation;
longer requested duration does not override these limits.

Completed managed sessions compact automatically. The latest three retain small
diagnostic files; older sessions move to `runs/training-history/sessions` with
original evaluation evidence, frozen inputs, saved replays, initial/latest models
and the best three distinct evaluated models per branch. Original run directories
retain an archive pointer and lock files. Compacted runs are not resumable, but
their retained actors remain eligible as future warm starts.

Cross-session accounting and archival of completed runs is **deferred until the
next launch**. When a session stops at its deadline the controller saves its final
stopped state first and then writes `history-maintenance.json` with
`status: "deferred"`; it does not walk managed history inside that deadline-bounded
exit (a full walk of a large run took longer than the 90-second cleanup grace and
cost the record of the stop). The next managed launch runs the compaction and
history-budget check in its preflight, printing `history maintenance +Ns: <phase>`
progress lines, and **refuses to start a controller** if the history budget is
exceeded or an accounting or archive error remains. In-session compaction and the
working, session and free-disk limits above stay active while a session runs.

To retain an entire new run, pin it **before** training starts:

```powershell
.\tools\Start-HybridTraining.ps1 -Hours 24 -Pin
```

A pin prevents reclamation and can therefore hit a disk ceiling sooner. You can
also pin or unpin a known run while it exists; pinning cannot restore data already
removed:

```powershell
python tools/manage-training-runs.py pin --run runs/YOUR-RUN
python tools/manage-training-runs.py unpin --run runs/YOUR-RUN
```

For recovery within a session's original deadline, run its frozen controller:

```powershell
python -B runs/YOUR-RUN/frozen/scripts/run-hybrid-training.py --resume runs/YOUR-RUN
```

This preserves the session's critic, optimizer and counters. It does not extend
the deadline. Start a new session to train longer after that deadline.

Old unmanaged runs are unchanged automatically. Inventory or preview one without
deleting it:

```powershell
python tools/manage-training-runs.py inventory
python tools/manage-training-runs.py preview --run runs/YOUR-STOPPED-RUN --out runs/cleanup-preview.json
```

After reviewing that exact preview, an explicit apply exports and verifies the
kept evidence before retiring the old controller and removing obsolete source
files. This loses full-run resumability:

```powershell
python tools/manage-training-runs.py apply --plan runs/cleanup-preview.json
```

The October 27/28 runs already have exact previews, together estimating
18.54 GiB reclaimable. They have not been applied. After reviewing
`runs/ach-1135/cleanup-summary.json` and the referenced previews, these are the
commands to apply them:

```powershell
python tools/manage-training-runs.py apply --plan runs/ach-1135/preview-oct27.json
python tools/manage-training-runs.py apply --plan runs/ach-1135/preview-oct28.json
```

Active, unknown, research, tracked-source, Cargo-cache and linked paths are
protected. A changed preview is refused. Interrupted archive transitions retain
their exact retry plan and report any pending work.

To prepare another profile with different budgets, use a **new** output directory:

```powershell
python tools/prepare-hybrid-training.py --from-prepared runs/hybrid-ready-retention-v1 --out runs/hybrid-ready-custom --workers 32 --soft-gib 4 --hard-gib 12 --history-limit-gib 20 --minimum-free-gib 10
.\tools\Start-HybridTraining.ps1 -PreparedDirectory runs/hybrid-ready-custom -CheckOnly -Hours 24
```

Preparation binds tool/data hashes. If readiness reports a changed input, prepare
a fresh profile; do not edit frozen manifests to bypass the check.
