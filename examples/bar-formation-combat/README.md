# Train current formation execution

Run from the repository root after applying the seven native patches:

```powershell
cargo run --release -p ach-train --locked -- --gradient-config examples/bar-formation-combat/ppo-with-formation-arrival.json --out runs/my-formation-training
```

This runs 256 PPO iterations with two workers. One shared eight-hidden-unit policy selects Direct, Screen, Pincer or Regroup for the platoon. Squad and unit controllers execute those plans. The existing model supplies initial weights; no weights are automatically installed or promoted.

`ppo.json` contains four raid/defense training families and two separate development families. `ppo-with-formation-arrival.json` adds two training withdrawals and one development withdrawal from the separately declared radius128 arrival probes. The original radius24 objectives are not widened or counted as successes here. Both use training seeds 7/19 and development 31/43; assessment/transfer families are excluded.

The catalog has actual Pawn, Blitz, Rocketeer, Centurion and Shellshocker values and Shellshocker's explicit +/-90-degree script yaw limit. Both sides use current Coordinated execution and legal witnessed-destruction confirmation. Forces, timings and sensor inputs remain unchanged from the source encounters. The only withdrawal goal change is explicit in the separate arrival curriculum.

These configs use gamma=1 and lambda=1: the complete terminal outcome supplies credit to early plan decisions without discounting through forced dwell observations. A matched 128-iteration experiment reduced the final-policy regression but did not establish better selected mission outcomes than the initial policy. This is a bounded experimental choice, not a convergence claim; retained-goal scoring and survival checks remain active.

Training prints progress, native episodes/ticks, throughput and ETA. It saves `best-policy.json`, `checkpoint.json`, `training.jsonl` and `report.json`. The current actor can regress while the development-selected best remains preserved. To add iterations with exactly the same executable, inputs and configuration:

```powershell
cargo run --release -p ach-train --locked -- --gradient-resume runs/my-formation-training --iterations 256
```

Changing source, catalog or optimizer configuration requires a new run. Long runs should copy executables and inputs into a frozen directory first; active project edits must not change a campaign's identity.

Inspect selected weights explicitly:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/bar-formation-combat/development/raid-ringed-nest.json --seed 31 --platoon-model runs/my-formation-training/best-policy.json --out runs/my-formation-review
Start-Process .\runs\my-formation-review\replay.html
```

Check physical spacing, actual launch counters, target progress and casualties as well as the mission result. Current hard raids remain exposed failures; successful arrival does not establish survival or competitive BAR competence.
