# ACH-1109 report: Armada opening source catalog

Status: delivered for review. Owner Claude. No Cargo, native simulation, training, sibling-file or frozen-input change. Nothing here is native-qualified.

## Delivered

| File | Role |
| --- | --- |
| [tools/prepare-opening.py](../../tools/prepare-opening.py) | Exporter. Writes only `catalog.json`, `provenance.json`, `flat-map.json`; refuses any repo path outside `examples/bar-opening/`, refuses dirs holding other files. |
| [tools/test_prepare_opening.py](../../tools/test_prepare_opening.py) | 46 pure tests (synthetic Lua + the real BAR checkout). |
| `examples/bar-opening/inputs/{catalog,provenance,flat-map}.json` | Generated, byte-reproducible (`--check`). |

```
python -I tools/prepare-opening.py            # regenerate
python -I tools/prepare-opening.py --check    # exit 0 if the committed inputs equal a fresh export
python -I tools/prepare-opening.py --require-all   # refuse if any requested unit is unreachable (exits 2 today: armart)
python -I tools/prepare-opening.py --units ... armvp # extend the requested set
python -I tools/test_prepare_opening.py       # Ran 46 tests ... OK
```

Receipts (sha256): catalog `7bec756c…704e81`, provenance `5e196fd4…2c92d52`, flat-map `4f8e2010…c8bd1`, exporter `bcec33ff…4259e`. BAR source commit `138018b6b2005cac07b4389d750c9d1f0273c0a4`, no tracked-source modification in `units gamedata scripts objects3d modoptions.lua`. Frozen `examples/bar-terrain-battles/inputs/catalog.json` stays `14664bd2…800b2cf` (also asserted by a test). The generated `provenance.json` carries the full hashes, plus per-unit source/script/wreck-model hashes and the four MiniBAR helper hashes.

## What the export contains

Native hello catalog (`catalog_version 2`, `starting_resources` 1000/1000), produced with the already-qualified helpers `prepare_from_replays.unit_entry` / `make_catalog` / `unit_db`, so movement, weapon timing, sensor, wreck and economy fields match the existing exporters. Twelve units: `armcom armmex armsolar armlab armck armflea armpw armwar armrock armllt armrad armguard`.

Verified from source and asserted by tests: commander 2 M/s +30 E/s, storage 500/500, build speed 300, distance 145, cost 2700 M / 26000 E, `commanderbot`; solar 155 M, **0 E**, `energy_upkeep -20` (negative upkeep is production), footprint 5x5 and yardmap; mex 50 M / 500 E, `extracts_metal 0.001`, upkeep 3 E, 4x4 yardmap; lab factory 6x6, build speed 150; builder `armck` with `armguard` in its menu (the commander cannot build it).

Build menus: `read_menu` implements Lua 5.1 constructor order (positional entries beat `[n]` keys) and BAR's `table.getUniqueArray` (integer keys only, sorted, lowest index wins, gaps vanish, unknown unit names dropped). Mixed, named, non-integer or `[0]` menus are refused. The commander's list is sparse (`[19]` absent) and yields 26 entries; the exported menu is that list filtered to exported units, in source order, with every omitted option and its reason in `provenance.units.*.omitted_options`. `armlab` exports `armck armpw armrock armwar armflea`; `armrectr armham armjeth` are recorded as omitted.

Closure is computed from `armcom` over the requested set. **`armart` is unreachable**: it is built by `armvp`, which is not in the requested set. It is excluded and listed in `unreachable_units`. Adding `armvp` to `--units` makes it reachable (tested; adds a tank movement class). That is a scope decision for root.

Mod options: the exporter does not run `alldefs_post.lua`, so it checks 36 BAR defaults are neutral (all multipliers 1, `evocom` false, `comrespawn` default `evocom` which is inert while `evocom` is false, unit-restriction and rework flags false) and refuses otherwise. `startmetal/energy` and storage defaults are all 1000 and are recorded.

## Findings that changed the export

1. **Commander sea laser never fires on land.** `ARMCOM_lus.lua` `AimWeapon` returns false for `uwlaser` unless `BelowWater(rloarm)`. Exporting it as an ordinary weapon would add 200 damage per 0.3 s that BAR never delivers. It is excluded on a land-only catalog, and the exporter re-verifies the script text on every run and refuses if the gate disappears.
2. **Commander DGun** (`weapontype DGun`, command-fire, 99999 damage) is excluded and declared. Only the 75-damage laser remains in `armcom`.
3. **`armguard` is a smart-select triple.** Mount 3 is a zero-damage trajectory probe, mounts 1 (low) and 2 (`hightrajectory`) are alternates. BAR's `unit_weapon_smart_select_helper.lua` and `armguard.bos` fire exactly one and block bonus shots while the other reloads. The existing exporters would export all three as independent weapons (double fire plus a dummy). This export keeps the priority weapon only and declares the other two. Cost: no lob over an obstructed line, which matters for Stage D hill/plasma work. Root decides if a mode switch is needed in native.

Other selected unit scripts (`armpw armwar armrock armflea armllt`) were grepped for aim gates; their only `return 0` hits are decal helpers. `armguard.bos` aim gates are the smart-select ones above. This is a grep, not a full script audit.

## Flat map

`flat-map.json` is a canonical `MapSource` (`source_version 1`), the schema `MapSource::from_json` accepts and `prepare_from_replays.flat_map_source` already emits, so no new schema. 4096x4096, flat height 10, no water, all-passable 64-elmo masks for each mobile movement class in the catalog (`bot2 bot3 sbot2 commanderbot`), six nodes in two point-reflected clusters (A: (768,768) (768,1920) (1920,768); B mirrored), every node `yield_value 2000` (= 0.001 x 2000 = 2 M/s). All pairwise distances exceed 1000 (the closest is 1152), so no extractor site is within the 500 range of two nodes. Node order is authored A then B and preserved. No start positions, scenarios or runner config are written.

## Declared limits (all in `provenance.json`)

`approximations` (7): armmex `extract_range 500` is an exporter fallback (the unit file has no `extractrange`; BAR takes it from the map), armguard priority-mode only, plus global notes (gravity 130 / averaged missile speed / instant aim fallback from `make_catalog`, `level_ground` false, codename as display name, specialised target categories, starting-storage semantics). `unsupported_mechanics` (41): excluded weapons above; `explodeas`/`selfdestructas` for every unit (a destroyed commander does not explode or damage neighbours here), `autoheal`, `damagemodifier` (solar takes full damage), capture, terraform, manual fire, unit-level reclaim immunity; commander cloak is exported as data but marked unqualified. Elevation-range (`elevation_range_v1`) is not enabled, matching the existing catalogs.

BAR resets total starting storage to 1000 after the commander is created; MiniBAR adds the commander's 500/500, so the runner must configure and qualify explicit totals. This export only declares 1000/1000.

## Not done / for root

- The catalog and map were not loaded by the native binary (no Cargo or native call was authorized). The first native step should be `--compile-map` on `flat-map.json` and a catalog load, which is not an episode but should be registered if it steps a world.
- Decisions: whether to add `armvp` (and therefore `armart`, tank masks); armguard backup-mode handling; death-explosion export before commander loss is treated as catastrophic.
- Exporter tests prove the export, not BAR fidelity in MiniBAR; no native qualification is claimed.
