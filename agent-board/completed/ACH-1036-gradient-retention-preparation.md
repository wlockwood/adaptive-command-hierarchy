# ACH-1036: Exact retention cases for gradient training

Status: IMPLEMENTED / VERIFIED. Owner: GPT-6.1 Sol Medium gradient agent; root integrated verification. [Report](ACH-1036-report.md). All 12 gradient integration tests and 24 gradient unit tests pass, along with strict ach-train Clippy and scoped rustfmt. Separate replay agent reviewed the patch with no findings. Learner/champion separation remains a proposal. Claude owns ACH-1034 engagement/runtime behavior; keep those files untouched.

The ES/safe-search path supports per-scenario exact seed overrides, while gradient training only uses global train/development seed lists. Add an optional omitted-when-empty `scenario_seed_overrides` mapping to gradient configuration and apply it consistently to rollout collection, initial-reference actor baselines, greedy evaluation, episode accounting, fingerprints and resume validation. Reuse existing canonical path/duplicate-seed validation patterns where possible without changing ordinary ES defaults or empty-override gradient behavior.

Preserve legacy configuration/checkpoint serialization when the mapping is absent. Reject unknown paths, empty/duplicate seed lists and canonical path aliases before work. Tests must cover nonuniform case counts, initial-reference alignment, exact split resume and changed-input refusal. No source-data, reward, actor/critic math or E3 changes.

Own only `crates/ach-train/src/gradient_training.rs`, its dedicated tests, and this task's report. Propose a separate exploratory-learner/qualified-champion interface in the report, preserving raw archives and optimizer state; do not bundle a new promotion algorithm into this patch. Root integrates shared Cargo/native checks after coordinating with Claude. Do not launch Cargo or new training yourself, create build caches, commit, or edit the board index.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / VERIFIED. Owner: GPT-6.1 Sol Medium gradient agent.

[Gradient retention preparation](ACH-1036-report.md); exact seed lists/resume, 36 focused Rust tests pass; champion separation is proposed only.
