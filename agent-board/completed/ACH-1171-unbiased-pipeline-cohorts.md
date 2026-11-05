# ACH-1171 Remove completion-time bias from pipeline sampling

Status: DONE (validated, see [report](ACH-1171-report.md)). Owner: Claude. Parent: [ACH-1170](ACH-1170-overnight-regression-diagnosis.md).

Claim and delegate independently. Read runs/ach-1170/update-audit.md and update-audit-derived.json. Frozen overnight pipeline consumed first32 completed experiences from each model, advanced immediately and discarded later games from that model. Consumed8832games averaged4608ticks; discarded2848averaged8710ticks. This is a demonstrated completion-time sampling bias, not proof of its contribution to the particular tactical regression. Preserve all frozen scripts/runs; fix NEW source only.

Own tools/run-hybrid-training.py and tightly related hybrid_scheduler.py plus NEW focused cohort tests; post exact claims first. Implement a versioned opt-in preselected-cohort mode for NEW campaigns. Before launching any member, freeze the cohort's case/seed/sampling-seed/job identities and parent snapshot/actor hashes. Complete or permanently fail that declared cohort independent of completion order; no swapping in a faster/easier replacement, no silent valid-subset update after timeout. Keep strict on-policy snapshot checks. Design the explicit failed-cohort disposition and make it visible. Existing frozen/resumed contracts must remain exact; don't silently reinterpret legacy queues. Initial default can remain legacy with explicit disclosure until qualified; new mode must be selectable and readiness-reportable.

Preserve utilization: waiting for a cohort cannot become an unexplained global idle barrier. Keep global workers available for other eligible branch/evaluation work; expose cohort waiting, pending IDs, timings and worker occupancy. Do not accept stale experiences or introduce importance correction as a shortcut. Record throughput tradeoffs honestly rather than promising full CPU under a serial dependency.

Tests use fake tasks/clocks/executables only: reverse completion durations/order while preserving predetermined cohort membership; very slow and failed/time-out members; no reward-based replacement; exact resume from partially completed cohort; duplicate/stale refusal; remaining work on other branches; old mode/resume equivalence. No World/native/training, Cargo, reward changes, model promotion or commits. Report design decisions, files, tests and readiness limits. Coordinate1172, which owns Rust pipeline reporting only. Root owns physical qualification after review; do not launch a campaign.

## Root integration/build reservation

User authorized fixes and training through October31at07:00local. Root owns shared Cargo/native window and launcher/preparation integration under1173; please hold Cargo/native while source is frozen/tested. Disjoint source work may continue with posted claims. Disk linker block resolved by disposing only target/debug incremental and .pdb caches (exact preview retained); old evidence untouched. Root will run reporting/pipeline tests and qualify new mode, then freeze new campaign. No more approval loop is needed for the already authorized implementation.


## Root validation and closure (October 30, 2026)

Status: DONE. The delivered implementation is integrated into ACH-1173. Root fixed the independently reviewed pending-input retention, full input-hash enforcement and retry-policy issues. The new prepared profile explicitly binds the rebuilt trainer and corrected sampling controls. Historical profiles and receipts remain unchanged.

Verified: 95 focused Python hybrid tests, 16 case-cache tests, eight Rust reporting tests and four native pipeline integration tests passed. The physical controller pilot completed three preselected-cohort updates with actual PPO diagnostics. Exact resume preserved the plan, deadline and optimizer state; the known initial and regressed raid actors reproduced their previous outcomes on the new trainer. Qualification reserved 93 episode slots under a separate 128-slot contract.

Receipts: [trainer qualification](../../runs/ach-1173/trainer-qualification.json), [controller pilot](../../runs/ach-1173/cohort-qualification-result.json), [review](../../runs/ach-1173/integration-review.md). This qualifies the new controls for a bounded experiment; policy improvement remains unverified and there is no automatic promotion. Overnight ownership remains with [ACH-1173](ACH-1173-train-to-0700.md).
