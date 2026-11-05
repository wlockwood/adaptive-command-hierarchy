# Scripted strategic opening

User authorization: November 2, 2026, plan an upward expansion, have an independent agent check it against the original architecture/training workflow, reconcile, then build. This is a deterministic upper-layer milestone while an independently frozen platoon campaign runs until November 3 at 05:00 America/Los_Angeles.

## Outcome

An opt-in Strategy controller consumes legal economic observations and actual Operations/Quartermaster feedback. Its priorities change both concurrent mission allocation and the admission of actual new construction/factory jobs. Existing Operations owns objectives and force ownership; the opening host remains the single Quartermaster executor. No new neural policy, macro trainer, unit-command authority or full-game Strategy claim is introduced.

The same scenario under Economy-first and Military-first strategic assignments must produce different enforced allocation priorities and discretionary Build/QueueProduction admissions. Current economic stress or an unmet defensive need must affect the next strategic decision. The demonstration reports actual jobs, spending, releases and mission members separately from predictions.

## Approaches and decision

1. Continue supplied-force Operations selection: closest to M5, but does not exercise the existing live economy.
2. Add learned full-game Strategy now: too early without a stable macro action boundary, matched baseline or complete live capability/delivery protocol.
3. **Build scripted strategic arbitration over the existing opening loop.** Chosen by root under the user's delegated planning authority. It gives the original architecture a working higher-level parent without expanding tactical behavior or inventing a second economy scheduler.

Original references: Hierarchical-Brains-v2 §§2, 3, 8.4–8.6, 9; AI-Training-Workflow-v2 §§2, 6, 9, 11. Independent review: [architecture review](ACH-Upper-Layers-Architecture-Review.md).

## Decisions and contracts

- Add `macro_strategy_per_side: Option<[Option<StrategicOpeningConfig>; 2]>` to opening configuration. Omission is serialized exactly as before and executes no macro branch. Explicit null disables one side. A configured side requires Operations and its adaptive economy. Macro plus the separate learned investment policy is unsupported initially rather than silently combining selectors.
- The pure core module is `ach_core::strategic_opening`, independent of MiniBAR. `StrategicOpeningConfig` contains a declared Economy-first or Military-first assignment plus bounded cadence/hold settings. Defaults: interval150 ticks, minimum posture hold300 ticks. Critical energy/defense feedback may interrupt dwell; this is documented deterministic behavior, not a learned decision.
- Versioned postures are ExpandEconomy, ReinforceDefense, ApplyPressure and RecoverEnergy. Strategy emits no unit command. Posture choices have a reason and maintain/defer semantics. Actor inputs include physical tick/horizon, current stocks and measured flows, remaining lifetime authorization, bootstrap charge, current discretionary category charges, legal threat summary and actual defense/raid shortfalls.
- RecoverEnergy requires a negative net energy flow whose eight-second forecast exceeds current energy stock; an affordable temporary draw from storage alone is not an emergency. Urgent defense remains a documented interrupt. A complete known-empty objective category has zero unmet demand; absent/malformed member or capability facts remain unknown.
- Use current actor contacts and public profiles only. Anonymous/radar uncertainty stays explicit. No referee outcomes, hidden enemy positions, future production or passive release traces may influence the controller. A current identified hostile observation can make pressure eligible; absence does not create a hidden raid target.
- Operations receives defense/raid priority and demand multipliers. Existing asset-defense and observed-raid creation remain responsible for lawful targets. Construction guards retain their higher priority and safety semantics; no strategic preference steals their units. Do not remove the existing guard restriction on creating a new Raid.
- Changing only allocation priority/desired value must not revise a mission, reset its tactical context or change unit owner/epoch. Add a narrow validated TeamRuntime metadata update for live opening contexts. Ordinary terminal contexts remain terminal; closed IDs cannot be reopened.
- Actual Operations reports/assignments supply current shortfalls. Quartermaster records admitted/deferred job categories, actual active/completed work and remaining authorization. The next strategic decision consumes that feedback. A missing ETA remains unknown. Existing full-cost reservations are authorization accounting, not cash paid up front.

## Resource semantics

Keep the **one original lifetime BudgetLedger authorization** and the existing independent streaming CashFlow feasibility check. Never grant a fresh budget ID, reset spent amounts or reprice an already submitted job.

The mandatory prepared bootstrap is exactly the `prepared.required_initial_jobs` prefix, grandfathered under its existing authorization/security/cash checks. Every later job is discretionary even before the latch: it must be explicitly deferred while bootstrap is incomplete. Build readiness requires actual completion and activation; Produce readiness requires actual factory release. Bootstrap success latches so a later loss cannot return the bot to an endless initial state. A failed bootstrap produces an explicit blocked status.

Classify discretionary jobs using public capabilities: damaging combat products and armed defensive structures are Military; builders, factories and other economy are Economy. The fixed producer recipes remain Quartermaster baseline code; this slice does not claim capability-composition planning.

An admission round is one strategic decision epoch. Its caps persist unchanged through subsequent host polls and individual job admissions until the next strategic decision; do not recompute `free * share` inside the submission loop. For each strategic admission round:

1. `lifetime_used` is the existing ledger's actual held-plus-spent total, including unspent cancellation releases already reconciled.
2. Maintain exact job/category/full-cost admission records. A live or completed reservation remains charged at its held amount; a canceled/rejected/lost reservation uses the ledger-reconciled spent charge. Unresolved work stays held.
3. `free = lifetime_limit - lifetime_used`; `category_cap = existing_category_charge + free * chosen_share`, componentwise for metal and energy. Baseline charge plus the two category caps cannot exceed the original authorization. Shares divide only currently uncommitted authority; they are not guaranteed permanent fractions of eventual spending or native resource-drain caps.
4. Every discretionary Build and QueueProduction crosses the category gate immediately before the original ledger reserve/commit. New admissions consume that round's allowance; repeated polls cannot debit twice. A later strategic revision may redistribute only still-uncommitted allowance while preserving existing charged work.
5. Existing cash/geometry/ownership/priority checks still apply. The old cash emergency exception cannot bypass the macro category gate. RecoverEnergy selects an economic allowance; it does not mint an unlimited emergency budget.

Missing or mismatched accounting retains the conservative original held cost and blocks new discretionary commitments with an explicit unknown reason. Missing subordinate feedback is unknown, not a zero shortfall. Allocation metadata must stay synchronized in TeamRuntime configuration/context and OpeningOperations' own spec map; construction-guard handoff cannot silently restore legacy priorities over the current strategic intent.

Initially use conservative fixed shares: ExpandEconomy 75/25; ReinforceDefense and ApplyPressure25/75; RecoverEnergy100/0. These are named baseline parameters, not learned or strategically qualified optima. A newly unaffordable indivisible project may be deferred truthfully. Submitted jobs are never canceled or reprioritized by this new controller.

## Persistence, evidence and bounds

Equivalent intent/allocation metadata preserves mission keys and unit epochs. Strategic records carry decision tick, stable intent identity/revision, selected posture/reason, actual inputs, category caps/charges and admission/defer events. Record maintain outcomes without treating a poll as a successful action. Omit all new records when disabled. Bound records; if a bound is reached, preserve the current legal intent and expose truncation rather than changing control to satisfy logging.

A legacy disabled opening, policy schema and training feature vector must remain unchanged. The overnight campaign uses its own frozen executable, input maps/catalog/model and Python closure. New source is not hot-loaded or credited to that campaign.

## Acceptance

- Pure tests: distinct assignments affect priorities/shares; energy stress and defense-shortfall feedback alter later commitment; dwell and emergency interruption; expiry/stale input; unknown contacts; deterministic hidden-world equivalence; resource conservation across multiple admissions, repeated polls, revision and canceled-work release; unresolved work remains charged; invalid numbers/shares/IDs fail closed.
- Operations tests: two simultaneous live objectives; metadata changes affect real allocation ordering through the existing allocator; repeated equivalent settings do not change mission revision, contexts or ownership; guards and terminal missions remain protected.
- Host tests: actual authored QueueProduction and dynamic Build admission both enforce the category gate; bootstrap sequencing/latch; feedback from real job states; disabled wire/behavior parity; fixed opponent unaffected; no new capability/learned-schema claim.
- Native demonstration after source tests: fresh finite contract, at most six opening episodes and four full captures, at most9000 ticks each, wall/capture/disk/owned-process limits. Compare declared assignments in two frozen situations, plus a disabled control and a resource-stress case. Count failures and keep unsuitable cases. Record actual submitted Build/QueueProduction, physical completion/activation/release, spending, concurrency with actual assigned members and parent feedback. Do not infer useful concurrent support from empty contexts.

## Deferred

Learned Strategy/Operations, generalized capability composition and delivery offers, tech transitions, economy self-play, simultaneous upper/lower policy training, rescue transactions and unresolved route/factory mechanics remain separate work. This slice establishes their deterministic parent boundary, not their completion.
