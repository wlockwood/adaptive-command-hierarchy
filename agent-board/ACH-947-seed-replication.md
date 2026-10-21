# ACH-947 independent optimization-seed replication

Status: **complete: both 512-update trainers and the hidden orchestrator have recorded actual exit code 0; all declared qualification finished. No faster-safe actor qualified.** No extension, full capture, integration or promotion occurred. Ownership is returned.

This second optimization seed again finds faster policies with disallowed casualties, rather than a faster policy inside the original per-case loss budgets. It is a bounded development result, not proof that either estimator can never improve or a statistically broad comparison.

## Training completion

| Seed 73 arm | Updates | Episodes | Native ticks | Final selected iteration | Owned exit |
| --- | ---: | ---: | ---: | ---: | ---: |
| InitialReference | 512 | 5170 | 8028011 | 381 | 0 |
| GAE | 512 | 5166 | 7446677 | 7 | 0 |

Tracked ACH-937 supervisors created and waited on their own children. InitialReference PID 83936 completed at 18:57:13.396980 UTC; GAE PID 76728 at 18:57:05.029974 UTC. Their live image paths and trainer hashes matched at startup. The outer supervisor also records orchestrator PID 79232 exit 0 at 18:57:27.443742 UTC. Child and helper stderr are empty. Process disappearance or helper-launch return codes were not used as success evidence.

Observed live-image-check-to-exit windows were 228.36 seconds for InitialReference and 219.97 for GAE, approximately 22.64 and 23.48 episodes/second respectively. These are process-window throughput figures, including startup work. Both checkpoints, reports and all 512 consecutive history rows agree on final counts and selection. All 17 native archive pairs per arm, from 0 through 512 in steps of 32, pass metadata/model SHA, build, fingerprint and input checks; raw 0 matches the initializer and raw 512 matches the final checkpoint actor.

## Complete ordinary qualification

All 17 raws plus the committed development-selected actor were evaluated per arm: **36 logical actors × 10 ordinary cells = 360 cells**. The 20 logical initializer cells reuse 10 exact native references; the remaining 340 ordinary episodes are new. Eight selected-actor hard controls are additional new report-only episodes. All **348 new qualification subprocesses returned 0**, totaling 525450 new native ticks. Every per-cell failure is retained; no fallback early stopping or sparse raw sampling was used.

Qualification cohort creation at 18:57:13.872989 UTC follows the later trainer exit receipt, confirming the reviewed no-overlap sequence. At most two training workers ran together, followed by at most two qualification workers. All ordinary cells have zero native rejects and zero completion disagreements.

| Development-selected policy | Ten goals / actor completion | Six-Raid first-success sum | All-ten episode ticks | Safety |
| --- | --- | ---: | ---: | --- |
| Initializer | 10 / 10 | 7077 | 13392 | pass |
| InitialReference iteration 381 | 10 / 10 | 6537 | 12858 | **fails two cells** |
| GAE iteration 7 | 10 / 10 | 7490 | 13812 | **fails three cells** |

InitialReference 381 is 540 Raid ticks faster in aggregate, but moderate seed 7 loses **3 versus both budgets of 1**, and moderate seed 19 loses **2 versus 1**. Its faster aggregate clock cannot qualify. GAE 7 is 413 ticks slower and loses **2 versus 1** on both favorable seeds, plus **4 versus 1** on moderate seed 7.

Only two changed raw policies pass all safety cells: InitialReference 224 has Raid sum 8847 / all-ten ticks 15168, and InitialReference 288 has 8660 / 14982. Both have seven total losses but are slower than initializer 7077. GAE has no changed safety-passing raw. All 36 actors, including duplicated initializer content disclosed per arm, are listed in `runs/ach-947/actor-table.csv`.

Both selected actors fail all four hard controls: crossfire seeds 7/19 lose 5/5, open-road seeds 7/19 lose 3/3. These results are report-only and do not alter optimization or acceptance.

## Matched-seed interpretation

The exact raw population 0..512 at interval 32 is available for seed 67 from completed ACH-924/936 and for seed 73 here. Neither seed produces a faster-safe raw in either arm. Seed 67 InitialReference has only changed safe raw 224 (9467 Raid ticks); seed 73 has safe raws 224 and 288 (8847 and 8660), still slower. Both GAE seeds have only their initializer passing safety. This comparison uses equal raw endpoints and avoids comparing selected actors captured at unequal observer milestones. Two seeds do not establish universal estimator performance or a cure.

## Provenance and closure

The reviewed manifest SHA256 remains `7e5bab7d5cab79f2265cd4c3a9c80d8d511aa3de1c1f29ca0f1afc20aad676f8`. Trainer SHA256 is `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`; runner `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`; 141-file source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`; initializer `a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68`. No ACH-934/941 behavior flags were introduced.

Committed `best-policy.json` hashes are `3d671db5ddfa8d267cc881b962e42ef202bd1cd395e74a35bc204a579421c1a7` (InitialReference) and `298c5adab00622f2eb7e59adeff0dcb0c2c2dbdb3027ca8a4a1e1d1fd4b08f89` (GAE). Evaluated selected snapshots preserve checkpoint indentation and have different byte hashes; their complete parsed model content is verified equal to these committed best policies. Latest raw actors were not substituted for selected actors.

All declared inputs, reviewed scripts, frozen binaries, archive pairs, selected models and every metrics reference pass final hash closure. New metrics use merged ACH build `9a06c36355da94e0`; initializer references retain older ACH build `1deec6f42d842d28` under the prebound production-source/native parity proof. All share MiniBAR `6425aad742f1fb46`; no identical-workspace-build claim is made for old references.

`root-launch-authorization.json`, each `jobs/<arm>/final-process.json`, outer `orchestrator-process/final-process.json`, `qualification/manifest.json`, `qualification/result.json`, `qualification/hard-report-only.json` and `final-audit.json` preserve authorization, real exits, complete outcomes and verification. Qualification result SHA256 is `8ff80afeabde60e36e808f6344316eaba9fefd11363131d8fbbbdeeec52248d8`; hard report `6593811c593388007a30cff748938d617232e17f33f13335f14aba574f8c18d3`.

Training outputs plus new ordinary/hard metrics occupy 15.23 MiB. Verified final free space is 3.46 GiB; the 1 GiB guard remained satisfied. Old runs, observers, production models and source were not modified.

## Historical preparation and startup

Before launch, full parsed comparisons proved the only changes from original per-arm configs were optimization seed 67 → 73 and limit 4096 → 512. Between new arms only InitialReference versus omitted/default GAE differs. Initializer, original cases, train seeds 7/19, development seeds 31/43, reward profile, diagnostics, teacher and optimizer settings remained matched; scenario/model/resource bytes are identical under fresh per-arm bundle paths. Relocated absolute input paths legitimately yield new fingerprints.

The tracked supervisor utility SHA256 is `c33c8072bcbb93cde9e933b25b3d0ee7cc811a30d2dd955d27a1987cdfa6700c`. Reviewed orchestrator SHA256 is `c947c08ffcbd0405bc0ad7ce4af4e73b0c03ebf1567281213e10a0938ab4107f`; `readiness.json` binds preparation, qualifier and frozen engine hashes. Syntax, source-member and input comparisons passed before explicit root authorization. Conservative allowances were 100 MiB training plus 14.4 MiB qualification; later cache reclamation increased launch headroom.

The hidden supervised launch began at 18:53:24 UTC. Historical first observations were 11 updates each, selecting reference iteration 2 and GAE iteration 7. Those startup observations are superseded by final results above; no further launch, extension or full capture is authorized by this completed task.
