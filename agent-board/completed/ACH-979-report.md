# ACH-979 report: independent review of the bounded temperature pipeline (ACH-978)

Reviewer: Claude (sub-agent, read-only). Date: 2026-10-21 (about 14:00-14:35 PDT). No launch, build, training, native run, Git write or edit of shared/other agents' files was made. Only this report and my own ACH-979 index row were written. The only other files I created are tiny scratch scripts and copies under my scratchpad (never inside `runs/ach-978`); `python -I` static parse/import checks ran on copies. I never executed prepare/orchestrate/qualify/bind_ready against the real directories.

## Verdict

**FINAL, bound to the frozen hashes root posted in `ACH-979-temperature-pipeline-review.md` at 14:16 PDT: no blocker.** The declared four-job study (default T=1.0 GAE/reference, then T=0.25 GAE/reference only after both exits 0 and exact default 64-row/raw 0/32/64 parity, two workers per wave, 160-cell compact qualification only after all four exits 0) is correctly implemented by the frozen scripts. I found no mismatched input identity, no learning-hiding normalization, no false completed-process inference, no way to launch a cooled job before the exact controls pass, and no wrong summary denominator. Remaining items are Low/Info robustness and wording points (below), none requiring a script change or re-bind. If root does edit any script for them, every script hash and `readiness.json` must be re-bound and this verdict re-checked.

The posted hashes matched the files on disk when I finished reading (re-hashed after root's 14:16 post; see the binding table). The pipeline changed three times during my review (13:40 -> 14:10 -> 14:12 -> 14:14 file edits; readiness re-bound at 14:13 and 14:15). My first pass read superseded versions (listed for the record); the findings and verdict here are for the final versions only.

## Binding: exact sha256 of what I read

Final bound set (matches root's 14:16 handoff and `readiness.json` `scripts_sha256`; all verified equal on disk, `readiness.json` bound-source closure of 239 paths re-hashed OK, trainer/runner executables re-hashed OK):

| File (under `runs/ach-978`) | sha256 |
| --- | --- |
| `input-manifest.json` | `0d47eb709614739b5b60a55b24af1c614abe1feb558cec37cedf4b3a4721d2c6` |
| `readiness.json` | `c7186ee7d1ba90e498cce463d503bfb5bb1a5a1ad59402334e04a3df705ef224` |
| `prepare.py` | `e793a44abf5bee8d1d5ef953cbb5fa4812e25ca4ee9cb72a293c3cac4b72b846` |
| `default_parity.py` | `aa915d9f623e8163b523176d77cb34da72e25b3620e64ac4b32867d7cce7b5f0` |
| `orchestrate.py` | `986b870ec19c4a8b46d1692d7d644efb823005e7aaea56233e93e3beaaf048e7` |
| `qualify.py` | `e596edaecdfa3ab441570b8fefb075fb03ab3f1d2e90c7f0059703c2aaff4de7` |
| `bind_ready.py` | `0194b82d38baf63cc01a682eb5e9441eecb288abb850e21f87128631e3df216c` |
| `temperature_checks.py` | `86fa670dcc695e56a67f7227d396f82402401f72fd5c0cfb69155d7d2ed15487` |
| `outer-job.json` | `45c2da7675f10f47d907123f2cfea7de21559a954ebc6da0627ab00d272e2852` |
| `final-preparation-check.json` | `48f49d4b793cb7e4e845c66859733e557ff86aeeac42bb5a27d97331ab38cec0` |
| `frozen/ach-train.exe` (trainer) | `e6619efa060636509c018f2fb7fb0a2f56864e828a3b93f50a9320afb3ecbe15` |
| `frozen/ach-runner.exe` (runner) | `48bef74aefa27145e5f160ac8d59121f281cde3238a5275a3f7be3496e47a477` |
| `frozen/identity/temperature-source.zip` (225 members) | `4fc928ae013a7955dd8623e2859e98db21d89235c6b95c528541a586a7a82ae8` |
| `frozen/identity/root-ready.json` | `56f9576e09c7505f3e41d5dc0c18a0f142bc6dfef2f8820e7f111b3521b70217` |
| `frozen/identity/source-receipt.json` | `79231f5f0e601a28b0a6f0118312298f13e4345816d9f0019bff3d7263599436` |
| `frozen/identity/validation.json` | `ffb3c5c8fd6570c12074756e45490a50e4c16f5e7c90f10cf18dbc10887078f6` |
| `frozen/identity/ACH-980-temperature-source-review.md` | `1cdca048e68dae231f34c1d526ee8027741dcc8aa8531cc51340a7b6c264f52b` |
| `frozen/references/gae/first64.jsonl` | `5128663a16dc1179a23571002175b4ce1d8890cab66d40f676b00e3fa047a535` |
| `frozen/references/initial_reference/first64.jsonl` | `d95bf57d8cd1c0b3902c0240b7b402fc8400167c49952129efdd2a6936bd614c` |

Original evidence read (hash at read time): `runs/ach-966/manifest.json` `3b60dc428477dc53437d69645f034460132de84d6f8967c1819abce37f43ed49`; `runs/ach-966/qualify.py` `edece864612550ab265ed46b057cd7aede15ab1ee277de89a3f79ba882234e56`; `runs/ach-966/orchestrate.py` `b56a5a1828294331c09909737e67ad1702f661be5cbc34cc210c7dbffbf0ba3c`; `runs/ach-966/frozen/screen-engine.py` (ACH-936 logic) `ef26b89620fcf3f1cfc6adfd6fa0ff51bfa274f7ee8a170c6b49d88bec7f364a`; `tools/supervise-training.py` `c33c8072bcbb93cde9e933b25b3d0ee7cc811a30d2dd955d27a1987cdfa6700c`; `agent-board/completed/ACH-901-report.md` `e0135543daa35b5c1fdf7ed6f41c4667b727cf96a91d3ba6591515e5fb5e3640`; `agent-board/completed/ACH-972-training-outcome-report.md` `8cae4e688054f05de6962e3fc5f8766a247b7fb5a48b0cba3e06cfc384e37531`; `agent-board/completed/ACH-976-report.md` `b02bb35e9108e554db01c5da3d26c269974d57da2879992b188b4cc0b2666cbc`; `agent-board/ACH-976-sparse-exploration-temperature.md` `25732d362ff70fad72d1402630c7a8d370cfe0f1c2a4ded0c7cd2234f641b616`; `runs/ach-976/ach-976.patch` `882cc33b189ac082ee30ee1999fa2c3f751600fab71273a57bcd947375663223`; `agent-board/completed/ACH-978-temperature-probe-preparation.md` `1d7705c8b231f6ef181bc26cdd69891be6390cec380a7166ec191c4c16760a77` (stale, see I-1).

Superseded versions read in the first (preliminary) pass, for the record only: `default_parity.py` `6f319b91...`, `orchestrate.py` `6437aa25...`, `qualify.py` `47937d24...`, `readiness.json` `0a85fda1...` (also preserved by root as `readiness-initial-binding-before-temperature-checks.json`), intermediate `orchestrate.py` `cf2ab156...`, `qualify.py` `86af0d15...`, `bind_ready.py` `71e748fc...`. Not bound.

## Findings by severity

### Blockers
None.

### Medium
None.

### Low

**L-1. `used_bytes()` can raise on a file being replaced while a trainer/runner is writing.** `bind_ready.py:8` (`sum(p.stat().st_size for p in OUT.rglob('*') if p.is_file())`), called through `capacity()` from `orchestrate.py:49` (`verify_ready`, which runs before launching the second job of each wave while the first trainer is already writing) and from `qualify.py:57-58` (before every native cell while the other worker is writing). Trigger: `is_file()` then `stat()` straddles an atomic temp-file rename (the supervisor's own `persist()` retries `PermissionError` for exactly this Windows reason), giving `FileNotFoundError`/`PermissionError`. Consequence: `main()` records `runtime-failure.json` and stops; the orchestrator is deliberately fresh-only, so the study would need a manual restart. No integrity risk (evidence is preserved, no further wave/qualification), probability per call is tiny (the window is microseconds). Bounded recommendation: either accept (documented recovery: relaunch a new fresh study directory or complete the remaining native cells with a separate frozen script) or catch `OSError` per file in `used_bytes()`. Changing it requires a re-bind, so I do not require it.

**L-2. Initial-runner parity failure does not stop qualification; the 160 cells still run.** `qualify.py:88-89, 107-112`. If `initial_actor_runner_physical_parity_allten` is false (new runner differs from the old runner on the unchanged initializer, summary/clocks/final state hash), the run still completes and the greedy safety verdicts compare new-runner outcomes to old-runner reference caps. This is acceptable because the flag is retained in `decision-summary.json` and `completion-receipt.json` and `longrun_blockers` lists it, and no progression is automatic. Recommendation (reporting only): treat greedy safety/time as inconclusive if that flag is false.

**L-3. Source is not "ACH-966 source plus the temperature patch"; the T=1 parity gate is the only guard for that.** I diffed `runs/ach-910/ach-source.zip` (141 members, the ACH-966 trainer source) against `frozen/identity/temperature-source.zip` (151 `ach/` + 74 `minibar/` members). All 141 old members are present; 16 differ and 10 are new. The 16 are `ach-core/src/{contracts,lib,runtime,scheduler}.rs`, `ach-minibar/src/{commands,replay,runner}.rs`, `ach-runner/src/{artifacts,inspector,main}.rs`, `ach-runner/tests/cli.rs`, four viewer files and `ach-train/src/gradient_training.rs`; the new files are fire-target/replay tests and `shared_fire_target.rs`, plus `sampling_temperature.rs`. The working-tree `gradient_training.rs` and `sampling_temperature.rs` normalize (CRLF to LF) to exactly the ACH-976 reviewed hashes (`b4363bbd...`, `bdbe5e1b...`). These other changes are the later opt-in shared-aim/mission-target/replay work that should be inert at defaults, and the readiness text already says old/new build identity is not assumed equal. Because the study attributes any cooled difference to temperature, the 64-row/raw-weight T=1 parity (trainer and native path on the three training and three development cases) and the initial-actor 10-cell parity (runner path) are the real evidence; they are correctly gating. Do not describe the new binary as "patch only" in the final write-up.

**L-4. Third ACH-901 E2 prediction is not evaluated.** ACH-901 section 7 also predicted dev cliffs <= 16 of 511 (ACH-947: 63/30). A 64-update probe cannot measure it, and ACH-976/978 correctly pre-register only P-switch (median <= 6) and P-fail (<= 1%). The final write-up must say E2's cliff prediction was not tested, and that passing P-switch/P-fail is not confirmation of the full E2 hypothesis.

**L-5. Completion evidence and robustness details (accepted, no change needed).**
- `orchestrate.py:76-89`: the loop waits forever if a supervisor dies without writing `final-process.json` (no timeout). This cannot cause a false completed inference; it only hangs. The supervisor writes `actual_exit_code: null` in its failure receipt, which fails the `== 0` assert.
- `orchestrate.py:90`: the orchestrator trusts `actual_exit_code == 0` but does not assert `start_identity.image_matches`/`executable_sha256`; the supervisor already refuses a launch whose image sha differs from `expected_image_sha256` (`supervise-training.py` run_job), and the command comes from the bound readiness, so this is covered.
- A partial failure mid-wave (for example job 2's launch failing after job 1 started) leaves job 1 running and unmanaged. Same as ACH-966's orchestrator; retained evidence exists; accepted.

### Info

**I-1. Stale documents.** `ACH-978-temperature-probe-preparation.md` still says DEFERRED / "no readiness receipt exists / unbound new binary", `preparation-check.json` carries the old script hashes and `source_identity_bound: false`, and `input-manifest.json` text field `identity_status` still reads "UNBOUND". Binding is real (it lives in `readiness.json`, which pins the manifest hash), so these are historical text, but root should update the board before any launch authorization so nobody launches from the stale statement.

**I-2. Selected actors are re-serialized, not byte-preserved.** ACH-966 wrote the exact `best_actor` substring; `qualify.py:29-32` writes `json.dump(parsed)`. I checked on the real ACH-966 `best-policy.json`: all 402 numeric tokens are textually identical after parse/dump, and f32 round-trips equal. Safe. The staged copy is also bound and `assert policy == cp['best_actor'] == best-policy.json` guards content.

## What I verified correct (read, not assumed)

Identity and inputs
- Manifest: four jobs, T1-gae, T1-initial_reference (wave 1), T025-gae, T025-initial_reference (wave 2); `config` parsed diffs vs the ACH-966 `ppo.json` are exactly `iterations: 2048 -> 64` and, for wave 2, `sampling_temperature: 0.25`; seed 67, workers 1, archive interval 32, diagnostics true, hidden 8, three training cases including `02-raid-ringed-nest-zplus128` (cases/inputs/catalog/map/initial policy byte-equal to ACH-966, bound in `bound_sha256`), development unchanged, no `shared_fire_target`/`raid_screen_search` keys in any training bot.
- All 112 manifest `bound_sha256` entries (including the `first64.jsonl` prefixes and the ACH-966 history/archives) re-hash correctly. Every file under any `frozen/` directory in `runs/ach-978` that the manifest covers is bound; the later-added executables/identity files are bound by `readiness.json` instead (239 paths, all re-hash OK).
- `first64.jsonl` equals the first 64 lines of the ACH-966 `training.jsonl` for both arms; the three archives (0/32/64) per arm are byte-identical to ACH-966's.
- `expected_completed_episodes` 816 (GAE) and 822 (initial_reference) match the first-64 history `total_episodes` (768 train/dev + 48 baseline, +6 once for the reference arm); total 3276 and 384 sampled episodes per arm (64 updates x 3 cases x 2 seeds) are right. The 160 ordinary cells equal ACH-966's 10 ordinary cells, with C1 budgets 0/3/1 (ringed initializer cap 2, C1 3), scenario copies differing from ACH-966 only in the `catalog_path`/`map_path` rewrite (resources hash-equal), references byte-equal.
- Config is `iterations`-independent except the loop bound/ETA: `gradient_fingerprint` zeroes iterations (`gradient_training.rs:748`), RNG and rollouts use the iteration index only, archives are written at interval or at the target (line 1080), so a 64-update run legitimately reproduces rows 1..64 and the 0/32/64 archives of the 2048-update run.

Default-parity gate (`default_parity.py`)
- Exclusions are exactly the four timing keys; scenario paths are mapped to config-relative case names; every other key/number/list/bool is compared by exact canonical JSON (`allow_nan=False`), so any new key (for example a leaked `sampling_temperature` summary) or any numeric difference fails. I ran the actual `canonical()` on copies against all 128 real ACH-966 rows (both arms) with the paths rewritten to the ACH-978 job folders: all equal; and perturbing `ppo.post_update.approx_kl` by 1e-12 is detected in both arms.
- Raw archives 0/32/64 are compared by bytes; mismatches write `default-parity-failure.json` (immutable) then raise; nothing launches wave 2.

Ordering / process evidence
- Wave 2 cannot start before `verify()` returns normally and `default-parity-results.json` says exact (`orchestrate.py:62-64, 90-94`); `verify` itself re-reads each `final-process.json` `actual_exit_code == 0` from the supervisor's owned `Popen.wait()` receipt (not file existence or PID); wave completion requires both receipts present then both exit codes 0, then `coherent()`; qualification is only reached after the second wave and a re-check that all four receipts are exit 0 (`orchestrate.py:96`). Exceptions go to `runtime-failure.json` with `further_waves_or_qualification_permitted: false` and a FAILED status; re-launch is blocked by the fresh-only assertion.
- Two workers per wave (`len(current)==2`, `workers: 1` each, supervisor `launch` returns immediately); qualification thread pool is 2 and starts only after wave 2; no overlap path exists in the code.
- `coherent()` (`orchestrate.py:13-36`) checks 64 iterations, exact episode count, history rows 1..64, `total_episodes`, `best_iteration` range, seed/workers/iterations, `sampling_temperature` (omitted == 1.0), initial_reference presence, and compares every `ppo.json` key against the checkpoint config (I confirmed on the real ACH-966 checkpoints that f32 config values round-trip as the same Python floats and only `iterations`/path fields differ, which the code handles).
- Candidate and default outputs are in separate per-job `training/<id>` and `processes/<id>` directories, written with `immutable` (create-exclusive) or fresh-directory assertions; no ACH-966 path is written.

Temperature validator (`temperature_checks.py`) against the patched trainer source (`gradient_training.rs:1239-1356, 1670-1680, 1883, 1939, 1990-2034`)
- Key names and types match `temperature_summary`, `actor_advantage_counts`, `temperature_episode`; `unforced` uses the same predicate as the existing `unforced_count`; `plan_switch_count` uses the same `count_plan_switches`; `reference_delta` uses the same `reward - reference` f64 as the diagnostics `reference_score_delta`; `ppo.raw_actor_advantage` is computed from pre-standardization advantages before the in-place standardization, so its count/zero/positive/negative match `eligible/raw_*`; mean/median arithmetic reproduces Rust's. T=1 rows must have no summary key (the ACH-976 invalidation), T=0.25 rows must have it, with `temperature == 0.25`, 6 episodes and consistent bounds. A mismatch fails `coherent()` and stops qualification, with the artifacts retained.

Qualification (`qualify.py`)
- 16 logical actors (4 jobs x raw 0/32/64 + selected) and 160 original ordinary cells, deduplicated by full actor content identity and case id; identical actors share one native run; `new_native_cells`/reuse counts are reported; no old native metrics are reused (all unique cells are executed by the single frozen new runner and a mixed-build assertion is present); the cohort manifest is frozen before any outcomes.
- Gates reproduce the ACH-936 `validate_metrics` set: requested goal, `actor_completed` and `actor_status == 'completed'`, zero rejects, zero disagreements, Raid objective clock present, and losses <= both initializer and C1 Off budgets; `normalized()` only strips paths and default-`off` executor keys, and map/catalog fingerprints must equal the reference. Faster-safe uses six Raid first-success sum strictly < 7077 and only among fully safe actors (six 'raid' ids: ringed x2, open-road x2, crossfire x2; 'withdraw'/'defend' do not contain 'raid').
- Sampled mechanism: 384 episodes per arm; median of `plan_switch_count` <= 6 and qualified-failure fraction (`not qualified_success`) <= 1% (<= 3/384), wave 2 only, both cooled arms required in `cooled_both_mechanism_predictions_pass`; raw goal failures and actor-incomplete are counted separately; reference zero/nonzero/null counts are reported; denominators in the concise summary are the literal 384. Mechanism results are written before any native cell and a failed prediction/parity is retained in `sampled-mechanism.json`, `decision-summary.json`, `longrun_blockers`, with no automatic extension/promotion (greedy safety is reported separately, as declared). `prediction_pass` operator precedence is correct (conditional expression).
- Initial-actor runner parity (summary, clocks, final state hash against the stored old-runner reference for all ten cells) is computed from the real iteration-0 actor and reported.

Resources
- Free 1.95 GB now, 1 GiB guard checked before each launch and each native cell, 100 MiB task budget (12.3 MB used; forecast about 20 MB; a measured ACH-966 metrics file is about 24 KB x at most 160 cells). Disk is not a problem.

Static checks: `ast.parse` OK for all six scripts on copies (Python 3.10.11, the interpreter in `outer-job.json`; `str.removeprefix`/`Path.is_relative_to` need 3.9+).

## What I could not verify

- Whether the default parity will actually pass, and every native/runtime behavior (no launches allowed). The gate is correct as code; its outcome is unknown.
- That `ach-train.exe`/`ach-runner.exe` were built from exactly the 225-member archive. `bind_ready.py` verifies the archive against the live tree and the root receipt (`observed_exit_code 0`, 225 files unchanged post-build) but the build is root's attestation; I did not rebuild or inspect the executables beyond their hashes.
- The new runner's configuration serialization against the old reference beyond what the code handles (`shared_fire_target`/`raid_screen_search` off are stripped; any other new serialized default would make the configuration assertion fail loudly in the first cell, after training, with retained evidence).
- Behavioral equivalence of the non-temperature source drift (L-3) other than through the declared parity gates.
- The ACH-980 source/math conclusions and ACH-976 gradients (out of scope here; I only confirmed ACH-980's review file hash is the one bound in `readiness.json`).
- Timing/performance and Windows file-sharing behavior during the run (L-1).

## Bounded recommendations (none blocking)

1. Update the board (ACH-978 row/report, stale `preparation-check.json`) to say the source/binary/readiness are bound and the study is awaiting launch authorization, so a stale "DEFERRED, unbound" note cannot mislead (I-1).
2. In the final write-up: do not call the binary "patch only" (L-3); state the dev-cliff prediction was not tested (L-4); if `initial_actor_runner_physical_parity_allten` is false, call greedy results inconclusive (L-2).
3. Optionally harden `used_bytes()` against `OSError` (L-1) only if root is willing to re-bind all script hashes and `readiness.json`; otherwise accept the documented risk.
