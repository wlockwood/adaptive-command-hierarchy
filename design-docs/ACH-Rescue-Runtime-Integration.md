# ACH-1204: rescue parent and executor integration (design, revision 2)

Written for: the root reviewer who will assign implementation. Status: design only, revised after root's "changes required" note. No source, Cargo, native, optimizer, frozen artifact or budget was touched; no fixture file was added (a Python re-model of a Rust state machine would prove only itself, so the checks are Rust tests, section 11). The independent audit `runs/ach-1195/review-rescue-integration.md` did not exist when this was written; I folded in the corrections stated on the task page after verifying each against source, and will revise again if the audit adds more.

Inputs read at the cited paths: [ach-1044-rescue-contract.md](ach-1044-rescue-contract.md), `crates/ach-core/src/team/rescue.rs`, `contracts.rs`, `missions.rs`, `runtime.rs`, `runtime_team.rs`, `roster.rs`, `team/{config,platoon,assignments,runtime,operations}.rs`, `brains/{operations,orderly_withdrawal}.rs`.

## 0. What changed from revision 1, and the evidence

| # | Root correction (task page) | Verified at | Effect on the design |
|---|---|---|---|
| C1 | `MissionOrder.recipient` is not the token owner of every unit; bind each named unit's actual current token, not a new scalar owner | `MissionOrder::new` sets `recipient: ControllerId(10)`; standalone squad owner is `ControllerId(10 + squad)` (`runtime_team.rs:25-29`); team platoons allocate a recipient, a scout owner and one owner per squad (`team/platoon.rs:24-52`); `Roster` tokens are per unit `{owner, epoch}` (`roster.rs:4`) | The scalar `owner` field I proposed is **removed**. Section 2 binds per-unit tokens. |
| C2 | Same-kind/same-target revision records `Superseded`, not `ProtectionAbandoned` | `MissionBook::apply` (`missions.rs`): abandonment only when the previous order is `Defend` and the new kind or target differs; otherwise `Canceled/Superseded` | My revision-1 claim was wrong. Section 8 separates the mission's own outcome from a rescue outcome and records abandonment in the rescue record, never by relying on a closure. |
| C3 | No live trigger and no reusable child creation API in the team runtime | `TeamConfig::validate_mode` accepts only `Raid`/`Defend` (and `Hold` for openings), else `UnsupportedConstraint` (`team/config.rs`); the withdrawal report is produced only when `order.kind == Withdraw` inside a `HierarchyBot` with a non-legacy `orderly_withdrawal` mode (`runtime.rs:1801-1811`), which itself requires a non-Legacy platoon policy and coordinated engagement (`runtime.rs:459-466`); `revise_opening_subordinate` and `retire_opening_subordinate` require `opening_wait_for_reserves` (`runtime.rs:760-810`) | Section 1 re-scopes the trigger honestly; section 7 designs a non-opening creation transaction from the real APIs. |
| C4 (D1) | u64 roster revisions throughout, checked arithmetic | `contracts.rs:264` u64 vs `rescue.rs` u32; mission revision is u32 on both sides | Adopted (section 2). |
| C5 (D3) | Mission expiry in the fresh context and clamped at application | `MissionOrder::validate` requires `issued <= now < expires` and `deadline <= expires` | Adopted (sections 2, 5). |
| C6 (D4) | A declared energy bound is never merely logged | see C7 below for the metal side | Adopted: `UnsupportedConstraint` (section 8). |

Additional findings from re-reading source:
- **C7. `max_expected_loss_metal` has no runtime consumer.** The only references are `MissionOrder::validate` (finite, non-negative, and positive for `Delay`) and two assignments of `10000.0` in `brains/operations.rs`. Nothing stops units once a loss "budget" is reached. My revision-1 statement that the child order would carry the metal budget downstream implied enforcement that does not exist; section 8 corrects it and raises it as decision D5.
- **C8. `TeamAssignments::transfer` is general, `transfer_reserve` is the restriction.** `TeamAssignments::transfer(unit, expected_token, destination, destination_owner, tick, roster)` validates both bindings, token equality and epoch overflow atomically per unit for any platoon-to-platoon move (`team/assignments.rs`); the "reserve only" rule is `TeamRuntime::transfer_reserve` (`team/runtime.rs:105`, `assignment(unit) != Some(None)`). This answers my revision-1 open question.
- **C9. `PlatoonRuntime::new` cannot adopt existing units.** It calls `roster.insert(unit, owner, Combat)` and `assignments.register`, which return `Duplicate` for a unit already in the roster (`roster.rs insert`, `assignments.rs register`). A split needs a new constructor, not the existing one.
- **C10. Membership follows tokens.** `reconcile_members` drops from a worker's squad any unit whose token owner is no longer that squad's owner (`runtime.rs:1081-1099`), so a token transfer detaches a unit from its old worker on the next reconcile.
- **C11. `OrderlyWithdrawalReport.emergency_release_requires_parent` is hard-wired true** and "protected" is a *unit in the controlled cohort* with a `WithdrawalRole::Protected` role, not a structure target.

## 1. Where a rescue can happen today (the trigger, stated honestly)

A `RescueAssessment` can currently be built from live data in exactly one place: a **standalone `HierarchyBot`** (no `PlatoonBinding`) running a `Withdraw` mission with `orderly_withdrawal` on. There its own Operations controller issues and revises orders (`runtime.rs:1252`, `binding.is_none()`), its units carry `squad_owner` tokens (`ControllerId(10+squad)`), and a withdrawal report exists. In `TeamRuntime` (supplied-force and opening) there is **no** trigger: Withdraw platoons are rejected by config and no withdrawal report is produced for Raid/Defend platoons. So:
- Phases P1 to P3 target the standalone bot only.
- Rescue in a team needs a separate prior decision to allow Withdraw child missions there, plus the creation transaction of section 7. That is P4 and is not committed by this document.

Out-of-band parent input already has a precedent: `HierarchyBot::assign_scout_job` and `release_scout_job` (`runtime.rs:596,607`) are public methods called between steps. Directives enter the same way: `submit_rescue_directive(...)` and a getter for the pending assessment, rather than a new field smuggled through `MissionReport` or `AdapterFeedback` (no wire change).

## 2. Contract v2 (P0, `team/rescue.rs` + its test file)

Schema 1 to 2 (v1 refused as `UnsupportedSchema`). Changes, all data-only:
1. `roster_revision: u64` in the assessment, directive, context and release plan. No `as u32` anywhere. Mission revisions stay u32 (the mission types are u32 everywhere) and every increment uses `checked_add`, refusing with `RevisionExhausted` and preserving orders.
2. **Per-unit token binding replaces the lease holder check.** The assessment gains `bindings: Vec<UnitBinding { unit, owner: ControllerId, epoch: u64 }>` for **every** named unit (protected, escorts, candidates), copied from the live roster token at assessment time. The context supplies `tokens: Vec<UnitBinding>` read from the live roster at validation time. Validation requires, for every unit the directive names, `current token == assessed token` (any transfer, reset or reassignment since the assessment makes it stale: `StaleUnitBinding(unit)`), plus live membership in the mission's roster. `ctx.parent` remains the **authority** (compared to `directive.parent` and `MissionOrder.parent` only); no scalar "owner" is introduced, so squads and scouts with different owners work unchanged.
3. `LeaseView.expires` is dropped as a free-standing field. Authority duration is `ctx.mission_expires = min(order.expires, order.deadline)` (C5), and a directive whose `expires` exceeds it is refused `DirectiveOutlivesMission`. The same clamp is enforced again at application (section 5).
4. `RescueContext.enforceable: EnforceableBudgets { metal: bool, energy: bool }`, both **false** until a downstream enforcer exists (section 8).
5. `RescueAssessment::content_digest()`: the digest with `observed_at`/`evidence_expires` zeroed, for repeat suppression (section 4). Equality of full content, not the 64-bit hash, decides sameness.

`RescuePolicyMode::Disabled` stays the default.

## 3. Legal assessment construction (P1, NEW `team/rescue_assessment.rs`, pure)

`build_assessment(&ActorSnapshot, &OrderlyWithdrawalReport, &MissionOrder, &UnitBindings, &CatalogPrices, &EmitConfig) -> Result<Option<RescueAssessment>, BuildRefusal>`; it reads no referee state and only the `EvidenceSource` kinds the contract permits.
- **Sets.** `protected` = units with role `Protected`; `escorts` = `Escort`; `candidate_survivors` = own, alive, mobile, in this mission's roster, not protected, with a current token. Support and Screen units qualify only when mobile and rostered. Anything not observed this tick is excluded.
- **Prices.** Catalog cost per definition, metal and energy kept separate (`ResourceAmount`); an unpriced unit makes the options `loss_value: Unknown` and adds `UnknownFact::OwnProfile`.
- **Options.** With no calibrated model `loss_risk` is `Unknown`. `loss_value` is `Bounds` only when honestly derivable (lower 0, upper = total replacement value of the units named in that option, basis "replacement-value cap"), else `Unknown`. `escape` is `Known*` only from a legal geometric test with declared evidence, else `Unknown`. **Never inferred from a stall, a disabled or immobile protected unit, or observed pressure.**
- **Uncertainty list** computed by the same rule the validator enforces, so the builder cannot disagree with it; a property test requires every builder output to pass `RescueAssessment::validate` or be a refusal.
- **Escalations** (`ProtectedImmobile`, `ProtectedStalled`, `ProtectedUnavailable`, and the rest) are copied as context and are the **trigger to emit**, never an input to feasibility or to any decision.
- **Freshness.** `observed_at` = snapshot tick; `evidence_expires = observed_at + evidence_ttl` (config, finite, at least 1 tick).
- **Emission throttle.** Emit on first escalation, or when `content_digest` differs from the last emitted by at least `min_reemit_ticks`, or after a known-basis review came due. Never when terminal, when one is already in flight, or when the mode is `Disabled` (the builder is not called, so default behavior is byte-identical).

## 4. Exactly-once consumption and finite deadlines (P1, NEW `team/rescue_ledger.rs`, pure)

Per-mission `RescueLedger` owned by the bot, with state `Idle | Awaiting{assessment, digest, submitted, pending_until} | Accepted{accepted, applied} | Retired{reason}`; `applied` is `No | Replan | Release(authorization_id)`. It also holds `consumed_authorizations`, `last_directive_revision: u32`, a bounded ring of sent `(digest, content_digest)`, a `poisoned` flag, and the append-only record log (section 9).

| Event | Guard | Action |
|---|---|---|
| `submit(assessment, now)` | `Idle`, enabled, mission live, throttle open, rounds left | `Awaiting{pending_until = now + pending_ticks}`; log `Submitted` |
| `submit` while in flight | any | `AlreadyInFlight`, no state change |
| same digest, different content | digest equal, content not | `DigestCollision`, preserve |
| `offer(directive, ctx_now, now)` | `Awaiting`, `validate_directive` Ok, expiry clamp Ok, energy gate Ok | **atomically** consume `authorization_id`, set `last_directive_revision`, `Accepted{applied: No}`; log `Accepted` |
| `offer` | any refusal | no state change; the id is **not** consumed; log `Rejected(refusal)` |
| `tick(now)` in `Awaiting` | `now >= pending_until` | `Idle`, outcome `UnresolvedParentAuthority`, original orders untouched; log `PendingTimedOut` |
| `tick(now)` in `Accepted` | `effect_at(now)` | see below |
| mission terminal | any | `Retired`; consumed set dropped |

`effect_at` handling: `ContinueBounded`/`Replan` applied once per directive revision (latched); `Release(plan)` applied at most once per `authorization_id` (a second `Release` for the same id is ignored); on `ReleasePlan::revalidate` failure the original orders stay, the record is `ReleaseRevalidationFailed`, and the same id is **never retried**; `ReviewDue`/`Expired` return to `Idle` and preserve; `UnresolvedParentAuthority` preserves.

**Finite by construction.** `pending_ticks` (at most `evidence_ttl`), directive `expires` (clamped to `mission_expires`), `latest_review_tick` in `(now, expires]` (already validated), and `max_rounds` per mission (default 8, then `RoundsExhausted` once and the original orders run to the mission's own deadline). A fallback always carries its own geometry or consent, so no state means "wait again".

## 5. Authority and fresh validation (P2)

- **Issuer.** Only the mission parent, `ControllerId(2)`; `validate_directive` refuses any other `directive.parent`. The recipient, executor and builder never construct a directive (a test submits one with `parent` = the squad owner and requires `WrongParent`). `authorization_id` is allocated by the parent from its own monotone allocator, never by the bot.
- **Fresh context, never cached.** `RescueContext` is rebuilt from the current snapshot, roster tokens and order at each gate: (1) at `offer`, against the **stored** assessment whose digest the directive names; (2) each cadence, `effect_at(now)`; (3) immediately before any application, `ReleasePlan::revalidate(ctx_now)` plus the order checks below in the **same step with the same snapshot**.
- **Application-time clamps (D3).** At application the bot re-checks `plan.expires <= min(order.expires, order.deadline)`, `now < plan.expires`, the mission is still live at the same `MissionKey`, `order.revision.checked_add(1)` exists, and the `roster_revision` matches. Any failure: preserve, record, no retry of that id.
- **Roster revision (who increments).** A `u64` counter owned by the bot, starting from the value in the order (`1` for a platoon, `0` standalone default), incremented with `checked_add` by exactly: a unit joining or leaving the mission roster (token transfer observed at `reconcile_members`) and an accepted release. Deaths do not bump it (the alive flag is validated separately). Overflow refuses with `RosterRevisionExhausted`.

## 6. Effects that need no new creation API (ship first)

`ContinueEscort` (bounded), `ReplanGroup` and the preserve outcomes need only the existing machinery: a new revision of the **same** mission through `MissionBook::apply` (acknowledged via `OrderAck.active_revision`), with the destination or region taken from the directive and the revision bumped with `checked_add` (never the unchecked `o.revision += 1` at `brains/operations.rs:56`). Nothing is moved between owners, no child exists, no unit is released. P2 delivers exactly this plus the assessment, the ledger and directive intake, so the contract is exercised end to end before any release exists.

## 7. Release: named child obligation, with its own creation/assignment/cancel transaction (P4)

Root prefers a real named child obligation. It cannot reuse the opening API (C3) or `PlatoonRuntime::new` (C9), and `transfer_reserve` moves units only from reserve (C8). The transaction below is composed only from existing atomic pieces, plus the new functions marked NEW. It lives in the **team** runtime (it needs `TeamAssignments`, controller ids and contexts), so it depends on the prior decision to allow a Withdraw child there (section 1).

**Preconditions (pure dry run, no mutation).**
1. Directive revalidated with a fresh context (section 5); energy gate (section 8) passed.
2. For every released survivor: the live token equals the assessed token; `checked_add(1)` on its epoch exists; it is not in `pending_resets` or `arrivals`; `TeamAssignments::assignment(unit)` is the parent platoon; the parent's destination bindings are available.
3. Allocation is available: a fresh nonzero `PlatoonId` absent from `contexts` and `retired_opening_ids`; a fresh `MissionId`; `ControllerIds::allocate` for a recipient, a scout owner and each squad owner (all `bind_controller(owner, Some(child))`-able).
4. Child order valid on its own terms: `issued <= now < expires`, `deadline <= min(directive.expires, order.deadline)`, region valid and containing the rally, success `Reach`; child settings pass `HierarchyBot::new` (as `TeamConfig::validate_mode` does for platoons, but that function rejects Withdraw, so a NEW `validate_released_group(...)` states the permitted child shape explicitly instead of weakening the public config rules).
5. Parent revision `n+1` order valid and accepted by a dry-run of `MissionBook::apply`'s checks (authority, legal target, revision ordering, `order.validate(now)`).

**Commit (order matters; first fallible step cannot follow a mutation).**
1. Build the child worker locally with `HierarchyBot::subordinate(config, binding, order, snapshot, false)` (the non-opening path already exists); a failure drops it with nothing else changed.
2. Apply the parent's revision `n+1` through `MissionBook::apply`; a rejection aborts here, before any unit moves.
3. Move units with `TeamAssignments::transfer(unit, assessed_token, Some(child), child_squad_owner, now, &mut roster)` for each survivor. The dry run covers every failure mode of this call (token equality, both bindings, epoch overflow, history tick order), so a failure here is an invariant breach: the ledger is **poisoned** (`Poisoned` flag, all further rescue refused, record written) and orders are left as they are. There is no silent partial state because membership follows tokens (C10) and the parent's `reconcile_members` removes moved units on its next pass.
4. Register native resets exactly as `transfer_reserve` does (`pending_resets` with a 30-tick deadline, `arrivals`), so tactics wait for the reset.
5. Insert the child context; bump both roster revisions; latch `applied = Release(id)`; write `ReleaseApplied`.

**Cancel and terminal.** NEW `HierarchyBot::retire_subordinate(reason)` (the non-opening twin of `retire_opening_subordinate`): reports `Canceled/Superseded` unless the child is a `Defend`, never claiming success. On child terminal, surviving units return to reserve through `TeamAssignments::transfer(.., None, reserve_owner, ..)` on a later cadence with tokens re-read; whether `hold_reserve` handles units arriving from a terminal platoon was **not** verified.

**Alternative shape S (standalone bot, no `TeamAssignments`).** A squad-scoped obligation inside the same worker (`Roster::transfer` to a new squad owner, which `reconcile_members` honors). It is the only shape with a live trigger today but I have not read how squads receive objectives (`PlatoonPlanner`), so I cannot specify it; it is listed so root can choose.

## 8. Outcomes and budgets

- **Original outcome is never manufactured.** The mission's own terminal status is whatever its **own** success condition yields (for a Withdraw, `Reach` of the protected unit; an abandoned protected unit means the mission cannot succeed and ends `DeadlineExceeded` or another honest reason). A same-kind revision closes the previous revision as `Canceled/Superseded` (C2): that is a revision closure, not an outcome, and says nothing about abandonment. Abandonment is recorded **only** in the `RescueRecord` (`abandoned_protected`, `original_outcome: Pending|...`), and scoring keeps `mission_outcome` and `rescue_outcome` as separate fields. If a Defend target is abandoned through an existing kind or target change, the existing `ProtectionAbandoned` rule applies unchanged; this design adds no new way to reach it and no reinterpretation.
- **Disabled or stalled protected asset alone grants nothing** (contract rule, unchanged). The builder sets nothing from it, the ledger needs a directive, and no deterministic parent rule may map a stall to a release.
- **Energy (D4).** There is no field or enforcer downstream. `IntegrationRefusal::UnsupportedConstraint(Energy)` is returned at `offer` whenever the energy dimension is at stake: the chosen option's named units have positive energy replacement value (or any energy value is unknown), and `ctx.enforceable.energy` is false. A declared bound is never logged and discarded. Until a typed downstream budget exists, any real directive for units with an energy cost is refused; that is intended and is the honest capability gap.
- **Metal (new, decision D5).** The same reasoning applies to `max_expected_loss_metal`, which is carried by orders but enforced by nothing (C7). Options: (a) apply the same refusal to metal (consistent, but then every directive refuses until an enforcer exists); (b) treat the order field as declarative and have the ledger monitor realized replacement-value loss of the named units, aborting any *future* step and recording `BudgetBreach` (it cannot undo a loss and does not cap it). I recommend (b) for metal only if root says so; as written, the integration refuses release for any unenforceable dimension the directive declares, which is option (a).
- **Unknown risk** stays `Unknown`; the contract's mandatory fallback (geometry for a replan, or a named release with consent naming exactly the unknowns) is applied at the review tick through the same revalidation; the ledger never invents consent.

## 9. Records (additive, omitted when the mode is off)

`RescueRecord`: tick, mission key, event (`Submitted`, `Rejected`, `Accepted`, `PendingTimedOut`, `Effect`, `ReleaseApplied`, `ReleaseRevalidationFailed`, `ReleaseNotAcknowledged`, `UnsupportedConstraint`, `Poisoned`, `RoundsExhausted`, `Retired`), digest and content digest, `authorization_id`, directive revision, refusal, and for an applied release the original and new revisions, child mission and platoon ids, named survivors, abandoned units, both roster revisions. `skip_serializing_if` keeps the default serialization byte-identical (required test).

## 10. Exact source file claims by phase (disjoint from ACH-1202)

ACH-1202 owns `terrain_navigation.rs`, "runtime config only", the generic runner compact transport and its tests. Nothing here touches those or any opening guard logic.

| Phase | File | Change |
|---|---|---|
| P0 | `crates/ach-core/src/team/rescue.rs`, `crates/ach-core/tests/rescue_policy.rs` | contract v2 (section 2) |
| P1 | NEW `team/rescue_assessment.rs`, NEW `team/rescue_ledger.rs`, `team/mod.rs` (two `mod` lines), NEW `tests/rescue_integration.rs` | pure builder and ledger |
| P2 | `crates/ach-core/src/runtime.rs` (`HierarchyBot`: ledger field, `submit_rescue_directive`, assessment getter, roster-revision counter, effects of section 6), `brains/operations.rs` (`checked_add` only) | standalone-bot wiring; no release |
| P3 | none | independent review of P0 to P2 |
| P4 | `team/runtime.rs`, `team/platoon.rs` (NEW released-group constructor), `team/config.rs` only if root chooses to allow the child shape through config rather than `validate_released_group`, `runtime.rs` (`retire_subordinate`) | release transaction; **requires root's prior decision** to allow Withdraw child missions in the team runtime |
| P5 | separate task | deterministic or learned parent rule that fills `decision` |

`runtime.rs` and `team/runtime.rs` are shared hot files: root must confirm no other active claim before P2 and P4. ACH-1205's wiring (destination revision, progress feed) touches the same files and `brains/operations.rs`; sequence ACH-1205 P2 **after** this P2. Cargo: shared lock, `--release`, `-j2`, named `--test` filters only.

## 11. Test plan (pure, no World, no native)

Contract: `roster_revision` above `u32::MAX` accepted and compared exactly, `2^32+1 != 1`; per-unit token mismatch refused for each of protected, escort, survivor; a unit whose owner differs from the mission recipient (squad owner, scout owner) accepted when tokens match; expiry clamp; v1 refused. Builder: always valid; no feasibility from stall or immobility; separate resources; unknown stays unknown. Ledger: replayed id refused; id consumed atomically with the revision and only on acceptance; same-digest-different-content refused; one in flight; pending timeout once; `max_rounds`; `Release` applied once across many cadences; revalidation failure never retried; energy gate refuses with `UnsupportedConstraint`; poisoned ledger refuses everything. Application (P2): `ContinueBounded`/`Replan` produce one acknowledged revision; revision exhaustion preserves; rejected ack leaves everything unchanged. Transaction (P4): every dry-run precondition has a refusal test; a forced failure after the dry run poisons and does not leave a mixed state; detached units leave the parent on reconcile; child terminal returns survivors to reserve; the original mission's status is never set by the rescue path. Off mode: serialized output and commands byte-identical.

## 12. Phases, decisions and what I did not establish

**Adopted from root:** D1 (u64, checked), D3 (mission expiry in context and clamped at application), D4 (`UnsupportedConstraint` for energy), D2 (named child obligation, transaction designed first, in section 7).
**New decisions for root:** **D5** metal budget (refuse vs monitor, section 8); **D6** whether to allow a Withdraw child mission in the team runtime at all (P4 depends on it); **D7** accept shape S as an alternative if D6 is no.

Not established: `PlatoonPlanner` and squad objective handling (needed for shape S); whether `hold_reserve` accepts units arriving from a terminal child; whether `MissionBook` supports a side-effect-free dry run of `apply` (the dry-run precondition 5 may need a small `check_apply` helper); the exact default values for `evidence_ttl`, `pending_ticks`, `min_reemit_ticks` and `max_rounds` (proposals, unmeasured). No calibrated loss model exists, so every real assessment has `loss_risk: Unknown` and exercises the fallback path; nothing here shows that releasing is operationally good.

## Codex takeover correction, November 2, 2026 (takes precedence over revision 2)

The independent [source review](../runs/ach-1195/review-rescue-integration.md) applies to revision 2 as well. The prior ordered child commit in section 7 is **not accepted as an atomic transaction**: poisoning after a partial transfer only diagnoses damage. P2/P4 remain unimplemented; no current child API or configuration is broadened by this correction.

The first delivered source slice is NEW `team/rescue_authority.rs`, with focused Rust tests in `tests/rescue_authority.rs`. `RescueAuthority` captures an explicit sorted complete original cohort: each unit's expected `OwnershipToken` (owner AND epoch), assigned platoon and mission recipient, alongside u64 roster revision, mission key, parent, mission expiry/deadline and evidence/authorization windows. `revalidate(&CurrentRescueAuthority)` compares that captured proof against current legal facts. Parent and recipient are not scalar unit owners. An effect must fail on changed evidence even before its timestamp expires; refreshing the current snapshot cannot renew the old authorization. The evidence-unchanged input is a required adapter check, not something the pure proof derives from a timestamp. The helper prepares no mission, creates no child, accepts no v1 directive and emits no control. Existing `rescue.rs` and its schema1 evidence are preserved; this supplemental slice is not a v2 migration.

### R1-R5 corrected future application boundary

- **R1:** use the new complete per-unit proof, captured on acceptance and retained unchanged. Actual current tokens belong to potentially distinct squad/scout owners. A fresh lease view cannot replace the expected proof.
- **R2:** the only identified live assessment source is standalone orderly Withdraw. Report-currentness requires exact mission key/tick and active report, with mobility from current own facts. Supplied-force TeamRuntime has no live Withdraw trigger. Its non-opening named-child creation is a NEW future API, not reuse of opening helpers. No TeamConfig or generic runtime change is authorized by the pure helper.
- **R3:** retain an immutable original obligation record containing all original named members, success condition and revision history. A future release records an explicit original-obligation release/abandonment outcome; it must not let reduced-roster Reach credit satisfy that original whole-cohort promise. MissionBook same-kind/same-target Superseded closure and child arrival remain separate records; unchanged MissionBook alone cannot enforce this.
- **R4:** require a NEW pure `PreparedRescueDelta` over identities, assignment bindings and tokens, parent/child mission books and closures, complete membership, counters, ledger receipt and native-control barrier. Validate the entire base state before mutation; reserve identities without consuming reusable cursors; prebuild all fallible worker state. Commit must be infallible across all components. Do not implement repeated `transfer` plus a poison flag as that boundary. No such prepared API exists in this slice.
- **R5:** every ownership/destination effect needs an explicit pre-generation gate and correlated `(authorization, effect phase, unit, expected token, control revision, ProposalId)` receipts. Transfer requires CancelOrders AND clear-fire ACK under the resulting exact token within 30 ticks before child tactics. Expiry, failed geometry or terminal authority requires a current-token stop; valid-until never auto-stops persistent native movement. Rejected/missing/late ACK quarantines live units; cleanup cannot grant joined, released, original success or tactical eligibility. External transfer suppresses old-token cleanup; the new owner owns its handoff. Final observation emits no cleanup command. These transport mechanisms are not present in the pure proof.

### P1 state table and accounting requirements

Freeze these requirements before implementing the builder/ledger, rather than treating the earlier table as ready:

1. Pending submissions consume a finite round slot immediately. Every accepted submission, timeout and review counts toward a fixed finite round budget. Bound accepted, rejected, failure tombstone and effect records separately; no active authorization/collision evidence is evicted.
2. Authorization consumption and effect consumption have different keys. Effect phases are Continue, FallbackReplan, FallbackRelease, MissionRevision, Reset, Stop and Cleanup. A committed Continue does not consume its fallback. Exact repeated receipts are idempotent; conflicting same-key payloads refuse before mutation.
3. An application or MissionBook ACK refusal closes that effect with a sticky tombstone and retires the authorization. Never remain Accepted and retry it each cadence. A genuinely new assessment and higher revision/new authorization can be offered after retirement, within bounds; it cannot reuse the failed id.
4. Accepted is not an evidence freeze: each pending effect compares fresh legal facts with the captured full-cohort proof and evidence expiry. A substantive change retires consent and permits reassessment; it never silently updates old expected tokens/evidence.
5. Builder options price the same complete union of protected, escort and survivor units once each over the same horizon. Missing price leaves the bound Unknown. Equal conservative `[0,total]` bounds prove no tactical superiority. Finite route search failure is only tested-candidate failure, never global KnownBlocked. A stall or immobility grants no release authority.
6. Stable substantive duplicate identity excludes *all* evidence observation timestamps by an explicit canonical projection, while the full original content remains stored for collision checking and freshness. A new timestamp alone cannot earn a new round; dedup must not weaken expiry.
7. Both immediate named release with explicit unknown-risk consent and delayed fallback require exactly the same fresh validation. Unknown risk does not always force waiting.
8. A declared unenforceable energy **or metal** constraint returns UnsupportedConstraint. Neither a log entry nor realized-loss monitoring enforces a future-loss cap. No implicit resource conversion, discarded bound or broad config option is introduced here.

The delivered proof intentionally stops before P1, child creation and native control. The next source claim must freeze the bounded ledger API and prepared transaction with the runtime owner first. No native qualification, default activation, tactical benefit, or new budget follows from these source tests.
