# ACH-1308 report: contested Defend panel generator

Worker: Claude board_1308. Status: source delivered, awaiting root review. No
native, Cargo, training, staging or commit action was taken.

## Changed paths (new files only)

- `tools/prepare_contested_defend_panels.py` (generator, importable and CLI)
- `tools/test_prepare_contested_defend_panels.py` (17 tests)
- `agent-board/ACH-1308-report.md` (this report)

`tools/prepare-procedural-battles.py` and `tools/movement_terrain.py` are loaded
read-only via `importlib` and are not modified. A test hashes both files before
and after a build and records those hashes in the bundle manifest.

## What it does

Every case is a side-0 (learner) Defend. The generator calls the unmodified
`encounter()` with an odd index (`2*i+1`), which makes side 0 the protected-asset
owner, then post-configures and validates the case.

- Attacker (side 1, `mission: raid`): `platoon_policy: coordinated`,
  `combat_execution: coordinated`, `raid_plan_mask: assault_only`, `rally` at the
  centre of its own mobile spawn formation, and `terrain_navigation: shortest`
  on ridge and choke maps (omitted on flat). The defender is set to the same
  policy and navigation explicitly, so parity does not depend on upstream.
- `pressure_ratios` (default `1.25, 1.5, 2.0`, each within `1.0..4.0`) cycle by case
  index. The attacker mobile force value is that multiple of the defender's within
  `tolerance` (default 0.15), via `sample_pressure_match`, which reuses upstream
  `budget_roster`.
- `engagement_gap` (default `[640, 1024]`, bounds `256..1792`) replaces the default
  1024..1792 formation gap. A `random.Random` subclass intercepts exactly the
  `randint(1024, 1792)` call inside `encounter`. A call counter makes the build
  raise `RuntimeError` if upstream stops drawing the gap that way. The lower bound
  widens automatically so large bodies and the differential shelf stay clear.
- Per-partition seeding: `sha256("ach-contested-defend-v1:seed:partition:index:attempt")`
  (a domain disjoint from upstream `case_seed`). Panels are `train`, `development`
  and `final`, each with its own count (defaults 128/32/32). Panel contents depend
  only on the seed, partition and index, so a final-only bundle reproduces the final
  panel of the full bundle byte for byte.
- Isolation: the build raises if any generation seed or scenario SHA-256 is shared
  between train/development and final, or between train and development. The result
  is recorded in `manifest.json` under `isolation`.
- Validation per case (`validate_case`): upstream `validate_layout`; radar coverage
  for the asset; map and scenario dimensions agree; passability layers equal a fresh
  `movement_terrain.passability_from_height`; every spawn footprint (centre cell for
  fixed assets) and both rallies are on passable cells of that unit's movement
  class; `validate_bot_config` on both bots; defender rally equals the asset; gap
  within the effective range. An infeasible draw is redrawn from the derived seed
  with `attempt + 1` (up to 32 tries, then `ValueError`) and the attempt is recorded.
- `validate_bot_config` is a Python mirror of the `BotConfig` field set (`deny_unknown_fields`)
  and the `HierarchyBot::new` rules that apply: terrain navigation or positioning needs a
  non-legacy policy and coordinated engagement. A test compares the field and enum
  vocabularies with `crates/ach-core/src/runtime.rs`, `terrain_navigation.rs`,
  `terrain_positioning.rs` and `contracts.rs` (read-only, skipped if absent). Nothing was
  loaded into a Rust `BotRuntime`; that would need Cargo.

Usage:

```
python -B tools/prepare_contested_defend_panels.py --catalog CATALOG.json --out NEW_DIR \
  [--pools P] [--seed 1308] [--train-cases 128 --development-cases 32 --final-cases 32] \
  [--max-units 128] [--pressure-ratios 1.25,1.5,2 --engagement-gap 640 1024] [--config settings.json]
```

Output layout matches the default procedural bundle (`train/`, `development/`, `final/`,
`inputs/`, `manifest.json`). Set a panel count to 0 to emit panels in separate bundles
(for example, keep `final` out of the training package).

## Verification (exact commands)

```
cd d:/code/BAR/adaptive-command-hierarchy
python -B tools/test_prepare_contested_defend_panels.py
```

Result: `Ran 17 tests in ~1.7s`, `OK`. Python 3.10.11. No other test file was run.

Mutation checks in a scratch copy under the session scratchpad (outside the repo): removing
`assault_only`, ignoring the gap, dropping `terrain_navigation`, and disabling the isolation check
each made tests fail or error.

## Optional structural smoke (not a win-rate measurement)

Real catalog `runs/ach-1059/export-qualified/catalog.json` (read only), default pools, seed 1308,
default 128/32/32 panels, output in the scratchpad directory only:

- 192 cases built in about 1 s. 188 used attempt 0 and 4 needed a redraw (attempt 1).
- Two builds had identical `outputs` hashes (386 files). Isolation counts were all zero.
- Terrain mix: 125 ridge, 62 flat, 5 choke.
- Achieved enemy/own value ratios spanned 1.06..2.29 (targets 1.25/1.5/2.0 within 15%; the
  spread comes from that tolerance). Measured gaps were inside `[640, 1024]`.

## Not run

- Cargo, `ach-train`, any native World/episode, calibration, campaign, or `HierarchyBot::new` itself.
- The whole tools test suite, or any other test file.
- No measurement of the initial Defend win rate. The 40%-75% band is recorded in the manifest
  as an objective with `measured: false`. The default ratios and gaps are unvalidated starting
  points; confirming or tuning them needs a separately approved finite native smoke on an
  isolated development panel (not on `final`).

## Limits and notes for root

- Choke maps are rare under the short gap: 5 of 192 in the smoke. Upstream `encounter` demotes
  choke to ridge when any body is within 256 of the map midpoint, and short gaps trigger that
  more often. Fixing it needs an upstream change, which this task forbids. If choke coverage
  matters, widen `engagement_gap` or add a follow-up.
- Redraws on infeasible cases mildly reshape the unit-count distribution. Attempts are recorded.
- Passability is the binary corner-slope approximation from `movement_terrain.py`, not Recoil
  terrain resampling. The footprint check is a conservative axis-aligned box.
- Only Defend episodes are generated; there are no raid-owner episodes. A policy trained only on
  these panels sees no learner-side Raid.
- Integration: wiring the panels into `overnight_fixed_training.py` (or any campaign
  preparation) is root's decision and is not done here. A frozen package would need this file
  copied beside `prepare-procedural-battles.py` and `movement_terrain.py`, along with
  `fixtures/bar-ground-movement-v1.json`.
- There is no `AGENTS.md` at `adaptive-command-hierarchy/`; the board rules in
  `agent-board/AGENTS.md` were followed. The parent `d:/code/BAR/AGENTS.md` covers BAR unit-definition
  work and was not read, as this task touches no unit definitions.
