# ACH-1303: Diagnose the three overnight success-to-failure regressions

Status: DONE / ROOT REVIEWED. Owner: Claude board_1303. Priority: P1.

Delivered (new files only): `agent-board/ACH-1303-report.md`, read-only helper
`tools/diagnose_overnight_regressions.py` and `tools/test_diagnose_overnight_regressions.py`.
Coordinator reran `python -B -m unittest test_diagnose_overnight_regressions` from `tools/`: 12 tests OK.
Agent-reported (not rerun): helper found 32 pairs / 3 regressions / 0 integrity problems; campaign file
count and bytes unchanged after its run; 5 mutation checks each failed a test. Findings: no trajectories
were recorded, so the outcomes are associated with the changed selected policy while trajectories remain unobserved; per-case
timelines are nominal and inferential (index 15's lab-loss timing is an inference); rally position equals the
protected-asset position in all 192 lane-1 scenarios (Regroup-in-Raid seam, read from source, not observed);
iteration 91 is a selection extreme (ACH-1304 covers that). Section 7 holds an UNLAUNCHED six-episode capture
proposal (needs root approval of native allowance); R1-R4 are proposed development reproductions. No native,
Cargo, training or replay was run; three cases cannot separate brittleness from systematic bias.

Root accepted the diagnosis and identity repair. The proposed captures and development reproductions remain unlaunched future work, outside this completed diagnosis.

Claim (new files only): `agent-board/ACH-1303-report.md`, optional read-only helper
`tools/diagnose_overnight_regressions.py` + `tools/test_diagnose_overnight_regressions.py`. Read-only over the E: campaign.

Next action: inspect existing compact outcomes, actor histories and recorded
inputs for lane 1 final indices 14, 15 and 30 in the November 13 campaign.

Blocking dependency: none. Follow [wave boundaries](../ready-work-2026-11-12.md)
and the [verified review](../../docs/OVERNIGHT-TRAINING-2026-11-13.md).

Campaign: `E:/ach/runs/resilient-20261113T072353960401Z`. Lane 1 selected
iteration 91 lost two Raid cases and one Defend case that the initial policy
won. Total spawn counts are 160, 8 and 6, so do not assume a scale-only defect.
Exact identities and raw scores are in the linked review receipt. All 128 raw
final results and the full unchanged source inventory were verified by root.

Own a new report and optional read-only analysis helper/tests. Do not change
executors, actors, rewards, scenario files or any run artifact. Separate known
outcome causes, candidate-policy differences, unknown trajectories and missing
capture evidence. Inspect mission success criteria, losses, resource-value
tradeoffs, elapsed ticks and action eligibility before proposing a cause.

Acceptance: explain each failure to the level supported by existing evidence;
identify responsible hierarchy seams and propose minimal independently authored
development reproductions. Missing trajectories require an explicitly unlaunched
bounded capture proposal, not a claim that a replay was watched. Do not launch
native evaluations or generate training labels from these exposed final cases.
No more data is needed to begin this read-only diagnosis.

## Independent review and repairs (Codex review_queue_20261113, November 13)

Accepted this read-only diagnosis delivery after one identity repair and qualified
report wording. A failing portable fixture proved that two different scenario
files sharing a basename could be joined as a policy pair; the helper now requires
matching actual scenario content hashes. `python -B -m unittest discover -s tools
-p test_diagnose_overnight_regressions.py`: **13 passed** (previously 12).

Independently ran the helper read-only on the actual lane-1 compact records with
every child creation and network blocked: **32 pairs, three regressions, zero
integrity problems**. Before/after metadata inventories match for all **7,502 files
and 317,517,347 bytes**; no campaign output was written. Exact identities checked:

| Index | Scenario SHA256 | Initial / selected attempts |
| --- | --- | --- |
| 14 | `423b90e4688f70a93bb03752e22bf7d9011dd0d8d08e686f5e7a6944315e6ed6` | `a000000347` / `a000000379` |
| 15 | `aad52a381c8a283c05555fdd55050c615e9c532771c033f21f8d32a9a8fbceab` | `a000000348` / `a000000380` |
| 30 | `9e9b4788a373ebcc300205c531eda4559ce3b2d25ea38e4a1a87eaf9f3a334ba` | `a000000363` / `a000000395` |

Report repairs distinguish policy-associated outcomes from untested determinism
and unknown trajectories. Zero casualties do not prove an undamaged or unexposed
survivor. The proposed six-episode capture now separates the historical expected
19,845 ticks from its prospective **27,600-tick ceiling**, and includes finite
worker/time/storage/floor proposals requiring an exact future contract and
capture-size review. No native episode, replay recapture, training label, Cargo,
registration or launch occurred. Root can archive the diagnosis task/report;
future reproduction and capture proposals remain separately unlaunched work.

Root verification: all 13 portable diagnosis tests pass. This archives the
read-only delivery; no future Native collection is authorized by completion.
