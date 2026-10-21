# ACH-819 paired witnessed-destruction matrix harness

Status: baseline and final native candidate are frozen; the 72-row paired comparison is complete.

The compact harness lives in `runs/ach-819/`. It runs `PreparedEpisode::run_metrics` over the six frozen BAR training families at seeds 7 and 19, plus the three frozen development families at seeds 31 and 43. Each encounter has four rows: side 0 scripted `Coordinated` or the selected best640 learned model, paired with evidence Off or Witnessed on both bots. Both bots use `CombatExecution::Coordinated`; side 1 keeps the fixture's scenario policy. The only per-row fixture changes are seed, learner policy/model, execution pin, and evidence setting.

The harness reads only the frozen fixture files, their frozen catalog/map, and `models/platoon/coordinated-ppo-2026-10-20.json`. It verifies the model SHA against metadata (`c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`). It records fixture and input hashes; both raw goals; side 0's qualified requested-mission goal, final mission, losses and survivors; actor status/reason and actor/referee disagreements; engine rejections; final state hash; episode/tick counts; and per-row/overall elapsed time. Qualification requires raw success, unchanged requested mission, and at least 75% of initial combat-role survivors for Withdraw.

`ach819-baseline.exe` was built against ACH `f0999783c0d9a2967f7fec8e00a249494c8afdb3` before the velocity candidate, with the native baseline declared as MiniBAR `12c6356013df8399c8c18c62e982b2d2e6486f43` plus the observed-death patch. The native revision string is supplied by the root task; the harness does not independently inspect the sibling worktree. Frozen executable SHA256:

```text
85b6f0d1881b145c00def1698fb9cae22c1f1af6f78b0c5362f7103ed296acc1
```

The completed baseline is `runs/ach-819/baseline.json`: 72 unique rows across all 9 fixture families, 18 fixture/seed encounters, and 18 rows per policy/evidence pair. It completed in 3.254 seconds. Baseline totals:

| Policy | Evidence | Raw side-0 goals | Qualified goals | Losses | Survivors | Actor/referee disagreements | Rejections | Ticks |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| scripted coordinated | Off | 10 | 10 | 27 | 75 | 5 | 0 | 30,060 |
| scripted coordinated | Witnessed | 10 | 10 | 25 | 77 | 0 | 0 | 27,903 |
| learned best640 | Off | 10 | 10 | 15 | 87 | 5 | 0 | 30,060 |
| learned best640 | Witnessed | 10 | 10 | 15 | 87 | 0 | 0 | 29,523 |

The comparison command indexes rows by fixture, family, seed, policy, and evidence. It rejects duplicate or mismatched keys and retains each full baseline/candidate row alongside deltas. A self-pair smoke check produced 72 pairs.

The baseline and final candidate each have 72 rows (144 total). The baseline executable remains at `runs/ach-819/bin/ach819-baseline.exe`; the final candidate is `runs/ach-819/bin/ach819-candidate.exe`. The isolated Cargo target is `runs/ach-819/target/`.

No product or native source was edited and no commit was created.

## Matched velocity candidate

The final candidate used the same harness source and frozen inputs. Its declared native identity is MiniBAR `12c6356` plus routing, splash, witnessed-destruction, and blocked-velocity portable patches. The final realized-velocity patch SHA256 is `d7afdee94c4b8acbe7b17af55a8ca700b4e3b981c788f3025ff33c2c7e9dd2e6`. `candidate-final.json` records 72 rows, the final executable SHA, and all fixture/catalog/map fingerprints. The comparator matched all 72 row keys; scenario, catalog, and map fingerprint mismatches: 0.

| Policy | Evidence | Baseline raw / qualified | Candidate raw / qualified | Losses baseline → candidate | Survivors baseline → candidate | Actor/referee disagreements baseline → candidate | Rejections candidate | Ticks baseline → candidate |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| scripted coordinated | Off | 10 / 10 | 10 / 10 | 27 → 27 | 75 → 75 | 5 → 5 | 0 | 30,060 → 30,060 |
| scripted coordinated | Witnessed | 10 / 10 | 10 / 10 | 25 → 25 | 77 → 77 | 0 → 0 | 0 | 27,903 → 27,903 |
| learned best640 | Off | 10 / 10 | 10 / 10 | 15 → 15 | 87 → 87 | 5 → 5 | 0 | 30,060 → 30,060 |
| learned best640 | Witnessed | 10 / 10 | 10 / 10 | 15 → 15 | 87 → 87 | 0 → 0 | 0 | 29,523 → 29,451 |

There were no raw-goal or qualified-goal flips, final-mission changes, actor completion/status/reason changes, casualty or survivor changes, or engine rejections. Actor/referee disagreements remained confined to evidence Off: five per policy group Off, zero per policy group Witnessed, in both native versions. Two rows changed duration: learned best640 / Witnessed / `raid-ringed-nest` at seeds 31 and 43 each completed 36 ticks earlier with the same successful goal, `ObjectiveMet` reason, losses, and survivors. All 72 final state hashes are retained in the matrices; 20 differ between baseline and final candidate, while only those two rows also differ in ticks.

The review correction changed the stationary velocity threshold to `<= 1e-4` and added its exact-boundary regression. The final 72 row outcomes and final state hashes match the preceding candidate exactly: 0 differing rows, and input fingerprints also match. The preceding candidate executable remains preserved as `runs/ach-819/bin/ach819-candidate-before-boundary.exe` with SHA256 `5fc18cf8173e24eb0c07b15bf0e50ef718fd08099601838b8142871a33ae1c92`; its matrix and comparison remain `candidate.json` and `paired.json`.

The final candidate run took 3.212 seconds versus 3.254 seconds for baseline. The baseline comparison is `runs/ach-819/paired-final.json`; final-versus-preceding-candidate comparison is `runs/ach-819/candidate-boundary-diff.json`.

Fingerprints for this comparison:

- ACH source commit: `f0999783c0d9a2967f7fec8e00a249494c8afdb3`.
- Harness `src/main.rs` SHA256: `3bec8e18f75f541a8e1c623001d330cbe27061b31d8edc392c4e5515178d4140`.
- Harness `Cargo.toml` SHA256: `106cd4c9fb1749e81d41d7183dac967ceca5426ee02c4e73a6b17984d1d7d04b`.
- Harness `Cargo.lock` SHA256: `c7610664e1bed59e9274f2fba84ec96a3b50ed95450f8b0782de0e45900ea33f`.
- Baseline/final-candidate executable SHA256: `85b6f0d1881b145c00def1698fb9cae22c1f1af6f78b0c5362f7103ed296acc1` / `5a2eba97e590bf11feb05dfbf74b90cd6d9394fd73e027af6388a8c1f838d229`.
- Best640 model SHA256: `c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`.
- Frozen catalog/map SHA256: `f6625b89b2366459ca68113a3d4a8be27c9ea5716d60aa04cb21ffd013ace0b6` / `a6cfe2c14378c44ab693187b71931591662ea45f5c6167d8b45a543de4449a12`.
- Per-fixture frozen scenario SHA256 values are recorded in each row's `input_hashes.scenario_sha256` in the baseline and final-candidate JSON.
