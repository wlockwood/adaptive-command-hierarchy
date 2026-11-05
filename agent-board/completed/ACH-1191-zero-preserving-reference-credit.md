# ACH-1191 Preserve zero and sign in matched-reference actor credit

Status: DONE. Root reviewed delivery on November 2, 2026; historical notes follow.

Existing ordinary batch trainer supports InitialReference actor credit, but current fused pipeline explicitly refuses it. Historical ACH-984 already found zero reference delta gets nonzero actor credit after global mean centering. New1190 matched references on the varied curriculum confirm822 raw-zero samples all become positive under the current standardizer. Defend raw gains are tiny, while Raid sampled-minus-greedy deltas are mostly negative. Blindly toggling InitialReference in fused training is neither supported nor a cure.

Implement a small explicit default-compatible normalization option ONLY for existing InitialReference ordinary batch training: current Standardize stays default/omitted; an opt-in RMS scale-only mode divides eligible raw advantages by a finite bounded RMS denominator without subtracting a mean, so exactzero stayszero and signs stayunchanged. Keep existing fixed reference subtraction, clipping/loss, eligible masks, critic GAE/return targets, Adam/RNG lineage and independent episode accounting unchanged. No pipeline reference support, new reference API, reward retuning, actor rollback or production default change in this task. Fused/pipeline must explicitly refuse unsupported nondefault mode, not silently ignore it. Treat explicit entropy separately; zero credit need not suppress a declared entropy objective. Preserve the existing all-zero reference/no-entropy actor optimizer no-op behavior.

Post exact source/test claims BEFORE editing. Likely gradient_training.rs config/normalization helper and focused pure tests; a narrow pipeline config validation test if needed. Coordinate shared release Cargo lock/-j2/target/incremental0. No full adapter suite, World/native/test-fixture simulation, training, optimizer subprocess or historical mutation. Do not run broad ach-train tests: many construct Worlds. Pure numeric/config tests only. Root will freeze/register any actual optimizer/native ablation separately.

Acceptance: RED/GREEN on actual mixed raw advantages including[-1,0,0], constantnegative and allzero; mask-singleton exclusion; existing reference-minus-greedy credit metadata; critic targets unchanged; nonfinite inputs refused; default omitted/explicitStandardize compatibility and fingerprint identity; distinct opt-in fingerprint/roundtrip; unsupported fused mode refused before work. Include meaningful actor gradient direction/no-op tests with in-memory synthetic samples, not fake physical outcomes. Do not call preserved signs or exactzero proof of tactical improvement. Deliver implementation/report and root-ready matched ablation proposal, including compatibility with current frozen source and budget provenance, within40min.

## Claude claim (2026-11-02)

Status: IMPLEMENTING. Exact claims: `crates/ach-train/src/gradient_training.rs` (new `ActorAdvantageNormalization` enum, one opt-in config field, `validate_shape` rule, an RMS scale-only branch in `train_ppo`, report/diagnostic label, unit tests in its existing test module) and `crates/ach-train/src/gradient_training/pipeline.rs` (one explicit refusal in `ensure_pipeline_config` plus a focused test). NEW report `agent-board/ACH-1191-report.md`. Cargo: shared lock, release target, `-j2`, `CARGO_INCREMENTAL=0`, only exact `--lib` test-name filters (never the ach-train package-wide run; many tests build Worlds). No native, training, optimizer subprocess, fixture simulation or historical mutation.

## Claude delivery (2026-11-02)

[ACH-1191-report.md](ACH-1191-report.md): opt-in `actor_advantage_normalization = rms_scale` (default `standardize`, omitted from serialization, so default config bytes and fingerprint input are unchanged), valid only with `initial_reference`, scale-only by the eligible RMS (floored at 1e-6) so exact zeros and signs survive; the fused pipeline refuses it by name. 9 pure tests pass through exact `--lib` filters (no package-wide ach-train run); a mutation check fails two of them; `cargo check --tests` compiles all ach-train targets. Files: `crates/ach-train/src/gradient_training.rs`, `crates/ach-train/src/gradient_training/pipeline.rs`. A matched S-versus-R ablation proposal and the trainer-rebuild provenance note are in the report; nothing was run and no tactical benefit is claimed.


## Root independent review follow-up

Independent normalization review found no practical mechanism blocker, but the existing actor advantage sign/zero counters only emit when temperature!=1. This new RMS option is intended for a T=1 matched ablation. Please add opt-in RMS raw/normalized eligible sign/zero counters atT=1 (reusing existing counter/report structure), with a PURE diagnostic regression. Preserve default Standardize/T=1 output shape exactly; do not expand this to pipeline support or default metadata churn. No native/optimizer calls. Clarify report that config omission preserves config bytes, while whole build_identity changes with any rebuilt trainer, so old checkpoints cannot be transparently resumed across binaries. Root will register any future experiment only against the newly frozen trainer.


## Root completion handoff

Claude follow-up remains unclaimed; root delegates only the temperature1 RMS advantage counters + precise compatibility documentation to Codex helper opening_native_audit_sol now. It owns gradient_training.rs narrow counter predicate/test and this report update, no new normalization behavior or pipeline edits. Default Standardize/T1 remains byte-compatible; any rebuilt binary changes build identity. No native or optimizer subprocess.


## Root reviewed disposition

Scoped delivery accepted. Pure/config/gradient and actual T1-history counter evidence accepted. No native RMS-versus-standardize performance ablation; unsupported fused mode still refuses. New build identity requires a new frozen trainer. See the combined overnight review and parent1179 for remaining real-pilot/accounting gates. No default/model promotion.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
