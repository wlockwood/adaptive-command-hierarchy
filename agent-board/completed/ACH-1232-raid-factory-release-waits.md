# ACH-1232 Diagnose factory-lane conflicts with Raid units

Status: DONE / ROOT ACCEPTED. Owner: Claude; reviewed by Codex root November 3, 2026.

Report: [ACH-1232-report.md](ACH-1232-report.md). Extractor and 10 pure tests: `runs/ach-1232/`. Next action: root decides whether to take the P1 wedge-candidate slice under a separate source window; no blocking dependency.

## Why this is next

The completed builder-continuity/local-clearance slice fixes quiet Defend lane
occupants and tiny friendly numerical contacts. Its final two openings have no
full-work products still unreleased at the horizon. A substantial earlier wait
remains: resource-stress V3 side 1 job 1000011/project 28/frame 4294967325 reaches
full work at 7471 and releases at 8971. An active Raid Armwar blocks it. The
existing quiet Defend ingress population correctly does not commandeer it.

Read [the independent final audit](../../runs/ach-refill-20261103/independent-native-final-review.md)
and the frozen `runs/ach-refill-20261103/comparison-v3/resource-stress-event/result/`
result, replay, release trace and manifest. All ten calls in the three windows
are spent and closed; do not rerun, extend, relabel or edit them.

## Deliverable

Write a task report and, if useful, a NEW pure read-only extractor under
`runs/ach-1232/`. Join exact within-run side/job/project/frame, blocker identity,
current owner/epoch/mission, issued actions, native feedback and realized poses.
Find when the blocking starts, what the Raid unit is actually doing, and why
its existing positioning cannot leave the lane. Separate active engagement,
stale contact, mission/assignment constraints, routing and numerical geometry.
Missing facts remain unknown. Do not join raw IDs across different runs.

Propose the smallest owner-preserving correction: a Raid actor can consider
factory release lanes while selecting legal movement/firing positions, or ask
its parent to coordinate a conflict. Identify exact source hooks and tests,
including cases where moving would sacrifice a useful firing opportunity or
violate the mission. Preserve shooting/target permissions and hard constraints;
never assign a second movement owner or silently force an engaged unit away.

This task is offline analysis and a concrete implementation proposal. No source
edits, Cargo, native World/qualification/preview, optimizer, teacher labels or
new budget. Claim this row before beginning; root retains any shared runtime
edits and serialized Cargo. Leave implementation/native qualification to a
separately coordinated follow-up.

## Root acceptance

Original offline analysis scope accepted after source/evidence review and fresh pure tests. [Root decisions, unverified limits and implementation follow-ups](../../design-docs/ACH-Ready-Delivery-Review-2026-11-03.md). This is not activation, native qualification or promotion.
