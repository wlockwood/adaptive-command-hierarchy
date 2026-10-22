# ACH-1006 report: allocation stress and participation prerequisites

**Verdict: DONE, all predeclared gates PASSED** on the qualified ACH-1008 Supported executor (runner SHA256 `b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889`, ACH identity `5e0963755bd47693`), selected safe actor `9ac634f50863079c268c8f2794f207036b6a61e23f1163e320b8d556b6341b17`. Gates and variants were taken unchanged from `runs/ach-1006/candidate-gates.json` and `input-manifest.json`; no tuning after outcomes.

## Stress cells (4 gated Supported calls, owned exit 0 each)

The Supported scenes are the frozen ACH-1006 scenes plus exactly `bots[0].station_recovery="supported"`; they are the scenes prepared under runs/ach-1007/stress, verified here to equal the ACH-1006 frozen scenes plus that single field (map/catalog hashes equal). Script `runs/ach-1006/candidate1008/run_stress.py`; receipt `candidate1008/stress-retention.json` (SHA256 `b4886cf4346d81c918a245b9460f4bd893a54e862cb7029f3f8420b3fd6e12e7`).

| Case | Own losses new / 995 / cap | First success new / 995 (delay) | Gates |
|---|---|---|---|
| translate-z-128, seed 31 | 1 / 1 / <=1 | 1124 / 1124 (0) | PASS |
| translate-z-128, seed 43 | 1 / 1 / <=1 | 1124 / 1124 (0) | PASS |
| mirror-z, seed 31 | 4 / 4 / <=4 | 1323 / 1323 (0) | PASS |
| mirror-z, seed 43 | 4 / 4 / <=4 | 1331 / 1331 (0) | PASS |

Four-case first-success sum **4902** <= 4902 (equal to the 995 baseline; zero slack, pass). Every case: requested Raid goal, actor completed, zero rejects, zero completion disagreements, valid first-success clock, exact f32/schema model transport, normalized configuration and map/catalog identity. The mirror weakness (4 losses each) is retained, not improved.

Behavioral note: both mirror cells match the 995 final state hash exactly. Both translate cells differ in final hash with identical clocks and own losses: seed 31 the opponent loses one extra unit (0 to 1), seed 43 the own side issues 286 versus 284 actions; ticks are identical (1129).

Informational control (not a gate, 4 extra calls): the same four ACH-1006 scenes on the 1008 runner with Disabled/default reproduce frozen-995 outcomes and final state hashes exactly, 4/4.

## Participation and spacing prerequisites for 1007 (existing capture tooling, 2 full captures)

Script `runs/ach-1006/participation1008/capture_review.py`; review receipt `participation-review.json` (SHA256 `6fc0871b35432c9973182e1eb4a9f5fac6578014efa1e002f7cc1e789d56335f`), data `participation-data.json`. Both owned captures exited 0 on the 1008 runner with the safe actor and Supported scenes, and match the compact 1009 Supported cells (summary and final state hash) and the ACH identity.

- Ringed31: world frames and decisions are identical to the ACH-1010 frozen-1005 capture (all 1100 frames); it diverges from the 995 replay at tick 961. The formerly idle Pawn (armpw 4294967300) now fires 19 shots (first at 1037) versus 0 and survives at full 370/370 health; first success 1096.
- Moderate7: frames and decisions identical to ACH-1010 (1238 frames); Pawn 4294967299 launches 87 versus 51, final health unchanged at 262.2/370; first success 1234 versus 1276.
- Spacing: identical to qualified 995 in both cases (Ringed31 minimum pair distance 45.106 at tick 543, 13 frames below 48, 431 below 96, none below 24; Moderate7 minimum 93.746 at 599, none below 48, 8 below 96). `spacing_review_passed=true` means no regression and no overlap-range pair; the inherited 45.1 pre-engagement close pass remains a documented limitation and the coordinator should confirm that judgement.

The frozen-1005 ACH-1010 playbacks are therefore backed by verified 1008 parity, and an actual 1008 capture receipt exists for the 1007 binder.

## Not done / handoff

- The two translated z+128 training readiness calls (seeds 7/19, `runs/ach-1007/warmstart_readiness.py`) were NOT run: the permission system denied creating its authorization and launching it, so I left it for the next stage. It still needs an authorization (task `ACH-1007 warmstart2 readiness`) and writes into runs/ach-1007. ACH-1007 binding also requires that warmstart receipt.
- No headless-browser playback of the new captures (data review only; frames are identical to the already-played ACH-1010 captures). No training. These are familiar and authored regression cases, not heldout evidence.
