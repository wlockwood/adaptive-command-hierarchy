# ACH-1062: fresh procedural batches with reproducible training and resume

Owner: Codex + Claude, READY after scale/value contracts. Depends on ACH-1057/1060/1061.

Generate new mixed-faction encounters across the configured random size range throughout training. The user explicitly rejected treating 20v20/10v40 as design cases. Likewise, generating one frozen 24-case sample and optimizing it all day is insufficient. Preserve old fixed cases as regression/retention diagnostics, with their original labels and seeds.

Define deterministic batch identities from generator/catalog/pool/runtime hashes, partition, cycle/generation and encounter seed. Use common sampled cases for proposals being compared within a generation; refresh future batches without changing prior evidence. Persist enough state to reproduce interrupted/resumed proposals exactly. Existing trainers deliberately reject changed input fingerprints: do not rewrite live frozen scenarios/configs under those checkpoints. Specify a versioned sampling/resume contract or separate immutable batch runs with an explicit optimizer-transfer mechanism.

Keep shape, faction pairing, composition, mission, approach, sensing, terrain and value/numerical imbalance dimensions independently sampled where feasible. Counts include single units through hundreds, with small and large cases appropriately weighted rather than letting expensive simulations erase smaller decisions. Resource parity is usual; numerical outnumbering is a different label. Supported withdrawal and extractor-outpost construction require their actual action/economic/support generators, not mislabeled Raid/Defend stand-ins. Do not use authored hidden roster/value labels as neural inputs.

Maintain independent partition seed domains and frozen development/guard protocols; do not read E3. Retain raw exploratory learner and separately qualified champion state. Report actual generated and evaluated cases, native ticks, useful decisions, value losses, mission results, throughput, stage ETA, accepted changes and actual child exits. Finite time/generation/patience/disk limits, compact evidence, bounded simultaneous workers and selected review replays remain required. Qualification must include unseen compositions/counts/terrain families, not merely new combat RNG on the same roster.

Measured ACH-1057 large-force execution: 295/204 units take 79.937 seconds for 8400 native ticks, while the first 120 ticks took 1.156 seconds. Use full-horizon evidence to plan the budget and worker count; do not extrapolate small-force speed or infer competence from a successful protected target with 155 own casualties. A day-scale campaign needs continued value/mission improvements on fresh batches and qualified transfer.

Do not require every randomly sampled disadvantaged encounter to win before learning. Separate structural validity and legal observability from tactical objective success, retain honest failures, and compare mission results, resource trade and preservation within size/value/role strata. Equal resource budgets do not imply equal combat power. A platoon may perform well in an unwinnable fight by inflicting losses and preserving useful value; its original mission outcome must still remain a failure when unmet.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / NATIVE SMOKE VERIFIED. Owner: Codex + GPT-6.1 Sol Medium review.

[Fresh sampled training batches](ACH-1062-sampled-batch-training.md); deterministic resampling, exact resume, common cases within proposal comparisons, independent guards and finite useful progress.
