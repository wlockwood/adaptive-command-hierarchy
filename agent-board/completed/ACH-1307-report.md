# ACH-1307 report: initial-actor logit and margin calibration

Worker: Claude board_1307. Status: delivered for root review. Task page:
[ACH-1307](ACH-1307-raid-logit-initialization.md).

## Changed paths (new files only)

- `tools/calibrate_platoon_initial_actor.py`
- `tools/test_calibrate_platoon_initial_actor.py`
- `agent-board/ACH-1307-report.md`

No existing tool, crate, schema, run package or board file was edited.

## What the tool does

`python tools/calibrate_platoon_initial_actor.py ACTOR.json --out-actor CAND.json --json-out AUDIT.json --markdown-out AUDIT.md`

- Reads any `DensePolicy` JSON (`ach-platoon-features-v1`/`v2`/`v3`, four actions
  `direct, screen, pincer, regroup`) and validates it like the Rust loader
  (exact key set, parameter count, finite values). The input is never opened for
  writing; the audit records its sha256 before and after the run.
- Fits a new candidate by changing only the four output rows (bias and weights).
  Hidden rows and input rows are kept exactly. The correction is the ridge,
  minimum-norm solution that moves centered logits of the five
  `first_update_gate.canonical_probes` plus deterministic jittered neighbors
  (8 per probe, amplitude 0.10, only continuous nonzero features) onto synthetic
  teacher targets. Hold/Withdraw/Delay control states are anchored to their
  current logits to limit collateral drift. The largest ridge in a fixed ladder
  that passes every contract, including 16 unseen validation neighbors per probe
  and a parameter-delta bound of 10, is chosen.
- Teacher labels are the source-controlled `DEFAULT_TEACHER_SPEC` (override with
  `--teacher-spec`): Raid probes prefer `direct` with `pincer` as the second
  assault plan; Defend probes prefer `screen`, intended set `{direct, screen}`.
  Targets use design slack above the floors: Raid assault mass 0.92, Raid margin
  0.60, Defend margin 0.50.
- Contracts verified with `first_update_gate` helpers on the unmasked `all`
  action set: Raid assault mass `P(direct)+P(pincer) >= 0.85` and logit margin
  `>= 0.25`; Defend greedy in the intended set with margin `>= 0.20`. The audit
  also contains `evaluate_actor_probes(initial, candidate)` output and a
  re-load of the serialized candidate.
- Publishes through `report_output.publish_reports` with the source actor as a
  protected file and `runs/` as a protected root. Existing outputs need
  `--replace-existing`. Exit 0 pass, 1 contracts not met (audit written, no
  candidate written), 2 invalid input or unsafe destination.
- Candidate numbers are binary32 values in shortest round-trip form.

## Evidence

Unit tests (synthetic actors only, 27 tests):
`python -B -m unittest tools.test_calibrate_platoon_initial_actor` -> `Ran 27 tests ... OK`.

Read-only trial on the frozen `ach-platoon-features-v3` initial actor
`runs/resilient-20261113T230211899618Z/lanes/lane-00/frozen/initial-actor.json`
(sha256 `ff1c0ba6...3ee9`, identical for lanes 00-05, unchanged afterwards),
outputs written only to a temp scratch directory. Result PASS, ridge 0.1,
36 of 652 parameters changed (L2 2.19, max abs 0.71):

| probe | initial greedy / margin | calibrated greedy / margin | calibrated assault mass |
| --- | --- | --- | --- |
| raid_multi_squad | regroup / 0.856 | direct / 0.616 | 0.916 |
| raid_single_squad | regroup / 0.749 | direct / 0.541 | 0.916 |
| raid_weak_force | regroup / 0.987 | direct / 0.621 | 0.923 |
| defend_multi_squad | pincer / 0.007 | screen / 0.514 | n/a |
| defend_single_squad | regroup / 0.000 | screen / 0.505 | n/a |

Initial Raid assault mass was 0.201 to 0.222. All 120 jittered neighbors pass.
Candidate sha256 `8f290ae9...5282`.

Mutation checks (monkeypatched, not committed): a no-op fit fails 11 of 27
tests, a mutated hidden row fails 6, and zeroed margin targets fail 5.

## Limits and findings

- Not run: Cargo, native or World episodes, training, optimizer, the whole tools
  suite, `first_update_gate` CLI on a campaign, any tactical evaluation. Passing
  is an initialization contract on synthetic probes, not tactical qualification
  or evidence of a better model.
- Teacher labels are an explicit specification, not traces of the Rust
  `Coordinated` planner (which depends on live state). Root should confirm
  `screen` as the intended Defend plan before the candidate is used, or supply
  `--teacher-spec`. Defend multi and single probes share nearly identical hidden
  activations, so giving them different teacher plans made the fit fail in a
  trial; same-plan labels are required in practice for this actor.
- Calibration can fail honestly. A synthetic actor whose hidden units barely
  respond to the mission flags could not meet contracts on neighbors at any
  ridge, and the tool then writes only the audit.
- Collateral drift is informational, not a contract: on the frozen actor the
  Hold/Withdraw/Delay controls move by up to 0.45 centered logit and their greedy
  plan changes to `screen` despite anchoring, because those states share hidden
  activations with the Defend probes. Root should weigh this before wiring a
  candidate into a new package.
- The Raid margin actually drops (for example 0.856 to 0.616) because the old
  margin was toward `regroup`; the contract is about assault mass and the margin
  of the assault leader.
- Python evaluates float64 on binary32-rounded parameters; the Rust runtime uses
  f32, covered by the design slack above the floors.
- Safe publication requires Windows (`report_output` fails closed elsewhere);
  the CLI/run tests are skipped on other platforms.

## Integration

Generate a candidate from the source actor of a future package, review the
audit, then supply the candidate through that package's normal preparation path.
The tool itself wires into nothing and edits no manifest.
