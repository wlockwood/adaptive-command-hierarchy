# Procedural faction encounter implementation plan

> For implementers: execute the generator and squad-configuration tasks with independent tests. Existing shared source edits must be preserved.

Goal: replace example army sizes as the training design with reproducible sampling of faction-consistent mixed ground forces from one to hundreds of units, usually at resource-value parity and sometimes numerically or economically disadvantaged.

The old 20v20/10v40 bundles remain regression diagnostics, not curriculum boundaries. ACH-1055 has already stopped for patience: 27048 native episodes, both seeds generation 10, no new qualified missions. Do not extend it as the corrected curriculum.

## Decisions

- `tools/prepare-procedural-battles.py` consumes a source-exported catalog plus `tools/fixtures/faction-pools-v1.json`. CLI accepts a new output directory, seed, case count, min/max units, parity probability/tolerance, outnumbered probability and energy-per-metal valuation weight.
- Default unit range is 1..256 **per force**, configurable through 512 for this initial bounded generator. Counts are random integers sampled across intersected size bands, including singleton cases; their values are not a list of fixed design cases. Both rosters remain within bounds.
- Units come only from their chosen faction's eligible mobile ground combat/scout pool. Faction pairs, roster composition, approaches, deployment spacing, terrain parameters and initial squad membership vary. Small forces cannot contain every role; mono-type encounters remain possible and are reported honestly.
- Default value is `metal + energy / 60`, a declared configurable sampling convention, not a claim that BAR has a universal exchange rate. Record metal and energy totals independently. Default parity probability .75, tolerance .15. Other cases sample enemy/own value ratios .5.. .8 or 1.25..2; realized ratios must meet their declared tolerance or fail construction. Numerical outnumbering is a separate constraint, including possible parity-value encounters.
- Budget matching uses each faction's actual catalog costs, no fake equal stats or mirrored-definition substitution. Impossible count/value combinations are rejected explicitly with bounded retries, never relabeled as parity.
- Build NEW train/development optimization cells with partition-domain-separated deterministic seeds. E3 is not opened. These are exposed search data, not independent evaluation. Regeneration of the same settings/source bytes must give identical output bytes; a different seed must vary compositions/counts. Existing output directories are refused.
- Map, spawn spacing, authority and mission clocks scale with both formations' body footprints and speeds. Initial terrain families are flat, graded ridge and choke with a traversable bypass; real class masks and metal-site annotations remain visible. Competing Raid/Defend is the initial mission slice. Withdrawal with armed refuge and outpost construction require their separate validated generator modules; do not spawn an unsupported retreat just to populate a mission label.
- `BotConfig.initial_squad_size` defaults to 2 and is omitted at that default, preserving existing serialized models/configs. New generated cases sample 1..16, bounded by force size. This changes initial grouping only; reinforcement/scout-return behavior is explicitly separate. No army/company hierarchy is introduced.
- Preserve v2's exact 64-input semantics and old reward profiles. Record count saturation and count-weighted loss limitations. Value-balanced **generation** is not value-weighted **reward** or a learned squad controller. Add follow-up tasks for a versioned scale/value feature contract, resource-value loss accounting/reward and refreshable sampled training batches.

## Implementation and checks

- [x] Source faction pool/export tool with MCP freshness, supported-definition validation and provenance. Owner ACH-1059.
- [x] Test-first generator: determinism, independent split seeds, all integer sizes permitted, singleton/hundreds coverage, no faction leakage, actual-cost budget tolerance, explicit infeasibility, numerical versus economic imbalance, body-safe spawn geometry, scalable map/authority, initial squad-size sampling and old-output refusal. Owner ACH-1057.
- [x] Opt-in initial squad grouping with default serialization parity, bounded validation, exact assignment/ownership/tails at sizes 1, 7 and 100. Owner ACH-1058.
- [x] Native source-catalog import and bounded construction checks, then measured compact rollout probes from singleton to hundreds. Keep errors and performance measurements; do not infer competence from acceptance or extrapolate small-force speed linearly.
- [x] Produce a reusable generation configuration and runnable guide, record measured limits and queue the feature/reward/batch follow-ups on the board. A broad campaign needs fresh sampled batches and scale/value-capable learning inputs; no day-scale launch on frozen examples.

Use the existing `runs/ach-809/target` cache. No new multi-GB build directory, no per-episode replay archive, no automatic model promotion and no changes to old frozen scenarios or E3.
