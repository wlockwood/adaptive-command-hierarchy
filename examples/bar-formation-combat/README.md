# Train current formation execution

Run from the repository root after applying the seven native patches:

```powershell
cargo run --release -p ach-train --locked -- --gradient-config examples/bar-formation-combat/ppo-headroom.json --out runs/my-formation-training
```

This runs 256 PPO iterations with two workers. One shared eight-hidden-unit policy selects Direct, Screen, Pincer or Regroup for the platoon. Squad and unit controllers execute those plans. The existing model supplies initial weights; no weights are automatically installed or promoted.

`ppo-headroom.json` contains eight training families and three separate development families, with training seeds 7/19 and development seeds 31/43. It adds two explicitly easier but contested raids: favorable open road retains a Pawn and Blitz as defenders; moderate crossfire retains a Pawn, Blitz and Shellshocker. Both preserve the original friendly units, objective, deadline, sensors and unit values. Advancing controls win these encounters with casualties; waiting controls fail. These new results do not count as wins on the original hard raids, which remain in training. [Provenance](training-headroom-provenance.json) and [qualification](../../agent-board/completed/ACH-835-training-headroom.md) record the differences.

The smaller controls remain available: `ppo.json` contains four raid/defense training families and two development families; `ppo-with-formation-arrival.json` adds two training withdrawals and one development withdrawal using separately declared radius128 arrival probes. The original radius24 objectives are unchanged. Assessment/transfer families are excluded from all three configurations.

The catalog has actual Pawn, Blitz, Rocketeer, Centurion and Shellshocker values and Shellshocker's explicit +/-90-degree script yaw limit. Both sides use current Coordinated execution and legal witnessed-destruction confirmation. Forces, timings and sensor inputs remain unchanged from the source encounters. The only withdrawal goal change is explicit in the separate arrival curriculum.

These configs use gamma=1 and lambda=1: the complete terminal outcome supplies credit to early plan decisions without discounting through forced dwell observations. A matched 128-iteration experiment reduced the final-policy regression but did not establish better selected mission outcomes than the initial policy. This is a bounded experimental choice, not a convergence claim; retained-goal scoring and survival checks remain active.

Training prints progress, native episodes/ticks, throughput and ETA. It saves `best-policy.json`, `checkpoint.json`, `training.jsonl` and `report.json`. The current actor can regress while the development-selected best remains preserved. To add iterations with exactly the same executable, inputs and configuration:

```powershell
cargo run --release -p ach-train --locked -- --gradient-resume runs/my-formation-training --iterations 256
```

Changing source, catalog or optimizer configuration requires a new run. Long runs should copy executables and inputs into a frozen directory first; active project edits must not change a campaign's identity.

The headroom config enables `diagnostics`. Each history row includes sampled training outcomes by scenario and seed, actual goal success, casualties, target damage, plan counts, entropy and switching. PPO summaries include raw advantages, critic targets/MSE, and the post-update sampled KL estimate and clipping fraction. These observers consume no random draws and do not change updates. [Diagnostic definitions and limits](../../agent-board/completed/ACH-836-ppo-observability.md) explain the fields. Inspect per-family success alongside unchanged development results; aggregate training scores from configurations with different case sets are not directly comparable.

Inspect selected weights explicitly:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/bar-formation-combat/development/raid-ringed-nest.json --seed 31 --platoon-model runs/my-formation-training/best-policy.json --out runs/my-formation-review
Start-Process .\runs\my-formation-review\replay.html
```

Check physical spacing, actual launch counters, target progress and casualties as well as the mission result. Current hard raids remain exposed failures; successful arrival does not establish survival or competitive BAR competence.
