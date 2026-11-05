# Larger-force battle checks

Ten exposed scenarios cover 20v20 Raid/Defend, 10v40 and 20v40 supported Withdraw, and 40v10 Raid. `train/*-a.json` and mirrored `development/*-b.json` use seeds 701/709. Counts refer to mobile armies. Withdraw also has four friendly armed HLTs and three total radar towers, reported separately in the manifest. These are flat-map diagnostic cases using unchanged catalog unit values.

From the repository root in PowerShell, build using the existing shared cache and run one compact check:

```powershell
cargo build --release -p ach-runner --target-dir runs/ach-809/target
& .\runs\ach-809\target\release\ach-runner.exe --scenario examples/bar-scale-battles/train/20v20-raid-a.json --evidence metrics --out runs/scale-20v20-review
```

`metrics.json` contains exact outcomes, objective clocks and final state hash. Choose a fresh output path for every run; existing paths are refused. For a standalone replay, use full evidence instead (larger files):

```powershell
& .\runs\ach-809\target\release\ach-runner.exe --scenario examples/bar-scale-battles/train/10v40-supported-withdraw-a.json --evidence full --out runs/scale-10v40-review
Start-Process runs/scale-10v40-review/replay.html
```

The replay has gold launch rings and red observed health-loss rings. Enemy health-loss pulses require continuous legally visible contact health; referee mode shows both sides' recorded units.

Validate construction without running episodes:

```powershell
python -B -m unittest discover -s tools -p test_prepare_scale_battles.py
python -B -m unittest discover -s tools -p test_armed_support.py
```

The generator refuses existing outputs and pins the catalog hash. New withdrawal destinations have whole-force geometric capacity with fixed-support reservations, real damaging weapon range covering the assembly and entry, and scaled arrival radii. This does not prove routes, sustained enemy pressure or successful execution. Missions and destinations are authored; Operations does not yet autonomously choose an armed refuge.

[Initial native results](../../agent-board/completed/ACH-1046-native-results.md) show substantial losses and withdrawal regressions. Experimental patrol/escort options remain off. These examples are not a qualified training curriculum or evidence of broad tactical competence. Preserve failed results and the original input hashes.
