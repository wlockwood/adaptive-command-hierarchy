# Motion experiment inputs

Prepare a self-contained input directory for one motion experiment:

```powershell
python tools/prepare-motion-experiment.py --mode turn-aware --out runs/my-motion-inputs
cargo run --release -p ach-train --locked -- --gradient-config runs/my-motion-inputs/ppo.json --out runs/my-motion-training
```

`--out` must name a new directory. The default PPO config is `examples/bar-formation-combat/ppo-headroom.json`; the initial policy is `models/platoon/geometric-headroom-candidate-2026-10-20.json`. These defaults resolve from the tool's repository even when invoked from another working directory. Optional `--base-config` and `--initial-policy` paths resolve from your working directory.

| `--mode` | Learner travel prediction | Learner station ordering |
|---|---|---|
| `nominal` | nominal | stable |
| `turn-aware` | turn_aware | stable |
| `approach` | nominal | approach |
| `combined` | turn_aware | approach |

Only the learner bot selected by the base config's `side` (default 0) receives these settings. Nominal removes its two experiment keys. Opponent settings, missions, units, stats, and PPO hyperparameters are preserved. Nondefault motion settings require coordinated or synchronized execution.

The output contains `ppo.json`, `initial-policy.json`, indexed scenarios under `train/` and `development/`, and byte-identical catalog/map files under `inputs/`, deduplicated by content hash. Runtime input paths are relative, so the whole directory can be moved. Use `ppo.json` as the training config and the copied development scenarios for ordinary evaluation.

`receipt.json` records the mode, learner side, flags, source HEAD, source paths/hashes, and hashes of every generated input file. Its absolute source paths are provenance; running the prepared inputs does not require those originals. Freeze the intended executables separately. Preparation does not build or launch training, and experimental modes have mixed native evidence; the qualified runtime defaults remain nominal/stable.

The preparer also supports an independent learner-only `--travel-formation assigned|line` override; see [efficiency experiments](../bar-efficiency/README.md). Line remains experimental and failed native safety gates.
