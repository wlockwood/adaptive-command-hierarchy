# ACH-1311 report: offline archive re-evaluation on fresh stratified panels

Author: Claude board_1311. Date: November 16, 2026. Status: source and tests delivered;
nothing was launched against a real trainer, campaign or panel. Awaiting root acceptance.

## Delivered paths (new files only)

- `tools/reevaluate_archive_stratified.py`
- `tools/test_reevaluate_archive_stratified.py`
- `agent-board/ACH-1311-report.md`

No shared tool, live crate, `runs/` artifact, board index or task page was edited. The tool only
imports `analyze_resilient_training.py`, `resilient_checkpoint_selection.py` and `report_output.py`
read-only.

## What it does

`python tools/reevaluate_archive_stratified.py (--dry-run | --execute) --panel PANEL.json
--initial-actor initial-actor.json (--archive-dir LANE/actor-archive | --candidate ACTOR.json ...)
--out NEW_DIR [--trainer EXE --max-episodes N] [--campaign-dir CAMPAIGN] [--every K]
[--max-candidates N] [--z-threshold 2.87] [--timeout-seconds S] [--json]`

1. Panel manifest (`format: stratified-panel-manifest`, schema 1): cases with `case`, `path`, `seed`,
   `mission` (`raid`/`defend`), `terrain` (`flat`/`ridge`/`choke`), optional `sha256`, `side`.
   Refused for a missing stratum, duplicate ids, missing scenario file, hash mismatch, or the same
   scenario bytes with the same seed twice. Relative paths resolve against the manifest folder.
2. Candidates: `iteration-NNNNNN.json` from the archive (sorted by iteration, `--every` stride) plus
   explicit `--candidate` files; unreadable, duplicate or `initial`-named candidates are refused;
   byte-identical actors produce a warning.
3. Plan: case-major single-episode `--pipeline-job` requests
   (`operation: evaluate`, `reward_profile: resource_value_v1`, same shape the resilient
   scheduler writes) for the initial actor and every candidate; plan carries a reproducible
   `plan_sha256`.
4. `--dry-run`: validates everything (including destinations through `report_output.check_destinations`)
   and prints the plan. It launches nothing and writes nothing.
5. `--execute`: requires `--trainer` and a `--max-episodes` bound the plan must fit. The output
   folder must not exist; it is refused when inside, above, or equal to the archive, its lane folder
   (`actor-archive` parent), the optional campaign package (`discover_package_sources`), any
   `--protect` folder, or any ancestor holding `resilient-manifest.json`/`actor-archive`. Actors,
   scenarios, panel manifest and trainer are protected files. Plan and job files, then
   `report.json`/`report.md`, are published via `report_output.publish_reports` (Windows-only, fails
   closed elsewhere). Episodes run sequentially through an injectable runner and the first failure
   stops the run with an `incomplete` report (exit 2) and no verdict.
6. Result acceptance mirrors the scheduler's `validate_final` (operation, validity flags,
   `policy_sha256`, `seed`, `side`, single `pipeline_scenario` hash, finite score, boolean success) and
   additionally refuses a result whose `outcome.mission` contradicts the panel mission.
7. Scoring: paired rows go to `select_stratified_panel_r1`. Each candidate reports `mean_delta`,
   `se_delta`, `z_stat`, `required_delta`, `raid_net_wins`, `defend_net_wins`, `panel_rule_passed`,
   `rejection_reasons`, and `strata.by_mission` / `by_terrain` / `by_cell` built with
   `analyze_resilient_training._compute_mission_breakdown` (so `inert_cases` is the analyzer's
   definition: raid, both arms failed with zero losses and zero target damage). Analyzer's `winner_*`
   keys are renamed `candidate_*`.
8. `promotion` is hard-coded `False` at report level and in `r1_verdict`; the R1 `promoted` flag is
   exposed only as `panel_rule_passed` for this single panel. Non-finite `z_stat` (zero-variance gain)
   is written as the string `"inf"`, keeping the JSON strict.

## Validation (exact)

All from `d:\code\BAR\adaptive-command-hierarchy`:

- `python -B tools/test_reevaluate_archive_stratified.py` : `Ran 29 tests in 57.367s`, `OK`
  (about 1 minute because every execute test publishes 24-48 job files through `report_output`).
- `python -B tools/reevaluate_archive_stratified.py --help` : prints usage.
- `python -B tools/reevaluate_archive_stratified.py --dry-run --panel nope.json ...` : exits 1 with a
  "refused" message and writes nothing.
- Mutation checks (in-memory patches, not saved): removing `inert_cases` from the analyzer breakdown
  fails `test_stratum_breakdown_and_inert_cases`. Forcing `promotion=True` inside `score_results`
  does not change the report because `build_report` independently hard-codes `False` (intended
  defense in depth); I did not mutate `build_report`.

Test coverage: panel validation, candidate discovery, dry-run does nothing and refuses existing,
nested, enclosing and protected outputs, `--execute` guards (trainer, cap, missing binary), full fake
run with exact `mean_delta`/`se_delta`/`z_stat`/net-win values for a steady gain, a one-case spike
and a raid-regressing candidate, stratum and `inert_cases` breakdown, written files, strict JSON,
trainer crash and invalid/mismatched results (incomplete report, no verdict), re-run into an existing
folder refused, `default_runner` exit/timeout/OS-error mapping (mocked `subprocess.run`).

## Not run, and limits

- No trainer, native episode, Cargo, training, calibration or `runs/` access. The real
  `--pipeline-job` `result.json` field layout was taken from the scheduler's `validate_final` and the
  checked-in fake boundary, not from a real result in this task; confirm with one real single
  evaluation before relying on `--execute`.
- Execution tests need Windows (`report_output.publish_reports` fails closed on POSIX); they are skipped
  elsewhere. Dry-run and unit tests are portable.
- Single-panel only: it cannot check that the fresh panel is disjoint from the campaign's
  train/development/final cases (no outcome-guided curation is enforced beyond the hash+seed duplicate
  check inside the panel). Root must supply a panel generated independently of held-out outcomes.
- The R1 rule and its thresholds (z 2.87, defend net wins >= -1, raid net wins >= 0) are
  those in `select_stratified_panel_r1`, unchanged. Terrain strata are descriptive only; R1 does not
  gate on them.
- Runs are sequential and not resumable (a failed run needs a new output folder).
- Passing the panel rule is not tactical qualification, not a promotion, and not permission to train.

## Integration instructions

1. Root authors a fresh panel manifest from independently generated scenarios (6 strata, equal counts
   recommended; the tool reports `balanced`).
2. Run `--dry-run --json` first and read episode count and warnings.
3. A real run needs an explicit native allowance, the frozen trainer, a new output folder outside
   `runs/` campaign packages, and `--max-episodes` equal to the plan.
4. A second independent held-out panel is required before any adoption decision.
