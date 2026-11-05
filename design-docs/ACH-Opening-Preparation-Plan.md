# Effective opening preparation and pilot readiness

Goal: complete the existing ACH-1163 contract so preview and execution share one prepared initial program, then use it to qualify the existing ACH-1162 executor. This continues the approved commander-opening milestone; no long campaign or promotion is implied.

The existing code prepares after constructing a World, then silently adds production inside OpeningHost. Preserve the transformation order: public factory-egress relocation, adaptive energy and graph aliases, rolling bootstrap and dependency aliases, required-plan length, bounded 24-product augmentation. Do not change the policies or retune the failed pressure fixture.

Use one `prepare_opening(&OpeningConfig)` entry point returning a `PreparedOpening`: immutable map/catalog, effective configuration, wind expectation and a serializable preview. Each prepared side records declared jobs, transformed bootstrap jobs, exact host jobs, required initial count, energy decision and stage input/output hashes. Native entity ids are not preview facts; use a local-only commander identity in a validated, public/owned-start planning view. Current planner geometry ignores mobile enemy contacts, and normal armcom starts retain their requested positions. Public static features stay in the compiled map; do not invent hidden occupancy.

Catalog loading has no public bytes parser. Verify bytes before/after the existing loader and fail on drift; describe this as a stability check rather than an atomic authenticity proof. Hash resolved config, map, catalog and optional wind contract bytes. A versioned plan digest binds those receipts and prepared jobs. The object returned to runtime is the same object described by the preview.

Files:

- New `ach-minibar/src/opening/preparation.rs`: preparation and receipts, graph/producer checks, exact production augmentation.
- `opening/mod.rs`: exports.
- `opening/runner.rs`: compatibility entry point calls preparation once; a prepared-runtime entry point constructs the World and passes prepared jobs/count/wind directly to hosts. Remove the old transformations and duplicate augmentation.
- `ach-runner/src/bin/ach-opening.rs`: read-only `--preview PATH`; actual invocation embeds the prepared receipt in its manifest and consumes that preparation.
- New `ach-minibar/tests/opening_preparation.rs`: pure static-input regressions. Existing energy, expansion, host, CLI and footprint tests remain relevant.

Implementation and evidence:

1. Write and observe failing pure tests for deterministic preview, wind/no-wind transformation, exact rolling dependency alias, production on/off and required-count boundary, source drift and missing producer/cyclic graph refusal.
2. Factor preparation without policy changes; run the pure tests and focused existing checks in the shared `runs/ach-809/target`, Cargo `-j2`.
3. Wire both CLI and runtime to the prepared object; validate preview creates no World, output directory or qualification reservation. Verify ordinary physical behavior separately on a new frozen build, not by asserting that a pure preview is native qualification.
4. Review delivered Claude work before freezing any shared source. Root owns Cargo/native; Claude has disjoint guard, legacy safety, profiling and hidden-world tasks.
5. Freeze executables/input identities and prospectively register any physical qualification. Use explicit small caps, preserve failed calls and all existing exhausted contracts. Qualify real layout/path/build behavior and the actual adapter/optimizer chain before a small sampled pilot; no long run until that works.

Rulings: shared checkout is required because the integration stack is dirty/untracked; no reset, cold worktree/target or unsolicited commits. User has requested continued implementation and board delegation, so routine decisions proceed under the existing approved milestone. Claude helpers must post file ownership and test commands before shared builds. Preliminary static preparation does not predict later adaptive offers, claim an engine-attested origin, or expose referee state to policy inputs.
