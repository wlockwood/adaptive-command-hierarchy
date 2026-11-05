# ACH-1127 temporary builder priority handoff

Implementation delivered; root owns all Cargo/native execution, sibling application and qualification. No helper native or Cargo call was made. No commit was made.

## Public interface

`ach_core::build_priority::TemporaryBuildPriority::default().reconcile(now: Tick, candidates: &[BuildPriorityCandidate]) -> Vec<BuildPriorityChange>` consumes a full owned-current-fact snapshot for one team. Root exports the module.

Candidate fields: `builder: UnitId`, `project: ConstructionId`, `urgency: u8`, `owned`, `live`, `safe`, `current_assignment` booleans, `status: BuildPriorityProjectStatus`, `progress: f64`. Status is `Active`, `Complete`, `Canceled`, or `Lost`. Positive urgency selects critical work; zero never promotes. Higher urgency wins; project ID and builder ID break ties deterministically.

Change fields: `builder`, `project`, `high: bool`, `expires: Tick`, `reason: BuildPriorityReason`. Reasons are `Promoted`, `Complete`, `Canceled`, `Lost`, `NewAssignment`, `Unsafe`, `Expired`, `Stalled`. Missing/duplicate facts clear active leases as lost. Nonfinite/out-of-range progress cannot promote. Repeated/stale ticks cannot refresh leases or replace newer evidence.

One policy instance allows at most one project and two builders. A lease lasts at most 900 ticks; late helpers inherit the original expiry. No progress for 90 ticks clears a lease. Any clear starts a 300 tick team cooldown, preventing immediate rotation through other builders/projects. Progress never renews expiry. Full progress clears as complete even before an explicit terminal status arrives.

`CoreCommand::SetBuildPriority { builder: UnitId, project: ConstructionId, high: bool, expires: Tick }` translates exactly to native `StrategyAction::SetBuildPriority { builder: EntityId, project_id: u64, high: bool, expires: u64 }`, without canceling work first.

`Roster::register_build_priority_assignment(builder, project, epoch)` enrolls trusted current project evidence after the project is enrolled through `register_construction`. `forget_build_priority_assignment(builder)` revokes it; forgetting a project or removing a builder also revokes it. Promotion requires controller 3, a Builder/Factory role, the current ownership token, owned project and explicit current assignment. Clear permits no assignment for idempotent cleanup, while retaining controller/actor token checks. Root should log clear reasons for lost actors without issuing a command to an actor that native code already removed.

`PendingActions::set_build_priority_assignments(BTreeMap<UnitId, (ConstructionId, u64)>)` replaces current trusted assignments. Promotion requires the disclosed active own actor, controller 3, matching assignment/epoch and an expiry in `(snapshot.tick, snapshot.tick + 900]`. Clear accepts an absent assignment and rejects an unrelated extant assignment. Roster remains the final authority for the current actor ownership token.

Native `World::realized_build_work(side: u8) -> Vec<minibar::world::RealizedBuildWork>` returns only that side's latest physical-step receipts. Receipt fields are `builder: EntityId`, `project_id: u64`, `work: f64`, `applied_progress: f64`. Work equals actually allocated progress times source build time. Receipts are transient evidence, excluded from state hashing. Root/Claude can use this for actual work clocks; requested build power is not realized work.

## Source audit and mechanics

BAR source: `D:/code/BAR/Beyond-All-Reason/luarules/gadgets/unit_builder_priority.lua`, SHA256 `6be3e1e232a3d1cbcd5180c8e999ed2fbca9d251228014c9e4d2f932dea3aa73`.

The gadget marks individual builders low/high (lines 62-72, 273-294), permits assisting/build-option actors (128-129), reserves full-speed nonpassive builder draw and nonbuilder draw before allowing passive builders to consume the remaining streaming budget (361-477), and restricts their actual build speed instead of requiring a full project cash reserve. BAR defaults high and uses periodic low-builder gating with small anti-decay nudges. ACH deliberately uses bounded normal/high leases and native economy tiers, an approximation rather than a claim of engine parity.

Native project demands are split across contribution tiers, not promoted wholesale. High tier 99 remains below upkeep 100. High potential work takes the project's remaining-work cap first; normal helpers receive the remaining capped demand, so they cannot dilute a high builder's near-completion demand. The economy allocates actual stored resources and this tick's gathered income. Allocations are recombined into one project progress ledger. Per-builder realized receipts use the actual per-tier requested work and fulfillment. The original plan/allocation path is preserved when no contributing builder has high priority.

Native leases require an active own capable actor and its explicit current owned project. Native bounds allow at most two builders on one project, at most 900 future ticks, and repeated promotion cannot extend an existing lease. Leases purge on expiry, project termination, changed project, lost ownership or death; Build/Assist reassignment, replacement movement/attack, repair/reclaim and explicit order cancellation clear them immediately. Factories bind priority to the current project, never future queue entries. Lease state is hashed only when nonempty, preserving legacy no-priority hash bytes.

Repair audit found multiple builders independently requesting the same missing health, spending for duplicate gains and overcounting `health_repaired`. The patch shares target remaining health before resource allocation; requested resources, applied gains and repaired-health metrics now refer to clamped nonoverlapping work. This can favor a lower builder ID for repair contribution, while preserving target gain/cost conservation.

## Native patch application

Canonical artifact: [minibar-build-priority.patch](../../patches/minibar-build-priority.patch), 551 lines, SHA256 `74e15dce697931071f6b4fdcf5bf5290f99a93ecbc913836941ab7cd82dd9f4f`.

Original sibling baseline byte hashes:

| File | SHA256 |
| --- | --- |
| `src/strategy.rs` | `1e70f91f7f351d99128a9b0a2ff078a00b7e5673ea234bed0246b96f3e377327` |
| `src/world.rs` | `54985c883debbe25260f4b5bf0ab3b85763fa87dba006979c3d975c00497d727` |

Root reported applying the initial 506 line canonical artifact with SHA256 `e7f63147eaf17e42cf337a1ce9530029a6431bd2fd69035100ec609488bc764d`. For that already-applied state, apply only [minibar-build-priority-incremental.patch](../../patches/minibar-build-priority-incremental.patch), 59 lines, SHA256 `0e1e86a9bae65e81dd9a9727b43627b04b3fc1e290915b0dddacfccb01a5a1fe`. It corrects the near-completion cap and receipt accounting and extends the existing shared-project test. Never apply the canonical patch on top of the initial patch.

After that initial patch plus incremental patch, apply [minibar-build-priority-expiry-test.patch](../../patches/minibar-build-priority-expiry-test.patch), 41 lines, SHA256 `3d95d513b2b5b37daa57e4b3d9e419c02b9adb0f2448785eeda51c9f0ce153fb`. This changes only the expiry test to use two shorter physical steps and adds per-step receipt/progress assertions. The latest canonical artifact already contains all three sequential patches.

For an untouched exact original baseline, root can run `git -C D:/code/BAR/minibar apply --check D:/code/BAR/adaptive-command-hierarchy/patches/minibar-build-priority.patch`, inspect the artifact, then apply it. For the already-applied initial artifact, substitute the incremental patch path. Root has sole authority to apply sibling changes and run Cargo/native checks.

## Verification prepared versus observed

Prepared six core pure tests in `crates/ach-core/tests/build_priority.rs`: team caps/expiry/cooldown; no-progress and rotation prevention; each terminal/unsafe stop reason; invalid/unknown facts; urgency, inherited helper expiry and stale ticks; actor epoch/project authorization.

Prepared three adapter transport tests in `crates/ach-minibar/tests/build_priority_transport.rs`: exact action without order cancellation; controller/epoch/project/expiry rejection; idempotent vanished-project clear and unrelated assignment rejection. These use only the strategy emitter, no world physics.

Prepared exactly seven native fixtures, all named `temporary_priority_*`, inside the patch: zero-bank scarce-income priority; shared-project per-builder priority including last-step cap; expiry and unrelated-project rejection; cancellation and idempotent clear; repair overcount/resource clamp; upkeep priority and legacy normal fairness/hash; changed assignment and nonrenewable native lease.

Root reported observing the initial core RED compile result for missing policy API/command before granting implementation GO. Helper observed successful patch generation, stable baseline hashes and a clean `git diff --check` (repository CRLF warnings only). Helper did not run Cargo tests, native fixtures or episodes and makes no passing/qualification claim. Root must record actual GREEN results and prospective-budget registration before native execution.

Root subsequently reported native qualification: six fixture tests passed; `temporary_priority_expires_and_rejects_unrelated_builder_project` failed its expected `.15/.05` progress split. Source diagnosis found a test expectation error, not an expiry phase error: native increments tick after physics, so the lease applies during the first step and expires before the second allocation. A one-second step requests full project work; on the second step the first frame has only `.9` remaining while the second has `1`, and the preserved normal allocator correctly splits scarce income proportionally across those capped demands. The original expected values incorrectly assumed equal demand. The test-only patch keeps exactly one world and two steps, changes each step to `0.1` seconds to avoid the remaining-work cap, and asserts first-step exclusive high work followed by equal normal work after expiry. Root owns the separately registered single-fixture rerun; it remains unobserved by this helper until root reports its result.

## Discrete metal placement followup

Separate artifact: [minibar-discrete-metal-nearest.patch](../../patches/minibar-discrete-metal-nearest.patch), 171 lines, SHA256 `4f571bf5de17ce6ec4d8c69712c20e756e5cd95b72466cff3047c07c62d23a6b`. The priority canonical patch was not changed by this followup. Baseline SHA256: `src/map.rs` = `d00bfda6289b9cacea7b53fa9d07aacb922feffbfc200ab56cf9f14ff94805b0`; `src/placement.rs` = `8b7ec1d0586a12368aac00382cf7b778fab8dbe454b3da38eb1faa116d3fa0d0`. Root checks/applies this separate patch in the sibling checkout.

Source diagnosis: native placement selected the first discrete source node within the extractor radius. With initial node `(3328,3328)` listed before expansion node `(2944,3328)`, spacing 384 and extraction radius 500, the expansion incorrectly selected the already reserved initial node. Meanwhile `CompiledMap::metal_yield_at` used the maximum yield of every node within radius, so selected spot identity and credited yield could refer to different nodes.

The patch adds public `CompiledMap::nearest_metal_node(x, z, node_radius) -> Option<usize>`. It selects minimum squared distance within reach; exact ties use source node index. It never consults dynamic reservations. Placement selects this node from the snapped prospective position, then rejects if that exact node is reserved. A farther unreserved node is never a fallback. `metal_yield_at` reads this same nearest discrete node's yield; its existing `max(raw_field_sample, discrete_yield)` combination is retained, avoiding double credit for two representations of the same metal. A farther richer discrete node cannot substitute its yield for the selected node.

This is explicitly a nearest-node, one-extractor-per-discrete-node simulator approximation for the public spot representation. It does not establish parity with BAR/Recoil's raw extraction-field and overlap mechanics. Raw metal-field sampling and continuous-extractor overlap logic are unchanged. The source node order remains part of deterministic tie identity.

Four new pure placement fixtures are included in the patch, prefixed `discrete_metal_nearest_`. They construct only `CompiledMap` and `OccupancyGrid`, never `World` or physical steps: distinct exact expansion remains legal inside another reserved node's radius; a nonoverlapping footprint selecting the same nearest node rejects despite a free farther node and becomes legal after reservation release; equal-distance selection stays on source index zero even when reserved; nearest discrete yield cannot borrow a farther richer node's yield or satisfy its minimum-yield requirement. These are prepared, not run by this helper. Root can run the pure `cargo test --lib discrete_metal_nearest_` filter in the sibling crate without adding native-world qualification calls.

Root admission audit: `opening/security.rs::assess_construction_site` reconstructs body footprints through `body_grid`, but that grid does not reconstruct discrete metal reservations. `opening/placement.rs::known_grid` likewise adds cell layers only. Therefore known extractors with different nonoverlapping footprints can still select the same public nearest node during preflight; native placement then rejects later.

Recommended bounded host fix: before admission, select the candidate's nearest node from its source-snapped position, facing, footprint and extract range. Compare against the same selection for every owned disclosed existing extractor/frame and every reserved `ProposedFootprint` extractor; matching node identity means `NoPlacement`. This uses public catalog/map and own snapshot facts only. Alternatively reconstruct actual resource reservations in the grid, but `OccupancyGrid::reserve_metal_spot` requires an enrolled occupant: add/check a distinct empty-cell synthetic occupant first, reserve its exact nearest node and check the result. Calling reserve with an unregistered ID silently returns false. Do not mask conflicts by selecting a farther free node.

## Failed rolling-call source diagnosis

Root reported frozen v3 ridge-rolling call 17 stopped with `opening side 1 tick 3961: Duplicate`; only CLI failure metadata was available. This helper made no reproduction call and inspected source only.

Strong candidate cause: `adaptive_runner.rs::update_site_security` retains requests by job across history and reinserts terminal bridge jobs with `finished=true`. `protected_sites.rs::update_construction_security` rejects duplicate builders across every request, including finished history. Therefore one constructor's finished forward project plus its next forward project creates two different jobs with the same builder and directly returns `CoreError::Duplicate`. This callback still runs with `require_forward_escort=false` whenever economic planning and Operations are enabled. It is a deterministic source-level failure path; the specific call remains to be confirmed by contextual error/partial evidence.

Recommended diagnosis context: wrap the construction-security callback and record `(job, builder, finished)` for its input requests. Recommended bounded correction: require unique job identity for all requests but builder uniqueness only among unfinished active requests, while still processing finished requests to retire their old guards; alternatively remove finished requests and rely explicitly on the callback's removed-request retirement path. Keep a pure regression fixture with one finished old job and one active new job sharing a builder, plus rejection of two simultaneous active jobs for one builder. Priority assignment registration itself returns authority/ownership/conflict errors rather than `Duplicate`, and budget duplicate reservation IDs return `ConflictingRevision`, making those paths weaker candidates.

Root integration verification: native priority/repair mechanics, focused pure controller/transport/Operations/security tests, source-wide compile and corrected bounded openings are recorded in [ACH-1126 results](../../design-docs/ACH-Protected-Expansion-Results.md). Completed code delivery does not establish a defensive champion; qualification limits and retained failures remain explicit there. No remaining helper source/Cargo/native reservation.
