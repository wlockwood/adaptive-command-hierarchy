# ACH-1238 Source-priced whole-job strategic allocation

Status: DONE / ROOT ACCEPTED. Owner: Claude; reviewed by Codex root November 3, 2026.

Report: [ACH-1238-report.md](ACH-1238-report.md). Prototype and 13 pure tests: `runs/ach-1238/`. Next action: root decides whether to add `job_quotes` and the quote-floor reallocation under a separate source window; ACH-1237 owns the `ceiling_below_quote` case. No blocking dependency.

Current fractional category caps can strand feasible total authorization. In ACH-1236's stressed treatment, remaining total metal authorization is 58, but military headroom 43.5 is below a 54-metal Pawn while economy has 14.5. Stocks are 1350; cash, total authorization and category permission are separate constraints. Read the remaining-spend-ceiling.json raw witness and source strategic_opening.rs / capability-supply integration before proposing a policy.

Propose a narrow source-priced parent allocation that can fund an actual useful job rather than only fractions too small for any requested product. Preserve held/spent job charges, total/componentwise metal+energy authority, pending prepared obligations, feedback unknowns, role/capability demands, expiry/dwell and single ownership. A cheap scout must not be substituted merely because its price fits when Operations needs a frontline unit. Placement/producer/route/ETA feasibility stays with Quartermaster; Strategy must not acquire command authority or fabricate quotes.

Compare minimum-feasible-job feedback/quotes, returning unusable category allowance, and selective reallocation of only uncommitted caps. Define how stale/infeasible offers are refused and how resource-value/time and lost economic opportunity are evaluated. Tie to the original hierarchy/training architecture. Provide exact source hooks plus pure boundary cases; optional prototype/tests live only under runs/ach-1238.

No production edits, Cargo, native/preview calls, optimizer, budget growth or campaign. Root integrates any accepted policy separately. Historical native budgets remain closed. Claim first; write a report. ACH-1237 handles total authorization renewal, so this ticket must work within an unchanged total ceiling.

## Root acceptance

Original offline analysis scope accepted after source/evidence review and fresh pure tests. [Root decisions, unverified limits and implementation follow-ups](../../design-docs/ACH-Ready-Delivery-Review-2026-11-03.md). This is not activation, native qualification or promotion.
