# ACH-845: frozen motion input preparer

Added `tools/prepare-motion-experiment.py` using only the Python standard library, with usage in `examples/bar-motion-experiments/README.md`. It generates new self-contained inputs; it does not build, execute episodes, launch training, or freeze executables.

Required options are `--mode nominal|turn-aware|approach|combined` and `--out NEW_DIRECTORY`. Defaults locate the repository's `examples/bar-formation-combat/ppo-headroom.json` and `models/platoon/geometric-headroom-candidate-2026-10-20.json` relative to the tool, independent of the caller's working directory. Explicit `--base-config` and `--initial-policy` paths follow the caller's working directory; scenario paths follow the base file and resource paths follow each source scenario.

Only `bots[base_config.side]` is changed (side defaults to 0). Nominal removes the learner's two experiment keys; other modes explicitly set both settings, so a preexisting learner experiment cannot silently survive selection of a different mode. Opponent settings, missions, geometry, units, stats and hyperparameters remain semantically identical. Historical learners reject nondefault experimental modes rather than producing silently ignored flags.

Output layout is `ppo.json`, byte-identical `initial-policy.json`, index-prefixed scenario files under `train/` and `development/`, and catalog/map files under `inputs/` deduplicated by SHA-256 content hash and resource kind. All runtime input references are relative. `receipt.json` records source HEAD, tool hash, source file hashes/roles, source-to-output scenario mapping, learner side, chosen/effective flags, and hashes of every generated input except the receipt itself. Absolute source paths are provenance only. Source HEAD can have working-tree edits; executable/source qualification remains root's separate freeze step.

The tool reads and validates inputs before creating the exclusive output directory. Existing directories/files are refused; duplicate/overlapping source scenarios, missing learner bots, invalid partitions and missing resources are rejected. No existing output is cleaned or overwritten.

## Verification

TDD RED: the bounded scratch test harness first failed because the requested tool did not exist. After implementation, `python -B runs/ach-845-preparer-checks/test_preparer.py` passes four stdlib tests:

- All four modes against the actual 11-scenario base, invoked from a foreign working directory. Exact JSON comparisons allow only learner motion flags, resource references and PPO input paths to differ; every other hyperparameter/objective/opponent/stat remains equal.
- All four modes against two custom scenarios with learner side 1 and preexisting experimental flags on both sides. The opponent retains its flags; only the learner receives the selected override/removal.
- Moving each generated full-base bundle preserves valid local PPO/scenario/resource references and all recorded output hashes. The 11 scenarios share exactly two copied native input files; model/catalog/map bytes equal the source files.
- Existing-output refusal leaves every prior file/hash unchanged. A Historical learner with nondefault motion is rejected before an output directory is created.

The harness verifies source hashes, every output hash, output hash coverage, relative runtime paths, source HEAD presence, unchanged policy bytes and semantic scenario equality. A retained 11-case combined bundle is under `runs/ach-845-preparer-checks/combined-inputs`; its receipt provides actual source/output hashes. `--help` was checked. No Cargo command, native episode, training, assessment, transfer or promotion occurred in this task.

The earlier untracked 33 experimental example fixtures were not touched. Owned tool/README/report are ready; ownership returned for integration.
