# ACH-1298 report: scout information and survival metrics

Worker: Claude board_1298. Diagnostics only. No scout policy, reward weight, running
recipe, Cargo target, native episode or real campaign run was touched or read.

## Delivered paths

- `tools/scout_information_metrics.py` (module and `--input JSON [--out JSON]` CLI)
- `tools/test_scout_information_metrics.py` (34 tests, synthetic authored fixtures only)
- `agent-board/ACH-1298-report.md` (this file)

## Validation

Run from `tools/`, named module only:

    python -B -m unittest test_scout_information_metrics

Result: `Ran 34 tests ... OK`. Python 3.10.11, stdlib only. Five throwaway mutations on
scratchpad copies (always-valid attribution, no reacquisition discount, stale contacts
counted fresh, scout-not-alive check removed, chaff category disabled) were each caught
by at least one test. Not run: Cargo, native/World, training, discover-all, any real capture.
No Lua check (no Lua change).

## Inputs

1. A capture in the `ReplayCapture` JSON shape. Only `frames[*].tick` and
   `frames[*].actors[side]` (`units`, `contacts`) are read. The `referee` block is never
   accessed, which a test proves by varying it (including NaN, wrong types, absent).
   Result carries `inputs.referee_read=false`.
2. A unit catalog: definition to `{metal, energy, health, nominal_dps, weapon_range,
   sight_range, radar_range, sonar_range, source}`. An entry without a non-empty `source`
   is wholly unknown (values become bounded unknowns). A radar/sonar range must be stated as
   `0` for units without that sensor; an omitted range is unknown, not zero. Fixtures use
   invented `synth_*` definitions, so no friendly unit name was resolved or used.
3. Optional authored: `assignments` (unit, role scout/chaff/other, optional tick window) or
   `scouts` shorthand; `engagements` (window, ally ids, target ids); `damage_events`
   (tick, attacker, target, damage, kill, harassment, optional `attribution
   {scout_id, evidence}`); `expected_targets`; `Params` (diagnostic constants, documented
   as not reward weights).

## What is measured

- **Fresh contact coverage.** Fresh = currently sensed and age within `fresh_age_s`.
  Ghost/remembered and over-age contacts are stale and give no coverage or credit. Time
  is the frame hold (capped by `max_hold_s`; the rest is reported as unobserved).
  Fractions use tracks-ever-fresh as denominator unless `expected_targets` is supplied.
- **Radar versus LOS.** Reported as separate `awareness` and `identification` families in
  coverage, credit and engagement output; never summed. Radar-only contacts inside a
  scout's nominal sight range are counted as an occlusion/mismatch flag.
- **Marginal versus team-wide.** `team_available_fresh_seconds` sits beside
  `scout_marginal_seconds {lower, upper}`. Lower = only scouts can have produced the
  contact; upper adds shared and unknown-range cases. Per-scout sole/shared is exact for
  overlapping scouts.
- **Track freshness and loss.** Fresh/tracked/stale seconds, longest gap, loss events with
  reason (ghost/remembered/absent/aged_out), reacquisition count. A loss coinciding with a
  scout loss is flagged `coincident_with_scout_loss`, always `causal_claim=false`.
  Killed targets (damage event `kill`) retire the track instead of counting a loss.
- **Novelty.** Detection weight 1 (0.25 for sourced zero-DPS targets). Reacquisition after
  a gap is worth `weight * r^n`; an identity upgrade (radar to LOS) is worth
  `identify_weight`. One track's total is bounded by `weight * (1 + r/(1-r))`.
  Sub-gap flicker earns nothing.
- **Information during allied engagement.** Per authored window: target-seconds fresh,
  LOS-identified, radar-awareness-only, stale/absent, scout-sole fraction, allies alive
  fraction, novel credit inside the window.
- **Damage.** Allied damage value (bounded), scout-sole co-occurrence (labelled
  non-causal), and explicitly attributed value. A causal claim is made only for an
  attribution with evidence text, naming a declared scout that is alive in the actor view
  at that tick. Everything else is recorded as invalid or absent.
- **Harassment.** Only events by an authored scout explicitly flagged `harassment`; unflagged
  scout damage is raw-damage only. Each is classed defended / possibly_defended
  (unidentified or unarmed-unknown nearby contact) / undefended (area within
  `defense_radius` inside a known sight circle, no armed contact) / unknown.
- **Scout survival and value at risk.** Loss tick (absent or health 0, cause `unknown`),
  lifetime, min health, value lost, known and possible threat seconds and value-seconds.
  Value is metal; energy is added only if `energy_per_metal` is declared.
- **Chaff.** Chaff-role units are excluded from scout credit and totals; their incidental
  credit, survival and loss are reported in a `chaff` block. Diversion is explicitly
  unknown.

Value bounds use `{known, unknown_count, lower, upper}`, where upper uses the largest sourced
catalog value per unknown and is `null` when none exists.

## Missing capture fields: bounded unknowns, no recapture

Every run lists `unknowns` (field, status, count, effect). Existing captures give:
no per-contact observer (attribution inferred from ranges, reported as lower/upper), no
per-unit sensor range (catalog used, otherwise unknown widens upper), no occlusion flag,
no damage log, no enemy target assignments.

Proposed passive extension (also emitted as `proposed_schema_extension`); all optional and
serde-default, so old captures remain valid:

- `ReplayContact.observers`: `[{unit_id, sensor}]` for exact attribution.
- `ReplayContact.first_current_tick`: separates new from re-found tracks.
- `ReplayContact.occluded_by_terrain`: own unit in nominal range without native LOS.
- `ReplayUnit.sight_range / radar_range / sonar_range / radar_active`.
- Sibling authored log: `damage_events` (tick, attacker, target, damage, kill,
  target_health_before), `sensor_assist {scout_id, evidence}` on an event only when the
  engine or scenario records the scout's sensing enabled that shot, `threat_targeting`
  (enemy to target), and `assignments`.

None of these is required for the metrics; they only tighten the bounds.

## Limitations

- Attribution is range geometry without terrain; sole-scout credit is a lower bound.
- Contact positions come from the actor view; the catalog sight range is nominal, so a
  scout with an upgraded range will yield `unattributed` contacts (visible in `unknowns`).
- Threat exposure counts only fresh enemy contacts, not stale threats.
- Co-occurrence of scout coverage and damage is descriptive only.
- Weights and radii in `Params` are diagnostic defaults chosen up front; they are not tuned
  to outcomes and were not calibrated against any real run.
- Sampled captures: a frame is held for at most 5 s; larger gaps are reported unobserved.
- Engagement windows include frames with `start <= tick < end`.
- Nothing is wired into any CLI, reward or board index; root decides integration. No
  source tests here are tactical qualification or permission to train.
