# ACH-1168 pressure-v2 acceptance criteria (written before any native observation of these cases)

These criteria classify what each case produced. They never retune a case. A case that does not create its
conditions stays recorded as failed and **unsuitable teaching data**; it is not renamed, reseeded, re-planned or
re-run with different inputs. Static fixtures and the pure previews support no pressure, success or learning claim.

## Terms

- *Forward extractor*: the single adaptive expansion (`max_expansions = 1`). It is identified from native evidence only:
  the first side-0 `jobs` entry with `definition == "armmex"` whose `requested_position` is exactly (1920, 768), built by the
  side-0 `armck`. The scripted home mex (job 1, (768, 768)) is never the forward extractor.
- *Unfinished project*: that job's frame is owned by side 0 and its `progress` is strictly increasing across at least two
  consecutive `construction_risk` samples (or two replay samples) before the job reaches a terminal state.
- *Window*: from the first progress sample to the job's terminal tick (completed, canceled, frame destroyed) or the horizon.
- *Pressure*: a side-1 armed unit whose profile weapon envelope (range + position error + body + 32) covers the builder or
  site, observed by the actor with the visibility class recorded (Radar = anonymous, LineOfSight = identified).

## Stage 0: pure, before any native call (must hold for every case; stored preview receipts)

Evaluated on the ACH-1163 schema-1 `--preview` of the exact case file, never on the declared plan:
I1 input hashes equal the case map/catalog/wind files; I2 exactly one scripted extractor per side, at index 0 on the public
home node (so no scripted forward mex exists for rolling_bootstrap to strip); I3 no LLT or other defense job in
bootstrap or host jobs; I4 host jobs equal bootstrap jobs (continued production appended nothing) and the metal limit leaves
less than one `armwar` (270) of slack; I5 production census exactly side 0 = armck, armpw, armpw and side 1 = armflea, armpw,
armpw (pressure cases) or none (calibration); I6 armck is produced by the lab and the two escorts follow it; I7 wind contract
applied and the energy opening equals the registered receipt; I8 `plan_sha256` equals the registered receipt; I9 dependency
graph acyclic; I10 the map exposes exactly home0, the forward node and home1, the forward node is outside `home_radius` and the
only discretionary addition is one expansion. A violation means the case is **not launched**. Enforcement point: `pressure_v2.py launch-check EXE CASE_ID`, a pure preview of the case from
the frozen copy immediately before its native call; a nonzero exit means do not launch.

## Stage 1 gates (native, seed 1168; every field is already emitted by `result.json`/`replay.json`)

- **N1 identity.** Exactly one forward-extractor job exists (definition, position (1920,768), builder armck). None, a different
  node, or a different builder: `unsuitable:no_forward_job` / `forward_job_wrong_identity`.
- **N2 unfinished.** The project satisfies *Unfinished project*. Otherwise `unsuitable:never_progressed`.
- **N3 pressure on the actual project.** Pressure begins after the first progress sample and before the terminal tick, and at
  least one of: a side-1 shot/hit onto the builder or frame (`referee.damage_events` / replay), builder or frame health decreasing
  between consecutive risk rows while pressure is in envelope. Pressure before the first progress sample is `unsuitable:pressure_before_start`;
  none in the window is `unsuitable:pressure_never_arrived`; envelope without any shot is `unsuitable:exposure_without_fire`.
  *Data source.* Progress and health come from `construction_risk` rows when the case emits them (risk-on cases); otherwise from the
  result's `samples` and the forward job's `progress`/`state` at the 1800-tick checkpoints. If those cannot show two progress
  observations, N2 and N3 are reported as `unobserved:no_progress_data` (not `unsuitable`) and the case is excluded from any
  comparison; this is decided from the field presence, never from the outcome. Captured replays add the replay samples.
- **N4 builder/guard pre-attempt.** Recorded without grading: the Operations guard/escort objective for the site (issue tick,
  unit ids, source value), guard-to-site distance at every replay sample from objective start to the terminal tick, whether
  any guard fired and at what range, and builder travel/arrival ticks. A guard that leaves its occupation scope is reported as
  such (see ACH-1164); it is not hidden by a pass.
- **N5 terminal state.** `completed`, `canceled`, `lost` (frame destroyed) or `censored` (still progressing at the horizon),
  with builder alive/lost, abandoned metal and the cancellation reason text. Censored work-in-progress is counted separately
  and is neither success nor failure.
- **N6 zero defects.** `rejected_actions == 0`, `sides[*].rejected == 0`, `sides[*].unresolved == 0`; any defect is `unsuitable:defect`.
- **N7 reporting complete.** Per side: jobs by state, canceled abandoned metal/energy, generated metal/energy and temporal integrals,
  builder-utilization seconds, builder and combat losses from `referee.casualties`, and `economic_decisions` rows for the forward job.

Case-specific:
- **fe-calibration-risk-on** (no side-1 combat): N1, N2, N5, N6, N7 and *no pressure at all*. It shows the forward project can complete
  unmolested under the effective plan and reports its window (first progress tick, terminal tick). Any enemy fire is a defect of the
  calibration. It never supports a risk-policy claim. *Calibration gate:* if N1, N2 and N6 do not all hold with no enemy fire, the
  forward project cannot complete under this plan and both pressure cases are reported as `uninterpretable:calibration_failed` without
  re-planning; the later Stage 1 calls are then not launched.
- **fe-pressure-risk-off** and **fe-pressure-risk-on** (same seed, plans, map, catalog, limit; they differ ONLY in
  `adaptive_economy.risk_priced_continuation`): N1-N7. Each is `conditions_created` only if N1-N3 and N6 hold.

## Attribution rules

1. A risk-policy comparison exists only if BOTH pressure cases are `conditions_created`. Otherwise report each unsuitable reason and stop.
2. The two runs must have identical issued actions and events up to the tick of the first `construction_risk` row of the forward job
   in the risk-on run (compare `events`/`decisions` prefixes; report the first divergence tick). A difference before that tick
   invalidates attribution (hidden coupling).
3. The pressure onset tick (first in-envelope armed contact) may differ between the two runs only after the first divergence tick;
   otherwise they did not face matched pressure.
4. Any improvement is attributed to the risk flag only if it is a terminal-state or loss difference at the forward job after the first
   divergence tick; economy-wide differences are reported but not attributed.
5. One seed pair is a diagnostic, not evidence of benefit.

## Stage 2 (seed 1169, same files except `seed`; no capture) runs ONLY if both Stage 1 pressure cases are `conditions_created`

Compact results only; same gates N1-N3, N5, N6; no edits after Stage 1. If either repeat is unsuitable it is reported as unsuitable.
A call that ends without a `result.json` is reported as `infrastructure_failure`, consumes its call, and is never re-run (no spare call exists).

## What these cases cannot establish

No win-rate, champion or economic-benefit claim from five episodes. No claim that the controller is correct under pressure, no claim that a
guard policy is validated, and no promotion or training. Analytic timing in the report is a design estimate and gates nothing.
Failures remain on record as unsuitable teaching data and are never used to tune another case.
