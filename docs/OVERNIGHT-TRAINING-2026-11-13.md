# Overnight training review: November 13, 2026

The November 12 overnight launch completed normally at **8:25 AM Pacific on
November 13**. This was the fixed platoon Raid/Defend campaign, not opening,
investment, route-choice or whole-hierarchy training. Neither selected policy
is promoted: one was essentially neutral and the other lost three formerly
successful held-out cases.

Campaign: `E:/ach/runs/resilient-20261113T072353960401Z`.
The immutable contract SHA-256 is
`6e3a47c7711e684c72f2ea92838ea96682ed8ce247e4011b69d13ad3d7351bbf`.

## Execution and accounting

- Two active lanes completed **266 updates and 43,136 committed episodes**;
  four independent reserve lanes remained unused.
- **396 attempts / 43,584 episodes were charged**. This reconciles to 43,136
  committed training episodes, a 320-episode ceiling for two cutoff-interrupted
  training attempts, and 128 completed final evaluations. Uncommitted allowance
  is spent; it is not a count of completed work and is not refunded.
- Both lanes stopped at the 8:23:53 AM training cutoff; their final comparisons
  finished before the 9:23:53 AM final cutoff. The guardian recorded exit 0,
  zero scheduler recoveries, no active workers and no campaign blocker.
- Each lane's recovery count of one records its cutoff-interrupted attempt.
  No replacement training attempt or reserve activation followed that cutoff;
  these counters do not establish an overnight hang.
- Retained campaign size was **317,517,347 bytes**, approximately 303 MiB,
  within its 5.5 GiB cap. No cleanup or further training was performed here.

## Selected policies against their original policies

The checkpoint was selected on development data before final evaluation. Lanes
have different panels and are independent studies; do not pool their results or
choose between them by inspecting these held-out outcomes.

| Lane | Committed updates | Selected iteration | Final mean: initial | Final mean: selected | Paired change | Successes: initial to selected |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 0 | 120 | 75 | 673.075 | 673.279 | +0.204 | 21/32 to 21/32 |
| 1 | 146 | 91 | 641.716 | 546.254 | -95.462 | 20/32 to 17/32 |

Lane 0's approximate paired 95% interval is [-0.272, +0.680]; this is not
evidence of a useful gain. Lane 1's interval is wide, [-203.736, +12.812]; the
three observed success-to-failure transitions still preclude treating this as
a safe improvement. Those failures are final indices **14 and 30 (Raid)** and
**15 (Defend)**. Their scenarios have 160, 6 and 8 total spawns respectively;
the regression is not confined to the largest force.

By mission, lane 0 retained Raid 5/16 and Defend 16/16. Lane 1 fell from Raid
4/16 to 2/16 and Defend 16/16 to 15/16. Raiding remains a practical weakness.

Both selected development scores improved: lane 0, 802.087 to 833.652; lane 1,
673.184 to 737.919. Latest scores later fell to 801.235 and 641.363. This is a
development/final generalization and selection warning, not proof of a specific
reward, optimizer or executor defect. More iterations alone are not justified
by these results.

## Evidence verification and tool repairs

Root independently checked the journal chain, contract/manifest identity,
status accounting, lane manifest pins, and all **128 raw final results** against
their policy, scenario, seed, side and validity records. The lineage auditor
passed without warnings. A full before/after inventory confirms all **7,502
campaign files remained byte-identical** during analysis.

Machine-readable evidence is in
[the review receipt](../.review/overnight-20261113-v1/receipt.json),
[detailed analysis](../.review/overnight-20261113-v1/analysis.json),
[lineage audit](../.review/overnight-20261113-v1/lineage.json), and
[source inventory](../.review/overnight-20261113-v1/source-inventory.json).
These are local review artifacts, not replacements for original run records.

Actual application exposed two defects in the delivered ACH-1276 analyzer.
Root repaired its incorrect top-level manifest filename and made lane-count /
status-counter conflicts refuse a verified result. Three added test methods
reproduce those failures; the analyzer now passes **11 tests**. The monitor's
**27 tests** and lineage auditor's **7 tests** also pass. The monitor correctly
identifies this real terminal campaign and directs the operator to final review.
The auditor's retained-state/resumability assessment does not grant a new
allowance or authorize relaunch of this terminal campaign.

## What can proceed now

| Work | November 13 disposition |
| --- | --- |
| ACH-1275 campaign monitor | Accepted after source/synthetic checks and real terminal observation; archived as delivered tooling. |
| ACH-1276 results analyzer | Real-run analysis now passes after root repairs; safe output boundary and real CLI verification accepted; archived. |
| ACH-1282 lineage auditor | Current producer fixtures and actual hardened CLI pass; archived as source tooling. |
| ACH-1280 retention | Accepted after independent retention race repairs and portable checks; archived. No real compaction performed here. |
| ACH-1303 regression diagnosis | Accepted read-only diagnosis after scenario-content identity repair; archived. Actual trajectories remain unrecorded. |
| ACH-1304 selection/generalization diagnosis | Accepted retrospective diagnosis after identity and iteration-zero repairs; archived. Larger panels and the proposed selection rule remain unlaunched design. |
| ACH-1305 offline report safety | Accepted after concurrent publication/rollback, parent-path and backup race repairs; all four dependent CLIs protected. |

The existing blocked parents keep their specific evidence requirements:
ACH-1241 needs actual whole-job protected finance; ACH-1240 needs genuine
competing investment coverage; ACH-1092/1054 need contextual route/terrain
qualification; ACH-1103 needs a lawful affordable pressure/delivery opportunity.
This platoon campaign did not exercise those mechanisms. It also does not
establish the 53-unit settlement/support gate in ACH-1048.

Next work is diagnosis and source-only experiment preparation. The exposed
final cases must not be repurposed as supervised labels or repeatedly used to
select a repaired policy. Use independently authored development cases and a
fresh prospective final panel for any later promotion experiment. No new
platoon simulation, replay recapture, optimizer run or model promotion was launched
as part of this retrospective campaign review. The separate one-episode opening
development collection is recorded in the
[finance review](../agent-board/ACH-1271-unblock-review-2026-11-13.md).
