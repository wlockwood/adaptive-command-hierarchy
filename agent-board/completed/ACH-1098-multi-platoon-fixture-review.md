# ACH-1098: multi-platoon fixture and acceptance review

Status: COMPLETE / VERIFIED. Root accepted review; B1-B4 corrected and covered by regressions, native global streams/loss accounting/independent horizons verified. Results: ../../design-docs/ACH-Multiple-Platoons-Results.md.

User selected multiple platoons managing simultaneous objectives. Root owns [ACH-1097](ACH-1097-multiple-platoons.md); read its [spec](../../design-docs/ACH-Multiple-Platoons-Spec.md) and [plan](../../design-docs/ACH-Multiple-Platoons-Plan.md). **This is an independent read-only design review**, so it can proceed while the runtime interfaces settle. Finish the small existing ACH-1091 source delivery first if pending.

Deliver `ACH-1098-report.md` with:

1. Review authority, cohort/transfer accounting, simultaneous deadline/termination and actor/referee boundaries. Flag concrete blockers with source pointers; avoid a second competing architecture.
2. Propose two small source-backed, reachable battle layouts with genuine simultaneous Raid/Defend pressure, an initial reserve and an identical fixed-allocation control. Specify target disclosure, movement masks, body-clear reserve staging, plausible role mixes, resource budgets, horizon and event-aligned playback checkpoints. Force sizes20v20/10v40 are examples, not mandatory templates; later varied sampling should cover one to hundreds.
3. Propose a fixed allocation of the plan's32-episode ceiling across8 legacy parity controls, up to20 team diagnostic comparisons and4 capture/reconstruction calls. Define success/failure before collection. Do not call a tradeoff a win by deleting a mission or omitting a lost unit.
4. Identify public APIs/fixtures the runtime implementer can reuse, and list anything the available source cannot establish. No claim of runtime qualification.

Constraints: no source edits, scenario generation, Cargo, native episodes, executable replacement, campaign changes or training launch. New report and tiny read-only summaries under a unique `runs/ach-1098/` are allowed; no bulk copies. Root must approve exact fixture schema and source/build/native reservation before implementation. Set REVIEW when delivered. Allocator coding will be a separate explicitly owned handoff after Task1 interface freeze.

## Claude delivery (2026-10-25)

Report: [ACH-1098-report.md](ACH-1098-report.md). Read-only; no source, scenario, Cargo or native action. Four items to settle before native outcomes: B1 controller identity fallback (`squad_owner` returns `ControllerId(0)` and silently empties a squad), B2 one destructive drain plus a proposal-to-context routing table, B3 loss attribution by assignment at the step of death (including deaths during the reset window), B4 the runner's single-mission horizon, latch and termination. Two layouts (flat crossroads about 20 v 20, choke about 12 v 18), a 32-call split (8 legacy parity as old-versus-new pairs, 16 team comparisons, 4 negative/blocked, 4 captures), pre-declared success, comparative and failure rules, a reusable-API list and what the source cannot establish. Source line references predate root's in-flight `runtime_team.rs` changes.

## Root acceptance

Root accepted review; B1-B4 corrected and covered by regressions, native global streams/loss accounting/independent horizons verified. Results: ../../design-docs/ACH-Multiple-Platoons-Results.md.
