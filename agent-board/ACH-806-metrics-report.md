# ACH-806/807 firing metrics

Metrics were generated from the three native firing traces and sampled actor views. Each replay reports 2,160 verified native ticks; firing traces cover ticks 1–2,160. The ACH-806 control's referee state-hash sequence is byte-for-byte equal to the original `movement-final-raid` sequence at all 2,160 ticks.

A shot is an increment in the native mount counter, attributed to the firing state's selected target ID. These are launched shots, not per-unit impact or damage credit. “First C/A” is first combat-target shot / first shot at any target. Main-force rows exclude the detached Tick (ID suffix 7308).

| Main unit | ACH-806 control first C/A; combat/factory shots | ACH-806 final raid first C/A; combat/factory shots | ACH-807 contested first C/A; combat/factory shots |
|---|---:|---:|---:|
| Blitz (7296) | — / 639; 0 / 95 | 303 / 303; 34 / 0 | 598 / 598; 22 / 0 |
| Northern Pawn (7297) | — / —; 0 / 0 | 266 / 266; 8 / 0 | 607 / 607; 34 / 0 |
| Rocketeer (7298) | 343 / 343; 5 / 0 | 322 / 322; 3 / 0 | 898 / 898; 6 / 4 |
| Centurion (7299) | 421 / 421; 19 / 0 | 381 / 381; 26 / 41 | 952 / 952; 37 / 3 |
| Southern Pawn (7300) | — / 684; 0 / 81 | 291 / 291; 54 / 0 | 649 / 649; 29 / 0 |
| Shellshocker (7301) | 242 / 242; 4 / 1 | 245 / 245; 3 / 3 | 916 / 916; 4 / 2 |

The final raid gets all six main-force units firing on combat by tick 381. Its peak 60-tick window contains five distinct combat shooters (ticks 322–381); the window counts unique shooters across time and does not mean they fired on the same tick. The control peaks at three (1062–1121), and the contested raid peaks at three (598–649). The final raid's Centurion's 41 factory shots occur much later (ticks 1262–1662), after its last recorded combat shot at tick 620.

Legal range opportunities use every other tick's actor snapshot (1,081 sampled frames, ticks 0–2160). A frame counts when a living main-force unit is within its own range of an identified, current combat contact's disclosed position; remembered contacts and the factory are excluded. Values are in-range frames / active frames.

| Main unit | Control | Final raid | Contested |
|---|---:|---:|---:|
| Blitz | 0 / 1081 | 52 / 203 | 39 / 335 |
| Northern Pawn | 3 / 143 | 11 / 144 | 59 / 360 |
| Rocketeer | 201 / 1081 | 149 / 1081 | 394 / 1081 |
| Centurion | 92 / 1081 | 120 / 1081 | 191 / 731 |
| Southern Pawn | 0 / 1081 | 81 / 226 | 54 / 372 |
| Shellshocker | 280 / 1081 | 226 / 1081 | 414 / 1081 |

Peak concurrent main-force units in legal firing range were 3 at tick 420 in control, 5 at tick 380 in the final raid, and 3 at tick 636 in the contested raid. These are opportunities in sampled frames, not evidence that a weapon fired.

| Run | Blue raid outcome | Red defense outcome |
|---|---|---|
| ACH-806 control | Factory destroyed; 1 loss, 6 survivors. Actor completion remains `evidence_unavailable`. | Factory lost; 5 losses, 0 survivors. |
| ACH-806 final raid | Factory destroyed; 4 losses, 3 survivors. Actor completion remains `evidence_unavailable`. | Factory lost; 5 losses, 0 survivors. |
| ACH-807 contested raid | Raid failed; 5 losses, 2 survivors; factory retained 45.6387% health (54.3613% damage). | Defense succeeded; 3 losses, 2 survivors. |

The final raid fixes the original participation failure against the legacy defender, while costing three more blue units than the historical control. Against the contested defender the blue force loses five units and fails to destroy the factory; coordinated participation alone does not establish success against that opponent. The northern Pawn's control trace ends after removal at tick 285 without a captured shot. More generally, removed units have no later firing-state rows, so a same-tick final shot at removal can be absent from these counts.
