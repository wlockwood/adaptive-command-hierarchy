# Run multiple platoons in MiniBAR

Start with the [review playbacks and results](../design-docs/ACH-Multiple-Platoons-Results.md). They show one side raiding an opposing factory while another platoon protects its own base. A reserve remains under Operations until allocated. The opponents have simultaneous Raid and Defend objectives too.

From the repository root in PowerShell, build the current source and run one example into a new output directory:

```powershell
cargo build --release -p ach-runner --locked --offline --target-dir runs/ach-809/target
.\runs\ach-809\target\release\ach-runner.exe --scenario examples/bar-multiple-platoons/scenarios/A-m1-s1-adaptive.json --out runs/my-team-demo
Start-Process runs/my-team-demo/replay.html
```

Choose a fresh output name each time. `--evidence metrics` writes compact results without a replay. The matching fixed-control scenario is `A-m1-s1-fixed.json`; its forces and tactical settings are identical, with reserve allocation disabled. These are finite demonstrations with several faction mixtures. Their sizes are examples, not fixed future training cases.

The replay starts with legal team knowledge. Use **Inspect platoon** to select its mission, squads and decisions. Other platoons and shared contacts stay visible. The hierarchy distinguishes reserves, transfers and losses. At the final tick, switch to **Referee** for separate physical objective results, actor confirmation and team resource totals.

In a scenario, `teams[side]` replaces that side's legacy `bots[side]`. Each platoon names its initial members and target, has an objective region, assembly region, priority and desired combat value. Every initial combat unit belongs to exactly one platoon or reserve. Child settings require an explicit zero `budget`, reinforcement production disabled and no sampled/teacher rollout. Initial named enemy targets must be legally disclosed. Supported objectives are Raid/Destroy and Defend/ProtectUntil.

`reserve_by_shortfall` sizes a shortfall using observed health-adjusted metal + energy/60. Armed reserves need a known movement class, body-clear route and ETA before deadline. Transfer ownership advances its epoch; native movement/fire resets must both be acknowledged before the receiving platoon can command it. An allocation or ETA is not physical arrival; the log reports observed arrival separately.

The current trainer rejects team scenarios. Continue single-platoon training through the existing campaign workflow. Learned Operations, flexible objective allocation and economy/construction execution are later milestones; this baseline should be reviewed before a long Operations training run.
