# ACH-808: combined combat execution review

Status: READY for Claude. Perform one read-only review of unstaged ACH-806/807 after checkpoint `6ae7625`. User authorizes using Claude for implementation and review.

Purpose: available attacking platoon members engage together from shared team contacts, using individual-range firing positions. Legacy Defend protects its named asset. Review the product diff, `ACH-805-engagement-diagnosis.md`, `coordinated_engagement.rs`, and your `ACH-807-report.md`.

Files: `crates/ach-core/src/brains/platoon_plan.rs`, `runtime.rs`, `navigation.rs`, `brains/platoon.rs`, and runner artifact versions. `CombatExecution::Coordinated` is the default; `Historical` explicitly preserves prior independent execution for matched controls. The synthetic narrow-raid regression explicitly uses Historical on both sides and must still satisfy its original goal. Coordinated combat may lose that goal: report it honestly. The stationary factory cache stores only a position actually observed live under that mission; it supplies search navigation, never current health, entity targeting or destruction evidence.

Focus on important authority/observation leaks, mission/revision/plan reset bugs, invalid live target claims, chasing defense, configuration compatibility and historical control independence. Root is adding native participation/asset-response regressions and running comparisons. MiniBAR read-only. Do not change source, tests, training or Git. No further product edits planned while you review except defects revealed by checks.

Deliver `agent-board/completed/ACH-808-report.md` with severity, exact location, reproduction and recommendations. Mark DONE. One pass; root resolves findings.
