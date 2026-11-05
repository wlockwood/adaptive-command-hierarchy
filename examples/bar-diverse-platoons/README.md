# Diverse platoon practice cases

These flat-map MiniBAR scenarios exercise changed travel directions, mixed unit roles, and enemies first encountered during an approach. They are experiments with BAR-backed unit data, not full BAR matches. Follow the repository [setup instructions](../../README.md) first; commands below run in PowerShell from the repository root.

To watch one exposed diagnostic case with the original competent warm start:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/bar-diverse-platoons/diagnostic/raid-westbound-probe.json --seed 101 --platoon-model models/platoon/safe-tempo-review-2026-10-21.json --learner-side 0 --out runs/diverse-first-look
Start-Process .\runs\diverse-first-look\replay.html
```

Choose a fresh output directory each time; existing outputs are refused. Use **Side 0** in the replay to see the learner's legal contacts. **Referee** reveals the whole world. “Surprise” here means an existing enemy starts outside friendly sight and becomes visible later; enemies do not spawn mid-episode. A scouted factory is a legal mission target, not permission to see all defenders.

Side 0 performs **Raid** (destroy a named enemy asset), **Defend** (protect its asset through the deadline), or **Withdraw** (reach its rally). Raid faces Defend; Withdraw faces a pursuing Raid. The unit roles are Pawn infantry (`armpw`), Centurion guard (`armwar`), Blitz raider (`armflash`), Rocketeer skirmisher (`armrock`), Shellshocker artillery (`armart`), and Flea scout (`armflea`). These labels add no stat bonuses. `armlab` is the factory asset. Coordinates and weapon ranges use world units; the map is 3072 by 1536. For example, Rocketeer range is 475 but sight is 380, so physical destruction can occur without legal confirmation if all scouts die.

Qualification requires both the physical goal and the learner's completed mission report. Raid needs a legally witnessed destruction event; arriving at an empty location afterward does not confirm the kill. A referee success can therefore coexist with a failed learner report.

| Folder | Cases × seeds | Purpose |
| --- | --- | --- |
| `diagnostic` | 4 × 101/103 = 8 | Exposed probes; inspect separately |
| `training` | 4 × 7/19 = 8 | Additional optimization cases |
| `regression` | 4 × 31/43 = 8 | Additional repeatedly checked guards |
| [Original source archive](../bar-diverse-platoon-sources/README.md) | 3 × 7/19 + 3 × 31/43 = 12 | Preserve familiar goals and tick limits |
| `evaluation` | 4 × 211/223 = 8 | Untouched final comparison |

A **case** is a scenario plus one seed. The 28 optimization cases are the 16 new training/regression cases plus 12 originals. Both optimizer partitions are exposed: development cases influence selection and are not independent evidence. “Heldout” means the eight evaluation cases stay out of training, diagnostics, and model selection. Choose and freeze the final policy before running them, then report every outcome without tuning to those results.

The following standard-library Python snippet prints a proposed `TrainingConfig` with seven train and seven development scenarios. It writes no file and launches no training. Paths assume a future config at `examples/bar-diverse-platoons/training-config.json`; keep that location if you save the printed JSON. All scenario and model inputs are tracked, so the mapping works without earlier `runs` artifacts.

```powershell
@'
import json
config = {
    "schema_version": 1,
    "train": [
        "../bar-diverse-platoon-sources/train/00-raid-open-road-favorable-two-defenders.json",
        "../bar-diverse-platoon-sources/train/01-raid-crossfire-moderate-three-defenders.json",
        "../bar-diverse-platoon-sources/train/02-raid-ringed-nest-zplus128.json",
        "training/raid-westbound-stagger.json",
        "training/raid-guard-led-oblique.json",
        "training/raid-north-flank-contact.json",
        "training/defend-reflected-yard.json"
    ],
    "development": [
        "../bar-diverse-platoon-sources/development/00-defend-eastern-factory.json",
        "../bar-diverse-platoon-sources/development/01-raid-ringed-nest.json",
        "../bar-diverse-platoon-sources/development/02-withdraw-southwest-column.json",
        "regression/raid-westbound-rocket-screen.json",
        "regression/raid-oblique-infantry.json",
        "regression/raid-south-flank-guard.json",
        "regression/withdraw-east-column.json"
    ],
    "seeds": [7, 19], "development_seeds": [31, 43],
    "side": 0, "hidden": 8, "reward_profile": "success_time_v1",
    "generations": 32, "population": 16, "workers": 8,
    "seed": 83, "sigma": 0.01, "learning_rate": 0.003,
    "initial_policy": "../../models/platoon/safe-tempo-review-2026-10-21.json"
}
print(json.dumps(config, indent=2))
'@ | python -
```

`hidden: 8` means eight hidden neural-network units. `success_time_v1` prioritizes completing the goal, retaining units, and finishing qualified Raid/Withdraw missions sooner. This is a bounded 32-generation, eight-worker proposal, not approval for an extended campaign. `TrainingConfig` alone does not enforce the campaign's safe-tempo rules: the warm start must complete all 36 exposed cases (28 optimization plus eight diagnostic cases). Selected policies must preserve those completions, per-case loss limits, and timing guards; exact thresholds and launch rules live in the [campaign report](../../agent-board/completed/ACH-1015-diverse-training.md), alongside current results and policy selection. The [initializer screen](../../agent-board/completed/ACH-1016-initializer-screen.md) explains why the original `9ac634…` model was the qualified warm start. The replay example uses that tracked warm start, not a claim about the final best model.

To check reproducibility without running any episode:

```powershell
python -m unittest discover -s tools -p test_prepare_diverse_platoon_curriculum.py
python tools/prepare-diverse-platoon-curriculum.py --out runs/diverse-regenerated-inputs
```

The test command checks hashes and regenerates the inputs in a temporary directory, requiring byte-for-byte equality with the tracked JSON. The generator command writes all scenario/input JSON and the split manifest to your chosen new directory; it does not compare that output itself. The [source archive](../bar-diverse-platoon-sources/README.md) supplies original scenarios; `split-manifest.json` retains their historical paths and hashes. Keep scenario, map, catalog, and split-manifest JSON unchanged after observing outcomes. See [authoring notes](../../agent-board/completed/ACH-1013-diverse-curriculum.md) for geometry and split details.
