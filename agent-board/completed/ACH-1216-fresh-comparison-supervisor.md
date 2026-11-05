# ACH-1216 Prepare a bounded fresh-lineage comparison runner

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical results and limits remain below.

Implement NEW tools-only supervisor and focused fake-process tests for the prepared [fresh comparison](../../runs/ach-1208/fresh-credit-ablation-v1/handoff.md). Do not launch any trainer, evaluator, preview, native process, World, optimizer or Cargo. Do not register a real execution budget or mutate prepared inputs. Root's current allowance is exhausted; code is for later review/authorization.

The actual schema3 bundle pins an untrained Rust-origin actor, producer v2 and consumer v4 separately, sixteen train/monitor/final cases each and three update phases:144 trainer episodes per arm,288 total plus48 separate final evaluations,336 future physical episodes. The global historical inventory remains UNKNOWN; only this new model-training lineage begins empty. Read the actual manifest/spec/configs, ordinary trainer resume/source APIs and existing owned-process executor. Never invent an evaluator flag or treat helper setup as a World.

Provide read-only check/dry-run and exact prospective registration. Any execution path must require a new explicit root-reviewed contract hash, frozen inputs/executable/source rechecks, durably precharged finite work, owned PID/tree cutoff, wall/disk/log/output limits, clear progress from actual episodes/ticks/activity, no retries/refunds and no automatic promotion. Default CLI use launches nothing. Current generic readiness text includes already provided build receipts; report completed versus genuinely pending gates accurately.

Resolve the counted-startup proof ordering from real supported APIs. Both complete immutable initial snapshots must be compared before later update phases/final evaluation. If ordinary CLI cannot pause before its first update, say so and design an explicitly bounded staged first-phase/resume plan with exact config/fingerprint binding and unchanged336 total; do not imply a guarantee the source lacks or race-copy a mutable checkpoint.

Final evaluation must use actual supported frozen-policy evaluation APIs, with the shared initial policy once and each frozen development-selected winner once. Final cases/results never enter training or selection. If supported evaluation needs zero-World snapshot wrappers, bind their true role/provenance and do not relabel trained policies as fresh origins. If an actual API is missing, expose that blocker and a reviewable patch proposal rather than faking execution or results.

Tests must cover accounting, startup mismatch, partial failure, stale pins, expired contracts, limits before Popen, owned cleanup, duplicate attempts, resume without resetting state, final isolation and no automatic launch. Write `ACH-1216-report.md` with source-backed commands and remaining gates. Shared Rust/index/other task ownership stays with root.

## Claim (2026-11-02)

Exact files, all NEW: tools/fresh_comparison_supervisor.py, tools/test_fresh_comparison_supervisor.py, agent-board/ACH-1216-report.md. Tools-only; fake-process tests; launches nothing; no edit to prepared inputs, the executor or any existing tool; index untouched.


Build-receipt lifecycle note: old v2/v4 receipts include at-freeze observations of shared Cargo target `build/*/output` paths, which later legitimate builds overwrite. Source authority is the immutable frozen executable, full source closure and recorded build identity; do not recursively treat every historical mutable build-output pointer as a consumed launch input. Never exempt actual data/config/executable/frozen-source pins. Current v5 additionally preserved matching build-output bytes in [this supplement](../../runs/ach-1208/build-output-snapshot-v5.json), without changing old receipts.


## Root acceptance November 3

[Individual acceptance and fresh verification](../../runs/ach-board-20261103/offline-review.md). Delivered scope accepted; parent/native/promotion limitations remain as stated in the review. Frozen evidence and spent budgets are unchanged.
