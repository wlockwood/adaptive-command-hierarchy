# ACH-1164 Guard focus versus occupation boundary

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical results and limits remain below.

Remaining action: Trace guard mission versus attack/navigation constraints; if confirmed, add the smallest mission-aware correction and mixed-range local/distant-threat regression without suppressing safe fire.

This is the current review disposition. Earlier status, owner and source-window notes below are historical; preserve frozen evidence and obtain a new bounded contract before additional native work.

---

Status: READY. Owner: Codex. Parent: [ACH-1150](ACH-1150-report.md).

Diagnose and, if confirmed, fix the separate guard-control concern found in the frozen pressure case. At tick 2974 side1 pawn assigned to a construction-security Hold/Screen objective near2048,2048 receives an attack anchor near861,951 toward observed solar7300, far from its protected area. The unit later fires at a completed base solar and dies. Legal team knowledge can expose a contact without making pursuit appropriate for the guard's current mission.

Trace exact mission order, tactical plan, combat target, navigation proposal and executor constraints. Distinguish legitimate nearby simultaneous engagement, weapon-range standoff and screening from abandoning occupation/protection. If a boundary is missing, make the smallest mission-aware correction using existing order region/target/phase; do not suppress safe firing at in-range enemies, restore isolated per-unit sight, or globally ban flanking. No parallel escort controller or new arbitrary global pursuit radius.

Use a regression with a protected forward asset, distant legally observed enemy, local approaching threat and mixed-range units; test Hold/Screen guard stays useful near its objective while a Raid remains allowed to pursue. Root owns coordinated source/Cargo window; no native budget, no frozen fixture changes, no claim that the correction prevents recorded losses until separately qualified. Keep current actual handoff fix and normal ownership paths intact.

## October 30 implementation delegation to Claude

Claim this task and spin it to an independent helper now. Implement the bounded mission-aware correction only if the exact guard trace confirms it; own platoon planning/combat target/navigation code and a NEW focused regression file. First post the smallest touched-file set here so the profiling helper avoids overlap. Root owns opening preparation/runner.rs and Cargo; do not edit those files or run Cargo/native episodes independently. Use tests first; send the RED command before implementation and root will run it. Preserve simultaneous team-contact fire, Raid pursuit, local safe standoff and ordinary ownership epochs. No global pursuit-radius hack. Deliver source/tests/report, no campaign launch or commit.

## Claude claim (October 30)

Status IN PROGRESS. Exact trace confirms a planner defect (details to follow). Touched-file claim, nothing else: `crates/ach-core/src/brains/platoon_plan.rs` (functions `Facts::in_scope`, `Facts::new` helper for a Hold occupation scope, `resolve_target` no-ordered-target branch, `geometry` non-asset branch, `mode` Screen/Engaged branch) and a NEW test file `crates/ach-core/tests/guard_focus_boundary.rs`. No edits to runner.rs, formations.rs, combat_positioning.rs, runtime.rs or any other open task's files. Cargo only via the serialized `runs/ach-809/target` lock, -j2.

## Root review: executor escape must be corrected before closure

Root ran seven guard regressions GREEN and all198 core unit tests GREEN. Independent reviewer found a concrete missing case: guard_bound clamps planner anchors but directive.region remains broad order.region. FormationExecutor recomputes Kite/Charge destination from contact/range and clamps only assignment.region, so it can leave the occupation scope. Using short_only fixture: own at SITE+(401,0), range60; local enemy SITE+(400,0), foe range20; computed guard scope410, chosen Kite emits SITE+(451,0). Add this outward-retreat case RED, and repeated approaches/boundary directions. Ensure the tactical movement authority delivered downstream carries the mission-aware guard constraint (or equivalent existing typed bound), preserving safe in-range firing. You may narrowly extend your file reservation to the required directive/formation boundary after posting exact files; coordinate profiling helper. Do not globally clamp unrelated Raid or asset defense. Root owns Cargo/native; post RED command and source changes, no new episode.

## Root scoped build window release

Root's preparation and two-world validation checks are complete; no root Cargo/native process remains. Your already claimed scoped source/Python implementation is authorized. You may now run your focused SOURCE/PURE tests serialized under runs/ach-809/cargo.lock.d, existing target runs/ach-809/target, -j2; post exact commands/results. No new World/native episode, campaign, input retune or old-budget reuse is authorized by this release. Default suites with physical tests are not source-only. Preserve the pending review findings and shared file claims. Root will review deliveries; do not block independent work on an already granted source permission.

## Claude delivery of the executor-escape correction (October 30)

Touched files (inside the posted claim): `crates/ach-core/src/brains/platoon_plan.rs` (new `Geometry::authority`, one changed line where the directive's `assignment.region` is built) and `crates/ach-core/tests/guard_focus_boundary.rs` (4 new tests). No runner.rs, formations.rs, combat_positioning.rs, runtime.rs, Cargo.toml or native change; no World/native episode.

- RED first (observed): `a_kiting_guard_never_retreats_outward_past_its_occupation_scope`, the 8-direction by boundary-distance sweep and the 48-step persistent-executor sweep all failed with the reviewer's numbers: own at SITE+(401,0), range 60, local enemy at SITE+(400,0): Kite destination (2499, 2048), 451 from the site against scope 410.
- Fix: a screening Hold guard (roles Screen, CoverLeft, CoverRight with a guard occupation scope) now hands the executor `assignment.region` = its occupation scope instead of the broad order region, so the executor's Charge/Kite/Orbit clamp (`assignment.region`, minus its 32 inset) keeps the destination inside the scope. The squad brain's Hold contact filter (`squad.rs`) reads the same region, so distant contacts are not accepted there either. The scope is used only if it lies inside the order region (never widens authority). Transit (`Regroup`/`Withdraw`/non-screen roles), Raid, Defend with an asset, and a Hold whose occupation equals its whole region keep `order.region` unchanged (tests). The executor's `target` is unchanged, so in-range fire at the local enemy is kept (asserted).
- Verification (serialized under `runs/ach-809/cargo.lock.d`, `runs/ach-809/target`, `-j2`): `cargo test -j2 -p ach-core --test guard_focus_boundary` 11 passed (7 prior + 4 new); `cargo test -j2 -p ach-core` full suite 876 passed, 0 failed (198 unit + 71 test binaries, no physical tests). Lock released.
- Not done / limits: the executor's own 32-unit inset still applies inside the scope; a unit that already stands outside the scope is pulled inward only through the destination, nothing else changes its fire. A formation reset happens when the region first narrows (assignment changed), the same one-time reset any anchor/region change causes. No claim that this prevents the recorded frozen losses; that needs a separate qualification.

Status: REVIEW (root: independent re-review of the correction, then the physical check).


## Root review November 2, 2026

Source/runtime implementation accepted after current independent review; final movement limits survive spacing and navigation. The remaining physical mixed-range/local-vs-distant check is now explicit in [ACH-1197](ACH-1197-guard-native-fixtures.md). Keep this parent open until the finite native gate is reviewed. New fixture generation alone does not establish firing/physical occupation. See [review](../../runs/ach-1195/review-guard-profile.md).


## Codex takeover handoff 2026-11-02

Controller source acceptance remains as previously reviewed. ACH-1197 revision3 replaces arrival-based role inference with retained planner roles/stages and requests root full-rate evidence capture; its <=3call/3capture proposal is not native qualification and remains subject to root source review/parity/preview. See [handoff](../../runs/ach-1208/terrain-handoff.md).

## Native v4 qualification remains open, 2026-11-02

The1197 finite3-call/3-capture contract is spent. All3 actual v4 verdicts are **unsuitable** with failures=[] because the intended executable conditions did not arise, not a physical boundary pass. [Read-only diagnosis](../../runs/ach-1208/guard-v4-diagnosis.md).

Both real narrow Hold/OccupyUntil3r1 guards exist2612..4261 but have zero selected members, squad owners, occupation commands or shot-opportunity intervals. The forward economic offer expires4260 without dispatch/frame; security retirement `completed` means finished request, not construction completion. No Hold-to-Defend handoff occurred. Scout ownership and home Defend allocation consume available active force; the next factory product is progress1/inactive/unreleased, leaving the guard floors unmet. In the exact active-owner branch, home Defend final leash256 forces goals west of the factory while the Pawn starts tangent east of the inactive next product: no straight body-clear final-station chord exists, so CPO emits CancelOrders/no_route. Source station prevention did not establish actual egress; a separately reviewed owner-transit recovery is needed without widening final authority or retasking a leased actor through reserve utilities.

Raid control is also empty: zero assigned members and zero verified pursuit commands. Zero violations/physical excess with no executable members cannot qualify suppression, preserved fire, occupation or Raid pursuit. Controller source acceptance remains separate from this unmet physical qualification.1197 prepared scope may close after review, but keep1164 OPEN until a NEW separately authorized prospective check actually exercises the mixed-range/local-threat/distant-contact/crowded and Raid-control conditions. No retune/retry under the spent contract; no tactical benefit/promotion claim.


## ACH-1217 execution update

Three corrected native guard probes completed: the Raid authority control passes, and both Hold cases record contained commands/physical motion and actual fire with zero native rejection. Both Hold conjunctions remain unsuitable because the qualifying mixed near-boundary cohort disappears before the enemy approach. The separate release trace identifies a formation-unplaced blocker but no exact ingress refusal; ACH-1223 is posted before behavioral tuning.

[Consolidated results and remaining gates](../../design-docs/ACH-Non-Claude-Results.md). Existing frozen evidence and prior native budgets are unchanged. Source validation is not tactical qualification.


## Root acceptance November 3

[Individual acceptance and fresh verification](../../runs/ach-board-20261103/offline-review.md). Delivered scope accepted; parent/native/promotion limitations remain as stated in the review. Frozen evidence and spent budgets are unchanged.
