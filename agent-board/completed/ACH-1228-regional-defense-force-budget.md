# ACH-1228 Regional defense and explicit force commitments

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical limits and results remain below.

Read [native analysis](../../runs/ach-1226/demo-analysis-final-v1.md), force-allocation-v1.json and allocation-metadata-v1.json under runs/ach-1226, plus original architecture §§3–4/8.4 and workflow§6.2. Four captured macro runs created Raids but never assigned a damaging member: every available combat unit was leased to four independent exact-asset Defend contexts. Priorities/desired-value updates preserved mission keys and epochs, so this is a higher-layer allocation/demand problem rather than a trace schema failure.

Deliver a design and pure scenario-level tests, no live source edit/Cargo/World/preview/native/training or old evidence changes. Compare: retaining all exact-asset obligations and explicitly deferring unaffordable Raid; shared regional defense covering a cluster; explicit parent-approved revision/retirement of a lower-value obligation. Do not silently release protected members, change a success radius, erase the original asset outcome or equate nominal overlapping range with actual physical coverage.

Propose a minimal typed objective portfolio and shared-force budget using actor-visible threats, geometry, movement/weapon capability, current readiness and truthful uncertainty. Separate idle reserve, assigned forces, pending reset/delivery and actual participation. Indivisible oversized garrisons and overlapping protected assets need explicit accounting. Capability supply alternatives belong to ACH-1227; coordinate contracts without duplicating that scheduler.

Preserve construction guards and existing safety/refuge/rescue authority. Any multi-asset success contract needs exact asset roster, revision/lifecycle/expiry and independent per-asset outcomes; no invented composite-success shortcut. A deferred Raid is not a successful Raid. Provide acceptance for feasible concurrent fronts, intentionally insufficient forces, stale/anonymous contacts, lost asset, guard handoff and changed priorities with stable ownership. Root will decide and register any future implementation/native comparison separately.


## November 3 delivery for root review

Bounded pure prototype and21 scenario tests delivered: [design, native-evidence reconciliation and exact next runtime seams](../../runs/ach-board-20261103/regional-force-review.md); [prototype](../../tools/regional_force_portfolio.py); [tests](../../tools/test_regional_force_portfolio.py); [synthetic comparison outputs](../../runs/ach-board-20261103/regional-force-scenarios.json).

The design compares retaining exact-asset protection with explicit Raid deferral, prospectively authored regional defense, and parent-approved retirement with preserved asset truth. Explicit shared/per-objective separate M/E force exposure, indivisible groups, concurrent-front capacity matching, fresh route/fire/readiness plus captured tokens, pending reset/delivery and separate observed participation are executable. Unknown/expired contacts and nominal overlapping range never prove physical success. New selections remain proposed_reset_delivery. Priority changes preserve leases. Retirement never frees a force before an external acknowledged handoff; construction guards remain protected.

`python -m unittest test_regional_force_portfolio -v` from tools:21passed,0failed. No registeredRust/Cargo/World/native/training or historical-budget/artifact change. Root review/integration remains separate; ACH-1226 useful native concurrency is still unqualified.


## Root acceptance November3

[Individual current-source acceptance](../../runs/ach-board-20261103/integration-acceptance.md). Own delivery accepted with exact limits; unfinished parent/native/tactical gates stay open. No policy promotion or old allowance reuse.
