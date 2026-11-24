# ACH-1312 report: first-update readiness audit

Worker: Claude board_1312. Status: delivered for review (source and synthetic tests
only; nothing wired into `prepare_resilient_profile.py` or the scheduler).

## Changed paths (all new)

- `tools/verify_first_update_readiness.py`
- `tools/test_verify_first_update_readiness.py`
- `agent-board/ACH-1312-report.md`

No existing tool, `runs/` artifact, Cargo file or board index was edited.
`first_update_gate`, `overnight_fixed_training` and `report_output` are imported
read-only.

## What the audit does

`python tools/verify_first_update_readiness.py <pilot_campaign> --panels <panels.json>
[--probes <probes.json>] [--policy-kind platoon|upper_layer] [--json-out <receipt.json>]
[--replace-existing] [--json] [--<threshold> N]`

Reads `<campaign>/lanes/<lane>/learning-*/` (same layout as
`first_update_gate.inspect_campaign`, including the earliest `actor-archive`
iteration for multi-update pilots) and audits every lane. All lanes must be ready
for `ready_to_scale: true`. Exit codes: 0 ready, 1 not ready, 2 refused or unreadable
inputs. The receipt (`schema: ach-first-update-readiness/v1`) carries per-check
booleans, failed checks, reasons, per-stratum numbers, thresholds, and sha256 of the
panel/probe inputs.

Checks per lane (all must hold):

1. First-update gate: `pilot_length` (1..3 completed updates),
   `first_update_behavioral_gate` (platoon: `evaluate_first_update`; upper-layer: same
   `oft.headroom`/dev-delta/credit logic without the Raid/Defend canonical probes,
   which cannot be built for other action sets), `dev_score_delta_floor`
   (`>= -max_dev_score_drop`, default 31.25), `positive_credit_share` (> 0),
   `initial_logit_margin_floor` (min initial top1-top2 margin, default 0.15) and
   `non_intended_probability_ceiling` (default 0.5). Platoon uses the gate's canonical
   probes (ceiling applies to the larger of the all-actions and no-screen mean Raid
   non-assault mass). Upper-layer lanes require `--probes`
   (`name`, `features` as a name map or list, optional `mask`, optional `intended`);
   forced single-action probes are excluded from the margin; the ceiling is the
   maximum per-probe non-intended mass. Missing probes fail closed.
2. Panels (`train` and `development`, both required): per mission/terrain stratum,
   ceiling rate (success 1.0, default cap 0.75), floor rate (success 0.0, cap 0.75),
   inert rate (zero losses and zero damage, cap 0.5), and `min_stratum_cases`. Caps
   are inclusive; a rate strictly above a cap fails. Malformed cases fail closed.
3. Advantage contrast from `first_row.actor_advantage_by_stratum`: both signs overall,
   at least 2 strata with credit, at least 1 stratum with both signs, and per-stratum
   counts that sum to `actor_advantage` totals. The signed net-contrast spread is
   reported, not gated.

Receipt output goes through `report_output.check_destinations` before any read and
`publish_reports` afterward, protecting the campaign package, manifest-pinned
files, the panels file and the probes file. Non-finite numbers are written as null.

## Validation (exact)

Run from `tools/`, with `TEMP`/`TMP` pointed at a scratch folder:

    python -B test_verify_first_update_readiness.py

Result: `Ran 33 tests ... OK`. Tests build synthetic campaigns in temporary folders
only. Covered: the 16/16 saturated Defend panel, separate strata by terrain, inert
and floor caps, cap boundaries, malformed panels, one-sided and single-stratum
advantage, near-tied logits, Raid non-assault bias, the -191.31 development drop and
the exact 31.25 boundary, pilot length, unchanged parameters, upper-layer probes,
multi-update archive handling, one bad lane blocking a campaign, and the CLI
(receipt written, exit codes, refusal inside the campaign or over the panels file,
existing receipt needs `--replace-existing`, threshold flags).

Mutation check (10 single-line mutations applied to a scratch copy: dev-drop
boundary, ceiling boundary, probability ceiling removed, margin floor removed, both
signs `and`->`or`, lane `all`->`any`, campaign `all`->`any`, inert `and`->`or`, floor
cap removed, destination guard removed): all killed by the suite.

## Not run, limits

- No Cargo, native or World runs, no training campaign, no whole `tools/` suite, no
  stage, commit or push.
- No real campaign under `runs/` was audited; the field names
  `actor_advantage_by_stratum` and the panel case schema are this tool's contract.
  Current trainers may not emit `actor_advantage_by_stratum`, so real pilots fail
  closed until a producer (or a converter) supplies it. This is the main integration
  gap, and it needs a root decision.
- Default thresholds (margin 0.15, ceiling 0.5, caps 0.75/0.75/0.5) are reasoned
  defaults, not calibrated against held-out outcomes. Do not lower them to pass a gate.
- Receipt publication needs Windows (inherited from `report_output`); the CLI tests are
  skipped elsewhere. `ready_to_scale: true` is review input for
  `prepare_resilient_profile.py` reviewers, not a tactical qualification and not
  permission to train.

## Integration suggestion (root)

Run it on the 1-to-3-update pilot output before preparing a multi-hour profile and
attach the receipt for review. Wiring it into `prepare_resilient_profile.py` is
untouched and left to root.
