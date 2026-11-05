# ACH-1201 Multi-update opening campaign driver

Status: DONE. Root reviewed delivery on November 2, 2026; historical notes follow.

Root implementation based on approved opening workflow and1194PartB: NEW tools/opening_native_campaign.py + tests/docs. Reuse existing PilotExecutor/PilotLedger, no second budget or executor rewrite. Immutable deterministic schedule with whole-layout paired learning cohorts, independent Teacher refs, multiple serial updates, paired monitoring, last-checkpoint-only declared candidate then locked final heldout evaluation. No retrospectively selected past actor or optimizer rollback. Stop on preregistered nonfinite/KL limit/failure; settle unused paired slots, preserve errors/deadline. Exact resume must skip completed Native/optimizer work and consume canonical updates once via reconcile_update. Explicit total calls includes unique references, all learning, initial/per-update monitors and final heldout. Default process-free check, execute separate under existing root authorization. Pure fake-child tests first; real qualification only under NEW frozen prospective contract after review. Existing pilot budgets consumed and never resumed as training. Root owns these files; Claude1198-1200 own independent preparation/design scopes.


## Root review November 2, 2026

Independent review found four interruption/deadline blockers. Root extends its source claim narrowly to tools/opening_pilot_executor.py: public evaluation reconciliation, idempotent heldout lock adoption, global wall-bound tool timeouts. Campaign distinguishes recoverable orphan refusals from durable scientific/operational stops. Five meaningful RED recovery tests precede those changes. No concurrent claimant owns this executor file; Claude1196 edits only run-safe-campaign.py/docs and1198-1200 own new files.


## Finite qualification in progress

Independent final source review accepted in runs/ach-1195/optimizer-process-final-review.md. Combined19 campaign +136 existing executor/pilot tests pass (155 total). NEW prospective contract runs/ach-1201/qualification/qualification-contract.json registers at most14 Native episodes,4 learning slots,2 updates,0 captures,1800 wall seconds,1GiB managed output and10GiB free-space floor. Initializer is freshly created from margin2 actor, maxepisodes4, actorLR.0006, KLstop.05. Five Python module bytes and all old immutable executable/input identities are frozen; installation authorization registry remains unchanged. Frozen check reports ready. Root owns the serial run and exact-resume review; helper Native/Cargo authority is not expanded. Existing budgets/failures remain unchanged. No model promotion or economic-benefit claim.


## Root delivery

[Implementation and qualification results](../../design-docs/ACH-Opening-Multi-Update-Results.md), [commands](../../docs/OPENING-CAMPAIGNS.md).20 campaign and136 existing executor/pilot tests pass, Python compilation/focused whitespace checks clean. Independent source reviews include optimizer process ownership and signed sampled-KL correction. Corrected real qualification completes14 calls/4 learning slots/2 updates and locked final evaluation; exact resume changes none of19 persistent receipts and launches nothing extra. Both actor updates change weights; monitoring unchanged, no benefit/promotion claim. First false-stop attempt remains frozen with10calls, and revised prospective cumulative ceiling24 is fully spent. Further native qualification needs its own contract; this task does not authorize an extended run.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Board-Review-2026-11-02.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
