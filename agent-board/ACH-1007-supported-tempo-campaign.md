# Finite supported-tempo campaign: completed

**Result October 22:** both optimizer seeds completed 64 generations, with all four owned trainer and outer exits zero and all qualification boundaries passing. Total optimization work: 26,136 episodes. Seed 67's saved best appeared at generation 10: original six-Raid time 6,676 ticks, versus the 6,777-tick common warm start; seed 73's best appeared at generation 7: 6,698 ticks. Both retain six losses, all ten original goals, and the four exposed stress cases. There is no automatic extension beyond 64. Fresh [diagnostics](ACH-1014-fresh-diagnostics.md) subsequently found a westbound regression in the fastest policy, so familiar-case gains alone do not justify a day-long extension. The [broader study](ACH-1015-diverse-training.md) owns the next work.

The earlier launch command was `./runs/ach-1007/start-training.ps1`. It is for first launch; do not rerun it against this completed campaign. Final receipts are under runs/ach-1007/chunk-finals; immutable models/checkpoints are under snapshots/seed67-g064 and seed73-g064. The read-only watcher can keep polling after completion; generation 64 with no trainer process means the bounded run ended, not that optimization is still working.

Running these commands in the user's own PowerShell terminal does not require a Claude Bash tool permission rule.

The original preparation brief below records the earlier unbound state; the update above supersedes that launch status. Existing budgets, scenario/model identities and qualification gates remain unchanged.


Prepared only in `runs/ach-1007`; **no training, compact readiness/qualification, full replay, build or source/cache edit was launched**. New1009 prerequisites are pending, so no campaign binding/authorization exists. The old1005 initializer timing failure remains preserved and unwaived; Supported initializer is not qualified.

Concrete first scope: two fresh optimizer seeds67/73, sequential32-generation chunks, common archived safe model `models/platoon/safe-tempo-review-2026-10-21.json` SHA256 `9ac634f50863079c268c8f2794f207036b6a61e23f1163e320b8d556b6341b17` (not formation232). The same12 optimization geometries/goals/seeds/resources from993, with the sole explicit scenario-field addition bots[0].station_recovery="supported"; side1 unchanged and resources byte-identical, P16/sigma0.01/LR0.003/workers2. All missions/rewards/deadlines, masks and original external initializer/C1 plus same-policy995 caps remain. Hard ceiling128 generations per seed;64/128 root reviews, no automatic next chunk or day extension.

| Target per seed | Episodes per seed, including its12 actual fresh reference episodes | Both seeds |
|---:|---:|---:|
|32|6540|13080|
|64|13068|26136|
|96|19596|39192|
|128|26124|52248|

Later chunks resume the exact existing ES/reference/evidence/count state and add6528 episodes each, with no fresh reference. Fresh initialization counts12 per seed, not12 per chunk. The common safe model is the internal baseline; actual qualified-source reference observations can tighten budgets/clocks, but may not silently replace the original external caps.

## Explicit readiness gap before campaign launch

A qualified source-bound passing1009 matrix (Disabled initializer+safe20 exact995 parity, plus Supported safe10 exact1005 parity), passing1006 stress retention, and actual full participation replay with allocated/usefully firing diagnosed pawn and acceptable spacing are required. The archived source/executable/input closure must still match at binding and every chunk. No995 runtime is silently reused for the new executor.

Also prepare exactly **two** separately authorized readiness compact calls on the existing translated z+128 training case, seeds7/19. Old safe loss caps2/1 and first-success1128 each are retained as comparison data. `warmstart_readiness.py` verifies actual learned f32/schema transport, exact expanded configuration/resource/new-build identity, goals/actor/errors/clocks and loss caps. Combined with the already qualified1009 Supported-safe original-ten outcomes, require all12 eligible first-success sum<=10729 and original six-Raid<=6819. It records all12 logical observations, with2 actual new calls and10 reused cells, before accepting a fresh training reference. Both seeds' new actual reference rows must reproduce those same losses/clocks/identities. These are existing train cases, not extra stress variants, and the later24 training reference episodes remain counted independently.

No readiness calls have run. Its authorization schema is task="ACH-1007 warmstart2 readiness", authorized/native_capacity_clear=true, manifest_sha256, script_sha256, matrix_final_sha256. Root owns the concrete scope review and authorization. The script stops if the source matrix has not passed.

## Existing supervision and finite chunk interfaces

- prepare.py freezes inputs/configs and declares caps/counts. validate_preparation.py passed pure AST, exact case/model byte, wrong-model/order, clock and parent-directory checks. A pure aggregate regression accepts stress4902 and refuses4903 even when every individual cell is otherwise valid.
- bind_ready.py accepts actual1009 default/Supported source-matrix, stress-retention, participation review and two-case warm-start readiness evidence; binds the qualified trainer/runner/source closure and creates eight outer-job specifications. It cannot bind while the matrix fails. Receipt adapters use minimal fields documented below; no new optimizer/source feature is required.
- chunk.py runs exactly one authorized seed/target, never the next. Root supervises the outer from outer-jobs/seed67-g032.json etc into outer/seed67-g032. The chunk uses the existing owned trainer supervisor under processes/seed67-g032. Training parent creation is explicit. Other native/outer work must have ended before another chunk can start.
- finalize_chunk.py --seed67 --target32 closes actual trainer0/owned outer0 (outer2 for a completed qualification regression), all actual cell receipts and final source/runtime/input closure, writing chunk-finals/seed67-g032.json. A later chunk requires the preceding final receipt; any failed boundary blocks continuation. Targets above64 also require both seeds' actual64 finals and a root-64-review.json allowing128, whose hash is authorized by root.

At a32-generation boundary, **changed saved safe policy bytes** trigger ten original compact calls. Their loss caps remain min(SAMEpolicyold995,formation232,C1), with goals/actor/error/clock checks and six-Raid<=6819. An actual safe external gain relative to the current-source common initializer (six-Raid6777 if1009 reproduces1005) triggers four1006 stress calls. Preserve every individual stress delay relative to both995 and the current-source warm baseline; require all per-cell gates **and aggregate first-success sum<=4902**. No automatic full capture. If the initial model is unchanged, cite the bound1009 Supported-safe/1006 baseline qualification explicitly; do not invent fresh qualification or charge repeated old logical cells as new native work.

Maximum first-scope new work is2 readiness +52248 optimization +80 original qualification +32 stress qualification =**52362** calls/episodes. Qualification is conditional, so actual work can be smaller and is recorded per chunk. No reference/script/source identity is reset to continue; no raw development-best or ES center replaces the safe incumbent. Save immutable checkpoint/reference/evidence/safe-model snapshots at each32 boundary.

## Binding/authorization contract for root review

`bind_ready.py --stress-retention PATH --participation-review PATH --warmstart-two runs/ach-1007/warmstart-readiness.json --confirm-ready` reads the qualified1009 matrix files. Stress receipt requires passed=true and four cells with case ID, actual_exit_code0, metrics path/hash. Participation review requires passed=true, actual_capture_exit_code0, allocated_and_fires=true, spacing_review_passed=true and matching model_sha256/runner_sha256. These are root-reviewed actual receipts, not prospective claims. Final root receipt formats can be reconciled while this preparation remains unbound.

Campaign authorization: task="ACH-1007 finite supported tempo campaign", authorized/native_capacity_clear=true, manifest_sha256/readiness_sha256, allowed_chunks (explicit IDs) and outer_job_sha256 map. For96/128 additionally review64_sha256. Root can authorize only the initial four32/64 chunks, review actual results, then decide whether to allow the remaining scope. No user permission question or automatic campaign extension is introduced.

Manifest SHA256 `5362c79a637e2b01e5c9b9a0d384199b16afe5289d053fb35a92c163e02ccfb2`; pure validation SHA256 `cd6f0ec459754348fb40bff3cc98994fc1e20d8ebc147238eae1170c82bcd331`; two-case readiness script SHA256 `70cb0a10e0416ee5f659ae00b7932f32334abe03975c0af2ef473f1772a93558`. Old unbound pre-readiness metadata is preserved under preparation-history. All candidate bindings, process directories and training outputs remain absent.


Mode revision: campaign scenarios, original-ten qualification scenes and four stress scenes now explicitly select Supported for side0 only. Root's new opt-in feature must preserve Disabled default parity separately; the failed1005 initializer/Supported result is not reclassified as a pass.1009's actual Supported-safe6777 outcome becomes the improvement reference only after reproduction. All original initializer/C1 and same-policy995 casualty gates remain unchanged. Prior pre-Supported preparation scripts, manifests and generated inputs are preserved under preparation-history/before-supported-mode. No new runtime has been bound or run.
