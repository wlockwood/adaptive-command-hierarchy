# ACH-1133 acceptance criteria (written before any simulation of these cases)

These criteria classify what each prospective case actually produced. They never retune a case. A case that does not create its conditions stays recorded as failed and **unsuitable for benefit evidence**; it is not renamed, reseeded or re-planned afterwards. Every field below is already emitted by `result.json` of the frozen opening runner (`sides[].jobs`, `sides[].construction_risk`, `sides[].economic_decisions`, `sides[].builder_utilization`, `sides[].temporal`, `rejected_actions`, `referee`) and, for contact visibility, the replay. Nothing here requires a new schema, a new native query or a source change.

Terms. *Pressured side* is side 0 (builds the construction under test). *Harasser side* is side 1. *Target job* is a side-0 job whose frame existed and whose `progress` increased between two consecutive `construction_risk` samples (or two replay samples) **before** the first current enemy armed contact entered the weapon envelope used by the controller. Analytic timing in `README`/report is an estimate used only to design the plans; no gate below depends on it.

## Gates common to all four cases (conditions created)

- **G1 owned progressing frame.** The target job exists with state progressing, has a frame id owned by side 0, `progress` is strictly increasing across at least two samples, and the builder is the job's builder. Evidence: `sides[0].jobs`, `sides[0].construction_risk` rows (`progress`, `frame_health`).
- **G2 pressure after start.** The first current enemy armed contact whose envelope (profile range + position error + body + 32) covers the builder or site occurs at a tick **after** the frame's first progress sample and before the job's completion or cancellation. No contact of that kind may exist at or before the tick the job was admitted. Evidence: replay contacts and `economic_decisions` admission rows.
- **G3 legal sensing recorded.** For every row used as evidence the visibility of the deciding contacts is stated from the replay/records: Radar (anonymous, `uncertain=true` in the risk row) or LineOfSight (identified, `uncertain=false`). A position is never described as seen without a LineOfSight sample.
- **G4 actual damage or shot evidence.** At least one of: `builder_health` or `frame_health` of the target job decreases between consecutive risk rows while an enemy armed contact is in envelope; a replay shot/hit event from the harasser side onto the builder or frame; `referee.damage_received` for side 0 increases attributable to the harasser side in the pressure window. Exposure with no shot at all is a failed pressure condition, not a continuation success.
- **G5 zero defects.** `rejected_actions == 0`, `sides[*].rejected == 0`, `sides[*].unresolved == 0`, and no risk row for the target job carries `action = "withdraw: missing current owned project"`.
- **G6 reporting complete.** Per side: canceled jobs and abandoned metal, completed jobs, metal/energy generated and the generated-time integrals from `temporal`, `builder_utilization` seconds (productive, travel, unassigned, assigned-nonproductive), builder and combat unit HP/losses from `referee.casualties`, and combat time from `temporal_score`. All reported even when a gate fails.

## Case-specific outcome gates

**Case 1, weak-raid control (risk off).** Gates G1–G6. Expected observable under the old controller: the target job is canceled at a 15-tick monitor sample when the envelope first overlaps (`economic_decisions` text "aborted: current observed weapon envelope threatens construction or builder"). Success of the control means the abort **and** G4 shot evidence are recorded; it is the baseline for case 2, not a benefit claim.

**Case 2, weak-raid enabled (risk on, same seed, same plans).** Gates G1–G6 plus: (a) at least one `construction_risk` row for the target job with `uncertain=false` and engaged (`continue_damage_fraction` not null and `> 0`) before the decision; (b) a row whose `action` starts with `Continue`; (c) the job reaches `completed` with no `canceled` state; (d) builder `health` at the end `>= reserve` (0.5 of max HP; 0.65 if the controller treats the commander as a key unit); (e) the lease started tick is recorded. If the only engaged rows are anonymous (`uncertain=true`) the case is **unsuitable for the identified-weak claim** (it becomes an anonymous observation).

**Case 3, anonymous-pressure control (risk on).** Gates G1–G6 plus: at least one engaged risk row with `uncertain=true` for the target job. Expected: the controller withdraws unless the realized finish estimate is within the anonymous-bound limit stated in the report; either outcome is recorded. The case is unsuitable if every engaged row is identified (the harasser never stayed outside line of sight while in weapon envelope).

**Case 4, fragile builder (risk on).** Gates G1–G6 plus: the target job's builder is the `armck` constructor (not the commander); the engaged rows end in a `Withdraw` action; the job is `canceled` through the normal owner/epoch path; the builder is alive at the end; no authority defect. Success is a **clean abort**, not completion. If the armck is destroyed, record it as a fragile-builder loss; the case is then a safety failure of this prototype, not a pass.

## What these cases cannot establish

- No win-rate, champion or economic-benefit claim from four episodes; at most whether the policy continues a weak identified harassment and aborts the unsafe cases, with costs reported.
- No claim that finite-slew guns provide cover: the observer gives them none, and these cases must not be read as evidence for or against cover.
- No claim that a case "worked" if its harasser never arrived inside the target job's progress window; analytic arrival estimates in the report are not outcomes.
