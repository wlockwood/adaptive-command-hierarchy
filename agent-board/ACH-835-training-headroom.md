# ACH-835: training Raid headroom and scratch curriculum

Status: bounded probe complete. Authored three **new training fixtures under `runs/ach-835/scenarios` only** and ran exactly 30 ordinary episodes, at most two concurrently. No product source, original fixture, unit statistic, model, ongoing campaign, promotion, assessment or transfer input changed. These are a proposed curriculum extension, not improved results on the original hard fixtures.

## What the existing evidence establishes

The final-runtime matrix `runs/ach-834/final/matrix.json` has zero Raid wins in eight `raid-open-road` rows and eight `raid-crossfire` rows: Direct and old selected model, seeds 7/19, Coordinated and Synchronized execution. Target damage ranges are .08651–.50300 for open road and .01755–.10781 for crossfire. Conversely all eight development `raid-ringed-nest` rows win. This establishes absent **demonstrated scripted/model training Raid competence in those controls**, not mathematical impossibility of the original training goals.

The ongoing `formation-arrival-ppo-2026-10-20` run was only read. A small history snapshot through iteration 284 is preserved as `runs/ach-835/source-training-history-snapshot.jsonl`. Its sampled training scores range 678.44288–680.36304 over 12 episodes per iteration. With `score_outcome` bounded between -3 and 1040, seven goal successes cannot average above 623.333, and nine cannot average below 747. Therefore these aggregate scores imply **exactly eight of twelve retained-goal successes in each observed batch**. The logger does not retain per-family sampled outcomes, so it cannot prove that all four Raid encounters failed in every sampled batch. The interpretation “four successful Defend + four successful Withdraw + four failing Raid” is consistent with the controls and aggregate results, and remains a hypothesis rather than a reconstructed trace.

The checkpoint's stored baselines are development-only. Direct, Coordinated and Pincer each succeed in all six development encounters; Screen and Regroup each in four. The initial selected model also has all-six development success, whereas the current policy's latest history windows repeatedly have four of six. These cannot establish training Raid coverage. Terminal gamma=lambda=1 removes short GAE credit but does not create successful training trajectories or eliminate feature sharing/interference between failing training Raid states and winnable development Raid states.

## New fixtures and exact provenance

Scratch root: `runs/ach-835`. The probe uses a byte-identical copy of the **current frozen final runtime**, SHA-256 `e92a403a23ca48a5c025634fe9d7b148a31d2e1e47c0183a7592fbb2c0ed326f`, and byte-identical old selected policy SHA-256 `c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`. This model is the campaign's initial policy, not the live campaign's current actor. The probe does not snapshot or evaluate that current actor.

`manifest.json` records all copied runner/model/input hashes, source fixture hashes, retained source-spawn indices and removed defenders. `inputs/` contains explicit immutable copies of the catalog, map and source evidence. Catalog SHA-256 is `7fe015b5d22c26afd409c7526a0156cb0ac018d01f5e60322f027a9ab8d75acc`; map SHA-256 is `a6cfe2c14378c44ab693187b71931591662ea45f5c6167d8b45a543de4449a12`. No health, damage, range, speed, sensor, timing or asset definition changes were made. Each source fixture preserves both bots' missions, authority, production/resources, all remaining spawn positions, every blue/recon spawn, named enemy factory, disclosed target, original radius, deadline and expiry. Paths point to the scratch input copies. The only behavioral change is removal of the explicitly declared defending combat spawns; the new name marks the different curriculum problem.

| New training fixture | Source geometry | Main blue / recon | Initial defending combat units | Defenders removed |
|---|---|---:|---|---|
| `raid-open-road-favorable-two-defenders` | original training open road | 4 / 1 | `armpw` light infantry screen + `armflash` mobile tank | both `armwar` |
| `raid-crossfire-moderate-three-defenders` | original training crossfire | 6 / 1 | `armart` artillery + `armflash` mobile tank + `armpw` light infantry screen | both `armwar` |
| `raid-crossfire-balanced-four-defenders` | original training crossfire | 6 / 1 | same three plus original central `armwar` infantry anchor | second `armwar` at (2205,630) |

The counts describe initial combat spawns and exclude the factory. Original open road has four main blue units, not six; preserving its original blue force avoids inventing additional units or borrowing development geometry. The two crossfire variants share geometry, blue composition, timing and nested defender subsets: **three fixtures represent two geometry ancestries**, not three independent families. All sides keep original source unit definitions and the opponent's Defend mission. Original hard open road/crossfire fixtures remain useful negative controls.

## Thirty ordinary probes

`runs/ach-835/probe.py` enumerates exactly three cases × seeds 7/19 × fixed Direct/Screen/Pincer/Regroup and the old selected model, with Coordinated execution and `ThreadPoolExecutor(max_workers=2)`. It uses ordinary `--scenario` invocations, never comparison commands or default assessment seeds. Full commands, outcomes and runner/model identities are retained in `matrix.json`; ordinary episode artifacts and command logs are under `episodes/`.

Each paired cell below is **success; ticks; blue losses; target damage fraction**, first for seed 7 and then seed 19. Full damage 1.0 is not treated as success unless the actual goal says success.

| Case | Control | Seed 7 | Seed 19 |
|---|---|---|---|
| Favorable open road | Direct | yes; 1003; 3; 1.0 | yes; 985; 3; 1.0 |
| Favorable open road | Screen | no; 1800; 1; .01742 | no; 1800; 1; .01742 |
| Favorable open road | Pincer | yes; 847; 2; 1.0 | yes; 847; 2; 1.0 |
| Favorable open road | Regroup | no; 1800; 1; .02963 | no; 1800; 1; .02963 |
| Favorable open road | Old selected model | yes; 1297; 2; 1.0 | yes; 1033; 3; 1.0 |
| Moderate crossfire | Direct | yes; 1171; 3; 1.0 | yes; 1099; 2; 1.0 |
| Moderate crossfire | Screen | no; 1980; 1; 0 | no; 1980; 1; 0 |
| Moderate crossfire | Pincer | yes; 1033; 1; 1.0 | yes; 1057; 2; 1.0 |
| Moderate crossfire | Regroup | no; 1980; 1; 0 | no; 1980; 1; 0 |
| Moderate crossfire | Old selected model | yes; 1483; 2; 1.0 | yes; 1483; 2; 1.0 |
| Balanced crossfire | Direct | no; 1980; 5; .68621 | yes; 1663; 4; 1.0 |
| Balanced crossfire | Screen | no; 1980; 1; 0 | no; 1980; 1; 0 |
| Balanced crossfire | Pincer | yes; 1351; 4; 1.0 | yes; 1621; 4; 1.0 |
| Balanced crossfire | Regroup | no; 1980; 1; 0 | no; 1980; 1; 0 |
| Balanced crossfire | Old selected model | yes; 1969; 4; 1.0 | no; 1980; 4; .95888 |

All 30 commands exit successfully. There are **zero rejected engine orders, zero completion disagreements**, and zero mismatches between controlled actor completion and actual requested Raid success. Every successful Raid has `actor_completed=true`, `actor_status=completed`; every failed Raid has `actor_completed=false`, `actor_status=failed`. Requested and final missions remain Raid. The balanced model's seed-19 run fails despite 95.9% target damage, correctly preserving the named-asset destruction goal.

These encounters are contested rather than free factory attacks: winning controls lose one to four blue units (favorable Direct loses three), while Screen/Regroup fail under the same enemies, target and deadline. Thus the favorable/moderate cases contain both positive complete-goal examples and explicit failure behavior. Fixed Pincer succeeds 6/6 across all variants; Direct succeeds 5/6 and the old selected model 5/6. The balanced case supplies a meaningful boundary: Pincer 2/2, Direct 1/2, learned 1/2 with little deadline slack in its successful seed-7 run.

## Recommendation

Integrate at most **two new positive training cases initially**: favorable open road and moderate crossfire, with seeds 7/19 and original hard open road/crossfire retained. Both offer demonstrated full Raid success for the initial actor and two fixed controls, alongside failing Screen/Regroup behavior. They span two original training geometries and different friendly/defender role compositions without touching development geometry. Keep balanced crossfire as an optional third difficulty step: it has credible Pincer headroom and real partial-damage/late-completion pressure, but only half of old-model runs succeed.

This supports one future matched curriculum experiment, not a promotion claim or permission to modify the running campaign. Freeze any integrated configuration under a new identity, keep the old initial model and development partition unchanged, and report Raid sampled success **by family and seed**, goal completion, target damage, loss counts and policy choices. Compare current and selected development results, including Defend and Withdraw retention. The present aggregate logger should be described honestly if left unchanged: it cannot show whether a sampled positive Raid appeared or whether competence was subsequently forgotten. The first question is whether adding demonstrated winnable training Raid states prevents the existing development Raid regression; source/unit-stat changes, unrelated reward changes and further scenario variants should not be bundled into that experiment.
