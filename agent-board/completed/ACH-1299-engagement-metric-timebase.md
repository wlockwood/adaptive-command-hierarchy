# ACH-1299: Correct engagement metrics for sampled and changing rosters

Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1299. Priority: P1.

## Root closure, November 13

The offline engagement metric is accepted after sampled-time/roster/unknown-loss
repairs and protected output integration. Captured gaps and missing shot/damage
attribution remain explicitly unknown; no tactical result was changed.

Root combined verification: **218 tests passed in 19.073 seconds**. The current
analyzer and auditor each ran with child creation/networking blocked into new
review outputs; before/after SHA256 inventories match all 7,502 campaign files
and 317,517,347 bytes. Scope is source/tool qualification, not Native training,
policy improvement, promotion or reuse of a spent allowance.

Next action: none for this accepted delivery. Later experiments remain separate.
Blocking dependency: none at the delivered scope.

## Earlier delivery and review history

Claimed paths: `tools/engagement-order-metrics.py`, `tools/test_engagement_order_metrics.py`. No Rust source, replay capture, or training recipe edits.

Next action: root review and acceptance of the corrected analyzer and tests.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own [engagement metrics](../../tools/engagement-order-metrics.py) and
[their tests](../../tools/test_engagement_order_metrics.py). The analyzer currently
uses `enumerate(frames)` as time and builds its roster only from frame zero,
while [ReplayFrame](../../crates/ach-minibar/src/replay.rs) records native ticks and
production can add units later. Existing fixtures omit ticks and do not cover
this mismatch. Treat this as a source-backed defect hypothesis to reproduce.

Use recorded native times for launch/exposure/death bounds and durations. Handle
reinforcements, multiple mounts, removed contacts and incomplete metadata without
assuming every absent unit died. Sampled observations cannot establish an exact
impact/death tick or continuous exposure between frames; report bounds or clearly
document the integration approximation. Legacy captures need an explicit
timebase convention, never an unlabeled index-as-tick result.

Acceptance: nonuniform stride, terminal frames, late spawns, duplicate/nonmonotonic
ticks, sensor-only disappearance and missing cost are covered. Distinguish shots,
hits and damage. Preserve original captures and emit versioned corrected reports;
do not regenerate training evidence or claim altered tactical outcomes.

## Delivery (Gemini worker_1299, 2026-11-13)

- Reproduced and fixed the frame-index-as-tick and frame-zero-only roster defects in [engagement-order-metrics.py](../../tools/engagement-order-metrics.py), emitting versioned schema `ach-engagement-order-metrics-v2` without modifying input captures.
- Uses recorded `frame["tick"]` values (`timebase="native_tick"`) with duplicate/nonmonotonic/mixed tick refusal; labels tickless legacy captures explicitly as `timebase="legacy_frame_index"` (refused under `--strict-timebase`).
- Discovers reinforcements across all frames (`first_seen_tick`, `spawned_after_start`), reports `{after_tick, by_tick, exact}` event bounds and `backward_hold` exposure tick approximations with `{min, max}` bounds, tracks multi-mount `shots_fired` cleanly (missing -> `null`), separates `shots_launched`, `observed_damage_taken`, and unavailable `confirmed_hits` (`null`), and avoids marking `sensor_only_disappearance`, `reappeared_alive_at_end`, or `removed_contacts` as unit deaths.
- Validation: `python -B -m unittest discover -s tools -p test_engagement_order_metrics.py` passed 8/8 tests in [test_engagement_order_metrics.py](../../tools/test_engagement_order_metrics.py).
- Limitations: sampled frames cannot prove exact inter-frame death/impact ticks or continuous exposure; `confirmed_hits` remains `null` because `ReplayCapture` lacks hit attribution; `observed_damage_taken` sums sampled own-unit health drops and does not recover unobserved inter-sample repair or overkill.

## Independent review and repairs (Codex review_queue_20261113, November 13)

Metric source accepted after red-to-green regressions; **keep REVIEW for ACH-1305 output safety**. A missing friendly unit with no current complete referee evidence previously acquired `died=10` and `metal_lost=50` from two actor samples. It now remains an unknown loss, while an actually complete referee roster can confirm death with the latest observed-alive bound. Exposure upper bounds now include all unsampled interior ticks, including gaps with two unexposed endpoints. Original fixtures that assert confirmed death now supply referee evidence. Added coverage for later referee confirmation without changing actor `last_seen_tick`. `python -B -m unittest discover -s tools -p test_engagement_order_metrics.py`: **13 passed** (previously 8). Independently reproduced `--output <run>/replay.json` overwriting its own input in a disposable fixture; no real capture was touched. ACH-1305 must cover this CLI before acceptance.

Follow-up missing-metadata regressions also preserve unknown exposure at absent
samples and use the last actual shot-counter observation for shot bounds.
Intermediate unexposed samples cannot exclude an earlier brief exposure, so the
first-exposure lower bound uses only an initial present sample (otherwise it is
unknown). Final rerun: **13 passed**. The ACH-1305 output issue remains open.
