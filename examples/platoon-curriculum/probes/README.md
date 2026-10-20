# Goal-pair behavior diagnostics

`goal-pair-raid.json` and `goal-pair-defend.json` have identical physical spawns, map, catalog, resources, timing, seed and sensors: six mixed combat units and one factory asset per side. They were frozen before their outcomes were run, after selection of the v3 experimental policy. They are outside all optimizer/development partitions.

The first pairs a blue named RAID with red DEFEND on the red factory; the second pairs blue DEFEND with red RAID on the blue factory. Goals change for both sides to keep objectives competing. This is a behavior diagnostic, not a causal neural ablation, sealed evaluation or replacement for the declared performance gate.

With the final `models/platoon/experimental-v4.json`, seed 61, both blue objectives succeed with zero rejected actions: RAID destroys the opposing factory with two combat survivors, and DEFEND preserves its factory at full health with three combat survivors. The RAID actor still reports evidence unavailable although the referee confirms destruction. These are post-selection diagnostics on the corrected executor, separate from the earlier v3 observations.

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/platoon-curriculum/probes/goal-pair-raid.json --seed 61 --platoon-model models/platoon/experimental-v4.json --out runs/my-goal-pair-raid
```
