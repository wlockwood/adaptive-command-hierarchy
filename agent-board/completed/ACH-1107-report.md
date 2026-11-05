# ACH-1107: native opening protocol patch receipt

Status: REVIEW / source patch delivered. Root owns application and red/green native qualification. Scope: new patch, task report and temporary copies under `runs/ach-1104/native-patch/`. No sibling edits, Cargo/native/simulation/training calls by this helper. Approved design and Task 2: [implementation plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md).

## Baseline and application

Temporary byte-for-byte baseline copies are in `runs/ach-1104/native-patch/base/src/`; edited copies are in `modified/src/`.

| Sibling file | Baseline SHA256 |
| --- | --- |
| `../minibar/src/strategy.rs` | `1247e5af32a39aa3b7de8bd8a56f57da1dff4187004502bac198cc322599bf95` |
| `../minibar/src/world.rs` | `6f783a759cdd2378c6e6605914c2cd40d3043389b37bc38ee098e933d49760b1` |

Delivered combined [patch](../../patches/minibar-opening-protocol.patch) SHA256: `a3a41fcc2888f94a847bfcaa4bf262eef5137ef64464d09df74133adc885b765`. Initial delivery was `4ecfe32414729b17b915de1dbacdec17bd8fdef66c5dc1a10c7ff2c34306c787`; ProjectLost-only combined version was `3c939347e09cbe6c1ae0faf6d1a529e2e98add25cd6fa00aa5d422c4ac02167b`. The combined patch now also includes the canonical-site follow-up below. Receipt with baseline and modified-copy hashes: `runs/ach-1104/native-patch/hashes.json`. Patch paths are `a/src/strategy.rs`, `b/src/strategy.rs`, `a/src/world.rs`, `b/src/world.rs`; root applies from the MiniBAR repository root after source review/permission. Verify current sibling hashes first; concurrent edits require refresh/review. No frozen campaign executable/input/log is part of this patch.

## Frozen public APIs

- `WorldEvent::BuildExecuted { side:u8, sequence:u64, builder:EntityId, project_id:Option<ProjectId> }`: actual executor receipt, distinct from action acceptance. Missing project is execution failure without hidden-state detail.
- `CancelTarget::ProjectId { project_id:u64 }`: new serialized target, validated through `ActionWorld::project_owner(&self, project_id:u64)->Option<SideId>`; default None preserves existing implementors. World reports only unfinished project owners. Executor rechecks ownership/unfinished state against completion races. Existing entity-targeted cancel semantics remain unchanged.
- `WorldEvent::ProjectCanceled { project_id:ProjectId, side:u8, spent_metal:f64, spent_energy:f64 }`: terminal removal receipt. Actual progress/cost is captured before construction removal, existing sunk-cost accounting is retained, and receipt is emitted after project/frame/tasks are removed. No refund.
- `WorldEvent::ProjectLost { project_id:ProjectId, side:u8, spent_metal:f64, spent_energy:f64, entity:EntityId }`: final native spend at destruction, emitted before linked construction/project removal and before EntityDestroyed. Added by the loss-boundary follow-up below.
- `WorldEvent::ResourceGenerated { entity:EntityId, side:u8, metal:f64, energy:f64 }`: actual per-entity gross physical-tick contribution at economy refresh, before overflow/gather. Includes negative upkeep, extraction, wind and tidal. Explicit base income is not attributed to an entity.
- `World::set_generation_evidence_enabled(&mut self, enabled:bool)`: default false and excluded from state hash; opening runner enables it. No generation events for zero contribution entities.
- No new snapshot accessor: root uses `world.construction.get(id)` and existing `world.project_entity(id)` only after side/job ownership is proven by BuildExecuted.

## Implementation details and compatibility

`strategy.rs` appends ProjectId and validates it with existing NotOwned/InvalidTarget rejection codes. All existing ActionRejection numeric values 1-17 and old serde variants retain their names. `world.rs` appends new event variants, emits execution receipt after issue_build, and emits confirmed cancellation with actual `spec.cost * progress` split into metal/energy.

Generation telemetry retains the original team income arithmetic order, avoiding numerical parity drift from regrouping contributions. It records current active/enabled/powered entity contributions before overflow, not a reconstruction from final bank balance. Team-only base income is explicitly separate; opening uses zero base income.

Known movement-class builders no longer receive a direct destination waypoint after an unreachable/empty route. Empty routes remain stationary; the existing build-distance check still executes before waypoint travel, preserving already-in-range construction. No automatic retry/replan is added; the controller's deadline must cancel/replan. Builders with no movement class retain historical direct travel and require separate fidelity qualification before use on obstructed maps.

Private ProjectRuntime stores its last placement rejection reason. Same project/reason emits once while physical placement rechecks continue; success clears that memory. Serialized BuilderTask is unchanged. Different failure reasons still emit new evidence. No native perpetual-wait policy is introduced: the opening controller owns its cancellation deadline.

Source-wide searches found only the strategy validator and world executor exhaustively matching CancelTarget; both are updated. Native WorldEvent consumers in `main.rs`, `live_server.rs` and `learn/strategic_telemetry.rs` have wildcard arms. Compilation remains root's gate; source search does not prove compilation.

## Validation and remaining gates

Root reported expected RED before implementation: `cargo test -p ach-minibar --test opening_native --no-run --target-dir runs/ach-809/target` lacked the new events/target/setter APIs. No stepping was executed. Root owns the test receipt and green integration.

Helper checks completed:

1. `rustfmt --edition 2024` on both modified temporary files: success (syntax/format evidence, not compilation).
2. `git apply --check --directory=runs/ach-1104/native-patch/base patches/minibar-opening-protocol.patch`: success against captured baseline; no mutation.
3. Sibling bytes still matched both baseline hashes immediately after patch generation.
4. Source-wide enum consumer search/manual exhaustive-match review completed. No helper Cargo/native calls or qualification episodes.

Flagged the initial root test's `construction.get(unplaced_id).is_some()` assumption: an unplaced project is in World's private project runtime, while its ConstructionSystem record appears only on placement. Use ActionWorld::project_owner or builder_task for the ownership assertion; a cancellation receipt proves terminal removal. This helper changed no test file.

Unverified until root integration: real blocked-route and already-in-range behavior, completion race, partial cancellation spend, extraction units, repeated placement rejection suppression, legacy supplied-force parity and actor-facing redaction/buffering. Root should cover missing/duplicate/late receipts, foreign cancellation, cancellation loss and delayed final-tick consumption.

This patch does not change authoritative placement previews or make them actor-safe. The opening actor must never use them as a free candidate oracle. Native events are referee/owned bridge input; the bridge must filter side/job identities before exposing actor facts.

## Same-tick loss follow-up

After root applied the initial patch and reported both native tests passing (two registered calls), source review confirmed an accounting gap: `destroy_entity_after_witness_capture` adds final `project_spent_value` to sunk metrics, then removes ConstructionSystem/project records before emitting EntityDestroyed. Construction advances earlier in a physical step than combat destruction, so post-step bridge sampling can miss that tick's final progress and spend.

The appended ProjectLost variant captures `construction.spec.cost.scaled(construction.progress)` in the existing linked-project destruction block, before those records disappear. This is the same final progress used by existing sunk-cost metrics, split into actual metal/energy without their legacy scalar conversion. Its emitted side/entity identify the lost frame; the bridge must use this final receipt before processing EntityDestroyed. It fires for any destroyed entity still linked to a project, including a completed linked project; the bridge must distinguish already completed asset loss from unfinished-job failure. Builder death alone still leaves an orphan frame and does not falsely imply frame loss.

Incremental patch for the already applied first version: `runs/ach-1104/native-patch/project-lost-incremental.patch`, SHA256 `bd3ce9dec83da377c9e84eccfeea3d48aed37fbad2ed962fe077a15ce47af686`. Pre-loss copies are retained under `pre-loss/src/`. Live sibling source normalized text matched those pre-loss copies; byte hashes differ because sibling application uses CRLF. Exact live pre-increment world hash: `d69f92aa9a7c96b9c369c1383d4aac6dc1f819d280246c3e00312e7bd6fddb87`. The combined main patch remains relative to the original baseline, not the already-patched source; do not apply the combined patch twice.

Both application checks passed: combined patch against `base/`, incremental against `pre-loss/`. Rustfmt parsed the updated temporary world file. No helper Cargo/native calls or sibling mutations. Root still needs missing-ProjectLost API red and final same-tick-loss behavioral qualification before claiming this follow-up works natively.

Clone/hash review: native World has no Clone derive or implementation, so there is no World clone path needing a new flag-copy field. The only concrete World initializer sets generation evidence false. Explicit World::state_hash ignores events, generation_evidence_enabled and private placement-rejection memory; the existing entity/resource/construction hash inputs are unchanged. Team income accumulation arithmetic order remains unchanged. This is source evidence; paired stepping parity remains a root-owned qualification gate.

## Canonical build site follow-up: first source-smoke asymmetry

Failed evidence remains unchanged in `runs/ach-1104/construction-smoke-01/`. Both mexes completed at tick 180. Side 1 solar placed at tick 255 and completed at 514; side 0 never placed and canceled after its deadline. Root's source regression `opening_native::mirrored_source_builds` reproduced the failure before application (registered qualification call 5: side 0 armsolar Canceled versus expected Completed).

Source diagnosis found a requested-versus-snapped reach mismatch, rather than evidence of an unreachable route. `World::issue_build_internal` stored and routed to the raw request; `advance_builders` checked range against that raw position, but `placement::validate_placement` checks against `snap_position`. Solar footprint 5x5 snaps each axis to `16k+8`. Commander build distance is 145 and footprint reach is 40, giving 185 total.

| Case | Side 0 | Side 1 |
| --- | --- | --- |
| Commander start | (640,768) | (3456,3328) |
| Requested solar | (576,1024) | (3520,3072) |
| Actual snapped solar | (584,1032) | (3528,3080) |
| Nominal position after 64 moves | (620.59715,845.61140) | (3475.40285,3250.38860) |
| Distance to requested site | 183.87876 | 183.87876 |
| Distance to snapped site | **189.94752: outside reach** | **178.32200: inside reach** |

This source-only arithmetic uses direct open-ground movement at 37.5/30 = 1.25 units/tick; its 64 moves exactly match the observed side 1 place tick 255 after dispatch execution at 191. Side 0 stops at raw-site reach and repeatedly fails snapped-site OutOfBuilderRange. Its native PlacementRejected reason/position should still be captured in root's diagnostics; this helper ran no native world. The flat input has uniform height 10, all passability masks true and no static blockers. Mexes are initially within build range and do not lie across these solar approaches. Pending projects have no occupancy reservation until placement, so the unplaced solar does not itself block its route.

Minimal correction at `../minibar/src/world.rs::issue_build_internal`, immediately before allocate_project_id (pre-fix line 1293): canonicalize `position = snap_position(position, target_def.strategic.footprint, facing)` for building definitions before storing ProjectRuntime and calling route_task. Routing, travel stop, construction reach, assist destination and placement then share the same physical center. Nonbuilding Build behavior is unchanged. `issue_wall` uses this same internal function, so building wall definitions receive the same correction. No inflated range, direct unreachable fallback, deadline increase or fixture relocation hides the failure.

Incremental patch: `runs/ach-1104/native-patch/snapped-site-incremental.patch`, SHA256 `910dc8092dcaaf8b35a5dfc92fd11133aa0852508802b681856884c2582c29dd`. Exact live pre-snap `world.rs` hash is `b47c85a19474c82ba6acddf47902ef04bcd175ca11997c4b7a7836ebeec0953c`; untouched byte copies are retained in `pre-snap/src/`. Both combined-to-original-baseline and incremental-to-pre-snap application checks passed. Rustfmt parsed the modified temporary file. Root applies and runs green regression; no sibling source or failed fixture/run was edited by this helper.

This corrects execution consistency, not mirror authoring: raw coordinates exactly on odd-footprint snapping ties do not map to exact mirrored physical centers. Later symmetric geometry should author already-snapped odd-footprint centers and verify both actual footprints; preserve this failed fixture as regression evidence. General approach-region routing near occupied goals/obstacles remains separately qualified; this patch retains legal routing and the already-in-range check.
