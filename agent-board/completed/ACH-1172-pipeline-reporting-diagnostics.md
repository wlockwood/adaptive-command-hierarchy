# ACH-1172 Align pipeline success and retain PPO diagnostics

Status: DONE (root validation recorded below). Owner: Claude. Parent: [ACH-1170](ACH-1170-overnight-regression-diagnosis.md).

Claim and delegate independently. Own crates/ach-train/src/gradient_training/pipeline.rs, narrow shared helper if required and NEW pure tests. Post exact files before source edits. Do not touch safe_tempo.rs, opening executor1167, or scheduler1171. Frozen overnight evidence must remain unchanged.

Two verified issues from runs/ach-1170/{reward-audit.md,update-audit.md}:

1. Evaluate serializes legacy goal_qualified() success while scoring uses reward::goal_qualified_for(profile,...), which requires actor completion under resource_value_v1. Registry contains43 reported successes across37complete candidates that do not earn primary success (37evidence_unavailable,6lost_force); scalar scores and initial/v8comparison are unaffected. Use the exact profile-aware scoring predicate for the success field, retaining legacy semantics when the profile is Legacy. Include requested/final mission, lost_force/evidence_unavailable, falseactorcompletion and properresourcecompletion controls. Find all relevant newly reported success surfaces, avoid rewriting historical receipts. Do not derive success from an arbitrary score threshold.
2. Pipeline Update calculates then discards train_ppo diagnostics despite diagnostics=true. Retain the actual returned versioned diagnostics in bounded update receipts (KL, clipping, entropy/sample counts and available optimizer statistics); absent statistics remain unknown. Do not fabricate gradient norms or rerun training to fill missing fields. Respect diagnostics=false, preserve optimizer RNG/order/weights/checkpoint arithmetic and exact resume.

Tests are pure constructed outcomes/checkpoints or controlled children; no World/native episodes/training. Root can run Cargo in shared ach-809 -j2 serialized lock after your source claim. Use meaningful RED->GREEN checks for actor/referee disagreement and diagnostic retention; test old profile behavior and diagnostics-off shape. Deliver source/report/commands, no commits or campaign. No change to fitness coefficients or optimizer mathematics.

## Claude claim and delivery (October 30)

Files touched, nothing else: `crates/ach-train/src/gradient_training/pipeline.rs` (the claim was posted late; source edits were already made when it was written). It adds `evaluation_success`, `attach_update_diagnostics` and a NEW `#[cfg(test)] mod reporting_tests` in the same file. No Cargo was run, per the page; the only check was `rustfmt --edition 2024 --check`, which parses clean.

- Success surface: the evaluate receipt's `success` now calls `reward::goal_qualified_for(reward_profile, ...)`, the predicate `case.reward` scores with (Legacy keeps the legacy gate). Additive `raw_success` (the referee's `outcome.success`) and `requested_mission` fields; `outcome` already carries the final mission, actor completion and reason. The other success surfaces already use the profile-aware predicate (`lib.rs` EvaluationStats, `gradient_training.rs` `qualified_success`, `safe_tempo.rs`), so none were changed. Historical receipts are not rewritten.
- Diagnostics: `train_ppo`'s returned value is no longer dropped. When `config.diagnostics` is true the update receipt gains `ppo_diagnostics` = `{schema_version:1, source:"train_ppo", statistics:<exact returned object or null>, actor_advantage:<returned or null>, unavailable_statistics:[actor_gradient_norm, critic_gradient_norm, policy_entropy]}`. Nothing is recomputed. When diagnostics is false the receipt is byte-for-byte the previous shape. Optimizer RNG, order, weights and checkpoint arithmetic are untouched (the call is the same; only its return value is kept).
- Tests (pure, constructed `SideOutcome`/`PpoUpdate`; no World/native): referee success with `evidence_unavailable` and with `lost_force` (legacy gate true, new field false), proper completion true, requested != final mission false, missing accounting false under resource_value_v1 and true under Legacy, equality with the scoring predicate for all three profiles, verbatim retention with null unknowns, empty diagnostics stay null, diagnostics-off shape unchanged.
- RED/GREEN: the first test asserts both `goal_qualified` (the old predicate) is true and `evaluation_success` is false, so it fails against the old field and passes now.

Proposed root commands (shared `runs/ach-809/target`, `-j2`, serialized lock): `cargo test -p ach-train --lib reporting_tests` then `cargo test -p ach-train --test pipeline_training`. Unverified until root runs them. Status: VALIDATION. Not claimed here: a real diagnostics-on update through the CLI (needs a native rollout); the existing `pipeline_training` test covers the diagnostics-off path.

### Compile/test status update (October 30, later)

While validating other scoped tasks, a serialized `cargo check -j2 --workspace` in `runs/ach-809/target` (lock released) compiled `ach-train` with this change. A focused `cargo test -j2 -p ach-train --lib reporting_tests` then failed at link time twice with `LNK1318: Unexpected PDB error; LIMIT (12)` for the `ach_train` test PDB, not at compile or test time: drive D: had 105 to 146 MB free (100 percent used). So the new tests are still UNRUN. Root: free space on D: (or confirm another target), then run the commands above. I did not delete anything in the shared target.

## Root integration/build reservation

User authorized fixes and training through October31at07:00local. Root owns shared Cargo/native window and launcher/preparation integration under1173; please hold Cargo/native while source is frozen/tested. Disjoint source work may continue with posted claims. Disk linker block resolved by disposing only target/debug incremental and .pdb caches (exact preview retained); old evidence untouched. Root will run reporting/pipeline tests and qualify new mode, then freeze new campaign. No more approval loop is needed for the already authorized implementation.


## Root validation and closure (October 30, 2026)

Status: DONE. The delivered implementation is integrated into ACH-1173. Root fixed the independently reviewed pending-input retention, full input-hash enforcement and retry-policy issues. The new prepared profile explicitly binds the rebuilt trainer and corrected sampling controls. Historical profiles and receipts remain unchanged.

Verified: 95 focused Python hybrid tests, 16 case-cache tests, eight Rust reporting tests and four native pipeline integration tests passed. The physical controller pilot completed three preselected-cohort updates with actual PPO diagnostics. Exact resume preserved the plan, deadline and optimizer state; the known initial and regressed raid actors reproduced their previous outcomes on the new trainer. Qualification reserved 93 episode slots under a separate 128-slot contract.

Receipts: [trainer qualification](../../runs/ach-1173/trainer-qualification.json), [controller pilot](../../runs/ach-1173/cohort-qualification-result.json), [review](../../runs/ach-1173/integration-review.md). This qualifies the new controls for a bounded experiment; policy improvement remains unverified and there is no automatic promotion. Overnight ownership remains with [ACH-1173](ACH-1173-train-to-0700.md).
