# ACH-992 implementation report

Complete in isolated `runs/ach-992/work`; main source unchanged. Root owns review/integration, release qualification and any pilot. No training campaign or assessment/transfer evaluation was launched.

## Deliverable and ownership

Portable patch: `runs/ach-992/ach-992.patch`, SHA256 `c0fb33c5807e15004026fbba583ad885d06bce3332a9b9d5c8a7f74a0941c117`. Read-only `git apply --check` passed against the current warm-start-integrated main. Four changed isolated files only: new `src/safe_tempo.rs`, one module export in `src/lib.rs`, CLI dispatch/help in `src/main.rs`, and new `tests/safe_tempo.rs` (all under crates/ach-train). Complete raw/LF before-after hashes and main-before equality: `runs/ach-992/source-hashes.json`.

Legacy `gradient.rs`, `gradient_training.rs` and `reward.rs` remain byte-identical in main/basework/work; exact hashes in `runs/ach-992/unchanged-legacy-hashes.json`. No legacy training-loop, reward, native engine, actor schema/observations, masks, temperature or MiniBAR source edit. Work/basework copied current integrated source; isolated MiniBAR copied the prior unchanged native copy. No Git write, deletion, cleanup, release-cache use or additional target cache.

## Behavior and interface

Separate CLI: `--safe-tempo-config FILE --out NEW_DIR [--generations N]` and `--safe-tempo-resume DIR --generations ADDITIONAL`. Uses unchanged TrainingConfig; explicit validated initial_policy required. Both configured train/seeds and development/development_seeds are optimization/regression data, explicitly disclosed in help/checkpoint/progress. No held-out validation claim.

Initial greedy native episodes must satisfy requested goals (including credited-survivor withdrawal retention), actor completion, zero rejects/disagreements, valid Raid/Withdraw first-success clocks, and completed duration for other missions before output creation. Their actual per-case losses become immutable budgets. Mode marker, build, model bytes/path, scenario/resource/config identities and seeds are bound through existing provenance and mode fingerprint.

Every candidate and the updated center evaluate both partitions. Minimization key is (bad-case count, sum of per-case excess-loss units, casualty-budget-violating-case count, eligible first-success tick sum). Multiple failed gates within one case count as one bad case. Ordinal fitness counts strictly worse keys; smaller tuples receive greater fitness and exact ties remain tied. Duration cases contribute zero timing and do not need first-success clocks. Invalid/missing eligible clocks contribute u64::MAX, with saturated aggregation, so failed clocks gain no timing advantage. Fully feasible candidates beat every infeasible one regardless of cross-case savings/speed.

The feasible incumbent starts from the reference and changes only on a fully feasible strict timing improvement. Raw scalar development best uses the existing reward/aggregation semantics and is separately labeled diagnostic, with no constraint guarantee. Artifacts:

- `safe-policy.json`: feasible incumbent.
- `raw-development-best-policy.json`: separate diagnostic model.
- `safe-tempo-reference.json`: immutable actual reference observations/budgets, hash-bound in checkpoint.
- `safe-tempo-safe-evidence.json`: actual incumbent observations, model JSON SHA256, key/generation, mode fingerprint and immutable reference hash. Updated only when actual safe incumbent changes; content hash bound in checkpoint.
- `safe-tempo-checkpoint.json`: exact ES/Adam state, config/provenance, incumbent/raw best, reference/evidence hashes and actual work counts.
- `safe-tempo-progress.json` and `safe-tempo-history.jsonl`: counts, safe/base timing, center/population constraint keys and diagnostic development score.

Resume validates input identities, immutable reference hash/identity, safe evidence hash/content/model/key/generation and key recomputation against per-case reference budgets, plus exact safe-policy artifact bytes, before persisted writes. It restores stored theta/moments/generation rather than reinitializing, and does not rerun the reference or perform uncounted verification episodes.

Let N=train-case count*train-seed count + development-case count*development-seed count. Reference work=N; every generation adds (population+1)*N episodes (all candidates plus center), so total=N*(1+generations*(population+1)). Counters candidate_evaluations and center_evaluations count models; reference_episodes counts native episodes. This contract is unchanged by evidence validation. For ACH-993's N12/P16/27 plan: reference12, candidates432, centers27, total5520 native episodes.

## Tests and review corrections

TDD RED: original CLI rejected the new mode, recorded in `red-integration.log`; the initial pure test declarations failed on missing implementation in `red-unit.log`. First implementation passed 3 pure and 3 native tests. Added native Raid and explicit nonzero stored-theta/Adam resume coverage.

Root's independent review identified invalid clocks receiving favorable zero timing and shape-valid forged safe_model acceptance. Both were corrected before delivery. The corruption regression demonstrably failed with `accepted forged safe_model` before the evidence implementation (`red-evidence.log`) and passes after (`green-evidence.log`, final-integration.log). Clock regression asserts invalid/missing/out-of-window eligible clocks get u64::MAX, sums saturate, and a same-violation/loss candidate with a real clock outranks a missing-clock failure. Mutation restoring zero timing demonstrably fails that test (`mutation-invalid_clock_zero.log`), and restored final source passes it (`final-unit.log`).

Final full ach-train suite: **102 passed, 0 failed**, log `runs/ach-992/ach-train-test.log`. New mode has five pure tests and six native CLI integration tests, covering lexicographic sign/ties/cross-case trades, goals/actors/rejects/disagreements/clock windows, duration semantics, strict safe improvement and unsafe raw-best separation, valid/invalid initializer reference refusal, native Raid clocks, exact counts, exact uninterrupted/split full checkpoint and reference/policy bytes, explicit stored nonzero theta/moments, changed/missing model/scenario/reference inputs, shape-valid forged model/key/rows, corrupted/missing evidence, and refusal before checkpoint mutation.

Strict focused `cargo clippy -p ach-train --all-targets -j 2 --target-dir D:/code/BAR/adaptive-command-hierarchy/runs/ach-809/target -- -D warnings` passed (`clippy.log`). Focused rustfmt --edition 2024 --check passed for all four patch files. No broad workspace rerun.

Six mutations all killed: reversed rank sign, unsafe incumbent replacement, omitted reference hash check, theta reset on resume, invalid clocks normalized to zero, omitted safe evidence validation. `mutation-results.json` and individual mutation logs preserve evidence; `verify-mutations.py` reproduces the checks. Original source bytes restored afterward; final five pure and six integration tests passed again (`final-unit.log`, `final-integration.log`).

## Legacy default parity

Independent preserved basework and final changed-work debug binaries ran identical omitted-initial-policy two-generation population-two 30-tick synthetic legacy ES fixtures. Final evidence: `runs/ach-992/parity-final`, `comparison.json`, `config-byte-parity.json`; reproducible script `verify-final-default-parity.py` (uses preserved prior synthetic fixture inputs). Checkpoint/report fully match after removing actual build_identity and dependent bundle_fingerprint only. History matches after removing measured episodes_per_second and eta_seconds only. ES theta/moments/generation/RNG controls, config bytes, outcomes, baselines and manifests match. Best-policy bytes are identical, SHA256 `722790afa6ac55aa07897dbd547c247603627b0239c55447a5bc457f070ce785`.

Actual isolated build ACH identities: pre-change `c82cbe443a6eab66`; final changed `86e4139b3e6281b3`; MiniBAR `c66ab00f98ca2d39` in both. This is focused synthetic legacy parity; root owns separately qualified merged/release/native controls. No improvement or promotion claim.

All Cargo commands used debug0/test-debug0/incremental0, at most2 jobs and >=1GiB D: free guards. Rust source mtimes refreshed before cache reuse; final D: free about10.6GiB. All builds/tests stopped; exclusive `runs/ach-809/target` debug cache is returned to root with this handoff.
