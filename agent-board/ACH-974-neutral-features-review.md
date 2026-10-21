# ACH-974 review: ACH-925 neutral feature playback

Scope: read-only review of `runs/ach-925/ach-925.patch` and `runs/ach-925/work`. No source, build, cache, native, or Git work was performed. Heap lineage end-to-end coverage remains an acknowledged limitation in the ACH-925 report.

## Finding

**Medium — malformed health history can crash the inspector.** In `crates/ach-runner/viewer/model.js:99-108`, `validFeature` validates each health sample's shape and finite values, but does not require the history to be ordered or to contain a sample at `first_tick`. `featuresAt` at lines 115-123 assumes `latest(item.health, tick)` exists and reads `.health` directly.

Concrete accepted input: a feature with `first_tick: 0`, `health: [{tick: 1, health: 1}]`, valid geometry, and the other required fields. It passes `validFeature`; the initial frame at tick 0 treats the feature as present, `latest(..., 0)` returns `null`, and dereferencing `.health` throws during snapshot/render. This violates the stated malformed-record rejection behavior and can prevent an otherwise readable replay from opening. Reject histories whose first sample is not at `first_tick` and whose ticks are not strictly increasing, or make evaluation tolerate a missing sample; add a regression case for this input.

## Reviewed behavior

- Capture uses an immutable `&World` tracker initialized at tick 0 and observed after `step()` plus hash verification. It does not feed actor observations or alter actions. The visible actor/referee frame DTOs remain separate from the top-level neutral feature list.
- Neutral ownership is selected by native `EntityRole::Feature` plus `owner == u8::MAX`, not by a name prefix. Map provenance is only assigned on the initial one-for-one position match to static blockers; wreck/heap provenance uses `WreckCreated` source IDs. Removal uses native entity-store absence and same-step events, with an unclassified fallback.
- The optional `neutral_features` field preserves absent/`None` versus recorded empty/`[]`; IDs and source IDs are decimal strings. The viewer returns `features: null` in actor modes and only resolves `feature` selections in referee mode.
- Feature presence and removal are evaluated against the selected world frame, so sampled-frame status is disclosed and scrubbing back restores earlier state. Drawing is toggle-gated, and selection hit targets are only added while features are drawn. I found no actor-view feature leak or selection/timeline interaction defect in the reviewed paths.
- Geometry and health disclosures distinguish map footprints and MiniBAR proxy health from catalog corpse collision radius and health. The synthetic evidence is appropriately labeled; no real BAR mesh claim is made.

No other concrete blocker found in this scoped source review.

Root resolution: reproduced this failure in a new regression (29 passed/1 failed with the null-health error), then rejected histories without an exact creation sample, strictly increasing sample ticks, or samples confined before native removal. All30 viewer tests now pass. The merged release also passes six actual browser checks and exact175-tick cover/action parity; see ACH-975's integration receipt.
