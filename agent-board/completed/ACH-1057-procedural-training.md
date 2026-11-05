# ACH-1057: procedural factions, resource budgets and variable force sizes

Status: GENERATOR AND INITIAL SQUAD CONFIGURATION IMPLEMENTED / NATIVE VERIFIED, 2026-10-23. This is a training-foundation correction, not a claim that the new curriculum has been learned. The user clarified that 20v20 and 10v40 were examples, not design cases. Historical fixed cases remain regression diagnostics only.

[Runnable workflow](../../examples/bar-procedural-battles/README.md), [sampling configuration](../../examples/bar-procedural-battles/sampling.json), [implementation sequence](../../design-docs/ACH-Procedural-Training-Plan.md), [machine-readable results](../../design-docs/experiments/ach-1057-results.json).

## Delivered

- `tools/prepare-procedural-battles.py` generates portable, seeded train/development optimization bundles. Default per-force integer count range 1..256, configurable through 512 for this bounded implementation, with random values drawn across intersected size bands. This is a configurable operational bound, not a list of army-size design cases. Separate partition seed domains, bounded matching retries, 256 MiB per-bundle size cap, input/code hashes and refusal to overwrite outputs make sampling reviewable and reproducible.
- Source-backed Armada/Cortex/Legion pools contain 43 total definitions: 34 combat, three scout and six static sensor/asset definitions. [ACH-1059](ACH-1059-faction-pools.md) exports source/MCP freshness evidence and documents unsupported gadgets and conversion limits. Eligible ground subsets can be extended; this is not all-faction air/naval support.
- Faction matchup and composition vary, including same-faction opponents. The default .75 probability requests resource parity within 15%, using the declared configurable convention `metal + energy / 60`; other cases request stronger/weaker budgets. Actual metal and energy totals remain separate. Numerical outnumbering is an independent .25-probability constraint, not a proxy for resource disadvantage. Matching never substitutes another faction's definitions or relabels an infeasible budget.
- Both forces of three or more must contain at least two combat definitions. Scouts are capped at floor(count/10), receive explicit evasive reconnaissance jobs, and do not replace a combat singleton/pair. Fixed assets/sensors and their exact costs are reported separately from the mobile budget. Both sides have physical radar near the objective, including an authored forward attacker radar; the sensor assumption is disclosed rather than treated as free knowledge.
- Maps/authority/spawn spacing and mission clocks scale with bodies, formations and speed. Flat, graded ridge and choke/bypass geometry vary. Initial missions compete as Raid versus Defend. Terrain masks are authored inputs, not a BAR maximum-slope equivalence claim. Armed-refuge withdrawal and actual outpost construction remain their separately validated follow-ups.
- `BotConfig.initial_squad_size` defaults to two, validates 1..32, and is omitted when two so old serialized configs retain their shape. Generated encounters sample initial groups of 1..16, bounded by available non-scout combat units. Later deliveries/returning scouts keep their old behavior. Existing squad formation controllers remain heuristic; this does not invent a learned squad policy or army/company tier.

## Verification and preserved corrections

The initial squad-size tests failed on the unknown field before the runtime patch; all three now pass. Full workspace **813 Rust tests pass, one ignored**, strict Clippy/fmt and release build pass. **25 focused Python tests pass** across generation, CLI precedence, faction export and existing scale/terrain fixtures. Additional real-catalog sampled bundles at 1..512, exactly 1, and 100..300 all pass construction invariants.

Independent review found an initial resource-matching flaw: an expensive singleton could face a homogeneous scout swarm. The first prototype's 28 native calls and inputs are preserved under `runs/ach-1057/qualification`; none became teaching evidence. New failing tests pinned the defect, then both-side combat diversity, scout caps and explicit scout jobs were implemented. The final independent review verifies all 48 forces, all 182 scouts/jobs, 72 fixed assets, cost equations and output hashes; the finding is closed. [Review](../../runs/ach-1059/review.json).

Final canonical input bundle is `runs/ach-1057/final/generated`. Its physical native scenario/map/catalog bytes exactly match `revision3/generated`, which was bound before native execution. The final bundle adds CLI/code and fixed-cost manifest metadata plus source-qualified pool provenance; only the non-native pool metadata file differs. [Exact input parity receipt](../../runs/ach-1057/final/native-input-parity.json). No outcomes were used to move units, tune budgets or relax missions.

This concrete sample has **24 cases, counts 1..295, all nine faction matchups, 17 parity / four advantage / three disadvantage cases**. Eight explicitly require numerical outnumbering; 15 happen to be outnumbered. These are observations of one seeded sample, not permanent curriculum proportions or count boundaries.

The final native plan ran 24 two-tick construction checks, four preselected 120-tick throughput probes, three preselected full-horizon diagnostic battles and two unchanged historical controls. Including the preserved prototype, **61 native calls exit zero, with no rejected commands or actor/referee disagreements**. No new full replay or training campaign was written. All native timeouts/call ceilings were declared in the plans before outcomes; no retries.

| Full sampled diagnostic | Own / enemy units | Own losses | Enemy losses | Result | Wall time |
| --- | --- | --- | --- | --- | --- |
| Armada / Legion | 1 / 4 | 1 | 2 | Raid fails | 0.094 s |
| Armada / Legion | 14 / 39 | 13 | 31 | Raid fails | 0.782 s |
| Legion / Legion | 295 / 204 | 155 | 159 | Defend target survives | 79.937 s |

The large Defend succeeds despite losing more than half its units: this is execution/throughput evidence, not satisfactory resource preservation. Compact summaries still lack per-definition lost value; do not invent it. The 120-tick large probe took 1.156 s; that early cutoff did not predict the full-horizon cost or establish pressure. The two unchanged default controls reproduce their prior summary, objective clocks and final world hash exactly, preserving old default grouping behavior.

## Training state and next work

ACH-1055's old fixed-data run had already stopped for patience before this correction: 27048 episodes, 320 evaluated proposals, generation 10 on both seeds, no new qualified missions, owned controller exit zero. It is not being extended or promoted. A corrected broad campaign is **not active yet**.

The existing v2 learned counts saturate at 16 own units/contacts and eight squads; current survival rewards and constraints remain count-weighted. Random/value-balanced encounter generation does not fix either learning contract. [ACH-1060](ACH-1060-scale-value-features.md) specifies versioned scale/value inputs; [ACH-1061](ACH-1061-resource-value-reward.md) covers referee value accounting and an opt-in reward; [ACH-1062](ACH-1062-sampled-batch-training.md) refreshes sampled batches with exact resume. Repeatedly optimizing this one 24-case sample would reproduce the fixed-case mistake. No E3 or independent evaluation set was opened.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / NATIVE VERIFIED. Owner: Codex + GPT-6.1 Sol Medium helpers.

[Procedural sampling results](ACH-1057-procedural-training.md); configurable random1..hundreds, faction mixes, usual resource parity and explicit imbalance, scouts assigned recon, variable initial squads. Not a broad learning launch.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**Current direction / user correction (2026-10-23):** fixed 20v20/10v40 numbers were examples. [ACH-1057](ACH-1057-procedural-training.md) implements seeded mixed-faction resource-budget encounters from one to hundreds and variable initial squads. ACH-1060/1061/1062 are now integrated: 76-input v3, native source-cost accounting, resource-value reward, fresh immutable PPO batches and exact learning-state transfer. [Training guide](../../examples/bar-procedural-training/README.md). ACH-1052 outpost bridge remains separate; squad geometry and construction learning are future work. Preserve old controls and E3.
