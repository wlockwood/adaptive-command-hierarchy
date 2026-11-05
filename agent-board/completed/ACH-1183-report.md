# ACH-1183 report: opening executor restart integrity and liveness

Written for: root, who reviews and physically qualifies the executor. Status: delivered for review. Python only; fake children and temp directories; no Cargo, native, World, optimizer or old-run change. This is not evidence that unattended training is ready: it removes the specific restart and accounting windows the independent reviewer found in ACH-1177, each reproduced first.

Files: `tools/opening_pilot_executor.py`, `tools/opening_pilot_plan.py` (one additive read-only method), NEW `tools/test_opening_executor_restart.py` (30 tests), the shared fixture in `tools/test_opening_pilot_executor.py` (passes the registry test seam). Commands: `cd tools && python -m unittest test_opening_executor_restart test_opening_pilot_executor test_opening_pilot_preparation test_opening_pilot_plan` (124 tests OK, about 80 s). Each window below was RED on the unmodified code before its change.

## P2 findings

| Concern | Reproduction (RED) | Change |
| --- | --- | --- |
| 1. Global budget identity | A copied plan directory and a second `write_plan` under the same authorization both opened a fresh executor with no refusal. | Execute mode pins the contract to an installation-managed registry (`DEFAULT_REGISTRY_DIR` = `<checkout>/runs/pilot-authorizations`; a spec that names `registry_dir` is refused `bad_spec`; the only override is the `PilotExecutor(registry_dir=...)` test seam, which must stay outside the plan directory; `contract_id` must be file-name-safe). On first open an exclusive record `<registry>/<contract_id>.json` is created binding the canonical plan directory, the plan contract hash and the ledger start-event hash; every later open must equal it or is refused `authorization_ledger_mismatch`. The journal records `authorization_pinned`. CheckOnly never touches the registry. |
| 2. Reference adoption | A swapped leftover `evidence.json` was adopted as the Teacher baseline; an internally inconsistent one too. | The `outcome` event now journals `evidence_sha256`. `_adopt_reference` requires that digest (else `reference_evidence_unverified`), equal bytes (else `artifact_drift`), the registration hash from the journal, and re-runs `_validate_evidence` against the stored registration and binding before caching. |

## Resume windows

| Window | Reproduced | Change |
| --- | --- | --- |
| Attempt consumed before registration | After a failure inside `_register`, the retry reused id `ref-...-a1` and the ledger refused it forever. | The attempt count is `max(journal attempts, ledger reservations with the id prefix)`; the ledger gained read-only `reservation_ids()`. The attempt limit counts the unregistered failure. |
| Cache file written, event lost | `_adopt_reference` hit `FileExistsError`, a permanent `reference_identity_collision`. | If the file is byte-identical to what would be written it is journaled as cached; a different file is still a collision. |
| Optimizer `fail` completed, `slot_failed` lost | `resolve_orphans` ran `fail` again; the optimizer refused (stuck), or another episode's slot would be spent. | The `fail` intent now carries its episode ids; settlement skips slots a completed `fail` already covers and only journals `slot_failed`. |
| Outcome journaled, episode event lost | The episode stayed `registered` with its slot unspent; `resolve_orphans` skipped it. | `resolve_orphans` reconciles from the verified bytes: success is checked against the outcome's evidence digest, the registration digest, the binding and `_validate_evidence`, then `episode_ready`; failure or any mismatch gives `episode_failed` (reason `reconcile_failed: ...`) and its slot is settled exactly once. Nothing is re-run. |
| Preview and side-file bytes | A registration failure after a written preview was charged 0 bytes; an orphan was charged only `out/` and the log. | One `call_bytes(inv)` (output, log, preview files, qualification side files except the manifest) is used for early failure and orphan accounting. |
| Reference versus sample plan parity | Different previewed `sides` reached the optimizer. | Bound specs: `update_batch` compares the retained previews' `sides` and `wind` of each episode with its Teacher reference and refuses `plan_parity` before any optimizer call. |
| Live child without a recorded pid | A stop after Popen but before the pid record made `resolve_orphans` treat the child as dead. | `run_owned(before_launch=...)` journals `launching` immediately before Popen. A call with `launching` but no `launched` pid is resolved only when the operator names it in `resolve_orphans(acknowledge_unknown_pid=[...])` (`orphan_pid_unknown` otherwise); a call that never reached Popen still resolves automatically. |

## Migration and refusals
- A spec whose `authorization` block contains `registry_dir` is refused at load (`bad_spec`); specs without any authorization block still pass CheckOnly and are refused for execute (`unauthorized`) as before. A legacy `outcome` without `evidence_sha256` is never adopted (`reference_evidence_unverified`); it needs a root decision, not a silent re-run.
- Moving a plan directory is refused by design; the registry record must be removed by the authority that created it.
- Test fixtures pass `registry_dir=` to `PilotExecutor` instead of putting anything in the spec.

## Not reproduced, not changed, or limits
- The journal and ledger hash chains still accept a line-boundary truncation; no external anchor exists (same-user threat model, documented here, unchanged).
- The `launching` marker covers native children only; the evidence and learn tool calls are short bounded children whose pids are not journaled before launch (unchanged).
- Windows read-only attributes remain advisory immutability; hash checks catch edits.
- Fake children prove ordering and accounting, not real native behavior. A small real adapter/update/resume pilot remains root-owned under a new budget, after genuine layout qualification. Unattended training is not claimed ready.

## Root follow-up (2026-11-02), all three reproduced RED first

1. **Preview identity before parity.** Editing only the sampled episode's retained `preview.json` to match its reference passed `plan_parity` and reached the optimizer. `update_batch` now loads each preview through `_retained_preview`, which requires the journaled registration digest and then the registered `plan_binding.preview.sha256` (`plan_binding_mismatch` / `artifact_drift`) before parity is evaluated; unedited previews still update, including after a restart.
2. **Launch skipped at the deadline boundary.** A call whose clock passes the reservation deadline after registration was charged 0 bytes although a preview (877 bytes in the reviewer's case) was retained. `_run_registered` now charges `call_bytes(inv)` in that branch; the call and episode stay spent and the outcome stays `wall_timeout`.
3. **Registry location.** The per-spec `registry_dir` is gone: a spec naming it is refused, and the registry is the fixed per-checkout `runs/pilot-authorizations` (`ex.DEFAULT_REGISTRY_DIR`) with a constructor test seam that must remain outside the plan directory. Reproduced and covered: a copied plan directory and a regenerated plan are refused (`authorization_ledger_mismatch`), ordinary same-plan resume works, a spec cannot redirect the anchor.

**Scope of the claim.** This binds one contract id to one plan directory and one ledger start inside one installation. It is not authenticated authorization: no signature or external service exists, a same-user process can edit source, delete a registry record or the plan directory, and a different checkout has its own registry. The authorization block's bytes are still part of the frozen spec; only the anchor moved out of it. API implications: `PilotExecutor(..., registry_dir=None)`; `DEFAULT_REGISTRY_DIR`; specs carrying `authorization.registry_dir` from the first delivery are refused and must drop the key.
