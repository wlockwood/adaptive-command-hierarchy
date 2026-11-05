# ACH-1026: low-sight Raid failure diagnosis

Status: DONE, diagnosis only. Exactly two full native calls captured the unchanged `raid-rockets-low-sight-oblique` training scenario, seed 307: initial v2 policy and the completed adaptive-131 checkpoint's `safe_model` (best generation 12). That checkpoint field is a bootstrap candidate, not a certified safe policy. No product source, scenario, statistics, goals or seeds changed; no build or training was performed here.

**The failure contains a concrete execution/observation mismatch.** The three surviving rockets can fire to 475 but see only 380. Whenever the executor assigns factory-surround stations, every station is exactly 389.5 from the factory (`0.82 × 475`), outside all three units' sight. After the scout and two Pawns die, the target repeatedly becomes a ghost. Native automatic acquisition correctly refuses ghost/remembered targets. The executor does not reserve a witness inside sight. This is a bounded fix candidate; these two failed captures do not prove the force is incapable of winning, nor prove that correcting witness geometry alone wins.

## Native results and provenance

The evidence paths retain `ach-1024` because that ID collision was discovered after capture. Only the following subpaths belong to this diagnosis; unrelated older ACH-1024 results were preserved and not opened:

- [Baseline full capture](../../runs/ach-1024/baseline/replay.html), [candidate full capture](../../runs/ach-1024/candidate/replay.html).
- [Frozen models/checkpoint/runtime](../../runs/ach-1024/frozen), [capture plan with complete SHA256 and f32 identities](../../runs/ach-1024/capture-plan.json).
- [Baseline verified receipt](../../runs/ach-1024/baseline-verified.json), [candidate verified receipt](../../runs/ach-1024/candidate-verified.json).
- [New diagnosis evidence](../../runs/ach-1026/hard-raid-diagnosis/capture-results.json), [baseline audit](../../runs/ach-1026/hard-raid-diagnosis/baseline-audit.json), [candidate audit](../../runs/ach-1026/hard-raid-diagnosis/candidate-audit.json).

| Result, side 0 | Initial v2 | Adaptive-131 candidate |
|---|---:|---:|
| Actual native process exit | 0 | 0 |
| Final tick / first-success tick | 1980 / absent | 1980 / absent |
| Goal / actor completion | failed / failed | failed / failed |
| Actor reason | `evidence_unavailable` | `evidence_unavailable` |
| Losses; surviving rockets | 3; all 3 | 3; all 3 |
| Factory HP remaining | 2680.18 / 2900 | 2169.53 / 2900 |
| Enemy artillery HP remaining | 70.08 / 620 | 247.90 / 620 |
| Rocket launch events | 33 | 28 |
| Rejections / completion disagreements | 0 / 0 | 0 / 0 |
| Final state hash, decimal | 10175344403776684683 | 5013611829458146743 |

Runner SHA256 is `6ccb703e0b723f010b145dd28fdc88a2becd7437f4996f8117273b8ff438bad6`. Both full manifests reproduce the frozen runtime's compiled ACH identity `4614553565b96051` (148 files) and MiniBAR identity `c66ab00f98ca2d39` (61 files). Both disclose `ach-platoon-features-v2`, 64 inputs, hidden width 8; model schema metadata and every parameter's f32 bytes match the supplied frozen model.

| Frozen object | SHA256 |
|---|---|
| Initial v2 model | `12d7b790279413bc4756541afd322d0d0c91a28d54cc710c1aaff665d90ce02b` |
| Initial parameter f32 bytes | `fc797a8d19c848585dc490ae12f4b1b10d2f941dc220d402c9c38c4b7b0a1cb5` |
| Candidate model | `c1068e1ea9727e6b027b87d388f89ae94dabdc3ebbab55091dd5e72a3e083dc0` |
| Candidate parameter f32 bytes | `23dafacc7b077ba7a207a3eed3953c07212f262f98401029e6a88682d236f9c7` |
| Frozen adaptive-131 checkpoint | `590a37b671142bebdd0791f800143b0cf0b3231253e04300796925ba82798d8f` |

Baseline summary matches the existing compact baseline exactly after f32 round-trip normalization; final state hash matches exactly. Full JSON writes shortest native f32 decimals while compact metrics widens those f32 values before JSON serialization. Candidate losses, goal failure and episode tick match its frozen checkpoint `safe_rows` entry. Full capture records every tick, 0–1980, with stride 1.

## What happens

The scout initially supplies legal factory sight. It dies at tick 182 in baseline and 227 in candidate. Both Pawns then die: baseline 631/723, candidate 638/710. All three rockets survive the deadline. Their first shots occur much later, at 575–691 in baseline and 602–738 in candidate. The platoon already reports Engaged at tick 30, while main-force approach and the scout's forward contacts are still unfolding.

| Own unit, ID suffix | Shots initial / candidate | Death tick initial / candidate | Movement distance initial / candidate | Minimum distance to any enemy initial / candidate |
|---|---:|---|---:|---:|
| Rocketeer 7296 | 11 / 9 | survives / survives | 2415 / 2273 | 305 / 293 |
| Rocketeer 7297 | 10 / 9 | survives / survives | 2320 / 2143 | 191 / 317 |
| Rocketeer 7298 | 12 / 10 | survives / survives | 2456 / 2037 | 294 / 356 |
| Pawn 7299 | 23 / 12 | 723 / 710 | 1934 / 1799 | 76 / 102 |
| Pawn 7300 | 9 / 2 | 631 / 638 | 1722 / 1779 | 109 / 154 |
| Flea 7306 | 6 / 2 | 182 / 227 | 614 / 708 | 52 / 123 |

Shot counts are cumulative native launch telemetry observed while each unit is present; a launch on a unit's removal tick would not be visible. Distance is sampled center-to-center movement over every recorded tick, not a pathfinding estimate. All ID prefixes are `429496`.

Factory LOS lasts 394/1981 ticks in baseline and 632/1981 in candidate. It is ghost-only during baseline 723–1737 (1015 consecutive ticks) and candidate 710–1454 (745). Candidate then repeatedly reacquires and loses sight: LOS 1455–1476, 1527–1552, 1600–1632, 1677–1703 and 1752–1779. The corresponding ghost intervals and every per-unit geometric witness interval are recorded in the audits. These are actual legal contact states, not an assumption that weapon range provides sight.

Every baseline factory HP decrease occurs at ticks 89–181, before any rocket fires; that damage comes from the scout. The factory takes no further baseline damage. Candidate HP changes after the early scout phase occur only at ticks 1456, 1932 and 1936. At deadline the factory is currently visible in both captures, but remains alive: this is not a completed destruction that the actor failed to acknowledge.

The enemy guard dies at 1211/1258, Pawn at 812/805, and Flash at 1915/1815. The Flash records zero launches in both runs. Artillery records 8/6 launches and survives, but does not eliminate the rockets. Its longer 710 range creates pressure; it does not establish force impossibility.

## Why progress is slow

The frozen [compiled source excerpts](../../runs/ach-1026/hard-raid-diagnosis/compiled-source-evidence.json) bind this explanation to the actual runner's source archive, not the changing worktree:

1. `combat_positioning.rs:174–214` prefers eligible current combat contacts over the named asset. Baseline focus reports comprise 27 artillery, 26 guard, 19 Flash, 2 Pawn and only 2 factory events; candidate has 22 artillery, 29 guard, 21 Flash, 4 Pawn and 5 factory events. Thus most surrounding effort and rocket fire services combat contacts.
2. `combat_positioning.rs:462–477` sets rocket surrounding reach to `0.82 × range`. All seven reported factory-focus station sets across both runs measure exactly 389.5 radius; rocket sight is 380. None of those intended stationary configurations preserves its own witness. Advancing formation movement can reacquire LOS, then surrounding movement again heads outside sight.
3. MiniBAR `world.rs:4324–4382` automatically chooses the nearest **current** eligible contact in range and excludes ghost/remembered contacts. Side 0 issued only native move/cancel actions: 221/9 in baseline, 208/9 in candidate. There were no explicit attack or fire-priority orders. The positioner's reported focus therefore is not proof of an individual weapon's selected target.

[Nearest-current-contact reconstruction](../../runs/ach-1026/hard-raid-diagnosis/baseline-inferred-native-targets.json), explicitly an inference rather than recorded selected-target telemetry, identifies combat units for 32 of 33 baseline rocket launches. The only inferred factory launch is at tick 1976. At about 399 distance and projectile speed 190, nominal flight is roughly 63 ticks, beyond the 1980 deadline. Candidate has two inferred factory launches at 1869/1876; the [candidate reconstruction](../../runs/ach-1026/hard-raid-diagnosis/candidate-inferred-native-targets.json) preserves every launch comparison. At final tick the nearest-current-in-range inference is factory for all three baseline rockets; candidate has two factory and one artillery.

The rockets are not uniformly inactive: many consecutive launches are 115 ticks apart, close to their 3.8-second reload at 30 ticks/s. There are nevertheless meaningful longer idle windows. Baseline rocket 7297 sees a current enemy inside its 475 range throughout ticks 1640–1706 (67 ticks), with previous launch 1432 and next 1746. Candidate 7297 has the same geometric/current-contact opportunity throughout 1516–1570 (55 ticks), with previous launch 1375 and next 1687. Both windows begin after more than a reload since the prior shot. This verifies an opportunity gap; the replay does not disclose per-mount obstruction, aiming or launch rejection reasons, so it cannot conclusively assign those gaps to a specific native fire gate.

All 132 positioning reports per run have **zero blocked units**. Mean reported squad quality is only 0.101/0.126, and execution-drift appears in 352/342 of 396 squad reports. The evidence supports prolonged movement, contact chasing and witness loss; it does not support a station-allocation failure marked `blocked_units` or an inference that everything in nominal range must fire.

## Bounded next step and limits

The concrete executor experiment is to reserve one authorized witness inside the named asset's actual LOS envelope, with a margin, while allocating the remaining firing stations. Reuse the existing sight/known-target data and normal observation rules. A separate explicit mission-target allocation experiment could then test the combat-contact priority cost. These should be isolated changes with matched frozen-case replays and unchanged loss/goals; neither result has been measured here. More mutations of four plan logits cannot by themselves express a per-unit witness station constraint shared by Direct and Pincer.

Chrome played both offline replays from 0 to 1980 through the actual inspector with no browser errors; [receipt](../../runs/ach-1026/hard-raid-diagnosis/browser-receipt.json) and [filmstrip](../../runs/ach-1026/hard-raid-diagnosis/screenshots/filmstrip.png) are retained. The browser was intentionally terminated afterward. No third native call occurred. The driver first stopped on JSON float formatting and then on its storage-size assertion; both existing native captures were verified without reruns. Native captures plus frozen snapshots occupy **104,908,883 bytes**, approximately 100.05 MiB, exceeding the requested 100 MiB ceiling by 51,283 bytes. They were preserved intact rather than deleting evidence after capture.

E3 had no execution or outcome read. Startup verified frozen file digests, including raw E3 input bytes; no E3 scenario was parsed for this diagnosis or used to choose a change. No older R3 or historical assessment outcomes were opened. This report diagnoses one training scenario and seed; it does not establish the cause of the other hard families or a successful replacement controller.

## Tracking summary (2026-10-24)

Status: DIAGNOSIS COMPLETE. Owner: Codex curriculum helper.

[Hard Raid diagnosis](ACH-1026-hard-raid-diagnosis.md); exactly two full low-sight captures; no E3/source edits.
