# ACH-1104 independent opening review

Review date: 2026-10-26. Scope: the approved [five-minute opening spec](../../design-docs/ACH-Five-Minute-Opening-Spec.md), core opening evidence/cash-flow/roster/team contracts, opening bridge/production/runner/Operations, command adapter, CLI and native protocol patch. Root was concurrently integrating fixes and defense presentation. This is a source review, not a frozen-build qualification receipt.

No source edits, Cargo, native calls, Git operations, training changes or campaign changes were performed. Only this report was written. The parent reported 19 of 48 registered qualification calls consumed when this review began; this review consumed zero.

## Final disposition after call 33

All concrete ownership, lifecycle and evidence defects raised in this review have been corrected or explicitly bounded in the final inspected source. No additional important feature finding was established before handoff. This disposition is based on source reads and existing artifacts, not new execution by this reviewer.

- Historical `plan_completed` now uses retained completion tick plus activation. Read-only inspection of `runs/ach-1104/opening-qualified-02/result.json` confirms side 0 remains plan-complete after two later losses: all 17 jobs historically completed/activated. Call 33 completed 9,000 ticks, zero rejected actions and zero unresolved jobs on both sides; its casualty-unknown list is empty.
- Existing pre-step casualty identities are updated when native EntityActivated/FactoryReleased events occur in the destruction tick. Any death lacking that pre-step identity is explicitly preserved in `referee.unattributed_casualties`, without invented type/cost/membership. Unknown metadata therefore remains a visible approximation limit rather than silently disappearing.
- Offline inspection now prefers self-contained replay final evidence. Only legacy replays missing final sides may consume a companion result; name, seed and horizon must match, and the presentation receipt includes the companion fingerprint.
- Factory cancellation and unfinished-product destruction reset the exact surviving factory project binding; known-route/menu/authorization/Armada preflight, Lost reservation reconciliation and physical objective timing remain present.

Read-only inspection of `runs/ach-1104/stage-d-summary.json` confirms **eight completed 9,000-tick cases**, zero rejected actions, zero unresolved jobs and zero unknown casualties. The [results document](../../design-docs/ACH-Five-Minute-Opening-Results.md) records 33/48 total calls used and all six captures consumed, including failures and repeats. This reviewer consumed zero calls. The eight-case D allocation is exhausted and must not be expanded from these outcomes.

Stage D establishes runnable terrain/investment contrasts and truthful negative evidence, **not defense-policy superiority or opening-learning readiness**. The four-LLT fortresses were not meaningfully attacked and fired zero shots; fourth-extractor greed remained roughly 9.5% constructed at the horizon; both central-gap choke LLT frames were lost before completion. The shifted-gap choke case produced nine shots from its surviving LLT. These are retained limitations, not reasons to score an unfinished extractor as future income or an unattacked fortress as effective defense. Further pressure/construction-safety qualification needs a new bounded manifest, as recorded by root under ACH-1120.

The supplied Guard call 24 is a separate 900-tick mechanic probe: root's results record 11 launches and 2,900 damage at horizontal distance 1,440, beyond nominal 1,220. Its explicit enabled/powered initialization does not establish passive source-default activation, normal opening construction activation or affordable five-minute plasma production. That exception remains an explicit limit.

## Earlier follow-up after call 23 (retained review history)

The source was reread after root's corrections. Factory cancellation and product-loss removal now reset only the matching producer project, leaving queue/repeat policy intact. Root reports call 22 passing the canceled/destroyed factory-product recovery check. The registration ledger retains earlier attempts 20 and 21; their existence is not overwritten by the later success.

The preflight now runs before World construction and requires the Armada commander, public known movement masks for mobile builders/products, valid source producer menus and a sufficient explicit lifetime cap. Lost reservations reconcile their unspent permission. Compact results now include a referee casualty ledger with type/definition, side, active state, source cost and pre-step platoon; this resolves ordinary preexisting-unit loss attribution. Timestamped Destroy windows and online ProtectUntil latches remain in the current source.

Read-only inspection of `runs/ach-1104/opening-qualified-01/result.json` confirms the call 23 artifact has 9,000 ticks, zero rejected actions, 17 submitted jobs and zero unresolved jobs on each side, seven casualty records, and 13 shots from side 0's source LLT. This is an existing artifact inspection, not a new episode. The two sides' plan completion is discussed below; submitted jobs do not establish all jobs finished successfully.

At this earlier review point the eight cases in `examples/bar-opening/placement/manifest.json` were preregistered inputs with no Stage D outcomes reviewed. Their final disposition is recorded above. The source-derived passive activation/firing fidelity of optional `armguard` remains a separate gate: an explicitly enabled supplied-unit mechanic probe can qualify that probe's firing geometry, but does not prove a normally produced source-default Guard will activate and fire without an explicit owned activation policy.

### Resolved in final source / call 33: plan completion erased by later product loss

The earlier `OpeningSideResult.plan_completed` required every job's **current** state to be Completed and activated. In call 23, side 0 had all 17 jobs with a recorded completion tick and activation, but `plan_completed` was false because two produced combat units later died. This conflated execution completion with subsequent survival. Side 1 had only 16 historical completions: mex job 1000010 was Lost before completion, so its false result was justified. The final source uses historical completion/activation, and call 33 records side 0 true after its later losses.

Use retained completion/activation evidence for historical plan completion, and report current survival/loss separately. This matches the existing `opening_policy::predecessor_resolved` contract that a completed Pawn's later loss does not undo execution of the plan. A pure result/policy test covering completed-then-lost versus lost-before-completion can verify the correction without another native call. Source: `opening/runner.rs` final `plan_completed` expression and the call 23 result above.

### Resolved by explicit lifecycle supplementation / unknown evidence: same-tick casualties

The initial casualty identity map was populated only from snapshots before `World::step`. An entity first placed and destroyed within that one physical step received a destruction ID/tick but no typed casualty record, while an existing inactive frame activating before same-tick death retained its earlier inactive flag. The final source supplements active status from exact activation/release events and explicitly lists deaths without identity under unattributed casualties. Pre-step membership remains the attribution boundary; unavailable metadata is not fabricated. All eight D cases and final C call 33 record zero unattributed casualties.

Focused checks can feed synthetic event sequences to a pure casualty recorder: same-tick placement/loss, inactive-to-active-to-loss, and an already active pending-transfer unit. Reconcile destruction coverage without pretending that a nanoframe loss was an active-army casualty. This is an edge of the new evidence implementation; it is not a claim that the seven call 23 casualties are incorrect. Source: `opening/runner.rs` construction of `casualty_identity` and conditional removal on EntityDestroyed.

### Resolved in final source: offline companion provenance

The earlier `ach-opening --inspect` overlaid sibling result data while recording only the replay fingerprint. The final source prefers self-contained replay evidence; legacy fallback verifies name/seed/horizon and records the consumed companion identity. Thus changing a used companion changes the receipt, and an accidental mismatch is rejected. Source: `crates/ach-runner/src/bin/ach-opening.rs` legacy companion and presentation receipt branches.

### Placement and normalization review limits

The updated siting module preserves a bounded candidate set, actual snapped footprint, known factory exit reservations, public movement/body checks, source weapon range/arcs and conservative terrain/known-static fire checks. Candidate ranking is a diagnostic over public approach probes; it does not claim actual enemy access, future occupancy, ballistic shot success or defense investment superiority. Coverage/Approach selection is now wired to submitted plan sites and retained in job evidence. No additional concrete hidden-world input leak was established.

Shared viewer normalization preserves scalar unit/project/controller identities as strings, including transfer membership endpoints and casualty platoons, while retaining tick/count fields as numbers. HTML embeds JSON with '<' escaped and shares the offline viewer path. The opening actor panel projects own objectives and withholds referee physical results until referee view; this is presentation separation, not a claim that a downloaded full replay is a secure redacted export.

## Initial findings, retained with resolution status

### Resolved in source / root call 22: factory bound to deleted work

`opening/runner.rs::OpeningHost::update_inner` sends `CancelConstruction` for every overdue job with a project, including Produce jobs. `commands.rs` translates this to native `CancelTarget::ProjectId`. The reviewed native `World::cancel_project` removes project runtime, construction state and product entity, and clears builder tasks, but does not reset the owning factory state. `Factory::pre_construction` preserves `Constructing { item, project_id }` indefinitely, and `post_construction` cannot advance when that construction entry has disappeared.

The bridge truthfully records cancellation and releases its factory lease. A later job can therefore queue against a factory still constructing the canceled identity; it stalls or the bridge rejects the mismatched old item/project. An accepted cancellation must reconcile producer state as well as delete the project. Also cover destruction of an unfinished factory product: `destroy_entity_after_witness_capture` similarly removes the linked project, and should not leave its surviving factory stuck on that ID.

Source: `crates/ach-minibar/src/opening/runner.rs:138`, `crates/ach-minibar/src/commands.rs:54`, `../minibar/src/world.rs:1390`, `../minibar/src/world.rs:1511`, `../minibar/src/construction.rs:584`, and the cancellation/loss hunks in `patches/minibar-opening-protocol.patch`.

Focused check: cancel a partially built factory product, verify exact sunk spend and removal once, then queue a different product and observe its own project/release; repeat after product-frame destruction. At initial inspection this was absent. The follow-up source includes both reset paths and root reports registered call 22 passing; see the current-status section above.

### Resolved for preexisting units: compact casualty/trade attribution

The initial compact runner exported final living `OpeningUnitResult` rows, aggregate side damage and destruction IDs/ticks without a dead unit's side, definition, role, source cost or platoon assignment at destruction. Decisions were retained only for full captures. Consequently those initial compact results could not establish commander/factory/builder losses, per-platoon losses or actual cost trades solely from the artifact. A current catalog plus a bare dead ID does not recover its definition or historical assignment. The follow-up source adds these fields; the remaining same-tick lifecycle edge is recorded above.

The approved measurement contract requires these distinctions. This is an evidence gap for Stage C and comparative claims, rather than evidence that construction or combat physics is wrong. Keep a referee-only pre-step identity/assignment ledger and emit a compact death record with tick, entity, side, role/definition, source cost and assignment at destruction; attribute each loss once, including units pending transfer reset. Preserve legal actor reporting separately.

Source: `opening/runner.rs::OpeningReferee`, the physical-step event collection, and final `units` construction. At final inspection, root had added timestamped `OpeningDestruction { unit, tick }` for objective evaluation; those timestamps fix the timing issue below but do not supply casualty attribution.

Focused check: pure event-ledger tests for a produced combat unit dying while reserve, after transfer and during reset; initial commander loss; factory/builder loss; duplicate destruction ingestion; matching side totals without repeated platoon totals. Qualification should inspect the compact result directly, not infer these metrics from a successful replay.

### Resolved at opening preflight: unknown builder movement class

The native route patch prevents direct fallback after a failed route when a movement class is known. It explicitly retains `waypoints.push_back(destination)` when the class is absent. The opening runner accepts any mobile builder with appropriate build options and does not itself reject an unknown builder movement class before dispatch. Such a catalog/start can still execute direct travel without a proven terrain route.

The new opening preflight rejects mobile producers/products whose movement class is absent or lacks a public mask before World construction. The legacy native fallback remains outside this qualified opening input boundary. This was not evidence that the known-class unreachable regression failed.

Source: `patches/minibar-opening-protocol.patch` route-task hunk (`has_movement_class`), native `world.rs::route_task`, and `opening/runner.rs::run_opening` commander validation.

Focused check: reject unsupported mobile builders with unknown route class before an episode starts, or explicitly keep them stationary with a bounded blocker. A pure catalog/config refusal test is sufficient to enforce the former without spending a native call.

## Issues reported and corrected in concurrent source

These were concrete issues in the initial reviewed source. Root changed source during the review; passing build/test evidence belongs to root's receipts.

1. **Objective time windows.** Initial `Destroy` physical success tested only membership in a global destroyed-ID list, so a target destroyed after an archived mission's deadline could count as success. Initial `ProtectUntil` examined final target survival rather than sampling its requested success tick. The latest source adds timestamped destructions, inclusive `issued..=min(deadline,expires)` filtering, exact physical-tick protection latches keyed by side/platoon/mission/revision, and `Option<bool>` for an unobserved protection deadline. This matches the intended separation of physical result and actor confirmation. Existing generated Operations missions use the opening horizon as their deadline, so the original final-survival shortcut happened to match those particular defense contracts, but was not a general contract.
2. **Lost-job authorization.** Initial `OpeningHost::capture` canceled ledger reservations only for Canceled/Rejected jobs. A confirmed partially spent Lost job retained its entire original lifetime authorization instead of retaining sunk spend and releasing only the remainder. Latest source includes Lost in this terminal reconciliation. Native stocks must remain unchanged; ledger release is permission, not a cash refund. Root should verify repeated capture remains idempotent and later confirmed spend cannot increase after reconciliation.

Focused checks: destruction exactly at issued/deadline/expiry, before issuance and after deadline; a protected asset surviving its requested tick then dying later; an unreached deadline returning unknown rather than false success; a partially spent Lost reservation retaining spent cost exactly once and permitting another investment only within the original cap.

## Ownership, evidence and lifecycle checks that look sound by inspection

- The team remains the single roster/proposal authority; builders and factories stay under ControllerId 3. New combat releases enter reserve. Opening revisions reuse persistent contexts and recipients; retirement changes epochs, retains archived mission outcomes and requires native reset before new tactics. Opening mode does not stop the economic horizon merely because current missions terminate.
- Construction acceptance is distinct from correlated `BuildExecuted` project identity. Progress and generation sampling follow proof of an owned project/frame. Missing execution evidence retains an unresolved lease instead of authorizing a duplicate job. Factory release requires the tracked product/frame/project, final progress and spend; activation is verified separately against the owned product.
- The bridge captures each physical tick, retains authoritative cumulative spend, and handles own generation separately from team stock/overflow. Final per-entity generation is reconciled against actual native generated totals. Builder loss does not itself fabricate frame removal or cancellation.
- Cash forecasting and lifetime authorization remain separate from native resources. Forecasting uses streamed demand rather than requiring a full above-storage energy cost in the bank. Existing commitments are included; the zero-energy generation exception still requires metal funding. These source checks do not establish that a particular opening avoids economic stalls.
- Operations uses legal current contacts, own assets and declared public survey priors. The inspected defense siting path constructs occupancy from immutable public geometry and actor-known bodies rather than querying live hidden-world occupancy. Native attempted Build rejection is redacted; it remains an attempted action with an operational consequence, not a free placement-preview policy query. No concrete hidden-position/stock leak was established in the reviewed paths.
- The runner observes the full finite horizon and finalizes actor state without emitting horizon orders. CLI inspection rebuilds presentation from recorded data without rerunning simulation. Full captures explicitly say `live_native_pass` and `verified_ticks: 0`; they should not be described as independently reconstructed/hash-verified replays.

## Qualification limits and handoff

This review does not approve new native calls or enlarge the 48-call/six-capture budget. Tests that construct/step a native World consume that budget even when launched under a test binary. Prefer the pure checks above; preregister any additional physics check through the owning root workflow.

Retain the factory-fix and final output qualification receipts, preserve failures and the bounded unknown-metadata behavior, and state Stage D's pressure/construction-safety limitations when handing off. The eight D cases are complete; their completion does not establish defense superiority or opening-learning readiness. The CLI manifest fingerprints executable, native source, patch, catalog and map, but a current source fingerprint alone is not proof that the executable was built from that source; root's source/build freeze and qualified binary receipt remain necessary.
