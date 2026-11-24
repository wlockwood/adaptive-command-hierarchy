# ACH-1312: Pre-campaign behavioral gate and upper-layer training readiness harness

Status: DONE. Owner: Codex root / pilot. Priority: P1.

## Root review, November 18

Accepted end-to-end physical pilot integration. A pinned historical initial actor was evaluated on separately generated 8-case train and development panels, sampled for eight training episodes, updated once, then re-evaluated on the same eight development seeds. All 32 native calls completed. Measured raw credit has both signs across five strata, and the development score changed 642.044 to 640.330 (−1.714). Both panels failed the gate (all Defend strata had no losses or target damage), initial minimum logit margin was 0.000286, and Raid non-assault mass was 79.0%. The [live readiness receipt](../../.review/ach1312-first-update-live-v1/readiness.json) correctly returns ready_to_scale=false. No threshold change, automatic scheduling or promotion.

## Latest integration, November 18

Next action: bind a measured 1--3-update pilot with its independent train/development panels to the whole readiness receipt. The live diagnostic pipeline now counts raw positive, negative and zero eligible PPO samples by verified authored mission/map stratum and refuses to present partial stratification for unknown maps. Default receipt shape is unchanged. Trainer and readiness checks pass; no package was auto-approved. The current campaign CLI still consumes a first history row, so a pilot must supply the exact matching receipt/history without hand-entering counts.

Blocking dependency: none.

---

## Root review, November 18

33 tests pass for the synthetic receipt gate. The required `actor_advantage_by_stratum` field has no live trainer producer. Next: implement and validate the stratified count from real update samples against a receipt, then wire the independent panel gate prospectively. Keep out of current package preparation.

Claim (new files only): `tools/verify_first_update_readiness.py`,
`tools/test_verify_first_update_readiness.py`, `agent-board/ACH-1312-report.md`.
Follow [parallel boundaries](../ready-work-2026-11-12.md).

Next action: implement `tools/verify_first_update_readiness.py` and
`tools/test_verify_first_update_readiness.py` combining `first_update_gate.py`
and stratified credit/margin checks.

Blocking dependency: none. Awaiting Root review.

Delivered 2026-11-16 (see [report](ACH-1312-report.md)): `tools/verify_first_update_readiness.py` and
`tools/test_verify_first_update_readiness.py`. Coordinator reran
`cd tools; python -B test_verify_first_update_readiness.py`: 33 tests OK. Not run: Cargo, Native,
real-campaign audit, whole tools suite. Known gap: the audit expects `actor_advantage_by_stratum`
in the first training row and a panels JSON in a format defined by this tool; no real trainer
producer was checked, so real pilots fail closed until one exists. Thresholds are reasoned, not
calibrated. Next action: Root review; decide the producer/converter and wiring into
`prepare_resilient_profile.py`.

## Context and findings

The mechanical headroom check in
[overnight_fixed_training.py](../../tools/overnight_fixed_training.py) previously
passed any run whose parameters changed and had nonzero advantage, allowing
campaigns with near-tied logits, `79%` non-assault Raid bias, `16/16` saturated
Defend cases, and `-191.31` first-update development drops (`lane-00`) to run for
54.5 hours.

Both [first_update_gate.py](../../tools/first_update_gate.py) and
[resilient_training_scheduler.py](../../tools/resilient_training_scheduler.py)
(`max_dev_score_drop`) now catch first-update development drops, and future
training efforts are moving to higher-leverage hierarchy layers (`opening` /
investment decisions, Operations objective ranking, route selection) as tracked
across [ACH-1240](ACH-1240-investment-opportunities.md),
[ACH-1271](ACH-1271-protected-finance-opening.md),
[ACH-1290](ACH-1290-operations-objective-ranking.md), and
[ACH-1092](ACH-1092-route-learning-readiness.md).

## Scope and required behavior

- Build a unified pre-campaign readiness audit script
  (`tools/verify_first_update_readiness.py`) for short 1-to-3-update pilot runs
  across either platoon or upper-layer policies:
  1. Run [first_update_gate.py](../../tools/first_update_gate.py) checks (initial
     logit margin floor, masked non-intended action probability ceiling,
     positive credit share, `dev_score_delta >= -max_dev_score_drop`).
  2. Audit training/development panel composition for ceiling/floor saturation
     (verifying neither `initial_success_rate == 1.0` nor inert `0`-loss/`0`-damage
     rate exceeds configured caps per mission/terrain stratum).
  3. Require nonzero positive-vs-negative advantage contrast across strata and
     emit a [report_output.py](../../tools/report_output.py)-guarded
     machine-readable receipt (`ready_to_scale: true | false`) suitable
     for [prepare_resilient_profile.py](../../tools/prepare_resilient_profile.py)
     reviewers before committing multi-hour runs.
- Keep all tests synthetic/offline using fixture campaigns; do not launch native
  training campaigns.
