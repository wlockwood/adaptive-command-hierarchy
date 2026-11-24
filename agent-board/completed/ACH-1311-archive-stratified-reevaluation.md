# ACH-1311: Offline archive re-evaluation runner on fresh stratified panels (ACH-1304 Stage 2)

Status: DONE. Owner: Claude board_1311. Priority: P2.

## Root action follow-up, November 18

Accepted the offline re-evaluation harness. The current validator also accepted 64 retained trainer evaluations against their original job files, exact actor/scenario bytes, requested mission and reward profile. This is real wire compatibility, not a new performance assessment. Do not score or promote from that already exposed panel; prepare an independently generated evaluation panel for future execution.

## Root review, November 18

Bound result acceptance to actual trainer receipt fields `requested_mission` and `reward_profile` even when `outcome.mission` is absent. Regression reproduced four accepted wrong/missing identities before the repair; all 30 tests now pass. Next: source an independent panel and obtain a separately bounded current-trainer smoke before relying on execution. No promotion output and no trainer was launched.

Claim (new files only): `tools/reevaluate_archive_stratified.py`,
`tools/test_reevaluate_archive_stratified.py`, `agent-board/ACH-1311-report.md`.
Follow [parallel boundaries](../ready-work-2026-11-12.md).

Next action: implement `tools/reevaluate_archive_stratified.py` and
`tools/test_reevaluate_archive_stratified.py` to score archived checkpoints on
stratified panels using `select_stratified_panel_r1`.

Blocking dependency: none. Awaiting Root review.

Delivered 2026-11-16 (see [report](ACH-1311-report.md)): `tools/reevaluate_archive_stratified.py` and
`tools/test_reevaluate_archive_stratified.py`. Coordinator reran
`python -B tools/test_reevaluate_archive_stratified.py`: 29 tests OK (about 53 s). All episodes in the
tests use fake stubs. Not run: Cargo, any real trainer or native episode, whole tools suite.
Limits: the `result.json` layout comes from the scheduler's `validate_final` and fake trainer helpers, so
confirm with one real single evaluation before relying on `--execute`; the tool does not check that the
fresh panel is disjoint from the campaign's train/development/final cases (the panel must come from an
independent source); runs are sequential and not resumable; `promotion` is hard-coded False.
Next action: Root review; decide the real-trainer smoke and panel source.

## Context and findings

Both [ACH-1304](ACH-1304-report.md) and
[resilient_checkpoint_selection.py](../../tools/resilient_checkpoint_selection.py)
establish that selecting `argmax` over 32-case development evaluations produces
winner's-curse spikes (`lane-01` iter 92, `lane-02` iter 262, `lane-03` iter 1)
that fail out of sample. Stage 2 of ACH-1304 calls for re-scoring existing
`actor-archive/iteration-*.json` checkpoints on a fresh, stratified panel without
modifying the closed campaign or launching new training.

## Scope and required behavior

- Accept a closed campaign lane's `actor-archive` directory (or an explicit list
  of candidate actor JSON paths plus `initial-actor.json`) and a fresh stratified
  panel manifest (`raid` / `defend` x `flat` / `ridge` / `choke`).
- Dispatch single-episode evaluation requests (`--pipeline-job evaluate`) into a
  **brand-new** output directory guarded by [report_output.py](../../tools/report_output.py)
  (refusing any destination inside source/campaign packages).
- Feed the paired per-case results into `select_stratified_panel_r1` from
  [resilient_checkpoint_selection.py](../../tools/resilient_checkpoint_selection.py)
  and emit per-candidate `mean_delta`, `se_delta`, `z_stat`, `raid_net_wins`,
  `defend_net_wins`, mission/terrain stratum breakdown (including `inert_cases`
  from [analyze_resilient_training.py](../../tools/analyze_resilient_training.py)),
  and the `R1` selection verdict (`promotion` strictly `False` unless evaluated
  on a second independent held-out panel).
- Include `--dry-run` / manifest-planning mode tested with fake evaluation stubs
  in `tools/test_reevaluate_archive_stratified.py`.
