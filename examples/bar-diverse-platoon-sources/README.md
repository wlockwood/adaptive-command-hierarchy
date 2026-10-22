# Diverse platoon source archive

This tracked archive makes `tools/prepare-diverse-platoon-curriculum.py` reproducible without the ignored `runs` directory. Its six scenarios and two resources are byte-identical copies of the exposed ACH-1007 frozen inputs. `source-index.json` preserves their original train/development ordering and seed pairs. It contains no policy or training instructions.

Scenario resource paths resolve inside this directory, so any guard can also be passed directly to a compatible ACH runner. For example, use `train/00-raid-open-road-favorable-two-defenders.json` with seed 7 or 19. This archive does not build or bundle a native runner.

The existing diverse-curriculum manifest retains its historical `../../runs/ach-1007/frozen/...` guard paths and hashes. Those paths record frozen provenance; they are not rewritten. On a clean checkout, resolve each through `archived_guard_path()` in the generator, which maps that exact prefix to this archive. The static tests verify every guard's original SHA-256 and both resolved resource hashes, then regenerate the entire curriculum byte for byte, including its manifest.

The archive contains only exposed optimization scenarios. It adds no evaluation case and changes no frozen scenario, model, goal, cap, resource, reward, or runtime flag.
