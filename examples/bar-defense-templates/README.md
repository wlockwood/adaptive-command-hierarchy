# Defense template experiments

This is ACH's separate offline search for completed defensive layouts. It tests two missions: **protect specified metal extractors** and **prevent attackers entering a specified region**. It searches building composition, clear spacing, barrier spacing, setback, rotation and position. This is parameter search, not neural-network training, and it does not change ACH's in-game policies.

To find which attack sizes a fixed layout resists, use the separate [independent attack ladders](ATTACK-LADDERS.md). They increase force cost, reset the entire scenario between waves, and retain mission outcomes and economic fitness at every tested size.

The larger [budget campaign](BUDGET-CAMPAIGN.md) enumerates every cost-bounded LLT/MLT/HLT/MRPC gun mixture, tests affordable teeth/wall variants, and scales attacks through thirty medium tanks of resources. New resource budgets use **metal + energy/60** with a separate build-work cap.

For the user-selected terrain contrast, see [Supreme Isthmus and All That Glitters](REAL-MAPS.md): source archive preparation, actual deposit clusters, diagonal choke layouts, open plateau and uphill approaches.

From the ACH repository root, with the Rust/Python and sibling MiniBAR setup described in the [main README](../../README.md):

```powershell
cargo build --release -p ach-minibar --bin ach-defense-template --locked --target-dir runs/ach-809/target
python tools/prepare-defense-templates.py --check
python tools/train-defense-templates.py --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-defense-smoke --sample-stride 30
```

Use a fresh output directory for each run. The default smoke study attempts at most 24 native evaluations: 12 templates on two cases, each with a fixed seed and a 60-second horizon. Other case specifications declare their own finite horizons. Inputs, scores, rejected placements and failures are retained. `summary.json` contains the rankings; `receipt.json` records costs, scoring weights, executable/input hashes and the planned call limit. `ledger.jsonl` registers every attempted native evaluation before execution. Frozen qualification directories under `runs/defense-template-*` belong to the research record; do not reuse them.

To inspect a sampled result, pass its matching files to:

```powershell
python tools/inspect-defense-template.py --input runs/my-defense-smoke/00019-choke-rich-pair-deny_region-31-smoke-05.input.json --result runs/my-defense-smoke/00019-choke-rich-pair-deny_region-31-smoke-05.result.json --out runs/my-defense-smoke/inspect.html
Start-Process runs/my-defense-smoke/inspect.html
```

List available pairs with `Get-ChildItem runs/my-defense-smoke -Filter '*.result.json'`. Each result has a matching `.input.json` with the same filename stem. The filename above belongs to the default smoke recipe; use the listed names for a different recipe.

The inspector is an offline referee view with terrain, metal deposits, buildings, attackers and a time slider. It shows all units; its information never enters the attacking policy. Sampling adds trajectory data but does not change the simulation.

## Templates, terrain and metal

The source-backed Armada catalog contains the ordinary extractor, light laser tower (LLT), medium laser tower (`armbeamer`), heavy laser tower (HLT), dragon's teeth and several ground attackers. Initial recipes include no defense, teeth alone, individual turret types, mixtures, and turrets with teeth. Native building footprints use **16-elmo blocks**, where an elmo is the game's world-distance unit. Clear gaps are measured between footprints before native placement snapping. Placement may reject a rotated, crowded or steep layout; the search records that result and never quietly moves or removes a building.

The controlled bundle has 20 explicitly synthetic maps and 40 mission cases. Each terrain family has a single 1.0-metal/s deposit, a pair of 8.6 deposits, a varied triangle, and an irregular five-deposit cluster. Terrain families cover flat ground, a choke, a hill, a depression and a cliff. Node values retain native resource units: a source extractor's `extracts_metal` multiplier converts them to metal per second. Different nodes are not summed into every extractor.

The current controlled attacks are four Pawns (`armpw`) with one combat seed. Additional source-exported attacker definitions are available, but varied force composition, flanks, attack timing and multiple seeds must be added before claiming general defense quality. Special cloaked/armed extractors and actual constructor scheduling are deferred.

## Costs and fitness

Every candidate is compared with **no defense on the same map, mission and seed**. The search can select zero spending. It retains separate metal, energy, build-work and actual operating-energy measurements. New runs value energy at **1/60 of metal**, as specified by the user; build work stays separate. Earlier frozen results retain their recorded 0.02 conversion.

- Protection benefit is additional gross metal generated, plus extractor metal value saved and additional attacker metal losses.
- Denial benefit is additional time until first entry, valued at 2 metal equivalents per second, plus 100 for each prevented unique attacker entry and additional attacker metal losses.
- Both subtract the entire installed metal and converted energy cost, plus additional operating energy relative to the control. Installed cost is charged even when every defense survives. Defense losses are reported separately rather than charging the same investment twice.

Damage, survivor identities, launch participation and build work remain on the scorecard. Damage alone does not earn fitness. Adjust budgets and weights using `--help`; the receipt preserves the choices. Completed structures are supplied at the start, with a common 1,000-metal/1,000-energy bank and 500 energy/s of external power. Power infrastructure and building time are outside this first evaluator; their costs must be tested in a later construction stage.

Richness affects the value of income preserved. Accessibility affects the matched control: a naturally unreachable site receives no incremental protection credit. Every ten seconds, an independent diagnostic checks attackers that have barely moved. If a larger route search finds a usable path forward, the episode becomes **unqualified**: a movement failure must not look like successful defense. Results identify these cases with `fitness_qualified: false` and `route_stalled_attackers`. This is a bounded diagnostic, not proof that every other route is correct.

A launch is one native weapon salvo event, potentially containing several projectiles. If a firing defense dies during a tick, its final launch counter can disappear before sampling. Exact `defense_shots` and `firing_defenses` then become `null`, with observations retained in `defense_shots_lower_bound` and `firing_defenses_lower_bound`. Fatal-tick region crossings use wreck positions; `unresolved_entry_deaths` also makes denial fitness unqualified when final positions are unavailable. Continuous-metal extractors with overlapping extraction disks are rejected until shared extraction-depth accounting is supported.

For a broader bounded search:

```powershell
python tools/train-defense-templates.py --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-defense-search --mode search --max-calls 432 --max-cases 16 --max-candidates 24 --evaluate-splits
```

Search preserves the starter recipes, removes duplicate placement geometry, and spreads additional samples across the parameter grid. Whole terrain families are separated: flat/choke for training, hill for development, depression/cliff for held-out transfer. The global training ranking uses the arithmetic mean of each candidate's fitness over all selected training cases and seeds; every one must have a qualified result. Transfer evaluates that fixed winner; it does not select a winner using transfer results. If no candidate qualifies on every selected training case, there is no global winner and fixed-winner transfer is skipped. Per-case rankings remain available; their cost/score Pareto lists retain designs for which another design is not both cheaper and at least as effective.

## Real archive terrain and metal

The included [Red Comet case specification](red-comet-cases.json) uses two actual deposits in a 2048-by-2048 crop. The installed archive is required; map geometry is not bundled as invented synthetic data. This workflow preserves the archive's 8-elmo height grid and 16-elmo metal grid, reads its extraction radius and projects catalog defaults to its map gravity:

```powershell
python tools/defense_template_archive.py --archive "C:/Program Files/Beyond-All-Reason/data/maps/red_comet_remake_1.8.sd7" --out runs/my-red-comet-inputs --x 512 --z 512 --width 2048 --depth 2048 --catalog examples/bar-defense-templates/inputs/catalog.json
python tools/prepare-defense-template-transfer.py --map runs/my-red-comet-inputs/map.json --catalog runs/my-red-comet-inputs/catalog.json --cases examples/bar-defense-templates/red-comet-cases.json --out runs/my-red-comet-cases --allow-archive-approximation
python tools/train-defense-templates.py --manifest runs/my-red-comet-cases/manifest.json --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-red-comet-study --sample-stride 30
```

Archive reading requires 7-Zip at `C:/Program Files/7-Zip/7z.exe` and the local BAR/Recoil source checkouts used by the source exporter. Change the archive path for another installation. The checked-in case coordinates belong to this exact crop; another map needs its own case specification.

Cases are JSON objects in the array passed with `--cases`. Copy [red-comet-cases.json](red-comet-cases.json) to create a new specification. `protected_nodes` selects zero-based indices in the map's `metal_nodes` array. `anchor` is the starting center for template variations; `attackers` gives source unit definitions and starting positions; `attack_goal` is their fixed public destination. For `deny_region`, `region.min` and `region.max` are opposite corners of the scored rectangle, which must contain the attack goal. Entries count unit centers crossing that rectangle. For example, these fields select the two deposits and the region used above:

```json
{
  "mission": "deny_region",
  "protected_nodes": [0, 1],
  "anchor": [1280, 672],
  "attack_goal": [1560, 768],
  "region": {"min": [1360, 448], "max": [1936, 1152]}
}
```

This excerpt replaces fields in a complete copied case; it is not a standalone case file. Keep its identity, source map, split, extractor radius, attacker list, seeds and finite horizon. Preparation validates bounds, starting clearance and extraction overlap before writing. Use the map-specific projected `catalog.json` together with its `catalog-projection.json`; radius alone does not establish correct weapon physics.

This is an **exposed real-map study with approximate movement**, not sealed evaluation or engine parity. The raw terrain and metal come from the archive; movement masks approximate source slope/depth rules, static features and live map gadgets are omitted, and deposit labels are derived from connected metal pixels rather than BAR's native spot finder. The map report retains those limits and hashes. The selected patches each yield 2.295 metal/s in isolation. Overlapping extraction disks remain unsupported.

For externally obtained engine captures, a separate strict importer accepts a full, paused frame-zero `MapSource` and its acquisition sidecar. No usable full native capture is supplied in this milestone; the archive workflow above is the runnable real-data example:

```powershell
python tools/defense_template_sources.py import-map --source CAPTURE.map_source.json --acquisition CAPTURE.acquisition.json --out runs/my-native-map --movement-class bot2
```

This command imports an existing capture; it does not launch Recoil or acquire one. Coarse replay maps, missing masks and changed source bytes are refused. Full native map acquisition remains follow-up work.

Validation: `python -B -m unittest discover -s tools -p 'test_defense_template*.py'` and `cargo test -p ach-minibar --bin ach-defense-template --target-dir runs/ach-809/target`. These focused Rust tests construct no native worlds. See [research results and retained failures](../../design-docs/ACH-Defense-Templates-Results.md).
