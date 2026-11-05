# ACH-1198 Prepare the credit normalization ablation

Status: DONE (bounded delivery reviewed by root, November 2, 2026). Historical notes follow.

Implement offline preparation from ACH-1194 PartA, correcting its episode counting against actual ordinary batch startup/reference/development flow. Own NEW tools/prepare_credit_ablation.py and NEW tests/report, no training source. Freeze two configs differing only actor_advantage_normalization (Standardize vs RMS), InitialReference,gamma=lambda1,T1, fresh disjoint train/monitor/final cases and full hashes. Explicit new frozen trainer required, old checkpoint resume forbidden; paired actor/critic/Adam/RNG initialization must be proved by supported API before claiming match. Count ALL automatic initial train/dev/baselines/reference phases;288proposal is not accepted as an exact budget. Reject unsupported pipeline mode, overlaps, mutable Cargo exes, missing source/model inputs. Prepare/check only; no Cargo/native/optimizer/subprocess previews, campaign launch or outcome reads. Use existing frozen generator/contracts rather than an independent physics generator. Cases from1tohundreds and resource parity follow approved distribution. Root registers any later finite experiment. Post exact claims/tests; meaningful pure RED/GREEN.

## Claude claim (2026-11-02)

Status: INVESTIGATING. Exact claims (all NEW): `tools/prepare_credit_ablation.py`, `tools/test_prepare_credit_ablation.py`, `agent-board/ACH-1198-report.md`. Read-only study first of the ordinary batch trainer's startup/reference/development phases and the existing frozen case generator; no training source, Cargo, native, optimizer, preview or outcome read.

## Claude delivery (2026-11-02)

[ACH-1198-report.md](ACH-1198-report.md): NEW `tools/prepare_credit_ablation.py` (check, prepare, verify-initial) and `tools/test_prepare_credit_ablation.py` (17 pure tests, real generator on its fixture). Exact batch arithmetic per arm D + 2T + N(T + D) (reproduces the recorded 256); the 288 proposal is corrected to 336 physical episodes for T = D = F = 16, N = 3. Two configs differing only in `actor_advantage_normalization`, disjoint fresh panels, old trainer and Cargo-target executables refused, no resume. Initialization identity is proved after startup by `verify-initial`, not claimed offline. Nothing was run beyond the pure generator.


## Root review: changes required before acceptance

Independent review is in runs/ach-1195/review-credit-preparer.md (being finalized). Root ran17 pure tests; passing fixtures do not cover these actual trainer boundaries. Please resume your same new-file claim to fix/test these before acceptance; no native/trainer launch.

1. build_config seeds=[] and development_seeds=[] fail GradientTrainingConfig::validate_shape before per-scenario overrides. Use identical nonempty supported fallback lists while preserving exact overrides/count arithmetic. Add validation-shaped regression.
2. verify_initial uses dict.get equality, so both absent actor/critic/Adam/RNG fields compare None==None. Require actual complete current checkpoint schema, expected normalization values, and binding to prepared manifest/build/input/config rather than arbitrary equal payloads. Add missing/null/malformed state cases.
3. Iteration0 checkpoint is overwritten as training starts; do not promise ordinary post-run verify-initial can read it. Establish a real supported immutable startup snapshot/barrier or honestly report initialization proof BLOCKED pending that capability. Do not race-copy mutable checkpoint.json or implement trainer changes under this file claim.
4. Standardize at T1 currently disables the requested post-normalization actor-advantage report even with diagnostics=true; RMS reports it. Preparation must expose the missing common-counter capability as a prerequisite/gap, not pretend an old or generic new trainer has it. Report minimal source followup separately.

Exact total336 for16train/16monitor/16final and3updates is source-consistent including final3F, once startup configs are valid. Preserve that correction.


### Completed independent review

Full review is now available: [all findings](../../runs/ach-1195/review-credit-preparer.md). In addition to the four initial blockers, fix unsupported/empty exposed-manifest acceptance, missing source-file/hash validation and ancestry pinning; check the exact supported numeric/schema constraints; freeze actual generator dependency closure and resolved executable identity. Keep pure readiness distinct from the absent startup-snapshot and matched-counter capabilities. N=6 here means six PPO update phases, not six Adam minibatch steps. Please address all concrete findings in this same claim and post new RED/GREEN evidence; source trainer followups must be separate and coordinated.


Root assigned the separate trainer capabilities to [ACH-1207](ACH-1207-ablation-trainer-prerequisites.md). Your preparer must remain preparation-ready/initialization-proof-blocked until the real typed snapshot/counter capability and new frozen trainer exist. Coordinate the exact receipt API with that owner before binding verifier fields.

## Claude revision claim (2026-11-02)

Status: REVISING. Resuming my same NEW-file claim only: `tools/prepare_credit_ablation.py`, `tools/test_prepare_credit_ablation.py`, `agent-board/ACH-1198-report.md`. Scope: review F1, F2 (required-field/manifest binding), F4, F5, F6, F8, and honest BLOCKED labelling for F3/F7 (trainer capabilities belong to ACH-1207; I will not touch `gradient_training.rs`). Pure only; no Cargo, trainer, native or generator-spending runs beyond the existing pure tests.

## Codex takeover, 2026-11-02

Owner: Codex training takeover; same preparer/test claim, preserving Claude revisions. Added matching ACH-1207 schema-1 immutable snapshot wrapper, record_initial_state=true configs, executable/config byte-hash binding, complete checkpoint/reference state requirements, actual train_scenario/development_scenario input-role names, complete scenario/map/catalog/model closure comparison, serde default equivalence, exact scenario-to-seed mapping and fail-closed malformed evidence. Full pure suite: **55 tests passed in26.231s**. Preparation remains distinct from a reviewed frozen build and registered launch budget. No Cargo/native/trainer or optimizer calls. Detailed RED/GREEN evidence and exact commands: [training handoff](../../runs/ach-1208/training-handoff.md).

## Separate fresh-lineage alternative (analysis only, November 2)

The inherited-policy full ablation remains BLOCKED: old 20261030 per-rollout seed overrides are not recoverable from retained generator metadata. The finite ten-World mechanism qualification and new offline matched-initialization proof do not make that history complete.

[Fresh-lineage proposal](../../runs/ach-1208/fresh-lineage-ablation-proposal.md): existing actual Rust `--pipeline-job` Initialize can generate an untrained random legacy actor with zero Worlds/optimizer steps; existing Rust `--upgrade-platoon-policy ... --feature-schema v3` can then produce a v3-compatible actor, with newly added input coefficients explicitly ZERO. If full 76-input Xavier initialization is required instead, a tiny scenario-free exporter wrapper must call actual `new_model_v3` plus the existing private RNG/Xavier routine; no Python reimplementation. Both routes need a root-owned pinned origin receipt, explicit new lineage, and a separate typed empty-training-exposure mode; current schema-2 inherited checks must remain unchanged. Both ordinary arms then load the one actor and independently prove matched fresh critic/Adam/RNG/reference startup; no pipeline checkpoint resume. Lineage-local empty prior training is supportable, but global historical seed novelty remains unproved. No actor, CLI, Cargo, World, optimizer or new source was produced/run for this analysis. This alternative is PROPOSED, not preparation-ready or launch-ready.

Concrete future command inputs are now prepared in [fresh-lineage-origin-inputs-v1](../../runs/ach-1208/fresh-lineage-origin-inputs-v1/command-input-proposal.json): exact initializer config/job, two existing Rust CLI argv, existing frozen-v2 executable/build pins, actual source API pins and disclosed diagnostic metadata-input closure. No proposed command was executed and both future actor-output paths remain absent. The proposal specifies a separate schema-3 `fresh_rust_initialize_upgrade_v1` origin branch requiring actual no-parent/zero-work/zero-Adam initialize checkpoint plus committed actor/result/build/command provenance and exact upgraded-actor binding; inherited schema-2 history rules stay untouched. Root review is still required before source changes or these zero-World CLI operations. The future 336-call experiment remains unregistered; no long training is authorized.


## Root scoped closure, November 2, 2026

Preparer source and actual new schema3 fresh-lineage16/16/16 inputs delivered;83pure tests pass. Actual untrained origin uses2zero-World CLI operations. Consumer v4 and producer v2 remain pinned separately. Historical schema2 global exposure remains UNKNOWN. Future336episodes are a proposal only: no registered budget, startup proof or long-run launch.

See [combined results](../../design-docs/ACH-Board-Takeover-Results.md) and [execution ledger](../../runs/ach-1208/progress.md). Completion records this bounded delivery, not runtime activation or production promotion.
