# ACH-509 Assault Navigator Integration Qualification

Ran the frozen release runner with `--platoon-policy coordinated --learner-side 0` on six existing RAID controls. No scenario, model, or source files changed. These are existing training and development cases, not sealed assessment cases.

| Scenario / seed | Deadline | Named target destroyed | Side 0 survivors / losses | Rejected actions | Actual navigator waypoints | Invalid waypoints |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `raid-open-road` / 7 | 600 | 471 | 4 / 0 | 0 | 65 | 0 |
| `raid-open-road` / 19 | 600 | 471 | 4 / 0 | 0 | 65 | 0 |
| `raid-crossfire` / 7 | 660 | 575 | 5 / 1 | 0 | 90 | 0 |
| `raid-crossfire` / 19 | 660 | 575 | 5 / 1 | 0 | 90 | 0 |
| `raid-ringed-nest` / 31 | 660 | 509 | 5 / 1 | 0 | 73 | 0 |
| `raid-ringed-nest` / 43 | 660 | 496 | 5 / 1 | 0 | 76 | 0 |

All six RAID objectives succeeded before their deadlines. Destruction ticks are the first verified referee replay frames in which the named target is absent; replay sampling is every tick. Each side-0 `assault_navigation` decision was checked using its emitted `actual CombatIntent` destination. All 459 parsed destinations are within the 32-unit map inset (`x=32..992`, `z=32..480`) and inside the side 0 mission region (radius 700 around `(512,256)`). No hidden referee contacts were used to derive navigation waypoints; referee replay was used only for outcome verification.

The runs used these commands (with the scenario, seed, and output path shown per row above):

```powershell
target/release/ach-runner.exe --scenario examples/platoon-curriculum/training/raid-open-road.json --seed 7 --platoon-policy coordinated --learner-side 0 --out runs/platoon-v4-raid-controls/raid-open-road-7
target/release/ach-runner.exe --scenario examples/platoon-curriculum/training/raid-open-road.json --seed 19 --platoon-policy coordinated --learner-side 0 --out runs/platoon-v4-raid-controls/raid-open-road-19
target/release/ach-runner.exe --scenario examples/platoon-curriculum/training/raid-crossfire.json --seed 7 --platoon-policy coordinated --learner-side 0 --out runs/platoon-v4-raid-controls/raid-crossfire-7
target/release/ach-runner.exe --scenario examples/platoon-curriculum/training/raid-crossfire.json --seed 19 --platoon-policy coordinated --learner-side 0 --out runs/platoon-v4-raid-controls/raid-crossfire-19
target/release/ach-runner.exe --scenario examples/platoon-curriculum/development/raid-ringed-nest.json --seed 31 --platoon-policy coordinated --learner-side 0 --out runs/platoon-v4-raid-controls/raid-ringed-nest-31
target/release/ach-runner.exe --scenario examples/platoon-curriculum/development/raid-ringed-nest.json --seed 43 --platoon-policy coordinated --learner-side 0 --out runs/platoon-v4-raid-controls/raid-ringed-nest-43
```

The requested smoke verification also passed:

```powershell
pwsh -NoProfile -File tools/validate-ach.ps1 -Profile Smoke -OutputRoot runs/platoon-v4-smoke
```

It verified all 26 release scenarios with zero rejected actions and wrote `runs/platoon-v4-smoke/verification.json`. HOLD negatives are checked against continuous per-tick referee control; withdrawal and on-time reinforcement checks remain active.

The pre-existing `runs/platoon-v4-invariance.json` records exact byte equality between the V3 and V4 `actions.jsonl`, `summary.json`, and `referee.json` for each of the Defend, Withdraw, and Legacy controls. The recorded action SHA-256 values are respectively `8cdf91d52587ba70af352b07e10a8ff386560e6a122e7ec028a3c201a7f2c048`, `3435ac62514dcf0c6fd805f7e9b4c7e0df88be6c9343760c6280005c67af200c`, and `7e72985b982e0b7af7eec1e51c9afcafae6abfd600291a345e70674adf15c5cd`.

Evidence exports are under `runs/platoon-v4-raid-controls/`; no new qualification claim is made for the assessment partition.
