# ACH-1055: bounded terrain and large-force adaptation

Owner: Codex. Status: COMPLETED / PATIENCE STOP, 2026-10-23. Revision 2 stopped at 12:12 PM Pacific with 27048 episodes, 320 proposals and generation 10 on both seeds; owned controller and final trainer exit codes are zero. Qualification remains 63/84; no model promoted. The user subsequently clarified that fixed sizes were examples only: see [ACH-1057](ACH-1057-procedural-training.md) for the corrected procedural direction. Do not extend this fixed-data recipe. Earlier running statements below are historical launch/progress evidence.

Train the existing 64-input, four-action platoon policy on the eight exposed terrain diagnostics and ten exposed larger-force diagnostics, retaining the 68 prior competence/retention cells with their exact combat seeds. Start from the unpromoted competence-bootstrap-v2 initializer. This changes the optimization problem rather than extending the plateaued 68-cell recipe. New cases remain exposed search data, including the development partition; E3 is excluded.

Use the existing reference-preserving adaptive search and campaign supervisor. Candidates may not add casualties to any reference case or lose any initially qualified case. Requested mission, actor evidence, clocks, rejection and disagreement checks remain enabled. Quiet defense outcomes are not proof of useful tactics; raw withdrawal arrival with excessive losses is not sufficient. There is no scripted positive-teaching label and no automatic promotion.

Freeze the current release trainer, initial model, configurations, source manifests, maps and catalogs under a new run directory. Preserve source scenarios byte-for-byte except explicit relocation of map/catalog paths. Record source and copied hashes. Keep the new scenario seeds exactly as declared in their manifests. Two optimizer seeds, 16 native workers, population 16, two-generation chunks, at most 16 generations per seed, eight-generation patience and one hour across the campaign. A finite running chunk may finish beyond the wall-time scheduling limit. Maintain at least 10 GiB free. Store compact metrics/checkpoints, not per-episode replays.

Before calling this running, verify the supervisor's owned process identity and actual advancing native episode/tick counters, then observe a completed generation and inspect reference outcomes. Preserve failures and actual child exits. Record commands, hashes, monitoring and exact resume instructions here once launch succeeds.

This can adapt existing direct/screen/pincer/regroup choices to the new encounters. Explicit high-point/choke/route actions and outpost construction are still absent, owned by ACH-1054 and ACH-1052 respectively. No claim that gradients or search learn unavailable actions. Source and runtime defaults are unchanged.

## Initial launch and evidence correction

The current release trainer built successfully in the existing cache; frozen SHA256 `f516ccb27238e9c37b7f8d745b9487fa60c91d1f867b581f11cfca1c881f2108`. The owned hidden controller and trainer identities matched their expected images. Campaign/supervision/preparation checks pass: 16 + 4 + 5 Python tests. Operational scripts and supervision are also frozen under `runs/ach-1055/control`.

The original run completed its first 86-case baseline: 40/40 historical retention, 12/28 extended, 4/8 terrain and 7/10 scale qualify. Initial losses are 50, 84, 48 and 80 respectively. These are stricter learned-policy/actor checks, not the coordinated heuristic's ACH-1053 5/8 terrain result. Root's initial commentary incorrectly said no baseline actor/referee disagreement; the row audit caught one and root corrected the statement immediately.

Specifically, high-ground-raid-a seed 751 records target destruction at tick 4276, 14 own losses and `actor_referee_disagreements` / `actor_not_completed`. This is **not** evidence that the actor could legally see the destruction. No referee completion is substituted. Both first-seed generations retain the initializer; neither has a reference-preserving proposal. Root stopped its owned campaign controller, retaining the supervisor's actual termination receipt, and lets any already-owned finite trainer chunk finish. No next chunk can be scheduled. Original inputs, outcomes, history and optimizer evidence remain under `runs/ach-1055`; do not resume that controller.

Revision 2 excludes **both** high-ground Raid mirrors from optimization until their actor evidence is qualified, retaining their files as diagnostic-only. This is a disclosed change of search scope based on consumed baseline evidence, not independent evaluation or a repaired scenario. The remaining 84 cells retain all 68 historical checks plus six terrain and ten scale cells. Expected baseline is 63/84 qualified, with no rejected-action/missing-outcome/disagreement violation in the retained rows. Per-case goals, deadlines, loss caps, models, rewards and sensors are unchanged. See [ACH-1056](ACH-1056-high-ground-completion.md).

Frozen revision-2 plan: `runs/ach-1055/revision2/inputs/plan.json`; preparation and exclusion provenance alongside it. All original source scenario/resource hashes remain checked. No E3 was read, no gradient/source change or new build cache was made.

## Current running campaign

Started at **11:57 AM Pacific, October 23**. Scheduling stops at about **12:57 PM Pacific**, or earlier at the generation/patience/disk limits; an active two-generation chunk may finish afterward. Only one optimizer seed is active at a time, using 16 native workers. The second seed runs round-robin after the first two-generation chunk.

Root verified the actual revision-2 baseline: **63/84 qualify, all 40 historical retention checks qualify, and no baseline rejected-action, missing-outcome or actor/referee-disagreement flags**. Native baseline ticks: 163850. Owned trainer PID 71452 matched the frozen executable at launch and had 17 threads during proposals (one main thread plus 16 workers). A PID is launch evidence, not a permanent process identifier; prefer the owned receipts and current controller status. [Verified progress](../../runs/ach-1055/revision2/verified-progress.json), [campaign status](../../runs/ach-1055/revision2/campaign/status.json), [launch audit and retired attempt](../../runs/ach-1055/launch-audit.json).

Read the live console from the repository root:

```powershell
Get-Content runs/ach-1055/revision2/controller-process/child.stdout.log -Tail 8 -Wait
```

Trainer counters advance at completed generations; the initial baseline pass is serial, followed by parallel candidate evaluation. The controller's `status.json` reports stop reason and actual child exit. Check `campaign/runs/seed127/safe-tempo-progress.json` and `seed131` for the latest incumbent/proposal data. Qualified candidate count, acceptance and mission outcomes matter more than CPU utilization or completed generation count. No model has been promoted.

If the controller is interrupted, resume **this revision only**, after its existing owned chunk receipt is available; the output lock refuses a second live controller:

```powershell
python -B runs/ach-1055/control/run-safe-campaign.py --resume runs/ach-1055/revision2/campaign
```

Keep the frozen controller, helper, trainer, configuration and inputs unchanged. Do not resume the retired `runs/ach-1055/campaign`. A completed generation/patience/wall-time stop is a finished bounded experiment, not a request to poll forever or a recommendation for a day-scale extension.

First-generation verification (11:59 AM Pacific): **1428 native episodes, 2823301 ticks, 16 evaluated proposals; three preserve every reference guard**. A generation-1 incumbent update improves reward at the same constraint key. It still qualifies 63/84 cases; this is not a newly successful mission or a promoted policy. The retained incumbent adds no per-case losses and preserves all initially qualified missions. Compact experiment evidence, including both retired seeds and both frozen input sets, occupies about 18.2 MiB at this checkpoint; no per-episode replays were produced.

By generation 2 (noon Pacific), total reference losses decline from **232 to 229**, with no individual-case increase and qualification still 63/84. Reward increases from 64723.204859 to 64725.024692. The first owned two-generation trainer chunk exits 0 and the campaign proceeds to seed131. [Early comparison](../../runs/ach-1055/revision2/early-generation-result.json), [durable launch receipt](../../design-docs/experiments/ach-1055-launch.json). These are exposed optimization results, not independent transfer qualification.

## Tracking summary (2026-10-24)

Status: COMPLETED / PATIENCE STOP. Owner: Codex.

[Fixed-data adaptation](ACH-1055-training.md); 27048 episodes, gen10 both seeds, no new qualified missions; owned exit0, unpromoted and not extended. Original attempt preserved.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**Prior training complete (2026-10-23):** ACH-1055 revision 2 stopped for patience at 12:12 PM Pacific: 27048 episodes, 320 proposals and generation 10 on both seeds; owned controller exits zero. No new qualified missions or promotion. Do not extend this fixed-case recipe as the generalized curriculum. The original 86-cell attempt and high-ground completion discrepancy remain preserved under ACH-1056.
