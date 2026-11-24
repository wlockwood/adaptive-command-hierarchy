# ACH-1298: Measure scouts by useful information and survival

Status: DONE / ROOT REVIEWED. Owner: Claude board_1298. Priority: P2.

## Root closure, November 13

The offline scout metric is accepted with unknown resource valuation preserved
and its CLI protected by the shared output boundary. Attribution remains bounded
sensor geometry, not demonstrated causal value or a new reward. The proposed
capture/schema extension is future work, outside this delivered metric.

Root combined verification: **218 tests passed in 19.073 seconds**. The current
analyzer and auditor each ran with child creation/networking blocked into new
review outputs; before/after SHA256 inventories match all 7,502 campaign files
and 317,517,347 bytes. Scope is source/tool qualification, not Native training,
policy improvement, promotion or reuse of a spent allowance.

Next action: none for this accepted delivery. Later experiments remain separate.
Blocking dependency: none at the delivered scope.

## Earlier delivery and review history

Delivered (new files only): `tools/scout_information_metrics.py`, `tools/test_scout_information_metrics.py`
(34 tests, authored synthetic fixtures), [report](ACH-1298-report.md) (definitions, limits, proposed
passive schema extension). Coordinator reran `cd tools && python -B -m unittest test_scout_information_metrics`:
34 tests OK. Agent-reported (not rerun): five throwaway mutations each failed at least one test. Limits:
attribution is range geometry only (sole-scout credit is a lower bound); value is metal-only unless
`energy_per_metal` is given; `Params` constants are fixed diagnostic defaults; nothing is wired into a CLI,
reward or recipe. No real capture was read.

Next action: root review and decision on integration/schema extension. Blocking dependency: root review.

Next action: implement passive offline sensor-contribution metrics with authored
actor-view contact histories and source-backed unit values.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new `tools/scout_information_metrics.py` and tests. Read
[observation model](../../crates/ach-core/src/observation.rs),
[replay capture](../../crates/ach-minibar/src/replay.rs), and
[training workflow](../../design-docs/AI-Training-Workflow-v2.md).

Measure fresh contact coverage, freshness/loss of tracks, information delivered
during allied engagement, scout survival/resource value at risk, and explicitly
known harassment damage value. Separate radar awareness from LOS identification
and marginal sensor contribution from team-wide availability. Do not claim one
scout caused an ally's hit without attribution evidence or use referee positions
as policy observations. Repeatedly reacquiring one harmless unit is not unlimited
new information.

Acceptance: overlapping sensors, missing attribution, ghost/remembered contacts,
occlusion/unknown range, scout loss, chaff assignments and undefended targets are
covered. Missing capture fields produce bounded unknowns and a proposed passive
schema extension, not a recapture requirement. Report diagnostics only; do not
change scout policy, reward weights or the running training recipe.

## Independent review and bound repair (Codex review_queue_20261113, November 13)

Metric source accepted after fixing an invalid uncertainty bound; **keep REVIEW for ACH-1305 output safety**. Reviewed actor-only reads, radar versus LOS, overlapping sensors, explicit damage attribution, novelty discount and missing-field diagnostics. An unknown/unsourced unit could exceed every sourced catalog value, yet the module used that unrelated maximum as a finite upper bound (an existing fixture even supplied unsourced metal 999 while asserting upper 200). Added a failing regression; unknown sums now retain the known lower amount with `upper=null`, while fully known sums remain exact. `python -B -m unittest discover -s tools -p test_scout_information_metrics.py`: **35 passed** (previously 34). The old report's finite-maximum statement is superseded by this repair. The `--out` CLI still uses unrestricted report writes and is explicitly included in ACH-1305; no real capture was read or recaptured.
