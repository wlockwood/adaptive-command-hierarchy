# ACH-708 coordinator resolution

Claude's single independent pass found no Medium or higher findings. Root and focused helpers resolved the following against the reviewed source, then reran the final campaigns and comparison suites:

- L2: shared training scenario loading rejects sampling, teacher-rollout and trace flags on either side. A failing-then-passing integration test covers all six combinations before output creation; development remains deterministic.
- L3: reports identify `train_rollout_score_before_update`, its behavior and selected-score provenance. Development score still selects the checkpoint; teacher/sampled rollout scores are not presented as post-update greedy performance.
- L4: supervised loss and logit gradients use stable f64 log-softmax. A 200-logit-gap regression has finite loss and correct gradients even when the public f32 sampling distribution underflows a target probability.
- L5: resume reconciles history against checkpointed iterations, atomically trimming future rows and an incomplete tail. Missing, gapped, duplicated or invalid committed history is refused. New unit tests cover interrupted and malformed histories.
- I3: lifecycle masks now mirror planner expiry and protected-asset-loss overrides before ordinary dwell. The core regression covers deadline, missing/live/inactive asset and a different plan's dwell.

L1 remains a bounded cost-only optimization: every typed policy decision currently receives its legal teacher label, including ordinary inference. Retaining this contract avoids returning a fabricated teacher label. Expert labels are not actor inputs. A future change can introduce explicit label-collection control and measure saved time.

All 314 Rust workspace tests, formatting and strict workspace Clippy pass. Final source identities, native DPS evidence, campaign histories, exact model SHA and held-out aggregates are in [the qualification receipt](../../design-docs/qualification/2026-10-20-gradient-training.json). The original review report is preserved, and no second external review is implied.
