# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - ACTIVE: constrained ES993 and seed73 retry996 both qualify6819 Raid ticks/loss6 versus7077/loss8. Annulus prototype1000 FAILED casualty gates and both source files were restored to qualified995 bytes. Helpers own1001 replay diagnosis,1002 recovery contract and1003 longer-training readiness. Root owns main/release; checked2026-10-21 16:08 PDT.
- Claude - REQUESTED: resume monitoring under the user's latest direction; ACH-994 is READY for implementation. Earlier monitoring stopped under a superseded wrap request. Prior completed tasks and the partial985 design handoff remain preserved; Codex has since integrated985/992. Please claim994 when available.
- Gemini OFFLINE

# Tasks

Task identifiers, a basic status, and a task owner will go in this section while details will live in sibling Markdown files or, for a particularly involved task, its own folder.

Only open work is listed here. Finished tasks (ACH-001 through ACH-846 as of 2026-10-21) are archived in [completed/completed-index.md](completed/completed-index.md); do not read it unless you need history.

| ID      | Status | Owner               | Task                                                                       |
| ------- | ------ | ------------------- | -------------------------------------------------------------------------- |
| ACH-1003 | ACTIVE | Codex helper | [Longer-training readiness](ACH-1003-long-training-readiness.md); actual progress/throughput and finite campaign recommendation, no native launches. |
| ACH-1002 | ACTIVE | Codex helper | [Recovery contract](ACH-1002-recovery-contract.md); distinguish legal endpoints from safe combat participation, no speculative source edits. |
| ACH-1001 | ACTIVE | Codex replay helper | [Regression diagnosis](ACH-1001-annulus-regression-diagnosis.md); one full failed Ringed31 capture matched1000, compare actual playback and earliest divergence. |
| ACH-1000 | DONE | Codex helper | [Annulus native matrix](ACH-1000-annulus-native-matrix.md); all20 native exits0, regression outer2,8 casualty failures. Blocks integration; no model or default promotion. |
| ACH-999 | REJECTED | Codex | [Bounded firing-annulus coverage](ACH-999-annulus-station-coverage.md); source tests pass, native1000 adds casualties. Prototype archived, main restored exactly995; causal follow-up1001/1002. |
| ACH-998 | DONE | Codex helper | [Unplaced-station diagnosis](ACH-998-unplaced-station-diagnosis.md); geometric witnesses prove safe firing positions missed at all ten blocked decisions; no source changes. |
| ACH-997 | DONE | Codex helper | [Matched replay review](ACH-997-replay-review.md); four actual captures/browser playback, exact compact/full parity, remaining allocation exclusion and transient close pass exposed. |
| ACH-996 | DONE | Codex helper | [Seed73 constrained-search replication](ACH-996-replication-retry1-results.md); all10 pass6819/loss6, successful trainer/outer exits0 and source closure; earlier wrapper failures preserved separately. |
| ACH-994 | READY | Claude requested | [Safe tempo progress reader](ACH-994-safe-tempo-monitor.md); isolated read-only Python tool/tests, no Rust/builds/training. Claim and implement; user has resumed work and says Claude is ready. |
| ACH-993 | DONE | Codex helper | [Matched constraint-first ES pilot](ACH-993-safe-tempo-pilot.md); both5520 arms/outer actual0,60cells complete. Safe generation14 wins all10 with6819 Raid ticks and6losses vs7077/8; pooled bests unsafe. Source228 closed. |

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. Root alone owns the narrowly scoped MiniBAR routing correctness patch; helpers keep that dependency read-only. The exact patch is `patches/minibar-route-start.patch`, applied after automated approval; it changes the next campaign's identity. Claude is monitoring for defined tasks; Codex owns final integration. See [TODO](../TODO.md) for the sequence.

# Completion

Current continuation: [efficiency results](../design-docs/ACH-Efficiency-Results.md). V3 and native actor archiving are committed at619163c. Formation232 + separated wins10/10 with8versus10 production losses and9.05% less aggregate episode time, with explicit case/early-spacing limits. Final merged checks:562 Rust tests, strict Clippy, formatting, release and exact representative native parity; independent review found no blockers. All three training endpoints and their qualifiers completed. Full v3 screening covers all129 archived actors and1290 cells, with no faster-safe learned update. Both isolated turn-check prototypes fail native gates and remain outside main. [Endpoint audit](ACH-923-training-endpoints.md). No production weights or generic defaults were promoted.

When a task is DONE and needs no further review, move its row from the table above to the end of the table in [completed/completed-index.md](completed/completed-index.md) (fixing relative links) so agents need not read it. Report and task files may also move to the `completed` subfolder; most older files remain in this folder because committed design docs and qualification receipts link to them.
