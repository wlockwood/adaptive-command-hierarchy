# Independent attack waves

Use attack ladders to measure how much force a completed layout can withstand on a specified mission. Each wave starts a **fresh native world** with the original buildings, full health, weapon state, economy and attack force. Destroyed walls and extractors return too. This measures independent attacks; it does not simulate repair time or carry survivors forward.

First build the evaluator as described in the [main guide](README.md). From the repository root, run this bounded example:

```powershell
python tools/evaluate-defense-ladders.py --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-defense-ladder --archetype raiders --counts 1 2 4 8 --template-id smoke-01 --template-id smoke-04 --seeds 31 47 --max-calls 24 --sample-stride 90
```

This tests one LLT (`smoke-01`) and one HLT (`smoke-04`) on the first synthetic training case. It attempts 24 battles: four force sizes, two seeds, and one shared no-defense control plus two layouts. Outputs require a fresh directory. Every native attempt is preregistered and consumes the finite call budget, including failed or unqualified attempts. The entire planned upper bound must fit before any process starts. Existing fixture files, campaigns and models are not changed.

The default packet counts are 1, 2, 4 and 8. A packet is one Pawn for `raiders`, one Stumpy for `assault`, one artillery vehicle for `artillery`, or a Pawn/Rocketeer pair for `mixed`. Repeat `--archetype` to select several; omitting it selects all four. Repeating packets preserves composition while increasing actual cost. Every configured size runs even after a break, so nonmonotonic outcomes remain visible. Extend the ladder or use denser counts near a break, for example `--counts 1 2 3 4 6 8 12 16`, with an explicitly sufficient call budget. No result at an untested size is inferred.

Costs retain separate metal, energy and build work. `metal_equivalent` is metal plus energy times `--energy-to-metal` (default 1/60, as specified by the user). Build work stays separate. Cost is measured from the actual source definitions, rather than a requested budget rounded to an unknown composition. Older frozen experiments retain their recorded 0.02 conversion.

## Real terrain

Prepare the preferred map manifests using [the real-map workflow](REAL-MAPS.md), then pass one to the same command. For example, with the All That Glitters plateau inputs prepared there:

```powershell
python tools/evaluate-defense-ladders.py --manifest runs/my-glitters-open-cases/manifest.json --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-glitters-ladders --archetype raiders --archetype mixed --counts 1 2 4 8 --max-cases 2 --template-id smoke-01 --template-id smoke-04 --seeds 31 47 --max-calls 96 --sample-stride 90
```

Use the uphill manifest to test the other approach. Supreme Isthmus uses map-specific template IDs: `isthmus-diagonal-05` is one LLT and `isthmus-diagonal-07` is one HLT. The command accepts repeated `--case-id` and `--template-id` filters; explicitly selected cases retain their original train/development/holdout labels. This command evaluates fixed templates and never selects a training winner.

Starting slots follow the case's original approach. Larger forces fill that row, then additional rows behind it, separated by `--row-spacing` (default 96 world units). Smaller forces are prefixes of larger forces within a ladder. The native evaluator rejects terrain/body-clearance problems and illegal placements; the driver does not silently move units to make a wave work. Large waves can therefore exceed the usable staging area before breaking the defense. Fix the declared case geometry and prepare a new study when necessary. All entities together must fit the native 128-entity limit.

## Read the results

`summary.json` contains a separate `ladders` entry for every map case, defense and attack packet. Its `waves` retain costs and individual seed outcomes, with links through filename labels to the raw native inputs/results. Economic `fitness` remains available per trial alongside casualties, income and delay in the native result. Inspect a battle using the [existing inspector](README.md).

A protection mission fails on the **first loss of any requested extractor**, regardless of which deposit is richest. A denial mission fails on the **first region entry**, even if the entering unit subsequently dies. Economic fitness still distinguishes how much income was preserved and whether spending was worthwhile. Defense destruction alone does not determine mission failure.

| Outcome | Meaning |
| --- | --- |
| `resisted` | Every requested seed passed; every paired no-defense control was qualified and failed the mission. |
| `broken` | At least one qualified defense trial failed the mission. A missing control prevents economic comparison, but does not erase the observed loss. Individual seed outcomes remain available. |
| `unchallenged` | The layout and its control passed, so this attack did not establish added defense capacity. |
| `unknown` | Required evidence was missing, failed, unqualified, or mixed with unchallenged results. |

`largest_resisted` is the most expensive force resisted on every requested seed. `cheapest_breaking` is the cheapest observed qualified failure on any seed. Either may be null. `lower_bound_only` means no break was observed; it does not mean the layout is invincible. A passing force above a cheaper breaking force sets `nonmonotonic: true`; those two observations must not be treated as a monotonic threshold. `incomplete` preserves missing controls or missing/unchallenged evidence even when a qualified break was observed elsewhere. `exact_breaking_point` is always false: the experiment reports observed capacities at declared sizes and a finite horizon.

Results apply to the declared terrain, approach, horizon, attacker controller, composition and seeds. Long-range attackers currently use the same conservative evaluator policy; they are not competitive siege micro. Archive movement masks remain approximate. Continuous waves, repair bots/turrets, repair resources and recovery time are a later endurance experiment.
