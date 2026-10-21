# Experimental platoon policy

`coordinated-ppo-2026-10-20.json` is the latest **unpromoted** Coordinated-execution PPO candidate. The 4,096-iteration campaign completed 73,782 episodes; development selection retained iteration 640. Both development raids still win with losses 4 -> 1 on each seed; defenses win and withdrawals fail, retaining 4/6 goals. All six main-force members survive and record combat-target shots in the two raids. This is development evidence, not held-out qualification, steady convergence or promotion. The final iteration scored worse than the retained checkpoint. [Metadata](coordinated-ppo-2026-10-20.metadata.json), [completion receipt](../../design-docs/qualification/2026-10-20-coordinated-training-complete.json).

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/bar-platoon-curriculum/development/raid-ringed-nest.json --seed 31 --platoon-model models/platoon/coordinated-ppo-2026-10-20.json --combat-execution coordinated --out runs/my-coordinated-ppo
Start-Process .\runs\my-coordinated-ppo\replay.html
```

Synchronized approach was not enabled in that campaign. Older scores below describe their original frozen executors and opponents; the former gradient model scores 17/24 assessment and 11/24 transfer under the current stronger combat/defense executors, as recorded in [combat results](../../design-docs/ACH-Coordinated-Combat-Results.md).

`bar-gradient-imitation-2026-10-20.json` is the Direct-teacher gradient POC on the corrected native splash kernel. It achieves 20/24 assessment and 19/24 transfer goals, matching current Direct. PPO retained this warmstart because no update improved development score. It remains **unpromoted**; withdrawal failures and role-aware execution are open. See [gradient results](../../design-docs/ACH-Gradient-Training-Results.md) and [metadata](bar-gradient-imitation-2026-10-20.metadata.json). This is a different simulator experiment from the overnight and synthetic models below.

`experimental-v4.json` is the development-selected hidden-8 network from optimization seed 1, generation 53. It uses `ach-platoon-features-v1` and the Direct/Screen/Pincer/Regroup action order. One shared policy serves the platoon; squads and units retain their own execution state.

It is **unpromoted**. It passes the original functional assessment at 24/24, with fewer casualties than the qualifying scripted controls. Transfer is 16/24, with all eight ambush withdrawals failing; these exposed synthetic suites do not establish generalization. See [results](../../design-docs/ACH-Functional-Platoons-Results.md) and [metadata](experimental-v4.metadata.json) for provenance and SHA-256. The metadata is descriptive; the runtime validates the network's own schema, dimensions and finite weights.

Run it from the repository root:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/platoon-curriculum/assessment/raid-two-lane-breach.json --seed 53 --platoon-model models/platoon/experimental-v4.json --out runs/my-learned-platoon
Start-Process .\runs\my-learned-platoon\replay.html
```

Use `--platoon-policy coordinated` instead of `--platoon-model` for the scripted fallback. The network file is portable inference data. Training checkpoints additionally bind optimizer/random state, source identities and input paths; they are separate from these weights.

`experimental-v3.json` and its metadata retain the historical model from before assault routing was corrected. Its [archived results](../../design-docs/ACH-Platoon-v3-Results.md) are a different execution experiment; do not attribute its scores to v4 or resume its training checkpoint against newer sources.

The BAR-backed overnight run is a separate experiment. Its development-selected `bar-overnight-2026-10-20-rejected.json` is **rejected for deployment**: it completes fewer assessment and transfer goals than Direct. It is retained for reproduction only; see [overnight results](../../design-docs/ACH-BAR-Overnight-Results.md) and its metadata. Do not confuse it with the synthetic v4 model above.
