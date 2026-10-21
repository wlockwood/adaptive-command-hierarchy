# ACH-930 CurrentScreen first native pair

Status: **first pair completed; CurrentScreen fails retained-goal and all-six-firing gates. No broader cases executed.**

| C1 ringed43 v3 separated | All control | CurrentScreen |
| --- | ---: | ---: |
| Raid success / actor completion | yes /yes | **no /no** |
| First objective success | 1508 | absent |
| Episode end | 1513 | 1980 |
| Friendly losses, including scout | 3 | 1 |
| Original six main units launching | 6 /6 | **0 /6** |
| Blitz zero-displacement/no-launch ticks305..765 | 461 | 119 |
| Pre930 all-friendly minimum pair gap | 42.990 | 81.329 |
| Pre930 pair exposure frames<=75 | multiple pairs | zero |
| Native rejects / completion disagreements | 0 /0 | 0 /0 |

All control matches ACH-905 **summary, every native state hash and objective clock** exactly. The candidate has fewer casualties and shorter measured idle time but does not accomplish the Raid: target damage fraction is only0.008280409, matching the early scout chip. All six main launch counts arezero; the scout alone launches3. Control main counts are50/63/5/17/65/5 (Pawn7296, Blitz7297, Rocketeer7298, Centurion7299, Pawn7300, Shell7301). This is failed mission participation, not a qualified efficiency gain.

First plan/derived-mask difference occurs155, after the scout dies and current contacts are absent: All retains Screen; CurrentScreen selects Pincer/Staging, with reconstructed free mask`[true,false,true,true]`. Candidate then selects Regroup/Assemble216, Pincer276, Regroup336, and repeats roughly60-tick alternation through1776. Pincer reaches Commit only1836, then Direct/Commit1902. The observed sequence repeatedly replaces staging before its240-tick timeout; the mode removes Screen but does not force a productive remaining plan.

First changed native action is165: candidate issues six replacement Moves for main units while control emits one Move for Centurion7299. The first native state difference is166. Candidate issues289 Moves andzero Cancels versus control261 Moves/nine Cancels; actual movement replaces much of the idle wait, but it never results in main-unit firing. First **native actor-frame** current-contact difference is928: control sees the factory, candidate has no current contacts. At control's Direct/Commit report756, captured actor-frame contacts are also empty. Do not infer a newly sensed threat from that plan switch or treat reconstructed masks as logged inference.

The six common-window idle counts (same unit order as above) are321/461/46/136/361/14 for All and61/119/71/107/61/105 for CurrentScreen. Every count excludes launch frames; both have zero main launches in this window. Candidate pre930 global minimum is81.329 for Centurion7299/Pawn7300 at666; named Blitz/Shell minimum276.340 at921. Better spacing is reported across all pairs rather than used to excuse failed goals.

Root-authorized frozen runner SHA256 `608aa3600c6ea1464cdf289e342003e3b88ae168a5e5ceebfa7bfc3cf069fcc3` executed exactly two full episodes with explicit return codes0. Root supplied144-file post-build archive identity `d83dcd19b2f65a94f27bfc9d2902c1ecf98ae8f129caba8166b467b0426500cc`; source review remains separate. Runner and all frozen input hashes passed closure. Both full replays/actions/decisions are preserved; `analysis.json` contains per-unit idle/launch data, plan/report mask reconstructions and every-frame legal contacts; `completion-receipt.json` binds final artifacts and gates. No source/build/observer mutation or broader execution occurred.

## Preparation record

`runs/ach-930/pilot.py` prepares exactly C1 ringed-nest seed43, qualified v3 separated transit, nominal prediction, Stable stations, Assigned formation, All versus CurrentScreen Raid plan mask. Only `bots[0].raid_plan_mask` differs between paired scenario JSONs. Opposition, goals, unit stats, deadlines, initial model and other fields remain identical to the original ACH-882/ACH-905 scenario. Catalog/map/C1 byte copies are frozen locally and SHA-bound in `preparation-receipt.json`. No TurnChecked mode, broader cohort or training is included.

Execution requires explicit root runner/hash, freezes and verifies that executable, permits at most two full-capture workers, enforces >=1GiB free space, preserves existing output directories, and checks all input/binary hashes afterward. No candidate binary has been executed.

Fixed first-case gates: All must match ACH-905 summary, every native state hash and first objective clock; candidate retains objective success with no additional friendly loss (<=3), first objective success<=1508 and actual shorter idle wait. All six original main units must launch. Common pre930 global/named pair minima and every <=75 exposure window are reported independently; there is no assumption that a mask-only change yields a physical line or universal spacing.

The read-only analyzer records native launches, observed displacement, zero-displacement/no-launch intervals, the common305..765 window for every unit, first state/plan/stage/current-contact divergence and positioning phase/focus. Existing baseline-only analysis verified the known Blitz7297 interval: **461 zero-displacement/no-launch ticks** over305..765 inclusive, zero launches, and retained objective first-success1508. Current contacts are absent at156 as expected from prior evidence. This uses existing ACH-905 replay data and launches no runner.

The unchanged full-capture baseline has no neural policy trace. To preserve the only-mode input difference and exact All control, the analyzer labels selection masks as **reconstructed**, using the public mask rule, previous plan/start context, lifecycle and actual current-contact visibility at planner updates. They are not presented as logged neural traces. Native plan events, actor contact snapshots, commands and shot counters remain the direct evidence. CurrentScreen must preserve current LOS/Radar/Sonar including unknown/current-factory contacts and sixty-tick dwell/protection; source review remains separately owned.

Python syntax/preparation, semantic input parity and baseline analysis checks passed. `readiness.json` binds both scripts and the preparation receipt. Candidate efficacy and first-case gates remain unverified until the explicit binary handshake and two runs. No source, build, product, prior evidence or observer file was changed.
