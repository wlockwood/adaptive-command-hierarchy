# Compare withdrawal approaches

The native runner supports two scripted approaches to the same withdrawal rally. `threat_aware` is the existing default; it can insert a waypoint around an identified line-of-sight threat. `direct` keeps the executor's pre-arrival proposals. Both retain the same post-arrival escape and stop behavior.

From the repository root:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/bar-platoon-curriculum/training/withdraw-west-rally.json --seed 7 --platoon-policy coordinated --withdrawal-approach threat_aware --out runs/withdraw-detour
cargo run --release -p ach-runner --locked -- --scenario examples/bar-platoon-curriculum/training/withdraw-west-rally.json --seed 7 --platoon-policy coordinated --withdrawal-approach direct --out runs/withdraw-direct
```

Use new output directories. `--learner-side 1` applies the override to side 1. The manifest records the selected approach; the opponent stays unchanged. The control requires a nonlegacy platoon and cannot be mixed with inspection or comparison modes. Scenario JSON can also set the bot's `withdrawal_approach` field. Omitting it preserves the previous default and serialization.

This changes routing, not the goal. Every surviving combat unit must still reach the existing 24-unit arrival circle by the deadline, and qualification still requires at least 75% of the initial combat force to survive. The learned withdrawal mask still permits only Regroup; selecting an approach here is a scripted control rather than a learned decision.

The first matched training/development comparison completes 2/6 cases with either approach. Neither improves the current retained-goal result. Crowding and arrival behavior remain the prerequisite to useful withdrawal learning. See [the measurements and limits](../design-docs/ACH-Movement-Withdrawal-Results.md).
