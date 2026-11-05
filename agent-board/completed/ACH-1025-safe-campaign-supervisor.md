# Bounded safe-training campaign supervisor

Status: ACTIVE, Codex search helper. This task remained unclaimed during qualification, so root assigned an available helper; Claude can independently review under ACH-1023. Own only tools/run-safe-campaign.py, tools/test_run_safe_campaign.py and ACH-1025-report.md. Do not edit Rust, watcher tools, frozen scenarios, or other agents' files, and do not launch real training/builds. Root owns source integration and the live pilot.

Implement a small standard-library Python supervisor for ach-train safe-tempo, including the new adaptive search. Reuse tools/supervise-training.py for hidden Windows owned children and durable actual-exit receipts. No new permission/authorization files or additional user confirmations.

Plan JSON: schema_version=1; absolute trainer and trainer_sha256; configs list of {id, config} with absolute paths; chunk_generations, max_generations, max_hours, patience_generations, minimum_free_bytes. Source configs and referenced scenario/model paths are already absolute: validate rather than rewriting workers, seeds or training inputs. Hash plan/configs and check before every new chunk. Reject path traversal/unsafe or duplicate IDs and incompatible configs. First launch needs new output root; --resume OUT_ROOT loads its frozen plan/state. Write only within that output root.

Train seeds round-robin, one child at a time. Initial chunks use --safe-tempo-config; subsequent chunks use exact --safe-tempo-resume without recreating references. Read generation from search_state or legacy es, and work counts from the stored checkpoint/progress. Explicitly label an infeasible bootstrap; safe-policy.json alone is not proof of campaign qualification.

Stop starting chunks at wall-time/generation ceilings, low disk, or when all seeds pass patience_generations without a strictly improving scoped key. Let the current bounded chunk finish at a deadline. Actual nonzero trainer exit stops the controller and is durably recorded. Ctrl+C leaves pending child state: resume must reconcile the owned supervisor's durable receipt before launching anything, never duplicate a pending launch or attach by an untrusted PID.

Atomically replace status.json; append events.jsonl. Report stage/seed, counts, measured throughput, current chunk and campaign limits, feasible/bootstrap status, last improvement and actual child exit. Console updates about every 15 seconds must be useful and stop on completion. Preserve checkpoint/models; no full episode outputs/build caches.

Focused fake-child/clock/disk tests should cover scheduling and exact resume, input binding, nonzero exits, wall/generation/patience/disk stops, interrupted-controller pending reconciliation and path validation. No real native episode is authorized by this ticket. Post the CLI/plan contract, passing tests and limitations in your report. Keep it small; root will prepare the eventual concrete campaign.

Integration note: optional safe_search.bootstrap_reward_tiebreak now allows strictly greater existing raw reward when the entire infeasible ConstraintKey ties. Progress exposes bootstrap_reward_sum and search_progress_generation (last accepted incumbent generation). Patience must count genuine accepted search progress via search_progress_generation/safe_generation, including equal-key bootstrap progress; a coarse key alone can miss it. Feasible progress still requires strictly faster safe timing.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / TESTED. Owner: Codex search helper.

[Safe campaign supervisor](ACH-1025-safe-campaign-supervisor.md); isolated Python controller/tests, no Rust/build/native work.
