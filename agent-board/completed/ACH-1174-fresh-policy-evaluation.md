# ACH-1174 Frozen fresh-case policy comparison and native coordination

Status: DONE. Root reviewed delivery on November 1, 2026; historical notes follow.

The user authorizes fresh evaluation and bounded mini-training while source work proceeds. Claim this task. Own only `runs/ach-1174/`, this task page and a new report. Do not edit production source, old campaigns or other board rows. No Cargo. Root reserves opening qualification and source builds; this coordinator may run at most 16 concurrent frozen native evaluation processes.

Campaign: `runs/hybrid-training-20261031T064441800615Z`. Freeze its trainer (SHA256 `a65b96134476788e7f83ed0877a19301c1c7d927ffe8e2fc5a6c0e07a62d3cc5`) and these four actors before any evaluation: starting actor `6de782bfa73575d50a8310fa019e018194b8cd3adf233116aeb136d8887750b2`; selected pipeline v9 candidate `fb05f610e4270c013bc63d16967414fec5505167d0c684cfad776203103a2275`; best batch v24 candidate `4979007b71f5f043b5563b9b507088d1fb17a4dce6f5fad22e51db029902c900`; late fully evaluated pipeline v142 candidate `eb7f2a92e7c25e49fd4a1a13527631c2c588a9bcf4da157cb91121b86625c4e4`. Candidate files and hashes are in the frozen registry. Verify everything.

Generate 64 NEW procedural layouts/cases with seed 2026110101 using the campaign's frozen generator, BAR-backed faction catalog and same mission/size/value mix; retain the generated inputs and exact seeds. Do not use new working-tree code if it changes distribution silently. All actors face identical cases and simulator seeds, greedy evaluation, resource_value_v1. The whole fresh set is validation data once read; no tuning on it.

Before any call, persist a prospective manifest with at most 260 calls (256 fresh + four actor controls on exposed old ACH-1170 case 0010), at most 90 minutes wall time, at most 3 GiB output, 10 GiB minimum free disk, no captures/optimizer updates/promotion, and immutable actor/trainer/scenario/map/catalog hashes. No replacement, refunds or retrospective exclusions. Charge attempts before launch; retain terminal receipts and bounded logs. Use the existing pipeline evaluate CLI and owned child behavior; do not add product features. Record the exposed control separately from fresh results. Stop safely if limits or uncertain ownership prevent continuing.

Report complete paired outcomes, score and success deltas, resource losses, mission/faction/army-size strata where recorded, paired bootstrap or exact discordance uncertainty with caveats. Missing fields stay unknown. Identify interesting positive and negative replay candidates without running captures yet. Keep old evidence untouched. Additional mini-training requires a NEW, independently frozen prospective contract/configuration chosen with root after the paired results; never consume leftover evaluation budget as optimizer authorization.

## Native reservation and frozen contract

Coordinator claims `runs/ach-1174/` and this task/report. At most 16 owned native children, no Cargo/source/optimizer/captures/promotion. Manifest: `runs/ach-1174/manifest.json`, SHA256 `5a945b432e21818115fd061651590d6d64b252b777b9550f5158908a6ea1f0b4`. Frozen before native calls: 414 input hashes, 260 requests, 64 fresh seed-2026110101 cases and one exposed old ACH-1170 control. All 93 campaign frozen files verified. Exact UTC deadline is in the manifest and monotonic runtime is independently bounded to 5400 seconds. Host clock date differs from the user's local date; no local-clock deadline inference was used.

Identity clarification: `fb05...`, `497900...`, `eb7f...` above are candidate IDs. Their verified actor file hashes are respectively `b86e67f9537de88de0f5236e46ebe9be279ba28e19df3f9fcc0641914c474ecf`, `58f69f16b7f0f14fc65a7573993cc944457547d91abf3fa43635c2312b7ee130`, `44b7ec6b6223e862c73116b5a9242198ac40b723d76b79e885dbb79d84be668a`. Both IDs and hashes are retained in the manifest.

Operational exception: coordinator omitted creating the shared `results/` parent before launch. Native `publish` uses `create_dir` for the per-call output and early calls failed exit 2 / OS error 3 after evaluation. At charged attempt 140 the empty parent was created; exact intervention UTC is appended to the ledger. No frozen input/manifest was changed, no attempt refunded/retried, no case replaced. Partial paired coverage must remain explicit; this contract cannot claim a complete 64-case comparison. Root was notified promptly. See [report](ACH-1174-fresh-policy-evaluation-report.md).


## Independently authorized recovery-v2

Root stopped the original experiment and explicitly authorized `runs/ach-1174/recovery-v2/`, using NEW seed 2026110102 and 64 new cases, 260 charged calls, 16 concurrent children, 90 minutes, 3 GiB output and 10 GiB free floor. Original contract/evidence remain preserved. Original stop audit: 260 charged, 256 durable owned terminal receipts, four charged calls without terminal receipt/result; all four recorded owned child identities observed absent. No original outcomes were used to choose actors/distribution.

Recovery manifest SHA256 `623b74f46923a70b35d2e7bf344ee55d84e8c52e0b11696ea1248c295f1d2179`. Missing-parent and existing-output negative readiness tests passed before native; independent dry-check found exactly 260 unique requests, resolved all actor/scenario/map/catalog paths, and confirmed all output parents ready. All 414 immutable hashes verified. All 64 fresh seeds are disjoint from the original 64. The first planned call ran serially as charged attempt 1 and published a valid, hash-bound result (SHA256 `2b4fb56317f34e8dd41f0054136ccaef167b16db287f1d01abc8199d93efe4a3`, exit 0). Root received manifest and smoke evidence before parallel dispatch of remaining 259. `STOP.request` now requests owned graceful cleanup.


## Delivered for review

Recovery-v2 completed all 260 calls with exit 0, complete 64-case four-actor fresh coverage, no failed/missing recovery outcomes, maximum 16 concurrent owned children, 18.6 MB run output, and about 392 seconds parallel-stage elapsed. Independent analysis verified all 414 immutable hashes, all result actor/scenario/map/catalog bindings, all 260 owned terminal receipts and original campaign 93 frozen identities after completion. [Recovery report](ACH-1174-recovery-v2-report.md) gives exact paired bootstrap/discordance uncertainty, resource/time summaries, strata, exposed controls and replay candidates. [Original failure report](ACH-1174-fresh-policy-evaluation-report.md) preserves 124 publication failures, 132 durable successes and four interrupted unknowns under the separate original budget.

No fresh improvement established: starting 736.16 / 46 successes; selected pipeline v9 720.77 / 45; batch v24 672.81 / 42; late pipeline v142 671.57 / 42. V9-minus-start score delta -15.39, paired 95% bootstrap [-77.99, 33.01]. The exposed old regression control succeeds only for starting actor. No promotion or optimization occurred. Root accepted the no-demonstrated-improvement finding and assigned separate ACH-1180 for a prospective matched learning-rate probe. The [earlier minimal follow-up proposal](ACH-1174-next-experiment-proposal.md) is not selected or authorized; root's ACH-1180 governs further work.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
