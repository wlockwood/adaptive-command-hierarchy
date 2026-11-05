# ACH-1127 Temporary streaming build priority

Status: COMPLETE / IMPLEMENTED / QUALIFIED MECHANICS. Owner: GPT helper + Codex integration. No remaining source/build/native reservation. See [report](ACH-1127-report.md) and [integrated results](../../design-docs/ACH-Protected-Expansion-Results.md).

## Original scope
Implement source-audited per-builder priority and bounded owned leases, command authority/transport, native patch artifact and pure tests. Read [plan](../../design-docs/ACH-Protected-Expansion-Plan.md). Root applies sibling patch and runs Cargo/native; helper makes zero native calls. Own contracts.rs,roster.rs,commands.rs,new priority module/tests and patch only; no runner.rs/builder_work.rs/operations.rs. Include repair accounting clamp only if Claude has not already delivered it; coordinate via1126.
