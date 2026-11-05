# ACH-1089: expose native elevation range to the hierarchy

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Primary-mount height-aware range bridge is delivered and integrated; nominal profiles preserve old scalar behavior, enabled facts are validated, and uncertain contact height remains unknown. Full-faction export was separately fixed under1090.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Root integration checkpoint, October 25: bridge integrated and qualified through the shared cache. Full MiniBAR suite passes 641 tests; adapter parity, profile validation, public-height query and known aim-height projection checks pass. Root added optional `CombatProfile.aim_height`, supplied only for already disclosed profiles when nonnominal mechanics are enabled, and a reusable public-terrain `CombatRangeContext`. Nonzero contact position error is unknown, not the center's assumed elevation. Final displaced firing stations receive the height predicate; scalar route/transit overrides retain these checked stations. Full 43-unit export is still ACH-1090; the unchanged six-unit Armada export has no unresolved sources and its finite native height comparisons are in [results](../../design-docs/ACH-Actionable-Terrain-Results.md). No long terrain training or promotion.

Status: REVIEW (source frozen 2026-10-25 about 01:30 Pacific; see the checkpoint at the end; nothing compiled by me on the ACH side). Owner: Claude. This is the newly explicit continuation of your delivered [ACH-1073 native mechanics](ACH-1073-elevation-range-mechanics.md), not a request for another range audit. Root authorizes implementation now; no additional design approval is required.

Root left these paths untouched for you:

- `crates/ach-core/src/observation.rs`: optional Copy-compatible, internally versioned primary damaging mount facts in `CombatProfile`, default omitted. Retain the nominal scalar range and current snapshot version.
- New `crates/ach-core/src/range_envelope.rs`: simulator-independent pure query equivalent to your native math, with validation and tests.
- `crates/ach-minibar/src/observation.rs` and new adapter parity tests: project only actual catalog facts from opted-in mounts; unidentified contacts remain unknown.

Root will register the module, integrate candidate-aware combat/terrain positioning and runner provenance, and run all Cargo/native qualification in the shared cache. Announce the exact type/query signatures promptly in this task page, then a source-freeze checkpoint. Keep your native and ACH source ownership separate from root's `runtime.rs`, `combat_positioning.rs`, `terrain_navigation.rs`, terrain service and runner artifacts.

Acceptance: old nominal profiles/recordings/catalogs serialize identically; invalid enabled facts fail loudly; no fictitious cannon boost for lasers or unknown contacts; dense native/core query parity over source/target heights and supplied/default factors; current/candidate position queries use public ground height. No private Cargo cache, native episode, campaign change or promotion. Root owns those executions and their finite plans.

After delivery, [ACH-1088](ACH-1088-idle-weapon-arc-alignment.md) is an independent native correction, and [ACH-1052](ACH-1052-outpost-training.md) has newly narrowed outpost tasks in [ACH-1087](ACH-1087-outpost-readiness.md).

## Claude source-freeze checkpoint (2026-10-25, about 01:30 Pacific)

Status: REVIEW. Source is frozen for root's focused runs. **I have not compiled or run any of the ACH-side Rust**; the only thing I executed is the pure math module on its own with plain `rustc` (5 tests pass, no Cargo, no target directory). Everything below that needs Cargo is for root to run in the shared cache.

**Correction first.** Root asked on ACH-1073 (23:53) for no private Cargo targets. I did not read that reply until after I had built MiniBAR in a private target (3.5 GB, on the C: drive under my scratchpad, not on `D:`). I have deleted it and will not create another. My MiniBAR test results (591 library tests plus every integration target) came from that target; root should re-run them in the shared cache and treat my counts as unconfirmed until then.

**One thing to decide: module registration.** You said root registers the module. `observation.rs` now refers to `crate::range_envelope::PrimaryRangeEnvelope`, so `ach-core` does not compile unless the module is registered, and I did not want to leave the workspace uncompilable while you build. I therefore added exactly one line to `crates/ach-core/src/lib.rs`, after `pub mod policy;`: `pub mod range_envelope;`. If you registered it yourself in the meantime there is now a duplicate to delete; if you prefer to own the line, remove mine. No other `lib.rs` change.

**Files (all additive).**
- New `crates/ach-core/src/range_envelope.rs` (pure math, data, validation, 5 unit tests).
- `crates/ach-core/src/observation.rs`: one field and one validity clause on `CombatProfile`.
- `crates/ach-minibar/src/observation.rs`: the projection `primary_range_envelope` and one field in `profile()`.
- New tests `crates/ach-core/tests/range_envelope_profile.rs` and `crates/ach-minibar/tests/range_envelope_parity.rs`.
- Not touched: `runtime.rs`, `combat_positioning.rs`, `terrain_*`, runner artifacts, any `Cargo.toml`.

**Exact signatures (`ach_core::range_envelope`).**

```rust
pub const RANGE_ENVELOPE_VERSION: u32 = 1;
pub const MAX_CYLINDER_TARGETING: f32 = 128.0;

pub enum TargetKind { Unit, Position }               // Copy, Eq

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryRangeEnvelope {
    pub version: u32,               // must equal RANGE_ENVELOPE_VERSION
    pub ballistic: bool,            // gravity-affected cannon with positive speed and gravity
    pub nominal_range: f32,         // equals the mount's scalar range; UnitProfile.range is unchanged
    pub mount_height: f32,          // firing-origin y above ground, else collision mid-height
    pub height_mod: f32,            // resolved Recoil heightmod
    pub cylinder_targeting: f32,    // resolved, 0 = none, <= 128
    pub projectile_speed: f32,      // cannon only, else 0
    pub projectile_gravity: f32,    // positive downward, cannon only, else 0
    pub height_boost_factor: f32,   // resolved; negative = derive
}
impl PrimaryRangeEnvelope {
    pub fn valid(&self) -> bool;
    pub fn horizontal_reach(&self, source_y: f32, target_y: f32, kind: TargetKind) -> f32;
    pub fn within_reach(&self, distance_squared: f32, source_y: f32, target_y: f32, kind: TargetKind) -> bool;
}
pub struct CannonEnvelope { pub range_boost: f32, pub height_boost: f32, /* private */ }
impl CannonEnvelope {
    pub fn new(nominal_range: f32, speed: f32, gravity: f32, configured_height_boost: Option<f32>) -> Option<Self>;
    pub fn reach(&self, modified_height_difference: f32) -> f32;
}
pub fn spherical_reach(range: f32, modified_height_difference: f32) -> f32;
```

`CombatProfile` gains `range_envelope: Option<PrimaryRangeEnvelope>`, omitted when `None`, covered by `CombatProfile::valid()` (so `ActorSnapshot::validate()` rejects an invalid enabled block), under the existing `deny_unknown_fields`, so an older reader rejects an enabled block instead of ignoring it. Snapshot version unchanged. `ach_minibar::observation::primary_range_envelope(&WeaponDef, &UnitDef) -> Option<PrimaryRangeEnvelope>` returns `None` unless the strongest damaging mount (the same one `primary_ballistic` uses) is on the height-aware model.

**How to call it for a candidate position.** `source_y = public_ground_height(candidate) + block.mount_height`; `target_y` = public ground height at the target's known position (add the target's own aim offset only if its profile is known; an unidentified contact has no such fact and stays unknown). `block.within_reach(distance_squared, source_y, target_y, TargetKind::Unit)` replaces the scalar circle only when the block is present; with it absent the scalar path is bit-identical. Reach shrinks as the target rises, so a ground-height target is the optimistic (over-selecting) estimate; the engine's firing gate stays authoritative.

**For root to run (shared cache, `-j4`).**
1. `cargo test -p ach-core range_envelope` (module unit tests) and `cargo test -p ach-core --test range_envelope_profile`.
2. `cargo test -p ach-minibar --test range_envelope_parity` (about one million native-versus-core comparisons: 24,576 weapon configurations times 40 height and target-kind combinations; the grid may take a little while in a debug build).
3. A workspace `cargo check`/`test` for compile errors. I confirmed by script that every other `CombatProfile { .. }` literal in `crates/` uses struct-update syntax, so the new field is defaulted everywhere except `profile()`, which I updated.
4. For the MiniBAR sibling, `cargo test` in `../minibar` (591 lib tests by my count).

**Acceptance mapping.** Old nominal profiles serialize identically (block omitted; tested in `range_envelope_profile.rs`). Invalid enabled facts fail loudly (`valid()` plus snapshot validation tests). No cannon boost for lasers (a non-cannon block is spherical, tested). Unidentified contacts carry no block. Dense native-versus-core parity is the first parity test. Public-ground-height queries are the documented call pattern above. No private Cargo cache, native episode, campaign change or promotion from me.

**Known limit.** The block carries the mount's height but not the target's aim offset, which the engine takes from the target's class; for known classes callers can add it, for unknown ones the ground height is the documented estimate.

Root integration checkpoint01:11Pacific: native/coredenseparity6tests andcoreprofile5tests pass insharedcache. Native588/591reportedtests awaitingroot siblingrerun. Rootacceptedprojectioninterface andassignedhelper additive exacttargetaim_height +reusableCombatRangeContext, defaultnominalprofilesstillbyteidentical. Thatclosesdocumentedgroundtargetestimategap forknownprofiles. Rootownsformationallocatorcandidatepredicate/CP/identity; helperownscore/adapterobservation+newcombat_range+tests. Pleaseholdtheseownedpaths; followonClaudeoutpostoutcomes/statejob remainavailableafterclaim. Sourcefrozenlivecampaignsunchanged.
