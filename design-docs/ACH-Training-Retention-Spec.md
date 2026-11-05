# Long-running training and bounded history

Status: accepted for implementation. User selected automatic compaction with full-run pins on October 28. Existing-run cleanup still requires its concrete preview/apply step; this does not authorize deleting research evidence or launching an overnight campaign.

## Outcome

An 8–24-hour training request should spend its available time learning rather than stop because already-consumed trajectories filled an arbitrary per-run cap. Starting a later session should use a deliberately selected learned actor, not silently replay the older initializer. Users can see disk usage, pin material worth keeping, and compact old training histories without losing useful models, scores or saved replays.

## Approaches

1. **Recommended: automatic working-data retention plus compact completed histories.** Discard disposable learning payloads after their durable consumer commit, retain selected models and evidence, and offer preview/apply for old runs. New managed sessions use this automatically; `pin` preserves a chosen run in full. This addresses growth during a run and across sessions.
2. **Preview-only maintenance.** The same inventory, compaction and pinning rules, with users applying each completed-history cleanup. Live consumed-payload retention is still necessary for long runs. This gives more direct control but needs periodic attention.

Increasing the old cap or compressing whole raw histories alone does not meet the bounded-growth goal. The guard counts logical bytes, and keeping every experience indefinitely still grows with training time.

The selected default is approach 1. Both modes expose an explicit preview and allow full-run pins. Thresholds below are configurable implementation defaults.

## Data to preserve

- Current learner checkpoints, actor/critic/Adam/RNG state needed for exact in-session recovery, and all input files those checkpoints validate.
- Original frozen executable/scripts/configuration/input identities, learning counters, scores, failed outcomes, process receipts and lineage metadata needed to interpret retained results.
- Initial actor; latest recoverable learner per branch; best three distinct available candidates per branch on a comparable fixed evaluation panel; manually pinned models.
- Explicitly saved replays, user review artifacts, and their required data/assets. Replays are never removed merely because they are old.
- A small indexed summary for every completed session, including stop reason, source actor, best candidates, learning/evaluation counts and storage-retention receipts.

“Best” means an available model with complete valid evaluation evidence under the same panel/reward/backend/input identity. Do not compare raw means from incompatible panels, call a partial evaluation a winner, or silently promote a production policy. A named source override and an explicit original-baseline mode remain available.

## Live working-data retention

Apply only to **new managed training sessions** whose frozen manifest declares the retention contract. Existing frozen campaigns retain their original execution rules.

An experience is disposable only after its native process has an authoritative terminal receipt and either its update is durably committed or the controller has durably rejected it as stale/unused. Preserve experiences in `ready`, `updating`, active native requests, pending recovery/retry, or an explicit pin. A staged update is protected even if its child has not launched yet. Publication of a result file alone is not proof that its process exited.

Persist the new controller/snapshot/registry state before reclamation. Record the removed file's relative path, size, digest, source snapshot/job, reason and accounting in an append-safe retention journal. Recovery must distinguish intentional removal from corruption. Replaying cleanup after interruption must neither double-count bytes nor replay a learned update. If Windows temporarily denies removal, retry within a bounded window, retain the pending receipt and report the remaining bytes.

Preserve all still-referenced immutable inputs. Historical receipts, scores and seeds identify older work without retaining every trajectory. Do not change PPO version/eligibility rules, rewards, optimizer arithmetic or worker budgets as part of retention.

Use incremental accounting and an eligible-work queue. Avoid rescanning hundreds of thousands of files on every job or status poll. Reconcile accounting on restart and during explicit inventory.

## Storage budgets and backpressure

Proposed defaults: **4 GiB soft working-data threshold**, **12 GiB hard per-session budget**, **20 GiB total managed training-history budget**, and the existing **10 GiB minimum actual free-space guard**. All are configurable for new prepared sessions and displayed by readiness/status. Logical retained bytes and actual free space are separate measures. Exclusions and unmanaged research data are reported rather than secretly counted as reclaimable.

At the soft threshold, reclaim eligible data before scheduling more rollouts. Learning, durable commit and necessary recovery must still be allowed to drain the queue. If an update batch itself cannot fit, stop with an actionable storage/episode-batch diagnostic rather than deadlock or delete its inputs. Account for in-flight writers and bounded overshoot; never promise an absolute cap that ignores active output.

At the hard threshold, reclaim eligible history and then stop cleanly only if protected/pinned/in-flight data leaves no safe room. A longer requested duration does not silently disable guards. Pinned data may exceed the automatic budget; report the exact reason and required action.

Expose retained bytes, eligible bytes, reclaimed bytes, pending-delete failures, pins, remaining budget, free disk and the current storage/backpressure stage in status and console progress.

## Completed histories and existing runs

New managed sessions compact automatically when finished. Keep the latest **three completed sessions with full small-file diagnostics**, plus full-run pins; older sessions retain the compact summary and selected models/evidence described above. Consumed raw trajectories are disposable even in these three recent sessions, unless explicitly pinned for debugging. Retain the top-level history index; relocate managed compact histories under a history directory so routine navigation does not accumulate hundreds of full working trees.

Compaction is an explicit archive transition, not unexplained missing files in a registry. Copy/export retained models and their dependency closure to stable managed paths, verify hashes and loadability, then publish an archive index and compaction receipt before removing disposable sources. Preserve original evidence bytes or a losslessly compressed copy with original hashes. The supported reader/source-selector understands compact histories; the retired frozen controller is not told that a compacted run remains resumable. Never rewrite old frozen hashes or pretend all removed candidate weights remain available.

For existing runs, default to a **read-only inventory and exact preview**. Applying a preview requires an explicit command and revalidation of its paths, identities, stopped status, references and pins. The preview identifies models/replays kept, deletions, estimated reclaimed bytes, unsupported directories and any loss of full-run resumability. It must be possible to compact one selected stopped training run rather than an entire repository.

All active/unknown runs, active defense-budget studies, generic qualification studies, tracked source files, shared Cargo caches (`runs/ach-809/target` and root targets), reparse points, external paths and foreign output formats are excluded by default. No recursive deletion through links. Validate resolved absolute paths within the selected managed root immediately before mutation. Explicit pins and any surviving source reference take precedence over age or size.

Broader research-history cleanup starts with inventory; supporting another experiment format requires its own retention rules. The user can explicitly select archival of a verified stopped study later; this first implementation will not infer that a defense result or failed qualification is disposable.

## Model selection and continuation

New sessions use the selected compatible completed hybrid candidate rather than the older long-training profile by accident. Show its campaign/branch/version, file hash, evaluation-panel identity and source-selection reason before launch. For the existing equal-success alternatives, preserve the previous winner and the new alternative rather than discard one because their means differ slightly.

Default source rule: an explicit verified model/run override wins. Otherwise use the most recent completed training session in this prepared profile's recorded lineage that has compatible trainer/catalog/reward/feature identities and an available completely evaluated learned candidate. Within that session, select the highest mean-score candidate on its fixed panel, with actor hash as the deterministic tie-breaker. Never compare raw scores across different panels; recency selects the session, not a claim that its panel is harder or its model stronger. Qualification/smoke sessions are excluded. Keep the other shortlisted/pinned candidates available for explicit selection. The current example would default to October 28 pipeline45 while preserving October27 pipeline114 and the batch alternative.

An original-baseline start is explicit when training history already exists. If known history exists but its learned models are missing or incompatible, fail readiness with the reason instead of silently falling back. A genuinely first-ever initialization can use the configured baseline and must label it as such. These source-selection defaults are the builder's proposed calls, not a production-strength claim.

The first implementation starts a new session from the selected **actor weights**, giving both hybrid branches the same actor and freshly initialized critic/Adam state. Call this a **warm start**, not exact optimizer continuation. Existing in-session resume continues to preserve actor/critic/Adam/RNG and the original absolute deadline. Cross-session full optimizer migration or extending an old frozen deadline is outside this first implementation; retained snapshots preserve that future option without fabricating native bindings.

Readiness must distinguish warm start, exact in-session recovery and original-baseline experiment. Never pick a model whose weights were pruned or whose archive/input validation failed. New prepared profiles bind the changed tools; existing profile/launch/frozen bytes remain intact. No model promotion or automatic extended run is part of implementation verification.

## Delivery and verification

Deliver one documented launch workflow, inventory/preview/apply commands, pin/unpin support and a compact-history reader/source selector. Extend the existing Python controller/launcher and frozen-file protocol; keep retention logic separate from scheduling, native learning and registry scoring.

Tests must cover a run longer than the old accumulation window using controlled time/jobs: bounded retained growth across many commits; protected ready/staged/active data; interruption between journal/commit/delete; Windows sharing failures; no duplicate learning/accounting on recovery; source selection from compact history; incompatible/partial candidates; pins; changed previews; traversal/reparse/active-run exclusions; and byte-preserved frozen inputs/evidence.

After focused pure tests pass, use a new prospective finite contract for at most **two five-minute, four-slot native smoke runs**, including interrupted recovery. Preserve failures. These qualify the workflow, not eight-hour strength or universal disk bounds. Do not run an overnight campaign or modify/prune the existing campaigns merely to test the implementation.

The existing October 27/28 campaigns are the first preview targets. Their raw rollout payloads are the dominant identified bulk; a live defense-budget campaign exists and must remain untouched. The concrete old-run deletion preview is the reviewable artifact before any existing-data cleanup.
