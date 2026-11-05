# ACH-1094: October 25 overnight review

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Completed overnight review, finite matched evaluation and continuation preparation are delivered. Selected parallel032 is an unpromoted initializer; subsequent launch state is historical and must not be interpreted as current readiness.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Codex.

User requested evaluation of the completed overnight campaigns, necessary readiness changes and instructions for more training. No new extended run is authorized by this task's interpretation: prepare and hand over the launch command.

[Results, commands and replays](../../design-docs/ACH-Overnight-Review-2026-10-25.md).

Both learners stopped on deadline: 123 committed updates, 13,600 total episodes including evaluation, 5,100 sampled training rollouts. All committed chains and frozen identities verify. Matched review: 132 historical calls over eleven actors, then 160 fresh calls over five frozen selections. Parallel update 32 is the unpromoted selected initializer: 20/32 confirmed goals versus bootstrap 18/32, with 21.21% less pooled lost resource value. Raid success remains only 4/16. Latest slope fails all sixteen Raids.

Added an opt-in new-campaign diagnostics flag, preserving defaults and frozen resume settings. Controller tests 29 pass; Python tool suite 256 pass. Four-episode smoke on frozen v7 validates telemetry/fusion/scheduling and finite outputs. Six captures reproduce compact final hashes. No Rust changes, Cargo builds or new long training in this review.

Prepared `runs/parallel-continuation-2026-10-25`: 32 workers, 128-case batches, 1–256 units/side, selected actor with fresh optimizer/critic, diagnostics/fusion/scheduling enabled, October26 07:00 Pacific cutoff. All bindings verify, ready, zero batches. Old frozen campaigns and experimental terrain switches remain untouched.

Native review window is complete. The prepared next learner is not running; check its state before starting other native work. Claude retains existing source ownership. [ACH-1095](ACH-1095-funded-raid-diagnosis.md) is a read-only follow-up that can proceed concurrently with training.
