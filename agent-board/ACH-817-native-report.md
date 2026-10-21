# ACH-817 native witnessed-destruction patch

Implemented and verified against MiniBAR `12c6356013df8399c8c18c62e982b2d2e6486f43`. The sibling checkout was read only. No commits were made.

Deliverables:

- `patches/minibar-witnessed-destruction.patch`: additive patch for the pinned `src/world.rs` only.
- `runs/ach-817/native/`: ignored isolated native crate, copied from the pinned commit. It includes `src/`, Cargo files, two viewer compile assets, the two example compile fixtures, and the 22 KB baseline-brain fixture needed by existing campaign-elite library tests. An empty `[workspace]` keeps its Cargo build independent. No sibling target, Git metadata, or large data directories were copied.

## API and semantics

`minibar::world::WitnessedDestruction` exposes `victim: EntityId`, `tick: u64`, `position: Vec2`, `definition: String` and derives Clone, Debug, PartialEq, Serialize, Deserialize.

`World::set_witnessed_destruction_enabled(bool)` controls collection, default false. `take_witnessed_destructions(side)` drains a persistent FIFO for that side; invalid sides return empty. `witnessed_destruction_overflow(side)` reports cumulative drop-oldest overflow, zero for invalid sides. Each side retains at most 1024 events. Disabling collection retains already queued events; explicit draining consumes them.

Evidence is captured only on actual `destroy_entity` removal of hostile, active, completed Mobile/Structure/Factory entities. Feature and Nanoframe roles are explicitly excluded, independently of `is_active()` (which checks lifecycle, not health or role). Cancelling a construction project never enters this channel. Own victims and neutral owners never enter it. A corpse is unnecessary.

Each observing side must have explicitly obtained an observation policy through `observation`/`observation_with_policy`. Missing policies fail closed. Filtered policies use actual `sensors::detect(...) == Some(Detection::Los)` at removal time, including terrain, cloak, sonar/radar and per-definition overrides. Explicit Omniscient policy is accepted. Policies are tracked in an independent evidence-only field because the existing memory-policy array does not register Omniscient reads. Changing the configured world policy clears this separate policy registration along with the existing policy reset.

For simultaneous combat deaths, all evidence is captured before the first victim is removed, with one sensor snapshot per observing side/policy for the batch. A dying observer therefore witnesses the entire batch regardless of entity ID order. The existing memory-removal loop still runs separately at the original removal times. Source comparison confirms `forget_observed_removal` is unchanged byte for byte and the original `destroy_entity` body is unchanged behind a private after-capture helper. No referee ledger, raw world-event delivery, or contact-memory inference is used.

Event ticks are supplied explicitly to capture: actual combat batches use `self.tick.wrapping_add(1)`, the post-step world clock matching LossLedger; public/manual `destroy_entity` uses `self.tick`, so immediately drained evidence never lies in the future. Queues survive later steps and drains cannot change recorded visibility or position.

Collection skips snapshots and death-list allocation while disabled. Queue data, enablement, overflow, and evidence policy state are excluded from `state_hash`; they never feed physics or observation memory.

## Verification

All commands used `--manifest-path runs/ach-817/native/Cargo.toml --target-dir runs/ach-817/target-native`.

- RED: eight initial focused tests compiled against no-op API stubs; six positive cases failed on empty evidence as expected, two exclusion cases passed.
- Tick regression RED/GREEN: the direct-removal test initially failed with event tick 2 versus current world tick 1; parameterized capture fixes that while preserving post-step combat batch ticks.
- GREEN: eleven focused `witnessed_destruction_tests` pass. Cases cover observed no-wreck death; persistence and side scopes; invalid sides; unseen/radar-only deaths and unchanged remembered-contact behavior; sonar-only detection asserted against the real sensor function; actual project cancellation; features/own units/nanoframes; event-time versus drain-time visibility; direct removal tick equals the current world tick without stepping; absent policy/explicit Omniscient; simultaneous actual combat deaths with swapped spawn/ID order; enabled/disabled hashes and serialized observations before/after draining; default disabled; FIFO overflow.
- Full `cargo test --quiet`: **514 library tests and 2 binary tests pass**, zero failures; doc tests also pass (zero cases).
- The first full library attempt failed two existing campaign-elite tests because the minimal copy omitted their baseline-brain fixture. Copying the pinned 22 KB fixture resolved both; the subsequent full suite is green.
- `rustfmt --check --edition 2024 --config skip_children=true runs/ach-817/native/src/world.rs`: passes. Formatting changed only intended additions/call sites.
- Patch forward `git apply --check` against a fresh exact baseline under `runs/ach-817/native/.patch-check`: passes.
- Reverse `git apply --check --reverse` against the patched isolated crate: passes.
- Exact body comparison of existing memory-removal and destruction implementations: passes.

SHA256:

- Patch: `eeeb52bcb8e58833fd45c8462d6a60ef9ac79c836dbc3dbb3f5849d28c2dda4d`.
- Patched native `src/world.rs`: `f36e56e9cb2eec1cc6f53d3b971505a1334cda215462a85b809e182522a77c39`.

This qualifies the isolated MiniBAR native implementation only. ACH integration, actor evidence/reporting, campaign behavior, P2 wreck inference and real BAR gameplay are outside this deliverable.
