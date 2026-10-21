# ACH-950: bridge legal platoon focus to optional native fire-target priority

Status: revised design-only review. The transport contract below follows the approved ACH-953 plan; ACH-953 is transport only. This note makes no source, build, test, or native-qualification claim.

## Recommendation

Use an additive typed `CoreCommand::SetFireTarget { unit, target: Option<UnitId> }` command. It is an independent fire preference operation, not locomotion, pursuit, or a durable Attack order. It carries the existing proposal owner, epoch, mission, validity, and proposal ID. Keep `CombatIntent.target` and the current rejection of non-pursuing explicit targets unchanged. Do not add a field to every `CommandProposal`.

Scheduler caches commands by `(unit, channel)`, with private `Primary` and `FireTarget` channels. Every existing command uses `Primary` with its current equivalence, deduplication, and acknowledgment behavior. Only the new command uses `FireTarget`; setting or clearing a fire target must not replace or reissue the primary movement command. Existing proposal IDs, inflight records, and receipt accounting remain in force. A pure `SetFireTarget { target: None }` is valid with no locomotion proposal, so clearing never needs a fabricated Move or CancelOrders.

The later shared-focus policy may append authorized pure fire commands after the actual Move or CancelOrders proposals, with monotonically increasing proposal IDs. That yields Move/Cancel then Set ordering without turning the two operations into one multi-action proposal or changing existing feedback accounting. ACH-953 should establish this transport and its tests before any runtime focus policy is added.

The target is a soft per-unit preference. Select only the current legal focus already produced by `CombatPositioner`; assign it only to an individually eligible shooter. The native engine still decides whether a weapon can fire. The preference does not authorize pursuit, force all units to attack one target, or guarantee a shot.

## Authority and pure clear behavior

Transport validates the normal proposal authority at acceptance and translation: current owner token, epoch, mission, and expiry must pass the existing roster/scheduler checks. The later runtime policy owns deciding which shooters remain in scope. For a still-active unit currently owned by this controller, it must track targets this controller requested and emit a standalone Clear using that unit's **current** valid owner token and current mission context whenever the shooter leaves the shared-focus scope, loses its legal focus, or the applicable mission/policy ends. This works even if the unit has no movement proposal that tick. Never reuse an old token or bypass current roster authorization to clear after transfer.

For a dead, removed, or transferred-away unit, the policy must not forge a Clear under stale authority; the native world is responsible for removing its state with the unit, while the host invalidates its local FireTarget delivery cache. On legal actor snapshots, Scheduler invalidates only the affected FireTarget channel when the target contact is lost or the shooter loses authority/is removed. It retains Primary cache entries and outstanding inflight proposals so eventual receipts are still accounted for.

Invalidation must also protect against late ACKs. Mark the in-flight FireTarget delivery as invalidated (or associate it with a cache generation) without deleting its proposal. Process the later receipt normally, but do not let an accepted stale Set repopulate the current FireTarget cache or erase a newer target state. Since the cache remains invalidated, reacquiring the same contact forces a fresh Set even if the primary command is unchanged. Rejected and expired proposals retain existing receipt behavior. This is scheduler delivery state, not an engine lease: it does not claim recovery after controller/process crashes or clear a target held by an unsupported external client.

Scope exit and mission/epoch change need explicit handling in the later policy and current-authority checks. Transport can reject stale work and forget its delivery cache, but it cannot safely issue commands for units no longer authorized. Do not add a TTL or native lease field absent engine support.

## Focus eligibility and what the native fallback guarantees

Use `PositioningReport.focus` from the existing `CombatPositioner::process`; do not independently pick an ordered mission target, retained search point, or nearest remembered enemy. Before assignment, verify that focus is still a current legal contact in the step snapshot. For each shooter, require active/alive status, own Combat role, membership in the current engagement cohort, not held by the approach pacer, and sufficient observed range after conservatively accounting for contact position error. Skip ineligible shooters; a shared squad focus does not make a short-range unit eligible.

ACH-948's soft fallback is limited to the ordinary current range/category candidate precheck. If the preferred target fails that precheck, native selection can continue with ordinary acquisition. If it passes and is selected, full weapon-specific checks still control launch. Cone alignment, reload readiness, obstruction, and similar mount/physics gates can prevent a shot; no alternate-target fallback is guaranteed for those later failures. Tests and reports must not claim that fallback handles fixed-cone, reload, or obstruction failures. Native action preference acceptance likewise does not prove a shot occurred.

## Adapter and scheduler invariants

The new command maps to MiniBAR's independent `SetFireTarget(Some(id))` or `SetFireTarget(None)` action. `Some` requires a currently available legal contact; unavailable-target feedback remains redacted under existing rules. The command produces one ordinary native action receipt tied to its proposal ID. It does not become Attack and cannot synthesize a chase destination. Leave existing `CombatIntent.target` translation/rejection and all production/movement command behavior unchanged.

Set and Clear share the FireTarget cache channel, independent of the Primary command channel. Repeated equivalent Set/Clear proposals are suppressed only within that channel. Loss/death/removal/authority invalidation clears that delivery state without touching Primary or deleting inflight receipt records. A lost-then-reacquired same target therefore resends. Wrong owner/epoch, mission, or expired proposals remain rejected by existing validation. A standalone Clear must pass with no movement proposal when current authority is valid.

The future policy must issue Clear for an in-scope active shooter when target control ends, then Set a new focus if eligible; order the new pure fire proposals after that tick's actual Move/Cancel proposals. These are separate proposals, so a fire rejection is reported independently and cannot be hidden as a partially successful locomotion proposal.

## Qualification gates

Transport-focused tests should cover independent Primary/FireTarget deduplication; Set and pure Clear with no movement; legal validation of owner, epoch, mission and expiry; lost contact then same-contact reacquisition; authority loss; late accepted ACK after invalidation without stale-cache revival; no loss of receipt accounting; redaction; and unchanged pursuit rejection. Adapter tests should show one-action Set/Clear translation and ordinary feedback. Native tests should establish no chase or locomotion change at queue exhaustion and accurately separate preference selection from actual firing.

Before a later shared-focus combat claim, test focus provenance and per-shooter eligibility, current loss/reacquisition, active-owner scope exit, mission revision, transfer, dead/removed shooters, and Clear without locomotion. Record requested target, native selected target, and actual launch separately. Compare movement with a neutral target control so fire-target changes cannot be mistaken for movement parity. Any fallback test should assert only range/category-precheck behavior unless source and native evidence establishes a stronger guarantee.

Keep the first native gates staged: first prove the zero-chase target transport and unchanged motion, then prove focus assignment and actual fire participation with movement/stations fixed. Only after both pass should an ACH-level matched test assess combat outcomes. Preserve existing ACH-946 production gates and baseline; this bridge does not predict or imply success.

## Capability, identity, and integration boundary

The later policy needs an opt-in configuration whose default is Off and preserves default serialization/artifact identity. Validate the resolved coordinated v3 profile and explicit adapter capability before enabling it; a bundle label alone does not prove support. Include the opt-in in effective configuration identity and disclose that it requests a current focus only for eligible members, does not alter movement, and leaves launch decisions to the engine. Keep that policy/config work separate from ACH-953 transport. The portable patch must identify the exact qualified native dependency and source archive; do not imply the unmodified v3 source supports SetFireTarget.

Do not edit the sibling, use machine-local dependency paths, or fold changes into rejected ACH-941/942/946 evidence. Controller-crash recovery, third-party leases, and native persistence are outside the transport contract unless the engine later supplies and qualifies those semantics.
