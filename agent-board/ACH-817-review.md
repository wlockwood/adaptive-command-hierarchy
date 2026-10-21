# ACH-817 whole-change integration review

Reviewed the working tree against `a7cf462`, the new source/tests/example, ACH-603 P1 design and portable native patch/applied sibling `world.rs`. ACH-818 scratch was excluded. No product edits or commits made.

## Important

1. **Attrition uses a different region position from the existing referee.** `crates/ach-core/src/brains/platoon.rs:158` tests the witnessed event's death position, while `crates/ach-minibar/src/evaluation.rs:21-49` records each victim's position before the world step. Movement across the objective boundary during the death step therefore creates actor/referee disagreement even with full LOS. This is a pre-existing referee convention newly exposed by the implemented actor Attrition path.

   Reproduced using the existing debug runner and synthetic JSON only: `runs/ach-817/review-region/edge.json` and `edge/summary.json`. The hostile combat victim was at `(255.3309, 202.3433)` at tick 15 and died at `(256.99756, 202.33614)` at tick 16. With objective center `(100,200)`, radius `156`, the referee reports success but the witnessed actor fails `EvidenceUnavailable`; `completion_disagreements` is `1`. The reverse crossing can create the opposite disagreement.

   Root's proposed bounded correction is sound: retain actual death position for diagnostics, and add an optional prior legal position for Attrition only when the host has exact LOS for this victim at `event.tick - 1`. Never populate it from radar, remembered contacts or authoritative private state. Missing prior LOS must leave Attrition unconfirmed; Destroy can still use exact victim ID and event tick. Keep the inclusive event-time mission window and serde default/empty skipping. Document that preserving the referee convention conservatively excludes a victim first seen at death from Attrition. Add both crossing directions and absent-prior-LOS regression cases. This evaluates the proposed contract; the correction itself was not reviewed or verified here.

## Optional improvement

- **Expose partial witnessed Attrition progress.** `platoon.rs:161` returns progress only after the threshold is met; one accepted loss toward a two-loss order still reports `0.0`/Unknown. ACH-603 proposes `min(count / min_enemy_losses, 1)`. This does not break completion, but hides useful observed progress. Add a one-of-two assertion if implemented, preserving default-off output.

## Remaining assessment

No other substantive findings in event-time LOS/side scope, completed-unit filtering, simultaneous-removal capture, queue retention and final delivery, exact-target matching, inclusive issue/deadline filtering, accepted-success precedence over same-observation force loss, default-off serialization/action paths, or viewer receiving-tick/large-ID handling. The native capture is separate from existing contact-memory removal and state hashing. The adapter does not read the referee ledger.

Reviewed existing focused tests and ran the synthetic probe plus `git diff --check` (passed). Workspace/native test results and bootstrap reconstruction were supplied by root; this review did not rerun those suites. Release/native parity and visible browser qualification remain root's pending checks, not results established by this review.
