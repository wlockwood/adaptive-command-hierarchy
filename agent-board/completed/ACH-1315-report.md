# ACH-1315 report: opposing (Shortest-favored) route witness

Status: NEGATIVE for the existing source-only TRAIN02 candidate; no credible
replacement candidate exists from source alone. Source and arithmetic only: no Cargo,
native/World run, training or optimizer. Owner: Claude board_1315.

## Observations (from retained read-only evidence)

- Source paths: Shortest 5760 (2 points), Safer 6709.02 (54 points, 128-unit grid
  steps, 630 degrees of total turning). Mover: Armmanni, speed 42, acceleration 6.435,
  turn 19.91 deg/s. Frozen deadline 4906 (formula adds 97.9 acceleration ticks and a
  15-tick cadence to Safer distance/speed ETA 4792.16).
- The deadline is 113.84 ticks above Safer distance/speed ETA, but only 15.94 above
  Safer ETA plus acceleration allowance and 0.94 above that plus cadence. Shortest ETA
  plus acceleration is 4212.19, so 693.81 ticks of slack. The window between
  Shortest-late and Safer-late is about 580 ticks.
- Both original masks are legal at the frozen deadline (mask is `distance/speed <=
  remaining`; turning and acceleration are not in it: `terrain_route_policy.rs:275`).
- Reward decomposition from retained actual runs: 1000 primary + 12 survival +
  about 1-3 timing bonus - action penalty. With zero starting energy, Corcan cannot
  fire, so no survival gap exists. If both reach, the gap is at most the timing
  bonus (about 3 raw) against the unchanged 100 raw threshold.

## Assessment: can the existing candidate distinguish Shortest from Safer?

Not as designed. A 100-raw gap requires Safer to fail the goal (timeout) while
Shortest completes. That depends on Safer's realized time exceeding 4906, i.e. less
than 1% above its ideal kinematic time. This is a knife edge set by unmodelled factors,
not a mechanism established by source. Direction is also unknown: the executor
(`terrain_navigation.rs` ~lines 770-805) shortcuts up to 16 waypoints ahead and, for
Safer, permits a chord only if its disclosed-threat cost does not exceed the planned
segment's. That is a source reading, not a measurement: it suggests realized Safer
distance could be well below 6709 and so would beat 4906, in which case both arms
reach and the outcome carries no headroom. Conversely a turn-limited mover could miss.
Realized/nominal time for a slow turn-limited mover is unmeasured (the only retained
movers were fast; Safer reached at 2090 vs 2040 for a straight route). Hypothesis,
not observation: either outcome is possible.

## Limiting physics and next concrete source change

Mask legality is evaluated on nominal distance/speed, while a Safer miss needs realized
time above the deadline. For both masks to stay legal AND Safer to miss, the gap between
nominal and realized time must be made large and known in advance, and the mask does not
see it. Pure source cannot establish it. No relaxation of thresholds or deadline below
Safer ETA is proposed.

Next concrete source changes (each source-only, needing Root review):
1. A source-side realized-time bound for the pinned Safer and Shortest executions (the
   repo's `ach-pressure-geometry.rs` already charges turns/turn_rate and braking for an
   upper bound; extend it to the executor's shortcutting so a retained lower AND upper
   bound for both arms exists before any native proposal).
2. Only if that bound shows Safer's lower bound above a deadline that still keeps
   Safer's nominal mask legal and leaves Shortest's upper bound below it, freeze that
   deadline by formula. Otherwise a different mechanism is needed (for example a
   consequence on the Safer route that is legal and observable, such as exposure to a
   source-identified weapon that can actually fire), which would be a new source family.

## Proposed opposing mechanism (HYPOTHESIS, unmeasured, conditional on change 1)

- Mechanism: slow, turn-limited mover; Safer is a many-waypoint detour; deadline sits
  between Shortest's realized upper bound and Safer's realized lower bound.
- Legal masks: both true at the frozen deadline by the unchanged `route_features`.
- Stable goal: Withdraw/Reach, rally (6528, 3200) radius 64, unchanged.
- Matched controls: exact S/F input copies (twins); a control with the deadline set
  above Safer's realized upper bound (expected both reach); a control with no detour.
- Unknowns kept honest: native delay, HP, goal outcome, enemy shot count, footprint.
- Falsification: (a) both arms reach in the twin-matched test (no headroom); (b) any
  reward gap under 100 raw; (c) masks change or pins invalidate; (d) Shortest does not
  outperform Safer in the development set; (e) held-out reversal.

## Bounded native protocol (PROPOSAL ONLY, not authorized, no registration)

- At most 4 calls (S/F plus twins), development family only; a separate held-out family
  with disjoint ancestry and seeds, and no outcome-guided curation.
- Identity pins: inputs manifest, proposal, source acceptance and report sha256 from
  `DELIVERY-RECEIPT-v2.json` (re-verified by the preflight); plus executable hash to be
  added by Root. Requires fresh explicit Root authorization and an independent review.

## Executable evidence

`runs/ach-1315/preflight.py` (pure, read-only) re-verifies the four pins, recomputes the
ETA arithmetic, and refuses the existing candidate. `check_proposal` refuses: missing
authorization, more than 4 calls, worker registration, changed threshold, illegal masks,
shared dev/held-out ancestry or seeds, spent-window reuse, outcome-guided curation, and
missing falsification criteria.

- `python -B runs/ach-1315/test_preflight.py`: Ran 5 tests, OK (log: `test-output.log`).
- `python -B runs/ach-1315/preflight.py --root .`: exit 0, all pins match, verdict
  admissible = false (output: `preflight-output.json`).

## Not run / limits

No Cargo, native, World, training or optimizer. The executor-shortcut reading is from
source only and was not simulated. Python 3 only; the preflight proves arithmetic and
refusals, not tactical outcomes.
