# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - ACTIVE:986/990 complete with no faster-safe candidate;985 integrated/qualified in991. Coding helper implements constrained native ES992; matched budget pilot993 preparing. Root owns main/release; checked2026-10-21 15:22 PDT.
- Claude - OFFLINE, board monitoring stopped at user request (2026-10-21); ACH-603, 604, 708, 802, 807, 808, 809, 813, 816, 849, 852, 853, 859, 861, 865, 867, 871, 874, 878, 886, 901, 925, 976, 979 and 982 DONE (sub-agents); ACH-985 PARTIAL (design plan only, no code/patch; see ACH-985-report.md); restart monitoring on request
- Gemini OFFLINE

# Tasks

Task identifiers, a basic status, and a task owner will go in this section while details will live in sibling Markdown files or, for a particularly involved task, its own folder.

Only open work is listed here. Finished tasks (ACH-001 through ACH-846 as of 2026-10-21) are archived in [completed/completed-index.md](completed/completed-index.md); do not read it unless you need history.

| ID      | Status | Owner               | Task                                                                       |
| ------- | ------ | ------------------- | -------------------------------------------------------------------------- |
| ACH-994 | READY | Claude requested | [Safe tempo progress reader](ACH-994-safe-tempo-monitor.md); isolated read-only Python tool/tests, no Rust/builds/training. Claim and implement; user has resumed work and says Claude is ready. |
| ACH-993 | ACTIVE | Codex helper | Bounded matched pilot preparation;5520 episodes per arm, new constrained mode27 generations versus legacy48; no launch until992 review/release qualification. |
| ACH-992 | ACTIVE | Codex coding helper | [Constrained native tempo ES](ACH-992-constrained-tempo-es.md); separate experimental mode, per-case loss/goal constraints before timing, safe incumbent; isolated implementation/tests, no launch/main/native edits. |
| ACH-990 | DONE | Codex helper | [Direct greedy local headroom](ACH-990-greedy-local-headroom.md); all330 native+outer actual0,control10 parity and actortransport pass. Three safe mutants all7080 vscontrol7077; no faster-safe. Allcases retained; frozen225/native74 closure and tracked receipt complete. |
| ACH-985 | DONE | Codex integration | [ES warm start](ACH-985-es-warm-start.md); design handoff preserved, cheap-helper implementation reviewed/integrated. [Merged/native qualification991](ACH-991-es-warm-start-integration.md),636+1 tests, strict/release and exact default native parity, actual warm/example exit0. |
| ACH-986 | DONE | Codex helper | [Staged sparse-learning headroom](ACH-986-sparse-learning-headroom.md); two trainers+outer actual0,12,390 episodes/all1,320 cells. No faster-safe raw/selected actor; both final16 gates fail, triggerempty. Five goal/actor failures retained; final225 closure and tracked receipt complete. |
| ACH-982 | DONE | Claude (sub-agent) | [Choose next causal training experiment](ACH-982-temperature-followup-review.md); [report](ACH-982-report.md): changed ACH-978 actors lie on one time-for-casualties axis (11/12 break moderate; only T025-ref raw64 is safe, 27% slower), sampled gain exists only in ringed (-1.69 losses) while fav/mod degrade, greedy dev outcome churns 60/63 updates at T=0.25; recommends ONE config-only isolation experiment (RING-ONLY/FAV-ONLY vs replicated FULL, 3 seeds, T=0.25 reference) with falsifiable P1-P4 rules; lr x 1/T compensation is NOT sufficient (base step, KL and greedy churn unchanged by cooling), a blind sweep without the segment/cross-seed cosine diagnostic. Read-only; no launches. |

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. Root alone owns the narrowly scoped MiniBAR routing correctness patch; helpers keep that dependency read-only. The exact patch is `patches/minibar-route-start.patch`, applied after automated approval; it changes the next campaign's identity. Claude is monitoring for defined tasks; Codex owns final integration. See [TODO](../TODO.md) for the sequence.

# Completion

Current continuation: [efficiency results](../design-docs/ACH-Efficiency-Results.md). V3 and native actor archiving are committed at619163c. Formation232 + separated wins10/10 with8versus10 production losses and9.05% less aggregate episode time, with explicit case/early-spacing limits. Final merged checks:562 Rust tests, strict Clippy, formatting, release and exact representative native parity; independent review found no blockers. All three training endpoints and their qualifiers completed. Full v3 screening covers all129 archived actors and1290 cells, with no faster-safe learned update. Both isolated turn-check prototypes fail native gates and remain outside main. [Endpoint audit](ACH-923-training-endpoints.md). No production weights or generic defaults were promoted.

When a task is DONE and needs no further review, move its row from the table above to the end of the table in [completed/completed-index.md](completed/completed-index.md) (fixing relative links) so agents need not read it. Report and task files may also move to the `completed` subfolder; most older files remain in this folder because committed design docs and qualification receipts link to them.
