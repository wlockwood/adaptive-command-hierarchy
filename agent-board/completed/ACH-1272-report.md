# ACH-1272 report: bounded opening timing campaign runner

Status: DELIVERED FOR REVIEW. Nothing real was run. No Cargo, no native/World, no real converter, learner or optimizer, no commit/staging. Fake children only. Claude worker `board_1272`, 2026-11-13.

## Files written (all new)

`tools/opening_timing/`: `__init__.py`, `util.py`, `clock.py`, `contract.py`, `credit.py`, `process.py`, `store.py`, `compaction.py`, `engine.py`, `cli.py`, `fakes.py`, `test_support.py`, `test_contract.py`, `test_credit.py`, `test_compaction.py`, `test_engine.py`, `test_cli.py`, `fixtures/example-spec-native.json` (placeholder paths, not a contract), and this report. Nothing else was touched; `git status` shows only `?? tools/opening_timing/` plus this report. Stdlib only, Python 3.10, always `python -B`.

Reused by import (read-only, unedited): `overnight_fixed_training.make_awake_clock/persist`, `resilient_training_state.Journal/OutputLock/reserve`, `resilient_training_process.OwnedProcess` (gated activation wrapper plus Windows Job Object).

## What it does

One finite campaign = `R` rounds of on-policy collection, one learner update each, then a locked candidate and a final paired evaluation.

1. Per round: Teacher references (fixed Teacher actor, update 0) -> `ach-opening-learn reserve --count n` BEFORE any Sampled call -> Sampled calls with the current actor (update `r`) on the same physical seed/template -> credit-presence precheck -> one `ach-opening-learn update` -> new actor/checkpoint pins.
2. After the last update the final checkpoint is locked as candidate (`candidate_rule: final_checkpoint`, the only rule). Only then do final Teacher references and Greedy candidate calls run. A final-role slot cannot obtain an actor before the lock, and optimizer/credit code accepts only train-role Sampled records.
3. Per call (one spent native attempt): scenario bound from an unbound template (physical `seed` and separate `investment_policy.seed`), durable precharge, `native --preview` compared with the frozen preparation preview (including the covering-plan digest, as the pilot's preview_validation does), registration before any World, `native --scenario --out --qualification`, external owned raw audit, real `ach-opening-evidence convert`, then episode validation, raw-row vs converter-row equality (side/tick/mask/action/behavior plus f32 inputs and logp), and `accepted.json`.
4. Canonical order is slot order (round-major: Teacher refs, Sampled; then final Teacher, final Greedy). Launch and precharge are in that order; completions may arrive in any order; optimizer files, references and credit pairs are assembled by slot, matched by pair key.
5. First failure stops the campaign: siblings are terminated through their owned trees and marked interrupted, unlaunched slots are retired, a reservation with no update is consumed once through `learner fail`, and `terminal.json` is published (charged + retired = scheduled, refunds 0, retries 0, `promotion: false`). A second `run` on the same root is refused (no resume, retry or adoption).
6. Disk: validated acceptance is committed, then `<case>/result/` (the raw native output) alone may be removed, only inside `<root>/cases/`, only if the owned writer tree is proved terminal, the slot is not a selected diagnostic/pinned case, and the audit shows no unknown/failed coverage (`hold_keys`, false outcome gates, missing keys). `compaction.json` records every discarded file with sha256 and `raw_replayable: false`; held cases keep raw and are counted against `max_raw_hold_cases`; exceeding it stops the run instead of relabeling. Scenario, qualification manifest and ledger, registration, precharge, attempt records, audit summary, converter evidence, receipts and scores are always kept.
7. Teacher reward cache: refused. `reference_cache` must be `{"enabled": false, "proof": null}` (disabled, clearly gated extension point; default recollects every reference). Nothing is derived from old actor JSON.

Every experiment input is an explicit contract field with no default: seeds (train physical, Sampled action, Teacher/Greedy action, final physical), the PPO file (epochs, minibatch, advantage scale/clip, clip, entropy, rates, tolerances), the reward file (every coefficient), credit thresholds, KL limit (or explicit null), budgets (`max_native_calls`, `max_updates`, `max_learning_episodes` must equal the derived schedule), workers (max 8), per-child allowances, byte caps, free floor, ledger cap (checked against a whole-state-journal forecast), offset-bearing `train_cutoff`/`final_cutoff` (future, ordered, within seven days, same rule as `preparation_settings`), retention lists. Worst-case storage is computed from declared caps only; unknowns are never assumed small.

## Exact CLI (run from `d:\code\BAR\adaptive-command-hierarchy`)

```powershell
python -B tools/opening_timing/cli.py prepare --spec ABSOLUTE/spec.json --out runs/NEW-campaign
python -B tools/opening_timing/cli.py check   --root runs/NEW-campaign --contract-sha256 <printed sha256>
python -B tools/opening_timing/cli.py run     --root runs/NEW-campaign --contract-sha256 <printed sha256> --review-receipt ABSOLUTE/root-receipt.json
python -B tools/opening_timing/cli.py fake-run --work $env:TEMP\ot-fake-1 --rounds 2 --pairs 2 --finals 2 --workers 2 --inline
python -B tools/opening_timing/cli.py fake-run --work $env:TEMP\ot-fake-2 --rounds 1 --pairs 2 --finals 1     # real owned fake processes
```

`prepare` and `check` launch nothing (tested with `subprocess.Popen` patched to raise). `run` in native mode requires a Root receipt `{"decision": "ACCEPTED_ACH1272_CAMPAIGN_CONTRACT", "study": ..., "contract_sha256": ...}` that binds the exact contract; Root writes it, nothing here does. Fake-mode contracts are only accepted when every tool is the checked-in fake script (sha-pinned) and every result is labelled `FAKE_CHILDREN_NOT_EVIDENCE`. Exit codes: 0 complete, 2 stopped with terminal accounting, 3 refused. `fake-run --faults FILE` takes `{"native": {"call-0003": "exit1_partial"}, ...}` (modes in `fakes.py`).

`fixtures/example-spec-native.json` lists every field with placeholder paths (3 rounds x 4 pairs + 4 final pairs = 32 calls, 8.0 GiB worst-case window, 1.9 MB journal bound). Running `prepare` on it refuses on the missing placeholder files, as it should.

## Verification run (all from `tools/opening_timing`)

```powershell
python -B -m unittest test_contract test_credit test_compaction test_engine test_cli
```

Result: 90 tests, OK, about 68 s (29 + 15 + 11 + 31 + 4). Dotted form from the repo root also works (`python -B -m unittest tools.opening_timing.test_credit tools.opening_timing.test_contract`: 43 OK). Real owned fake processes (Windows Job Object) are used in 4 engine tests (full run, post-failure settlement, hung-child kill, expired cutoff inside launch); the rest use in-process handlers running the same fake scripts, and the script-mode CLI test spawns the CLI itself with `--inline`. Three full fake campaigns also ran by hand: 12 calls inline, 32 calls inline, and 6 calls with owned processes.

Mutation check: 15 deliberate regressions were applied to a temp copy; 14 were caught by the intended test. The survivor (removing the Store's existing-journal refusal) is covered by the identical preflight refusal. One real bug was found and fixed by this process: the abort event that stops sibling workers would also have killed the `learner fail` settlement child under real owned processes (test: `test_settlement_after_first_failure_is_not_killed_by_the_abort_that_stopped_the_campaign`).

Controls and where they live:

| Control | Test |
| --- | --- |
| malformed/different f32 weights | `test_contract` (NaN, Inf, bool, string, f32 overflow, short/long, equal-bits-different-decimal accepted, differing bits refused), `test_engine.OptimizerControls` (learner returns different/short actor, wrong budget) |
| stale actors | `test_credit` (sha, update index), `test_engine` (`stale_index`, `stale_actor`, `actor_for` guard) |
| wrong seeds/source/reward | `test_contract.SeedsAreSeparateStreams`, `test_engine.EvidenceControls` (`wrong_seed`, `wrong_catalog_identity`, `wrong_pair_key`, `wrong_reward_identity`) |
| omitted rows | converter/audit drop forced row, mask drift, each asserted by message |
| failed reservation / update | `OptimizerControls` (no Sampled call after failed reserve; update never repeated/adopted) |
| no credit | `test_credit.CreditPresence`, `OptimizerControls.test_no_actor_credit_...` (reservation consumed once via `fail`) |
| concurrent completion order | `OrderingAndAccounting` (forced out-of-order acceptance, canonical episode/reference order, precharge order, worker bound) |
| partial child outputs | `exit1_partial`, `no_manifest`, `truncate_stdout`: raw kept, never accepted or compacted |
| no automatic retries | per-slot launch counts, no re-charge, second run refused |
| compaction/pinning safety | `test_compaction` (diagnostic, pinned, unknown/failed coverage held and never relabeled, hold allowance, unproved writer tree, interrupted deletion leaves intent, out-of-campaign and link refusals, qualification evidence intact) |
| deadline during durable precharge | `DeadlinesAndResources` (fake clock advanced inside the durable append: charge stays spent, nothing launches, status `DEADLINE_CROSSED_DURING_PRECHARGE`), precharge-commit failure, `OwnedRunner` expired-inside-launch, hung child killed at its awake allowance with tree proved terminal |

## NOT run

Cargo, any real `ach-opening`, `ach-opening-evidence`, `ach-opening-learn`, the real raw audit (`raw_intake_v2.py`), the Rust learner, any World. No real-size file, no FNV of a real executable, no multi-hour soak, no sleep/suspend test of the awake clock, no non-Windows run. `check --deep` is untested against a large file.

## Interfaces: verified from source vs inferred

Read from Rust source (not executed): learner CLI flags and `reserve/update/fail --out NEWDIR`, checkpoint/receipt field names and budget keys (`ach-opening-learn.rs`, `opening_ppo.rs`), `OpeningPpoConfig` strict fields, converter flags and `OpeningEvidenceBinding`, including the eight required source-identity keys (`opening_evidence.rs`). The runner computes three of them (FNV-1a-64 of catalog, map, native exe) and requires the other five in the spec.

Inferred from pilot Python only: native CLI (`--preview`, `--scenario/--out/--qualification`), preview schema and covering digest, manifest/`result.json` layout, the raw audit's `--proposal/--case/--result/--out` interface and its `structural_valid/outcome_gates/original_rows` output (proposal assembled as in `controller_v5.py`), template field names (`investment_policy_per_side`, `adaptive_economy_per_side`, ...). The fakes mirror these guesses, so passing tests prove consistency with my reading, not compatibility. Real-Rust-converter compatibility is unverified.

## Choices the pilot forced

- No resume: a pilot-style closed ledger. Each scope is fresh.
- Teacher episodes use a separate pinned Teacher actor (pilot used the initial actor); Teacher and Greedy episodes embed an actor because the converter binds one.
- Credit precheck mirrors the pilot's presence gate (eligible nonforced Sampled rows, nonzero clipped advantage, nonzero first-batch gradient, pair-key and physical-seed spread) but does NOT reproduce Adam/shuffle/epochs; the Rust update is authoritative and probes judge its actual effect. The pilot's pinned `epochs==1/minibatch` assertions were dropped because epochs are now an explicit input.
- Optimizer operations use `final_cutoff` as their wall deadline (they are settlement-sized), native calls use their phase's cutoff.
- A valid sibling call terminated by a first failure is marked interrupted, not retained as evidence.

## Limits and unverified

- Audit-hold detection is a heuristic over contract-listed `hold_keys` (status/verdict/state words unknown, fail, failed, hold, incomplete) plus false outcome gates; the real audit's forecast/coverage schema was not inspected.
- Journal rows carry the whole O(slots) state; size is bounded by a prepare-time forecast (measured 563 KB for 32 slots against a 1.9 MB bound) and a runtime cap.
- The guard rescans the campaign tree each poll; fine for compacted campaigns, untested at scale.
- `OwnedRunner` relies on `resilient_training_process` (Windows Job Object, or process group elsewhere). Termination proofs were tested on this Windows host only.
- Free-space and window arithmetic is declared-cap based; actual GiB sizing, `compact_case_bytes` and per-call allowances need Root measurement before a contract is reviewed.
- Training-round deadline: an incomplete batch is never used for an update; a cutoff stop retires the rest and settles the reservation.
- Optional Teacher cache is a refusal, not an implementation; the independence source proof, invariance tests and Native comparison remain future work.
- Nothing here shows a learned timing improvement; it is plumbing, accounting and refusal behavior only.
