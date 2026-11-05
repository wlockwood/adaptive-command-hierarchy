# Hybrid Training Implementation Plan

> For agentic workers: use superpowers:subagent-driven-development. Execute tests-first; no additional approval checkpoint.

**Goal:** Deliver a reversible 16/16 comparison with independent matches and shared evaluated candidates.

**Architecture:** Native immutable IPC jobs reuse existing PPO; a Python coordinator schedules branches and a pure registry tracks common evaluation evidence. Independent native and registry tasks have disjoint file ownership. Root implements coordinator, integration and bounded qualification.

**Tech Stack:** Rust, existing Rayon/Serde/PPO, Python standard library, Windows owned jobs.

**Spec:** [ACH-Hybrid-Training-Spec.md](ACH-Hybrid-Training-Spec.md).

## Global constraints

Preserve existing frozen runs and unrelated dirty source. No extended launch or production promotion. One absolute deadline; 16+16 default slots including update/evaluation. Exact model-version acceptance; bounded queues. Keep legacy CLI behavior and fingerprints unchanged. No shared Git commit in this dirty checkout; user did not request integration.

## Review focus

Wrong-version or duplicate experience must fail; malformed/nonfinite native data must fail before publication; interruption must not replay committed updates; evaluators must not oversubscribe slots or rank partial panels; batch-only fallback and old frozen readiness must still work.

## Tasks

1. Native IPC (`crates/ach-train/src/gradient_training/pipeline.rs`, minimal module/CLI hooks, `crates/ach-train/tests/pipeline_training.rs`). Tests first for initialization, real rollout/update/evaluation, exact snapshot and duplicate rejection, finite validation and legacy capability compatibility. Native implementer owns these files; root owns isolated build window.
2. Pure candidate registry (`tools/hybrid_registry.py`, `tools/test_hybrid_registry.py`). Atomic single-writer snapshots, immutable candidates, idempotent per-case scores, complete-only ranking, supersession and recovery validation. No process ownership in this module. Registry API is documented in task brief.
3. Coordinator (`tools/run-hybrid-training.py`, scheduler helpers/tests) and new prepared launcher. Tests first with controlled fake native processes for immediate refill, branch/total slot caps, stale experience exclusion, update priority, common panel evaluation, deadline/cancellation and crash reconciliation. Reuse frozen procedural preparation for the batch branch; new experiment artifacts under `runs/hybrid-ready-2026-10-26`.
4. Qualification and docs. Focused Rust/Python suites, legacy Python suite, native IPC tests and a bounded dual-branch native campaign. Check actual updates/optimizer continuation, candidates and panel scores, slots and original frozen hashes. Independent review; record qualified trainer hash and all remaining limits. Do not start long training.

- [x] Native IPC
- [x] Registry
- [x] Coordinator and launch preparation
- [x] Qualification and documentation
