# ACH-1174 original contract: stopped after setup failure

The requested complete seed-2026110101 comparison was not achieved. The coordinator omitted creating the shared native output parent. All 260 planned attempts were charged: 124 exited 2 after publication failure, 132 exited 0 with durable results, and four remaining owned children lacked final wait receipts/results when root requested immediate stop. Read-only observations found those four recorded process identities absent after the exact supervisor session was interrupted. No retry, refund, replacement or fabricated receipt occurred.

The missing parent was created at charged attempt 140. Because some earlier long evaluations finished afterward, available outcomes are a nonrandom mixture by launch order and runtime. They were not used for tuning or comparison conclusions. All partial results, per-call process receipts, bounded logs and frozen inputs remain preserved.

Root independently authorized a recovery with a new 64-case seed, its own 260-call budget, negative readiness checks and a serial charged publication gate. See the [recovery-v2 report](ACH-1174-recovery-v2-report.md).

Original evidence: [manifest](../../runs/ach-1174/manifest.json), [append-only ledger](../../runs/ach-1174/ledger.jsonl), [stop accounting](../../runs/ach-1174/original-stop-summary.json), [interruption observations](../../runs/ach-1174/interruption-audit.json). The original actor/trainer/scenario/map/catalog input hashes and contract were not edited. The source campaign was not mutated. This original contract does not support a complete paired performance claim.
