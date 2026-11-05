# ACH-1177 report: opening qualification integration review and native-gate handoff

Written for: root, who registers the next finite native contract. Status: delivered for review. No Cargo, World, native episode, `--preview` subprocess or training was run. Offline fake-child tests only.

Independence: I wrote ACH-1162/1167/1168, so I did not review them alone. A fresh read-only reviewer (no prior context) read the executor, ledger, tests and pressure-v2 files and ran the two Python test modules (54 OK). Its findings below are from reading code, not from adversarial runs; every one needs a RED test before it is called a defect. Root's separate Rust review (`runs/ach-1179/independent-review.md`) covers ACH-1164/1093.

## Disposition

- **Executor/binding (Python): no blocker found.** Native calls cannot exceed the single PilotLedger budget through any envelope, crash, resume, preview failure or second executor instance; no consumed failure is refunded; a mismatching or partial preview never reaches conversion; resume keeps the ledger deadline; a sampled result cannot become its own baseline; whole-layout mates are checked. Findings are liveness/accounting and integrity gaps (table below), none of which breaks the budget.
- **Guard (ACH-1164): one blocker before any guard-bearing native gate.** Root's review F1: the narrowed occupation scope reaches `FormationExecutor` but is lost in `CombatPositioner` (Hold gets `movement_limit=None`, slot search uses the broad order region) and in terrain route guards, so a final command can leave the scope (source-derived counterexample: factory-crowded station, destination about (2522,2048) against a 410 scope). This is a defect in my ACH-1164 delivery; I could not reproduce it because root holds the Rust build window (ACH-1179). The fix and its RED test (`guard_scope_survives_runtime_spacing`, final `BotStep.commands`, plus an obstacle-route variant and an outside-scope recovery case) belong to the Cargo window; I have not edited Rust.
- **Layout qualification: a missing piece.** `opening_pilot_executor` refuses unqualified layouts and defines the receipt (`opening-layout-qualification`, schema 1) but nothing produces it, and the checks it records (AR-04 load, AR-05 pathing to every node, AR-06 no rejected orders/stalls) have no purpose-built native mode: `ach-opening` only has `--scenario` (a registered full-horizon run), `--preview` and `--inspect`. A shortlist run can decide AR-04 and most of AR-06 from `result.json` (`rejected`, `unresolved`, `factory_egress.allowed`, job states, `rejected_actions`); AR-05 is only decided for nodes the rolling arm actually visits. Root must either accept that weaker AR-05 or add a pathing probe. I have not written a receipt producer: its acceptance semantics are a root decision, and a receipt must never be fabricated.

## Exact next native gates (recommended order)

| Gate | Needs | Native calls | Question answered |
| --- | --- | --- | --- |
| N0 (no native) | Rust window: ACH-1164 F1 fix with RED/GREEN, ACH-1093 F2 clock-read gating, then freeze executables | 0 | Does the guard scope survive to issued commands? |
| N1 profiler identity | frozen runner + in-module `run_prepared` harness (root-owned); new finite contract | 2 identical-input episodes (profile off/on) on one small frozen scenario, 4 if an independent metrics pair is wanted | Does `ACH_CONTROLLER_PROFILE` leave state hashes, actions and decisions unchanged? |
| N2 whole-layout qualification | frozen `ach-opening`; layout manifest `runs/ach-1136/opening-layouts/manifest.json` sha256 `fc76a279d557d33a80d6dc5a5981e49c18638e397379254ee0de3b1fa2a648e6` (status `unqualified-proposal`); receipt producer (root) | 6 full-horizon runs: its own shortlist, 3 non-held-out layouts x 2 orientations, rolling arm, recorded seeds; 2 more validity-only loads if the plan includes the held-out layout | AR-04/05/06 for every orientation in the plan |
| N3 pressure-v2 stage 1 | frozen `ach-opening`; N0 recommended first (the guard escort is part of the fixture); refreshed receipts | 3 (calibration, off, on), 3 captures; stage 2 adds 2 compact repeats only if both pressure cases are `conditions_created` | Does the fixture create the intended pressure? Not a policy test |
| N4 first real learning pilot | N2 receipt; three frozen executables (`ach-opening`, `ach-opening-evidence`, `ach-opening-learn`); a plan whose contract ids embed the real hashes; initial checkpoint | smallest meaningful: one whole layout, both orientations, same seed and focal side: 2 Teacher references, 2 learning episodes, 1 optimizer update, 1 greedy evaluation, plus exact-resume check (no extra native call) | Do reference, sampled conversion, update and exact resume work on real output? |

Recommended first physical gate: **N2** (it unblocks N4, the only path to learning) in parallel with **N1** (tiny, independent). N3 does not block N4 and can wait for N0. Be aware that the layout manifest has only 2 train layouts and 1 selection layout: a pilot is a mechanism check, not a training set.

### Pressure-v2 (N3) concrete inputs
Case files, all under `examples/bar-opening/pressure-v2/`: map `ff2e8a27...`, `acceptance-criteria.md` `037039a9...`, `qualification-proposal.json` `28a50841...` (max 5 calls, 3 captures, executable hash to be supplied), `preview-receipts.json` `4e7c74ff...`; case config hashes `e175d09b...` (calibration), `39fe86ad...` (off), `48dd8298...` (on), `4d2a5551...` (off repeat), `2290fa3e...` (on repeat). Commands:

```powershell
python -I examples\bar-opening\pressure-v2\pressure_v2.py check --strict            # fails until receipts are refreshed
python -I examples\bar-opening\pressure-v2\pressure_v2.py preview <frozen ach-opening.exe>   # pure, refreshes receipts incl. case_sha256
python -I examples\bar-opening\pressure-v2\pressure_v2.py launch-check <frozen exe> <case-id> # before EACH native call; nonzero = do not launch
```
Then `ach-opening.exe --scenario <case> --out runs/<new>/<case> --qualification <registered manifest>`, order: calibration, risk-off, risk-on. Classification only by `acceptance-criteria.md`.

### One global budget
The executor writes a one-call qualification envelope per invocation (native requirement); the reviewer confirmed each envelope is bound to a `reserve_call` in the single PilotLedger before launch, gets a fresh directory and native ledger, and cannot be reused. The executor does not pin which plan directory is "the" ledger (finding P2-1), so root should record the start-event hash of the one real plan directory in the authorization block.

## Changes made in this task (Python only)

`examples/bar-opening/pressure-v2/pressure_v2.py`, `acceptance-criteria.md` (regenerated), manifest (regenerated), `tools/test_pressure_v2.py`: receipts now carry `case_sha256` (new `preview` runs write it; the existing receipts do not, so `check` lists them as UNBOUND and `check --strict` fails until refreshed); new `launch-check` pre-launch gate (fresh preview must equal the registered `inputs`/`wind`/`sides`, runs the effective-plan invariants, reports the path-specific `plan_sha256` as informational); criteria now name the enforcement point, the N2/N3 data source for compact runs (`unobserved:no_progress_data`, decided from field presence, not outcome), a calibration gate (`uninterpretable:calibration_failed`) and the no-rerun policy (`infrastructure_failure`). These criteria edits precede any native observation. Tests: `test_pressure_v2` + `test_opening_pilot_preparation` 61 OK (7 new). I did not touch `opening_pilot_executor.py`.

## Reviewer findings on the executor, not fixed here

| Sev | Where | Gap | Minimal fix |
| --- | --- | --- | --- |
| P2 | executor 659-667; plan 121-136 | Budget is "this directory's calls.jsonl"; the spec does not pin the ledger start event, so re-running `write_plan` or copying a plan directory yields a fresh budget (and copied journals keep absolute paths) | root pins the start-event hash in the authorization block; preflight refuses others |
| P2 | executor 1208, 1319-1341 | `_adopt_reference` adopts a crash-leftover `evidence.json` without re-validation or a journaled hash | journal the evidence sha256 in the `outcome` event; re-run `_validate_evidence` on adopt |
| P3 | 1310, 773-784, 952-958 | a reference call failing inside `_register` or during preview writes neither `registered` nor `preview_failed`; the retry reuses the invocation id and the ledger permanently refuses it (no overspend, reference dead) | count the attempt at reservation |
| P3 | 1336-1339 | crash between writing `references/<key>.json` and `reference_cached` makes adoption raise a permanent collision | journal an existing valid, matching file |
| P3 | 886-895, 1222-1229 | crash after `fail` but before `slot_failed` events makes resume call `fail` again, spending another slot or sticking | put the episode ids in the intent's `expect` |
| P3 | 1208-1214, 1570-1572 | crash after `outcome` before `episode_ready` leaves the episode `registered` with its slot unspent and skipped by `resolve_orphans` | reconcile from `outcome.json`/`evidence.json` or fail explicitly |
| P3 | 954, 1539, 1552 | orphan/registration-failed calls under-count preview and `qual/` bytes | use the same `measure()` |
| P3 | 1170, 1536 | `launched` is journaled after `Popen`; a crash leaves a live child with `pid=None` | journal launch intent first |
| P3 | 1447-1466 | `update_batch` does not compare previewed `sides`/`wind` of the reference with each sampled call | compare them |
| P3 | 594-610 | a line-boundary truncated journal still has a valid chain; no external anchor | document (same-user model) |

None can exceed the global budget. P2-1 and P2-2 should be fixed before a multi-session pilot; the P3 liveness items before an unattended one. Each needs its own RED test and a claim before I edit the executor.

## Not claimed
No native behavior of the executor, guard, profiler or fixtures is established. No result supports a pressure, tactical or learning claim.
