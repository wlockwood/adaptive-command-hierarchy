# ACH-002 report: independent contract and scope review

Reviewer: Claude. Pass 1 (V2 docs only) 15:13; pass 2 (against `design-docs/ACH-First-Milestone.md`) 2026-10-19 America/Los_Angeles.

Reviewed: `Hierarchical-Brains-v2.md` ("Arch"), `AI-Training-Workflow-v2.md` ("Train"), `ACH-First-Milestone.md` ("Spec"). Not examined: MiniBAR source (ACH-003's scope), so the Spec's claims about MiniBAR behavior are taken as stated, not verified. Appendix A was not needed for this review.

## Verdict

**No blockers.** The Spec resolves the three problems I would have called blockers from the V2 docs alone: stale-revision handling, an ownership model, and a budget/reservation ledger. Five items below should be settled in the implementation plan before task ownership is distributed (R1–R5). The rest are follow-up.

Severity: **High/Medium** = settle in the implementation plan. **Low** = follow-up.

## Result against the seven checks

| Check | Status in Spec | Residual |
| --- | --- | --- |
| Six responsibility boundaries | Preserved. Six controllers, each with a POC and an evidence line (Spec §3). Builders stay with the Quartermaster, combat units with squads (§3, last paragraph). | Say outright that builders never join squad rosters (L5). |
| Operations/Quartermaster peers | Asserted (§1). Strategy grants envelopes, a reservation ledger rejects overcommitment, and Operations cannot spend the Quartermaster's reservations (§4). | Per-request vs standing authorization is unclear (R3). |
| Bidirectional mission/report | Orders carry revision. Reports reference the exact revision, with progress, coarse feasibility, blockers, ETA interval and alternatives. Objection does not redefine the mission (§4). | Rejected revisions and refusal semantics (R1). Canonical objection scenario is not an acceptance test (R4). |
| Stale revision rejection | Addressed: older revisions rejected, exact duplicates idempotent, conflicting same-revision content an error, terminal states immutable, replacement revision invalidates prior assignments and queued commands atomically (§4, check 2). | R1, R2 below. |
| Exclusive unit ownership | Addressed: persistent roster, transfer removes the old owner's pending commands first, casualties drop out, new units stay with the Quartermaster until acknowledged, pending proposals carry generation/ownership/revision (§4, §5, check 3). | Emergency-override ownership (L3). |
| Persistence of formations | Addressed in prose: stable unit-ID slots, same-mode same-assignment selection preserves state, dwell, separate clocks (§5). | What a revision resets vs preserves is undefined (R2). |
| Honest observability | Strong: core never sees `World`, unknown HP/type stay unknown, separate evaluator, `Filtered` policy on the world, redacted events, and twin tests that vary hidden state (§5, §6, check 5). | Actor-vs-evaluator completion mismatch is not tracked (L2). |

## Settle in the implementation plan

### R1. Rejected revisions, refusal and expiry fallback are undefined (Medium–High)

Spec §4 gives the lifecycle PROPOSED → ACCEPTED → ACTIVE → COMPLETED/FAILED/CANCELED (+AT_RISK/BLOCKED) and says "rejected initial orders receive a reason without becoming active." Gaps:
- It is silent on a rejected **revision** of an ACTIVE mission. The mission could stay on the prior revision (my recommendation), or go dormant. Either way the parent needs a typed rejection report so it does not assume the new revision is in force.
- "An objection does not … automatically authorize refusal" leaves open whether a subordinate may ever refuse. Arch §3.4 requires report, recommendation and refusal to be distinct, and says hard impossibility returns a blocker. State which cases are blocker, which are rejection (invalid order), and that there is no discretionary refusal in this milestone.
- "Expiration … selects a defined safe fallback" does not say what the fallback is per mission kind (HOLD, WITHDRAW, DELAY, DEFEND, RAID).
- Capability requests and offers have IDs and a reserve/commit/cancel life, but the Spec does not say a request can be revised or withdrawn, or that an offer expires. A late offer for a canceled request has nothing to be rejected against.

**Fix:** in the plan, add a rejection report type that names the revision in force, a one-line table of expiry fallbacks per mission kind, and request/offer revision plus offer expiry. **Test:** feed a revision rejected for an invalid target, then a delayed report for the old revision; the parent's state must be unchanged and both events traced.

### R2. What a replacement revision resets in formation state (Medium–High)

Spec §4 says a replacement revision "invalidates prior squad assignments, queued commands and report authority atomically," while §5 says "assignment revisions deliberately refresh relevant state" and that a same-mode same-assignment selection preserves state. Taken literally the first sentence resets slots, orbit phase and dwell on every revision, including one that only moves a deadline. That would reintroduce the thrash the persistence rules exist to prevent. Casualties during ENCIRCLE/ORBIT also have no slot-reassignment rule (the roster drops the unit, but the remaining slots are not described).

**Fix:** a short invalidation table: a change to target/anchor/region ⇒ new slots; a change to deadline, priority or loss allowance ⇒ keep slots, phase and dwell; a casualty ⇒ defined slot compaction. Orders and commands are still invalidated; formation state is what is conditionally kept. **Test:** revise only the deadline mid-ORBIT; direction, phase and dwell must be unchanged. Kill one unit mid-ENCIRCLE; the others' slots change in a documented way.

I withdraw my pass-1 snapshot/restore test: the Spec explicitly does not promise arbitrary snapshot restoration (§7). Replay determinism (check 8) covers this.

### R3. Is Strategy authorization per request or a standing envelope? (Medium)

Spec §4 says Strategy "grants resource envelopes," and check 7 lists "request → offer → authorization/reservation → factory job." Arch §3.5 routes each request through Strategy before the Quartermaster returns anything. If authorization is per request, the Quartermaster only acts after Strategy approval, which makes it Strategy's subordinate in practice and weakens the "peers" claim. If it is a standing envelope, "authorization" in check 7 is just the Quartermaster reserving against it.

**Fix:** pick one for this milestone. I recommend the standing envelope, with the Quartermaster reserving against it directly and Strategy involved only to change the envelope, plus a denial path when the envelope is exhausted. **Test:** with Strategy frozen, an Operations request is offered and reserved with no Strategy message. Two requests that together exceed the envelope produce one reservation and one typed budget refusal, with no double spend.

### R4. The canonical objection scenario is not an acceptance check (Medium)

Arch §3.4's canonical case is a damaged platoon told to hold 120 s that estimates 40 s, reports the shortfall, and either gets a revised order or an explicit sacrificial-delay approval. The Spec has the pieces: paired HOLD/WITHDRAW/DELAY fixtures (§7), "blocker → revision/cancel/confirmation" evidence (§3), authorized sacrifice versus preservation (check 2). No check requires the platoon to **raise the objection from its own estimate** and then follow both branches. The Platoon's feasibility method is also not stated (force ratio? range/time?). The hierarchy's core claim, upward feedback that changes a decision, is therefore not directly tested.

**Fix:** add one acceptance check and fixture: same start, platoon objects, branch A Operations revises to WITHDRAW, branch B Operations confirms with DELAY and an explicit loss allowance. Assert the objection fires once per revision/blocker change, and that no objection fires in a control run where the hold is comfortably feasible. State the Platoon's feasibility heuristic in the plan and label it heuristic.

### R5. Closed vocabularies and the edge list (Medium)

The Spec describes order and report fields in prose (§4). Still undefined: the typed forms of "desired effect," "typed intent," "allowed deviations," "blockers" and "geographic envelope," and the message types for edges other than Operations↔Platoon:
- Strategy → Operations/Quartermaster (priorities, envelopes).
- Platoon → Squad assignment.
- Squad → Platoon execution report (requested/accepted/executing, per Spec §3).
- Quartermaster → Operations delivery progress (late delivery, unavailable prerequisite).

Free-text deviations and blockers cannot be tested for "obeyed authority" or for "truthful alternative" (check 7).

**Fix:** the implementation plan should list every edge in the hierarchy with its message types, and fix a closed enum for conditions, constraints, blockers and deviations for this milestone.

## Follow-up (Low)

- **L1. "Executing" must be measured, not echoed.** Spec §6 notes MiniBAR auto-pursuit can leave a HOLD unit moving. The "executing mode" in reports should be derived from observed positions against the anchor/range tolerances, not from the accepted command. Otherwise the report is dishonest exactly where the probe expects trouble.
- **L2. Actor vs evaluator completion.** Platoons report completion from the actor view, while the runner scores outcomes from authoritative state (§5, §7). Record both and surface mismatches as a metric, since a mismatch is a measurable honesty failure.
- **L3. Emergency overrides.** Spec §5 allows "configured emergency overrides" but §4's ownership rules do not say who emits them. Model it as a logged, bounded lease from the owning squad, so a second writer never appears.
- **L4. Squad selector basis.** The reported formation preferences (encircle for brawlers, kite with range advantage, orbit as fallback) are an unverified project observation (Arch §6.2, §14). The heuristic's rules should be justified by range/mobility/mission logic, with no hard-coded ranking, and the Spec should say M1 does not reproduce or validate those rankings. Check 4 tests state retention, not rankings, which is appropriate for this scope.
- **L5. Constructors.** Arch §6.1 (Quartermaster `ASSIGN_CONSTRUCTOR`) and §6.2 (engineer/reclaim squads) both claim builders. The Spec's split is workable; add one sentence that builders never appear in squad rosters this milestone.
- **L6. Name collisions.** `HOLD` and `KITE` appear as mission kinds, doctrines and formation modes. Namespace them in the serialized trace (`mission.hold`, `formation.hold`) so logs cannot be misread as equivalent. Rust enums already separate them in code.
- **L7. Forecast labels.** ETA intervals and losses are scripted. Tag them `basis: heuristic` and make no calibration claim. If the own-unit build-progress supplement (§6) is not ready, the Quartermaster ETA is a model estimate and must say so.
- **L8. Naming.** `brains/` in the proposed layout (§2) and "Brains" in the V2 file name suggest learning. Consider `controllers/`; the Spec already says these are not trained networks (§3).
- **L9. Deferred by design, no action now:** calibration datasets and censoring (Train §9.2), mixed-role squads, team-game ownership, learned selectors.

## Smallest useful POC of each controller

The Spec's §3 table is close to what I would propose. Assessment:

| Controller | Spec POC | Assessment |
| --- | --- | --- |
| Strategy | Pick defend/raid/delay doctrine from scenario intent; issue priorities and a bounded authorization | Adequate. Add an exhausted-envelope denial path (R3). |
| Operations | Assign missions, consume reports, request a missing capability, revise or cancel | Adequate. R4 makes its report handling testable. |
| Quartermaster | Catalog match, single reservation, one factory job, handoff, late or unavailable report | Adequate and appropriately real (MiniBAR factory). Needs the supplement or labeled model ETAs (L7). |
| Platoon | One mission into squad assignments; aggregate feasibility | Needs its feasibility rule stated (R4). |
| Squad | Five modes via heuristic, persistent state | Adequate once R2 is settled. |
| Unit Execution | Legal moves/targets, ownership enforcement, fallbacks | Adequate. Override ownership (L3). |

## Accidental promises of learning or BAR fidelity

The Spec is careful here: it states that neural policies are future replacements (§1), that the six are decision responsibilities not trained networks (§3), that synthetic stats are illustrative (§1), and that BAR fidelity is unverified and results qualify MiniBAR only (§8). Remaining places to watch are L4, L7 and L8, plus the project name "Adaptive": in this milestone adaptation means rule-based revision and reporting, and the README and trace documentation should say so.

## What I did not check

- Whether MiniBAR actually exposes the cited APIs and behaviors (ACH-003).
- Whether the proposed Rust layout compiles or the tests are achievable. Nothing was built or run.
- Any claim about formation performance.
