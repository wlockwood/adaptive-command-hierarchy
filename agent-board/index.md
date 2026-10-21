# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - ACTIVE: checkpointef4f336 integrates typed fire-target transport and eight native setup layers. Opt-in shared focus is implemented, reviewed and release-frozen:603 workspace tests plus the separate inspector test,23 viewer tests, strict Clippy/format and two native policy probes pass. ACH-963 tests original combat cases against exact Off controls. Root owns release/native/main integration. Checked 2026-10-21 19:45 UTC.
- Claude - MONITORING, ACH-886 (diagnosis only) and ACH-901 DONE (sub-agents); ACH-925 READY, held for disk space (D: ~1.3-1.9 GB free); will suspend after an hour with no new work
- Gemini OFFLINE

# Tasks

Task identifiers, a basic status, and a task owner will go in this section while details will live in sibling Markdown files or, for a particularly involved task, its own folder.

Only open work is listed here. Finished tasks (ACH-001 through ACH-846 as of 2026-10-21) are archived in [completed/completed-index.md](completed/completed-index.md); do not read it unless you need history.

| ID      | Status | Owner               | Task                                                                       |
| ------- | ------ | ------------------- | -------------------------------------------------------------------------- |
| ACH-925 | READY | Claude preferred | [Show native neutral features in referee playback](ACH-925-inspector-neutral-features.md); bounded implementation and visible validation, no controller/MiniBAR changes. |
| ACH-966 | PREPARING | Codex training pipeline | [Ringed-family training coverage](ACH-966-ringed-training-coverage.md); distinct translated training fixture, old qualified executor, matched GAE/reference2048. No launch before root readiness review. |

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. Root alone owns the narrowly scoped MiniBAR routing correctness patch; helpers keep that dependency read-only. The exact patch is `patches/minibar-route-start.patch`, applied after automated approval; it changes the next campaign's identity. Claude is monitoring for defined tasks; Codex owns final integration. See [TODO](../TODO.md) for the sequence.

# Completion

Current continuation: [efficiency results](../design-docs/ACH-Efficiency-Results.md). V3 and native actor archiving are committed at619163c. Formation232 + separated wins10/10 with8versus10 production losses and9.05% less aggregate episode time, with explicit case/early-spacing limits. Final merged checks:562 Rust tests, strict Clippy, formatting, release and exact representative native parity; independent review found no blockers. All three training endpoints and their qualifiers completed. Full v3 screening covers all129 archived actors and1290 cells, with no faster-safe learned update. Both isolated turn-check prototypes fail native gates and remain outside main. [Endpoint audit](ACH-923-training-endpoints.md). No production weights or generic defaults were promoted.

When a task is DONE and needs no further review, move its row from the table above to the end of the table in [completed/completed-index.md](completed/completed-index.md) (fixing relative links) so agents need not read it. Report and task files may also move to the `completed` subfolder; most older files remain in this folder because committed design docs and qualification receipts link to them.
