# ACH-1018: headroom experiment and plan-selection fix

Status: DONE (analysis and experiment; no promotion). Requested by the user after [ACH-1017](ACH-1017-report.md): run the proposed experiment, explain why Pincer and the other plans never ran, and fix that.

Results, tables and the day-scale verdict are in [the results report](../../design-docs/ACH-Headroom-Experiment-Results-2026-10-22.md) and [machine-readable JSON](../../design-docs/experiments/ach-1018-headroom-2026-10-22.json). Summary: the current recipe should not be extended. Plan selection has noisy headroom, ES from the warm start produced no feasible candidate in 1,024 draws, and a distilled policy that actually selects Pincer (29% of development decisions) loses 8 to 10 raid losses on reserved cells.

## Changes

- `ach-train` safe-tempo: opt-in `allow_infeasible_reference` (default omitted from serialized configs). Native test `infeasible_initial_policy_is_refused_unless_explicitly_allowed`; all `ach-train` tests, fmt and strict Clippy pass. Trainer SHA256 used: see the JSON.
- New frozen curriculum [`examples/bar-headroom-platoons`](../../examples/bar-headroom-platoons/README.md) with generator and tests. R2 was executed once and is now spent.
- Experiment scripts archived under `design-docs/experiments/ach-1018`; the local run folder is `runs/ach-1018` (git-ignored).

## Not done

No policy was promoted and no default changed. Interface work (target-relative, witness-slack, enemy-strength, lag and spacing inputs) and aggregate loss caps remain recommendations. No commit was made.
