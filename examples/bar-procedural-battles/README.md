# Sampled faction encounters

Generate different force sizes and compositions instead of treating example army sizes as the curriculum. Each side uses its own Armada, Cortex or Legion ground-unit pool. Cases sample integer counts from one through the configured maximum, with coverage across size bands so the smallest groups and hundreds both appear.

From the ACH repository root, export a new source-backed faction catalog, then generate a new bundle:

```powershell
python -B tools/export-faction-pools.py --minibar-root D:/code/BAR/minibar --bar-root D:/code/BAR/Beyond-All-Reason --out runs/faction-export
python -B tools/prepare-procedural-battles.py --catalog runs/faction-export/catalog.json --pools runs/faction-export/faction-pools-v1.json --config examples/bar-procedural-battles/sampling.json --out runs/sampled-battles
```

Output names must be unused. The export checks current unit DB facts and records source hashes. The generator copies the catalog/pools and writes portable scenarios, maps and `manifest.json`. It does not run a simulation or read E3. Generate another sample with a different `--seed`; the same settings and source bytes reproduce the same bundle. Explicit command options override the configuration file. Train and development have separate random-seed domains; both are exposed optimization material, not held-out evaluation.

The default range is 1–256 units **per force**, configurable through 512 for this first bounded implementation. Change `--max-units 400`, for example, rather than creating special “400 versus 400” scenario code. Initial squad membership also varies from 1–16 units, subject to the available combat roster. That is an initial partition, not a promise that later reinforcements preserve squad capacity. Squad formation controllers remain heuristic; the current learned policy chooses the platoon's four existing plan types.

Normally the opponent's mobile force is within 15% of the learner's resource value. The declared default valuation is `metal + energy / 60`; metal and energy totals are also reported independently. This is a tunable sampling convention, not a universal BAR exchange rate. The default probability for instead requesting a stronger or weaker resource budget is 25%. Numerical outnumbering is sampled separately: equal-value forces can have very different unit counts. Resource parity does not imply equal combat power or a winnable objective for every composition. Impossible budget combinations are retried within a fixed bound, then reported as errors rather than mislabeled as parity.

Forces of three or more use at least two combat definitions; scouts are at most 10% of a roster and get explicit evasive reconnaissance jobs. Singletons and pairs use combat units. The initial pools cover a supported ground subset with varied cost, speed, range and durability; unsupported air/naval/gadget units are excluded with source-conversion notes. All pools are extensible through the exporter. This is not a claim of full BAR mechanics parity.

Scenarios compete over a named stationary asset with Raid versus Defend. Spawn spacing, map extents, authority and mission clocks scale with formation geometry and speed. Flat, graded ridge and choke/bypass terrain is sampled. Fresh masks use local height gradients and pinned BAR movement-class slope limits: flat elevated tops stay locally passable, and access depends on their approaches. This is a binary authored-grid approximation, with body clearance checked separately; it does not reproduce Recoil slope speed penalties or water rules. Both sides have a physical radar near the defended asset, including an exposed forward attacker radar; this is an explicit sensor-support assumption, not free omniscient knowledge. Fixed sensors/assets and their resource costs are separate from mobile force budgets. Construction and supported withdrawal need their own validated generators.

Run an individual generated case with compact evidence:

```powershell
cargo build --release -p ach-runner --locked --target-dir runs/ach-809/target
runs/ach-809/target/release/ach-runner.exe --scenario runs/sampled-battles/train/0000.json --evidence metrics --out runs/sampled-review
```

For fresh-batch learning, use the [runnable training guide](../bar-procedural-training/README.md). It upgrades old policies to versioned v3 scale/value inputs, uses source-cost outcomes and the opt-in resource-value reward, and transfers the full learning state across newly sampled batches. Old v2 policies retain their original 16-unit/eight-squad count saturation and old rewards retain their historical semantics.
