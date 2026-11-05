# ACH-1114: opening evidence scorecard

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Auditable scorecard exists, was used on retained real qualification runs, and preserves separate currencies, checkpoint causality, unknown attribution and protocol-only completion. Current pure suite rerun passes 14 tests; no unsupported defense strength is invented.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner GPT helper, claimed after root authorization and an exact-byte board recheck while this task remained READY/unclaimed. Delivered tool and nine passing pure synthetic/tempdir tests; see [ACH-1114 report](ACH-1114-report.md). Independent implementation under the approved opening spec/plan. Own only NEW `tools/opening_scorecard.py`, `tools/test_opening_scorecard.py` and `ACH-1114-report.md`. No Rust/Cargo/native episodes or edits to existing run artifacts.

Turn compact `ach-opening` result.json plus manifest.json into an auditable JSON/Markdown scorecard across one or more run directories. Read [ACH-1105 report](ACH-1105-report.md) and current `ach-minibar/src/opening/runner.rs` output structs. Use separate resource columns and explicit unknown fields. Never invent scalar reward or claim defense strength from turret cost.

Required: 60-second/horizon own checkpoint metal/energy generated/spent/stored/overflow and recorded income rate; generation split commander/extraction/other using the source-native catalog facts, with unknown grouping if catalog inaccessible; construction/production timing, first attributable mex income and productive ticks, completed/rejected/canceled/lost/unresolved counts, sunk project spend by economy/production/defense/mobile classes where source supports them. Starting bank is not production; per-job cost and native total spend/upkeep are not interchangeable. Keep first-income time separate from a second duplicate reward for rate/integral.

Result schema presently has sides/economy/generation/jobs/samples, events, ticks and action counts. `jobs.builder` may be a factory producer for production; source catalog role determines classification. `plan_completed` is protocol completion, not competitive victory. Root is extending production/combat; tolerate optional future fields without guessing their meaning. Enemy trade, asset retention under attack and actual defense utility remain null/not recorded until explicit evidence exists. Actor/referee labels must remain clear.

CLI suggestion: `python tools/opening_scorecard.py --run DIR [--run DIR...] --out NEW_DIR`; do not overwrite existing results. Produce scorecard.json and report.md, recording input hashes and missing-evidence reasons. Pure tests synthetic/tempdir only: input integrity, no initial-stock income, no scalar or guessed exchange rate, checkpoint selection never future, grouping by facts not names, missing catalog/metrics unknown rather than zero, nonfinite/refused malformed evidence, same-run mirrored side summaries. No training or simulator invocation.
