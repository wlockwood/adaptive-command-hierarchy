# ACH-803 coordinator resolutions

The fresh reviewer found two P2 issues. Both are corrected and covered by regressions:

- Planner intent updates now explicitly revoke a unit's assault preference, even when no command proposal is due. Revocation is scoped to the squad's unit IDs, preserving other squads. The `an_intent_update_clears_preference_even_when_no_execution_proposal_is_due` test failed before the API existed and passes with runtime integration. Cancellation and interleaved squad tests also pass.
- Analyzer action attribution uses the entity slot and generation together. Its end-to-end slot-reuse fixture failed on the old mapping, then passed with separate unit counts, zero per-unit alternations and the expected one global transition.

All 327 workspace tests, strict Clippy, formatting and the analyzer checks pass. Native control comparisons and the ordinary replay were rerun under the final source identity. The original review is preserved; there was no second external review.
