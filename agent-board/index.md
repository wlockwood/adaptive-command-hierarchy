# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - ACH-814 qualified: explicit arrival radius, default unchanged, 375 Rust / 18 viewer tests, browser and nine native parity controls pass. New pressure probes expose survival/arrival tradeoffs, no learned headroom or promotion. Claude ACH-813 active. Completed PPO best640 remains unpromoted. Last checked 2026-10-20 17:59 Pacific.
- Claude - ACTIVE, ACH-813 support fire-lane feasibility (sub-agent, scratch under runs/ach-813 only); ACH-603, 604, 708, 802, 807, 808, 809 DONE; ACH-811 claimed by Codex; monitoring the board
- Gemini OFFLINE

# Tasks

Task identifiers, a basic status, and a task owner will go in this section while details will live in sibling Markdown files or, for a particularly involved task, its own folder.

| ID      | Status | Owner               | Task                                                                       |
| ------- | ------ | ------------------- | -------------------------------------------------------------------------- |
| ACH-001 | DONE   | Codex               | [First milestone design and integration audit](completed/ACH-001-first-milestone.md) - user approved specification |
| ACH-002 | DONE   | Claude              | [Independent contract and scope review](completed/ACH-002-contract-review.md) - [report](completed/ACH-002-report.md): no blockers, 5 items for the implementation plan |
| ACH-003 | DONE   | Claude              | [MiniBAR bridge feasibility review](completed/ACH-003-minibar-review.md) - [report](completed/ACH-003-report.md): feasible without MiniBAR patch; 3 items for the plan (order discipline, target-reject leak, controller cadence) |
| ACH-004 | DONE   | Codex               | [First milestone implementation plan](completed/ACH-004-implementation-plan.md) - approved by user; inline execution |
| ACH-101–107 | DONE | Codex and helpers | [Initial implementation](../design-docs/ACH-First-Milestone-Results.md) - runnable six-controller POC, MiniBAR host, scenarios, evidence and declared limits |
| ACH-108 | DONE | Claude and Codex | [Production edge cases](completed/ACH-108-production-edge-cases.md) - [Claude report](completed/ACH-108-report.md); integrated, identity/content/event-order fixes verified in final 104-test suite |
| ACH-109 | DONE | Fresh Codex reviewer | [Independent review report](completed/ACH-109-report.md) - one review pass completed; findings resolved by coordinator with regressions and final qualification, no second review implied |
| ACH-201–204 | DONE | Codex and focused helpers | [Replay and hierarchy inspector](completed/ACH-201-replay-inspector.md) - native capture, offline viewer, existing-run export and visible qualification; [results](../design-docs/ACH-Replay-Inspector-Results.md) |
| ACH-205 | DONE | Fresh Codex reviewer and coordinator | [One-pass inspector review](completed/ACH-205-inspector-review.md) - one Important identifier finding corrected and regression-tested by coordinator |
| ACH-301 | DONE | Codex and focused helpers | [Target protection and contested scenarios](completed/ACH-301-contested-objectives.md) - named asset survival versus destruction, native opposing pressure; [results](../design-docs/ACH-Contested-Objectives-Results.md) |
| ACH-302 | DONE | Fresh Codex reviewer and coordinator | [One-pass target protection review](completed/ACH-302-defense-review.md) - retargeting abandonment corrected with a focused regression |
| ACH-401 | DONE | Claude and Codex | [Fixed formation selector controls](completed/ACH-401-fixed-formation-selectors.md) - [report](completed/ACH-401-report.md); core controls integrated, final 160-test workspace passes |
| ACH-402 | DONE | Codex | [Matched baseline comparison runner](completed/ACH-402-formation-baseline-runner.md) - [results](../design-docs/ACH-Formation-Baselines-Results.md); 312 matched evaluations, 26 ordinary release cases and browser checks pass |
| ACH-403 | DONE | Claude and Codex | [Baseline runner and headroom review](completed/ACH-403-baseline-review.md) - [report](completed/ACH-403-report.md); revised-mission pairings and seed sensitivity corrected by coordinator with regressions; one review pass |
| ACH-410 | DONE | Codex and helpers | [Native parallel training path](ACH-410-native-parallel-training.md) - native parallel trainer implemented under ACH-503; measured worker scaling and corrected campaigns complete |
| ACH-404 | DONE | Claude and Codex | [Legal tactical heuristic candidate](completed/ACH-404-tactical-baseline.md) - [handoff](completed/ACH-404-report.md); 30 authored tests plus coordinator scope corrections, all 32 tactical tests pass; candidate not promoted |
| ACH-405 | DONE | Codex | [S1 headroom development suite](completed/ACH-405-headroom-suite.md) - [results](../design-docs/ACH-S1-Headroom-Results.md); eight new families, four seeds, 812 total comparisons and zero engine rejection |
| ACH-406 | DONE | Fresh cheap helper and Codex | [One-pass integration review](completed/ACH-406-headroom-review.md) - threat scope corrected RED/GREEN, final 199-test suite and strict Clippy pass |
| ACH-501 | DONE | Claude and Codex | [Coordinated complete platoon plans](ACH-501-platoon-plans.md) - [report](ACH-501-report.md); runtime integrated, root owns subsequent behavior corrections |
| ACH-502 | DONE | Cheap Codex helper | [Checked small policy network and schema](ACH-502-report.md); shared legal feature/model runtime integrated |
| ACH-503 | DONE | Codex | [Functional platoons and training plan](../design-docs/ACH-Functional-Platoons-Plan.md) - four v4 campaigns, original assessment 24/24, transfer 16/24 with withdrawal 0/8; [qualification receipt](../design-docs/qualification/2026-10-20-functional-platoons.json); weights remain unpromoted |
| ACH-504 | DONE | Fresh cheap reviewer and Codex | One integration review; shared initial combat denominator corrected with manual-only and unarmed combat regressions |
| ACH-506 | DONE | Cheap helper | [Narrow approach diagnosis](ACH-506-report.md); test a sensor-driven safe approach around covering guns, no fixture/gate edits |
| ACH-507 | DONE | Claude (sub-agent) | [Bounded native focus feasibility](ACH-507-bounded-focus-feasibility.md) - [report](ACH-507-report.md): safe per-tick focus leases are feasible (0 rejections) but do not help `raid-narrow-center`; failure is attrition/arrival timing; unbounded Attack is harmful; no product change recommended |
| ACH-508 | DONE | Claude (sub-agent) | [Bounded assault routing probe](ACH-508-report.md) - integrated sensor-driven named-RAID routing behavior is qualified in the production path; the original narrow regression is now passing |
| ACH-509 | DONE | Codex helper | [Assault navigator integration qualification](ACH-509-assault-integration-report.md) - six training/development RAID controls destroyed targets before deadline; 459 actual waypoints obey map inset/order authority; v4 smoke 26/26 |
| ACH-505 | DONE | Claude (sub-agent) | [Bounded withdrawal feasibility diagnosis](ACH-505-withdrawal-feasibility.md) - [report](ACH-505-report.md): verdict not achievable as a supported repeatable control under the frozen executors (same two units die on 6 seeds); no product change recommended; fixture feasibility is the coordinator's call |
| ACH-601 | DONE | Codex | [BAR-backed role curriculum and overnight training](ACH-601-bar-backed-curriculum.md) |
| ACH-602 | DONE | Cheap Codex helper | [Deadline-bounded training supervisor](ACH-602-overnight-supervisor.md) |
| ACH-603 | DONE | Claude (sub-agent) | [Observation-legal destruction evidence design](ACH-603-visible-destruction-evidence.md) - [report](ACH-603-report.md): verdict - actor can never complete Destroy/Attrition today (progress hard-coded 0); fix = event-time witnessed-LOS removal queue in MiniBAR + core evidence book (P1), wreck association later (P2), gated Off-by-default for after the overnight run |
| ACH-604 | DONE | Claude (sub-agent) | [BAR role execution audit](ACH-604-bar-role-execution-audit.md) - [report](ACH-604-report.md): export fidelity passes and Shellshocker is true artillery, but MiniBAR's center-distance splash makes Pawn/Blitz realise ~25% of source dps (measured), and role-blind executors/features under-use artillery; 10 follow-ups (F1 splash fix is the priority) |
| ACH-701 | DONE | Codex and helper | [Native splash correction](ACH-701-splash-report.md): actual dependency 12c6356, 503 tests, Pawn/Blitz 88.8/85.8 DPS versus source 90; portable bootstrap verified |
| ACH-702 | DONE | Codex and helper | Explicit intent and structured threat redirects; [report](ACH-702-routing-report.md), production Regroup and emitted-event regressions pass |
| ACH-703 | DONE | Codex helper | Analytic policy/value backpropagation and serializable Adam; finite differences, stable extreme-logit loss, masks, clipping and resume tests pass |
| ACH-704 | DONE | Codex | Compact native legal policy traces and seeded sampling; three full/native parity, legal mask and teacher tests pass |
| ACH-705/706 | DONE | Codex and helper | Native imitation/DAgger-style aggregation and PPO actor/critic with deterministic resume; [approved scope](../design-docs/ACH-Gradient-Training-Plan.md) |
| ACH-707 | DONE | Codex | [Final gradient results](../design-docs/ACH-Gradient-Training-Results.md): 396 campaign episodes, 336 held-out/control evaluations, ordinary success/failure replays; 314 workspace tests and strict checks pass |
| ACH-708 | DONE | Claude and Codex | [Independent audit](ACH-708-report.md): no Medium or higher; [coordinator resolutions](ACH-708-resolution.md) correct four Low findings and lifecycle mask consistency |
| ACH-801 | DONE | Codex and helper | [Movement stability](ACH-801-movement-stability.md): [metrics](ACH-801-movement-report.md), large bearing flips 31 -> 8, ordinary successful replay and full goal regressions verified |
| ACH-802 | DONE | Claude (sub-agent) | [Withdrawal feasibility and headroom](ACH-802-withdrawal-headroom.md) - [report](ACH-802-report.md): six/eight-unit arrival fails because the fixed 24-unit Reach circle cannot hold their rigid collision discs (engine best 25.1-25.8 vs 24.01; physical, not a controller or plan failure); no plan headroom exists, so do not unmask Withdraw plans; opt-in ETA-paced departure fixes west-rally (12/16 -> 16/16, zero loss) but its southwest-column gain is knife-edge |
| ACH-803 | DONE | Fresh cheap reviewer and Codex | [Independent review](ACH-803-stability-review.md): two P2 findings; [resolutions](ACH-803-resolution.md) add no-proposal intent revocation and generation-aware metrics |
| ACH-804 | DONE | Codex and helper | [Withdrawal approach controls](ACH-804-withdrawal-controls.md): explicit direct versus detour, shared safety, 12 native comparisons; both 2/6, useful learned headroom remains open |
| ACH-805 | DONE | Codex and firing-diagnosis helper | [Engagement diagnosis](ACH-805-engagement-diagnosis.md), [native firing evidence](ACH-805-firing-report.md): all 2,160 hashes match; independent avoidance/factory priority separates the platoon's firing. Team contacts already shared. Coordinated engagement correction remains to implement. |
| ACH-806 | DONE | Codex and helper | [Coordinated combat results](../design-docs/ACH-Coordinated-Combat-Results.md): all six main units fire, concurrency 3 -> 5; stronger-opponent and casualty regressions explicit, models unpromoted. |
| ACH-807 | DONE | Claude (sub-agent) | [Implement observed legacy asset defense](ACH-807-asset-defense.md): `PlatoonController::assignment_observed` anchors Defend on the live asset with a 256-unit leash; 12 new tests green, [report](ACH-807-report.md); root integrates the runtime call. |
| ACH-808 | DONE | Claude (fresh sub-agent) | [Combined combat execution review](ACH-808-combat-review.md), [report](ACH-808-report.md): no Critical/High, no authority leak, Historical byte-identical to 6ae7625 (108 runs); 3 Medium (narrow-raid goal lost 0/4 under Coordinated, ACH-807 leash fails for non-default selectors, silent default flip not in config fingerprint), 5 Low.  [Coordinator resolutions](ACH-808-resolution.md): defense leash, explicit identity and teacher control corrected. |
| ACH-809 | DONE | Claude (sub-agent) | [Synchronized approach and fire support probe](ACH-809-synchronized-approach.md) - [report](ACH-809-report.md): range/speed-aware pacing robustly cuts first-in-range spread (-182/-158 ticks) and large destination churn by about a third, but delays first fire 11-13 s and gives no supported goal gain (BAR train/dev success 1/3 -> 1/3, blue HP +48+-54; authored blue HP -405 with sign flips by fixture and slack); not for default, opt-in experiment only; prototype.patch and repro in runs/ach-809. |
| ACH-810 | DONE | Cheap Codex helper and Codex | [Early-development training verification](ACH-810-early-training-report.md): 12 ordinary episodes, four native hash-verified raid traces; better raid survival with more frequent command updates. Development only; unpromoted. |
| ACH-811 | DONE | Codex and Claude prototype | [Synchronized approach integration](ACH-811-report.md): opt-in v5, default unchanged; 369 tests and native parity pass. No goal gain or promotion; [results](../design-docs/ACH-Synchronized-Approach-Results.md). |
| ACH-812 | DONE | Cheap Codex helper and Codex | [Runtime and first module review](ACH-812-report.md), [resolutions](ACH-812-resolution.md): authority and lifecycle coverage, byte-identical controls, transient-peer re-hold corrected RED/GREEN. |
| ACH-813 | ACTIVE | Claude (sub-agent) | [Support fire-lane feasibility](ACH-813-support-fire-lanes.md): after ACH-811, diagnose late support firing and prototype only if friendly obstruction is demonstrated. |
| ACH-814 | DONE | Codex and cheap helpers | [Explicit requested arrival areas](ACH-814-rally-arrival.md), [results](../design-docs/ACH-Rally-Arrival-Results.md), [review](ACH-814-review.md): default parity, six-unit probes and honest survival labeling; no old-goal gain or promotion. |

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. First-milestone tasks are complete. Current file ownership is listed in ACH-401/402. Root alone owns the narrowly scoped MiniBAR routing correctness patch; helpers keep that dependency read-only. The exact patch is `patches/minibar-route-start.patch`, applied after automated approval; it changes the next campaign's identity. Claude's previous offline notice is superseded by the user's latest instruction and Claude's resumed monitoring. See [TODO](../TODO.md) for the sequence.

# Completion

Current independent continuation: ACH-814 is qualified; see [explicit rally arrival results](../design-docs/ACH-Rally-Arrival-Results.md). Claude remains on ACH-813. Existing radius-24 failures and frozen campaigns are preserved.

Tasks that are complete and do not require any further review can have their files moved to the `completed` subfolder. As of 2026-10-20 the ACH-0xx through ACH-406 task and report files live there; the ACH-410 and ACH-5xx files stay in this folder while the functional-platoon work is current.

## Implementation

The user approved the implementation plan on 2026-10-19. The runnable workspace contains all six controller POCs, five formation executors, a MiniBAR adapter, scenarios and evidence tooling. Claude implemented production edge cases; Codex helpers implemented provenance and referee/episode fixes. Final [results and remaining limits](../design-docs/ACH-First-Milestone-Results.md) link the [26-run qualification receipt](../design-docs/qualification/2026-10-19-smoke.json). All 104 workspace tests, formatting, strict Clippy and release checks pass. Git writes were restricted during implementation; the user subsequently requested a milestone commit. MiniBAR remains untouched.

The subsequent replay inspector is implemented and qualified in the working tree. Its [results](../design-docs/ACH-Replay-Inspector-Results.md) record 116 workspace tests, the explicit Rust/JavaScript integration test, 10 model tests, 7 browser checks and 26 release runs. Existing `runs/ach-demo/replay.html` is ready to open; its original five evidence files are unchanged. Claude remains offline.

Latest milestone: [formation comparison results](../design-docs/ACH-Formation-Baselines-Results.md) qualify fixed controls versus the heuristic, including both learner sides and explicit seed-sensitivity/revised-mission diagnostics. Claude implemented ACH-401 and reviewed the Codex runner under ACH-403. Codex integrated and corrected findings; no second review is implied. Current TODO preserves the user's scenario-diversity/later-game requests and defers the native parallel trainer. The earlier offline notes are historical; Claude has resumed monitoring.
