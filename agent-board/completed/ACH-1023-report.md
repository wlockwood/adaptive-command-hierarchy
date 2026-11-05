# ACH-1023 review report (Claude, 2026-10-25)

Scope: independent source review of the committed ACH-1019 to ACH-1031 training changes named on the [task page](ACH-1023-training-readiness-review.md): v2/v3 policy interface and runtime dispatch, `safe_tempo` deterministic adoption, equal-infeasible-key reward tie-break, pending-generation journal recovery, the Python campaign supervisor, and the new curricula's portability. Review only. **No Cargo, native, training, product-source or frozen-input change was made by me.** Everything below is from reading source and tests; I did not run the Rust test suites, so nothing here confirms root's reported 691 passing tests.

## Findings, most severe first

### F1 (Low to Medium): a campaign waits forever on an orphaned launch and ignores its own wall/disk limits while waiting

- Source: `tools/run-safe-campaign.py:420-437` (`_run`, pending branch), `receipt()` 346-370; `tools/supervise-training.py:154-173` (`launch_job` records only the helper PID in `supervisor-launch.json`).
- The wall-time and low-disk checks run only when no chunk is pending (438-442) or when a pending folder does not exist yet (427-433). Once the folder exists, the loop is "receipt is None, status `pending_receipt`, sleep, repeat".
- Counterexample: launch a chunk, then terminate the hidden worker (or reboot). The child may run on or die, but no `final-process.json` is ever written. `resume` reaches the same branch again: the folder exists, so there is no relaunch (correct), and the controller then polls forever. `max_hours` is never reported as exceeded and there is no operator-visible "orphan suspected" state.
- Existing test `test_ambiguous_pending_directory_is_never_relaunched` (test_run_safe_campaign.py:260) asserts the no-relaunch half and escapes the loop by raising from the injected sleep, so the unbounded wait is accepted by the tests, not exercised as a failure.
- Fail-closed no-relaunch is correct and should stay. Suggested hardening (not authorization to change): once elapsed wall exceeds `max_hours * 3600` plus a declared grace while a receipt is missing, set `stage` to a distinct `failed` stop reason such as `unreconciled_launch_past_deadline`, never kill or relaunch anything, and surface the helper PID and start/prelaunch receipts in `status.json` for the operator. Add a test with a fake clock past the deadline and a pending folder with no receipt.

### F2 (Low to Medium): a stale bootstrap `search-policy.json` remains next to the certified `safe-policy.json`

- Source: `safe_tempo.rs:1101-1129` (`publish_commit`), `1037-1041` (`commit_payloads`), `636-650` (`validate_checkpoint`).
- `publish_commit` removes `safe-policy.json` when it writes `search-policy.json` (1123-1125), but no code removes `search-policy.json` when a feasible incumbent first publishes `safe-policy.json`. The transition infeasible to feasible is the only one that exists (`improves_safe` never regresses), so it is the one that matters.
- Counterexample (source-derived, not executed): `allow_infeasible_reference: true`, generation 1 adopts an infeasible bootstrap (writes `search-policy.json`); a later generation adopts a feasible candidate (writes `safe-policy.json`). Both files now exist; `validate_checkpoint` reads only the active one, so the stale file is never detected. The existing tests assert the file's presence while infeasible (tests/safe_tempo.rs:161, 449) and its absence of `safe-policy.json`, but none covers the transition.
- Impact: the certified artifact is correctly named and correctly bound, so there is no false certification. The risk is a consumer or human preferring `search-policy.json`, or a later tool that treats "search-policy exists" as "still bootstrapping" (docs/BOUNDED-TRAINING.md:23 describes it as a bootstrap diagnostic). Suggest unlinking `search-policy.json` in `publish_commit` when publishing `safe-policy.json` (mirroring 1123), rejecting coexistence in `validate_checkpoint`, and a transition test. The same atomic recovery ordering already protects the removal because it is part of the journaled publish.

### F3 (Low): `safe-tempo-history.jsonl` is outside the journal, so a recovered generation leaves a permanent gap

- Source: `safe_tempo.rs:800-808` and `947-955` append the history line after `persist`; `recover_pending` (1131-1180) completes the checkpoint but never writes the missing line. `watch-safe-tempo.py` reads history (lines 177-189) and notes torn lines, but not missing generations.
- Counterexample: crash after `persist` returns but before the history append, or crash inside `publish_commit` and later recovery. Resume continues at generation N+1 and history has no record for N, although the checkpoint and progress files do.
- The campaign supervisor reads checkpoint or progress, not history, so campaign decisions are unaffected. Suggest either appending the missing line during recovery (derived from the recovered checkpoint) or having the watcher report history/checkpoint generation gaps explicitly.

### F4 (Low, documentation/interpretation): v2 aggregate features 15 and 16 read "unknown" as "none"

- Source: `platoon_policy.rs:554-590`. `enemies` keeps only current contacts that have a public profile (`profile_for_contact(c)?`) and whose role is Combat and that sit within 512 of a member's exchange range; `enemy_hp` additionally drops contacts without `health_fraction`.
- Counterexample: five radar-only blips with no identity and no health give `enemies` empty, so x[15] = x[16] = 0; x[19] (remembered/ghost share) is 0 because radar is not remembered/ghost; only x[10] (own units with any current contact in range) and x[20] (nearest current contact distance) move. The vector is close to "no enemy force" with no explicit unknown count.
- v2 does honestly flag target health (x[5]) and sight-range coverage (x[7]) and uses no hidden state. v3 adds the missing pieces (enemy identity/cost coverage at v3 index 7 and the unknown-potential-combatant count `count_scale(enemies.len() - enemy_values.len(), 16)` at platoon_policy.rs:409). Schemas are immutable, so this is not a v2 defect to patch; it is a reason to prefer v3 for new training and to say so in docs, and to avoid claiming v2 "marks unknown enemy health honestly" beyond the target-health pair.

### F5 (Info): policy features see the full snapshot, the action mask sees the scout-free platoon view

- Source: `runtime.rs:1253-1308`: `model_features(model, order, full, ...)` uses `full`, while `action_mask_with_raid_plan_mask(order, s, ...)` uses `s`, the snapshot with detached scouts removed. `features_v2_extra` builds `observers` from all live units (platoon_policy.rs:430), so detached evasive scouts' sight ranges enter x[7] to x[9].
- This may be deliberate (scouts are real legal sensors for the platoon) and it only matters when evasive scouting is enabled together with a v2/v3 model. It should be stated in the scouting docs and covered by a test that fixes the intended behavior, because it changes a trained model's inputs when scouting is toggled.

## Checked and found consistent (by reading; not run)

- **Named exploration scales** (`feasible_search.rs:102-139`): parameter layout verified against the forward pass (`policy.rs:64-104`, bias first in each row). Input-weight sigma indexes `row*(inputs+1)+1+index` for every first-layer row (all action rows when `hidden == 0`); output-bias sigma indexes `offset + action*stride` with stride `inputs+1` or `hidden+1`. RNG consumption is independent of the scales (noise is one Gaussian per coordinate, scaled afterwards), so named scales and the pair multipliers do not perturb the stream; the tests assert bit equality and the exact 150x ratio.
- **Config hygiene**: duplicate scale names are rejected at deserialization (`unique_scales`), zero/negative/nonfinite scales and unknown action names fail validation, and defaults serialize without the new fields.
- **Deterministic adoption** (`safe_tempo.rs:238-263, 872-935`): feasible candidates need strictly lower `timing_ticks` than the incumbent, so ties keep the incumbent and earlier index; the infeasible reward tie-break fires only when `candidate == incumbent`, `!candidate.feasible()`, and the reward sum is strictly larger; the winner scan and `consider()` pick the same feasible candidate, so the Adaptive center always equals the adopted model, which `validate_checkpoint` re-derives (688-710).
- **Reference preservation invariant**: with per-case loss caps (enforced by `run_new` and `validate_checkpoint`; aggregate cap with `safe_search` is refused), `feasible()` implies every row has zero violations and `losses <= reference.losses`, which is exactly `bootstrap_preserves_reference`. `consider()` therefore cannot adopt a feasible candidate that the bootstrap guard would reject.
- **Never certifying an infeasible reference**: `commit_payloads` selects `safe-policy.json` only when `safe_key.feasible()`; infeasible incumbents are always `search-policy.json`, and the progress text states bootstrap/diagnostic use.
- **Journal recovery** (`persist`, `publish_commit`, `recover_pending`): hashes every payload before use; requires current checkpoint equal to the pending next checkpoint, or equal to the recorded previous one with identical build/reference/bundle/inputs and exactly one generation of advance; a missing checkpoint is accepted only for generation 0 with no previous hash; validates before the first write; checkpoint is published last, so a hash-equal checkpoint implies all derived files were published.
- **Migration exactness** (`platoon_policy.rs:253-318`): `upgrade_model_v2/v3` copy each first-layer row prefix and the whole output layer by offset, append zero columns, refuse v3 to v2 downgrade; `validate_model` pins the exact input-name sequence per schema. Existing logits are preserved when new columns are zero.
- **Supervisor containment and binding** (`run-safe-campaign.py`): all paths pass `inside()` after `resolve()` (junctions leaving the root are rejected); inputs and the helper are hashed at plan time and re-verified before each launch; the pending job must equal the frozen command; child success requires an owned `Popen.wait()` receipt with image identity not false; an exact chunk target and monotone counters are checked; strict key regression raises; equal-key progress is accepted only with the reward tie-break. A failed child is permanent (resume returns the stored failure).
- **Curricula portability**: `bar-extended-platoons` (25 JSON files) has no absolute or run-directory references and relative `../inputs/*` resource paths; `bar-retention-guards` (27 files) has one `runs/ach-1019/frozen/initial-policy-v2.json` string in `source-index.json` (`baseline_model`) which is provenance only, since the test binds the SHA-256 and `/runs/` is gitignored; its directory-local `.gitattributes` (`*.json -text`) and the root rules freeze CRLF bytes. Older `bar-diverse-platoons/split-manifest.json` still points at `../../runs/ach-1007/...` (pre-existing, not part of this change).

## Not verified

- Anything that needs execution: the Rust and Python suites, native default parity (80/80), the 691-test count, strict Clippy.
- E3 isolation and original-guard qualification were not re-checked; this review does not certify any policy.
- I did not examine `gradient_training.rs` (4,891 lines) or `reward.rs`/`safe_tempo.rs` beyond the targets above; the completed ACH-1021 and ACH-1024 task pages are the record for those paths.

## Suggested follow-ups (none authorized here)

1. F2: unlink-on-transition plus a transition test (smallest, clearest defect).
2. F1: bounded, non-destructive unreconciled-launch stop reason with a fake-clock test.
3. F3: recovery-time history backfill or a watcher gap report.
4. F4/F5: documentation notes; add a pinned test for the scout/feature interaction before enabling both together in training.

## October 30 implementation delegation to Claude

Current authorization supersedes the historical review-only restriction: fix confirmed F1 orphaned pending_receipt handling in tools/run-safe-campaign.py and F2 stale search artifact handling in crates/ach-train/src/safe_tempo.rs. Use an independent helper. No new optimizer/reward/sensor behavior. Orphan uncertainty must fail closed while original deadline/disk limits remain active; successful safe publication must not leave a misleading stale search artifact. Preserve old schema caveat and all frozen evidence. Own those two files plus focused tests; root owns shared Cargo -j2 in runs/ach-809/target. Pure Python tests may run; send Rust RED command for root execution before source fix. Deliver report and current test results, no native calls/commits.
