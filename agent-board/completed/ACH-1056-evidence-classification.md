# ACH-1056 evidence classification: high-ground-raid-a seed 751, learned initializer

Author: Claude, 2026-10-30. Read-only. No Cargo, native call, training, source edit, git commit or write under `runs/`. The original 86-cell attempt, revision 2, both excluded mirrors and every retired artifact are unchanged. For reading only I extracted a handful of small files from the verified archive into my scratchpad (not under `runs/`); they are not used as run inputs. Labels: **retained** (read from a retained artifact), **source** (read from current code), **derived** (computed from retained artifacts), **unknown** (no retained record).

## 1. Outcome

1. The original frozen inputs and the compact row identities are located and hash-checked (section 2). They are not on disk under `runs/ach-1055` any more: `runs/archive-results-2026-10-26` archived and removed them. `ach-1055.7z` is verified (327 files, deleted_files 327, `retained: []`).
2. **The death-tick evidence for the learned run does not exist in any retained artifact**, so the case cannot be classified into legitimate unwitnessed kill versus witnessed-but-undelivered evidence. Nothing retained records unit positions, shooters, the target's visibility or the evidence queue at tick 4276 for the learned policy. I did not recreate it.
3. What the retained evidence does settle, by elimination (section 4): **delayed reporting is excluded, an objective/actor accounting error is not indicated, a late kill is excluded.** Two explanations remain and cannot be told apart from compact data: (a) a legitimate unwitnessed kill (the structurally expected outcome on this map, derived in ACH-1056's report), or (b) a witnessed kill whose event never reached the actor (an evidence-channel defect). Nothing retained supports (b); nothing retained excludes it.
4. Recommendation and decision for the user: section 6 (one exact bounded native capture, or explicit retirement). Neither is performed here.

## 2. Frozen input and compact-row identities

All paths are inside `runs/archive-results-2026-10-26/archives/ach-1055.7z` (SHA256 `224c6640c1dfee8013c2e55dc3493b7ee9394c7390b7d9f9a50a91d620580dae`, manifest `ach-1055.manifest.json`, verification `ach-1055.verification.json`). Original path prefix was `runs/ach-1055/`.

| Item | Archived path | Bytes | SHA256 |
| --- | --- | --- | --- |
| Compact row (row index 30, `source` ends `...train\high-ground-raid-a.json`, seed 751, side 0, mission `raid`, losses 14, violations `actor_referee_disagreements` + `actor_not_completed`, `first_success_tick` 4276, `timing_ticks` 4276, `episode_ticks` 4500, `raw_score` 1023.5625) | `campaign/runs/seed127/safe-tempo-reference.json` | 40324 | `4deaadbac84f2082fd986da4438cd8410b991a632a2671828f381361b7ac5b0d` (equals `reference_sha256` in `safe-tempo-progress.json` and `safe-tempo-safe-evidence.json`) |
| Same row, second optimizer seed | `campaign/runs/seed131/safe-tempo-reference.json` | 40324 | `0f0f7d9e7f88014841f9c72d36b015a6583e1f66a6bc9d1b0944c8a71c4be368` (row 30 is byte-identical to seed127's; the files differ elsewhere) |
| Bundle fingerprint (86-cell original) | in the reference file | | `3d48d4f676930144f63aaa8184b473f45ce6321e7318e01ad2e0d262b20a392b` |
| Frozen scenario (training partition) | `inputs/scenarios/bar-terrain-battles/train/high-ground-raid-a.json` | 9177 | `71536eae114bf86b610ffe290ccdeb1509eeca92a22301247958fcfedc37ece9` |
| Revision-2 relocated copy of the same scenario (paths only) | `revision2/inputs/scenarios/.../train/high-ground-raid-a.json` | 9199 | `047e7790842b35ab093fe019d54fca346dddaaf86971c352f62df94ab9a90232` |
| Catalog (`train_catalog`) | `inputs/resources/14664bd25044f2df2f2fe51dc7efa8b3a931f4cf6da91cd599a2fa42f800b2cf.json` | 59693 | same as file name |
| Map (`train_map`) | `inputs/resources/9e4e55a5bbd8470df24dc22e17f401ab371b718b39c6b7a6d3ddc2a3d15ec84e.json` | 438992 | same as file name |
| Learned initializer (`model_sha256` in the safe-evidence file) | `inputs/models/initial-policy.json` | 8346 | `b4ff6234dec86e0e744e99b73650a67864cd31ebc6cd15f6d47945c90a0e3b09` |
| Frozen trainer | `inputs/trainer/ach-train.exe` | 5467648 | `f516ccb27238e9c37b7f8d745b9487fa60c91d1f867b581f11cfca1c881f2108` |
| Build identity | `campaign/runs/seed127/safe-tempo-progress.json` | | `ach 818fe55f95b45b46`, `minibar c66ab00f98ca2d39` (fnv1a64-path-and-content-v1, stage cargo-build) |
| Retirement receipt | `launch-audit.json` | 1264 | `3aa041f700e60a6e1e851b18449bf3e56ee41c3a9ba8b216b3921b065a92b11e` |
| Excluded development mirror (diagnostic only) | `inputs/scenarios/.../development/high-ground-raid-b.json` | 9178 | `04dbbce74b3657873f81497d811466d9a6ba8c3e96600c23152e6268e3d9c64c` |

Scenario facts (**retained**): map 6144 x 3072, seed 751, `max_ticks` 4530; side 0 raid bot, `combat_execution coordinated`, `platoon_policy coordinated`, deadline 4500, expires 4530, `destruction_evidence: witnessed`, `station_recovery supported`; side 1 defends. Side 0: 20 mobile (4 each armwar, armrock, armart, armpw, armflash) plus one armrad; side 1: the same 20 mobile units on the slope and plateau (x 3616 to 4384), the target `armlab` named `protected-asset` at (4700, 1536), and an armrad at (4500, 600). Sensors `sight 0, radar 0, error 8` for both sides (no override).

Other retained evidence about the case:

- Row 77 (development mirror `high-ground-raid-b`, seed 757) never succeeds (`requested_goal_failed`, `actor_not_completed`, `missing_or_invalid_first_success_clock`, 16 losses). It is not evidence for or against a witnessed kill.
- Baseline (heuristic, not learned) full capture of the same case: `ach-1053.7z` -> `revision2/native/high-ground-raid-a-full/{replay.json 79,931,654 B sha256 ad01f7b8...a24e, summary.json, manifest.json sha256 cad9c95e...c5e9e}` (archive `ach-1053.7z` SHA256 `dc29e94d7f272374bda8f1fd16b3455b7faaafea0f2ecb8794cab63bea6c561d`). The target takes zero damage, so it contains no death tick; it validates the visibility rule only.
- The same episode appears in two independent optimizer seeds with a byte-identical row, so the compact row is at least reproducible by the frozen trainer. That supports, but does not prove, that one deterministic replay would reproduce it.

## 3. What the compact row can and cannot say

Retained fields: seed, side, mission, `losses`, `violations`, `first_success_tick`, `timing_ticks`, `episode_ticks`, `raw_score`. There are no positions, health, shots, contact lists, evidence-queue contents, or actor mission status in the row. `safe-tempo-checkpoint.json`, `history.jsonl` and `progress.json` contain optimizer state and bundle input hashes (the scenario appears only as a `bundle_inputs` path/hash), not per-case episode traces. I searched them for the case name: the only hits are those input records.

## 4. Classification by elimination (retained row + current source)

| Candidate explanation | Verdict | Basis |
| --- | --- | --- |
| Late kill / success outside the actor's window | **Excluded** | Mission window is 0 to 4500 (expires 4530); 4276 is inside it (**retained** scenario). |
| Delayed reporting of a real witnessed event | **Excluded as an explanation of `actor_not_completed`** | **Source**: the actor accepts a `WitnessedDestruction` by its own `event.tick` against the order window (`crates/ach-core/src/brains/platoon.rs`, `evidence_progress`, the `in_window` predicate), not by arrival time. `EvidenceBook::ingest` (`crates/ach-core/src/evidence.rs`) keeps any event with `event.tick <= snapshot.tick` regardless of how late it arrives, is idempotent, and never expires within the 256-entry cap. The episode ran 224 ticks past the kill. A merely delayed event would have completed the mission before tick 4500. Only an event that was **never queued or never ingested** would leave `actor_not_completed`. |
| Objective/actor accounting error | **Not indicated** | **Source**: the two violation flags are produced exactly by `success != actor_completed` (`crates/ach-train/src/safe_tempo.rs` `case_violations`; referee success from `objective_met` over the authoritative world in `crates/ach-minibar/src/runner.rs`). A referee success without a witness yields both flags by construction, so the row is the expected output of an unwitnessed kill, and also of a dropped event. It carries no evidence of a counting mistake, and no retained record contradicts the referee clock. |
| Legitimate unwitnessed kill (including missing legal wreck evidence) | **Plausible, structurally favored, unconfirmed** | **Derived** (ACH-1056 report, validated against 1,497 of 1,501 baseline frames with zero engine-visible frames missed by the rule): every position from which any own unit type could see the armlab at ground 160 is on the plateau top 364 to 430 units from it; artillery (range 710, sight 364) and Rocketeers (475, 380) can kill from outside their own sight. Separately (**source**) the ACH adapter drops all Feature entities, so the globally disclosed `armlab_dead` wreck never reaches the actor. Where the unit stood at 4276 is **unknown**. |
| Witnessed kill whose event was not queued or not delivered (evidence-channel defect) | **Not indicated, not excluded** | **Source**: the pre-removal LOS capture and a 1,024-entry world queue make a drop unlikely; no test or record shows one. Settling it needs the death-tick positions. |

Net: the question "legitimate unwitnessed kill, missing legal explosion/wreck evidence, delayed reporting, or incorrect accounting" narrows to the first two (they are the same observable on the actor side) versus an unobserved defect. It cannot be narrowed further from retained data. Retiring the diagnosis would leave exactly that disclosed ambiguity.

## 5. Exact bounded native contract (if the user authorizes capture)

Name: `ACH-1056-C1`. Not authorized by this document; not started.

- **Call count: 1** native `ach-runner` episode, full evidence, no retries, no extra arms, no seed or scenario variants.
- **Objective:** produce the death-tick evidence for the single learned-policy episode whose compact row is row 30 above, then run the classification of section 5.2. It is not a training run, not a new search arm, and does not change any case set or promotion state.
- **Frozen inputs (hash-verified before the call, from the verified archive, not edited):** scenario `inputs/scenarios/bar-terrain-battles/train/high-ground-raid-a.json` (`71536eae...ece9`) with its catalog `14664bd25044f2df2f2fe51dc7efa8b3a931f4cf6da91cd599a2fa42f800b2cf` and map `9e4e55a5bbd8470df24dc22e17f401ab371b718b39c6b7a6d3ddc2a3d15ec84e`, model `inputs/models/initial-policy.json` (`b4ff6234...3b09`). The scenario embeds absolute `D:\code\BAR\adaptive-command-hierarchy\runs\ach-1055\inputs\resources\...` paths, so the files must exist at those original paths. Restore only `ach-1055/inputs/{scenarios/bar-terrain-battles/train,resources,models}` with the documented command (`NanaZipC.exe x ...ach-1055.7z -oruns -aos`, restricted to those members). That is a restoration from a verified archive, not a re-run; root owns the restoration and the call.
- **Command shape** (the runner's documented interface in `crates/ach-runner/src/main.rs`): `ach-runner --scenario <restored train/high-ground-raid-a.json> --seed 751 --platoon-model <restored initial-policy.json> --learner-side 0 --evidence full --out <new, unused directory, e.g. runs/ach-1056/c1-learned-hg-a-seed751-full>`. Root must confirm these flags reproduce the trainer's episode (platoon policy, combat execution and evidence mode from the scenario's own bot block); the gate below enforces it.
- **Runner:** root's current frozen release `ach-runner` with its source and build hashes recorded. The original build (`ach 818fe55f95b45b46`, `minibar c66ab00f98ca2d39`) was not reconstructed here and the working tree has modified files since, so equivalence is established by the gate, not assumed.
- **Equivalence gate (mandatory, evaluated before any classification):** the capture's referee summary must show `first_success_tick` 4276, 14 own losses, episode 4500 ticks, and the actor must report not completed. If any of these differs, the capture is a **different episode**: record it as such, do not retry, do not tune, and record the case as unclassifiable (equivalent to retirement). If it reproduces, proceed.
- **Disk and time:** the heuristic baseline capture of this case is about 135 MB (replay.json 80 MB, replay.html 40 MB, decisions 15 MB, actions 0.3 MB, referee 0.2 MB). Budget 300 MB free on the output drive. Compact calls cost about 1 s and full captures about 6 s in earlier runs.
- **Preserve:** no overwrite of any existing path; the original attempt, revision 2, row 30, row 77, the two mirrors and `launch-audit.json` stay as they are. Both mirrors remain excluded from search regardless of the outcome.

### 5.2 Classification procedure on the capture (offline, no further native call)

Use the validated visibility rule in `agent-board/ACH-1056-witness-geometry.py` (its `ROOT` path points at the original `runs/ach-1055/inputs`, so restore first or pass paths) and the replay frames.

1. `t_d` = first frame at which the target's health is 0 and the first tick of the `armlab_dead` neutral feature. Check `t_d == 4276` (accounting check; a mismatch is the "incorrect accounting" class).
2. At `t_d - 1` (the pre-step snapshot the engine uses), list every active own unit's distance to the target, ground height, sight and whether the rule gives line of sight, with the margin to the sight boundary. Allow a 3.2-unit ambiguity band (the largest rule/engine disagreement seen in the 1,497-frame validation).
3. List the shooters whose `shots_fired` rose in the preceding 30 ticks and their ranges to the target.
4. Read the actor's contact for the target in the last 30 ticks, and whether the actor mission transitioned to Completed/ObjectiveMet and when.
5. Decide:
   - **Legitimate unwitnessed kill** (annotate: legal wreck evidence is not forwarded by the adapter): no own unit has line of sight outside the ambiguity band at `t_d - 1`, the actor never held a `line_of_sight` contact on the target in the last 30 ticks, and the actor never completed.
   - **Witnessed but not reported (evidence-channel defect):** some own unit has line of sight with margin greater than 3.2, yet the actor never completed.
   - **Delayed reporting:** the actor completed, but later than one execution cadence (15 ticks) after `t_d` (the equivalence gate would already have failed, since the compact row says not completed; recorded only for completeness).
   - **Accounting error:** referee success tick differs from `t_d`, or the replay target is not dead at the claimed success tick.
   - **Boundary-ambiguous:** the only qualifying observers lie inside the ambiguity band; report as unresolved, do not round.
6. Report the result in a new file; change no frozen artifact.

## 6. Decision for the user

Choose one:

- **A. Authorize `ACH-1056-C1`** (one call, about 6 s plus about 135 MB, restoring the three small input folders from the verified archive). Outcome: classification, or an explicit "episode not reproduced, retire" if the gate fails. It informs only whether a declared spotter/positioning arm or a wreck-based evidence mode is worth specifying; it changes no training scope.
- **B. Retire the diagnosis now.** Record: the family is structurally expected to give unwitnessed kills (derived and validated), the learned-run death tick was never observed, delayed reporting and accounting error are excluded or not indicated, both mirrors stay excluded from search, and any future high-ground work must be a new declared arm with its own evidence mode. This loses nothing already recorded and costs no native call.

My recommendation: A is the lower-regret choice because the call is tiny and gated by exact reproduction, but B is a legitimate disposition because the training scope already excludes both mirrors and the result would not alter the current campaign. The choice is the user's.

## 7. Status

Located: all original frozen input and compact-row identities (archived, hash-verified). Not recreated: the learned run's death-tick evidence. Classified from existing data: delayed reporting excluded, accounting error not indicated, late kill excluded; unwitnessed kill versus dropped event remains open. Native and retirement decisions are listed in section 6.
