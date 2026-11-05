# Terrain and extractor-defense diagnostics

Eight exposed scenarios add actual elevation and movement masks at 20v20 and 10v40 scales:

- High-ground Raid: plateau, graded approach and class-dependent cliff traversal.
- Choke-exit Defend: narrow passage plus a wider independent bypass.
- Supported bypass Withdraw: armed refuge across the same terrain choices.
- Mex-outpost Defend: real extractors, metal sites, solar power and armed support.

`train/*-a.json` and mirrored `development/*-b.json` use seeds 751/757. Mobile counts exclude separately recorded fixed structures. Existing unit records are preserved; new extractor/constructor/solar definitions have source provenance. The constructor is catalog-only, not spawned. These are synthetic maps, not captured BAR maps or qualified construction-training cases.

From the repository root in PowerShell:

```powershell
cargo build --release -p ach-runner --target-dir runs/ach-809/target
& .\runs\ach-809\target\release\ach-runner.exe --scenario examples/bar-terrain-battles/train/high-ground-raid-a.json --evidence metrics --out runs/terrain-raid-review
```

For a replay, use a fresh output path and full evidence:

```powershell
& .\runs\ach-809\target\release\ach-runner.exe --scenario examples/bar-terrain-battles/train/mex-outpost-defend-a.json --evidence full --out runs/terrain-mex-review
Start-Process runs/terrain-mex-review/replay.html
```

The viewer shows height shading/contours, selectable named movement masks and public metal nodes. Red mask cells block the selected class; dynamic occupancy is separate. Metal labels are raw source yields, not per-second income. Actor views share public terrain while hidden entities and referee-only features remain excluded.

`metrics.json` reports `summary.outcomes[*].economy`: actual generated income, spending, overflow and stored stock separately. Initial stock is not generation. Mex sites are authored for nominal 2 metal/s per powered active extractor using the unchanged native factor; placement and generation rules are distinct. The exporter fallback extraction radius is not demonstrated BAR parity. The generator checks snapped FIRST-node reservations; three visible nearby nodes alone are not sufficient.

Validate or generate a separate new bundle:

```powershell
python -B -m unittest discover -s tools -p test_prepare_terrain_battles.py
python -B tools/prepare-terrain-battles.py --out runs/new-terrain-inputs
```

Generation uses a small tracked added-definition fixture and requires no ignored export directory or sibling BAR checkout. Existing output paths are refused.

[Native results and review replays](../../agent-board/completed/ACH-1053-terrain-integration.md) retain failures. Current controllers meet 5/8 goals, with expensive failed raids and withdrawal losses. The tactical service supplies terrain facts/candidates, but the unchanged learned model does not consume them yet. [The outpost plan](../../design-docs/ACH-Terrain-Outpost-Plan.md) separates site/route choice, actual construction, build order/placement, productive defense and abandonment. This bundle's prebuilt extractor defense does not prove any constructor Build action or construction learning.
