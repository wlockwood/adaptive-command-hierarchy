# ACH-994 report: safe-tempo progress reader

Status: DONE. Deliverables: [tools/watch-safe-tempo.py](../../tools/watch-safe-tempo.py), [tools/test_watch_safe_tempo.py](../../tools/test_watch_safe_tempo.py), this report. Read-only, standard-library Python (3.10 verified). No Rust, builds, training, MiniBAR runs or Git writes. Frozen runs were only read; SHA-256 of every file in `runs/ach-996-retry1/training/safe_tempo` was identical before and after the smoke runs.

## Interface read (crates/ach-train/src/safe_tempo.rs, ACH-992)

Files in a safe_tempo output directory: `safe-tempo-reference.json` (immutable, written once), `safe-tempo-progress.json` (the checkpoint minus models/ES state, plus `generation` and `raw_development_best_usage`), `safe-tempo-checkpoint.json` (full, includes `es.generation` and weights), append-only `safe-tempo-history.jsonl` (one progress object per generation), `safe-tempo-safe-evidence.json`, `safe-policy.json`, `raw-development-best-policy.json`. The real example contains exactly these seven files. Order inside a generation: `persist()` writes evidence, policies, checkpoint, then progress (each atomic temp+rename); the history line is appended afterward. So history may lag progress by one line and the checkpoint may lead progress by one generation for a moment; the tool prints that as a note, not an error.

Fields used: `mode`, `generation`, `config.generations` (the target of THIS run or resume: `resume_run` sets target = generation + additional, so it is a chunk target, not the campaign), `config.population/train/seeds/development/development_seeds`, `reference_episodes`, `base_tick_sum`, `safe_key{case_violations,excess_loss_units,casualty_violating_cases,timing_ticks}`, `safe_generation`, `last_center_key`, `last_population_keys`, `completed_episodes`, `native_ticks`, `candidate_evaluations`, `center_evaluations`, `raw_development_best_score/generation`. No wall-clock field exists in progress, checkpoint or history, so a single snapshot can never yield throughput or an ETA.

## What the tool prints

Usage: `python -I tools/watch-safe-tempo.py RUN_DIR [--supervisor-dir DIR] [--campaign-generations N] [--chunk-size N] [--watch [--interval S (1..3600, default 10)] [--max-polls N]]`

RUN_DIR may be the safe_tempo directory or a run directory holding `safe_tempo/` or `training/safe_tempo/`. Default: one snapshot, then exit. Exit code 0 = readable snapshot, 3 = pending or unreadable, 2 = usage error; the code says nothing about the training process. `--watch` re-polls (interval >= 1 s; Ctrl-C ends cleanly with exit 0), printing a full snapshot when generation/counters change and a one-line heartbeat otherwise.

Sections: optimizer/mode and ES parameters; generation vs current-run target with explicit chunk-boundary wording; optional user-declared campaign total and chunk size (the files do not record the campaign); safe incumbent generation, feasibility, baseline vs best eligible ticks with count and percentage; current center constraint violations, center ticks vs baseline, and how many of the last population were fully feasible; counted episodes and native ticks with the derived expectation `reference_episodes once + generation x (population + 1) x cases` (reference/case count comes from `reference_episodes`, cross-checked against the config and `safe_rows`; mismatches print WARNING lines); remaining generations/episodes to the chunk target; throughput and ETA; raw development best labelled DIAGNOSTIC ONLY, possibly UNSAFE; supervisor exit; a fixed line stating policy qualification is not assessed.

Rules enforced and tested:
- Reaching the target prints a chunk boundary only. No ETA line at the target (never ETA 0 as success).
- Absence of `final-process.json` is "exit NOT RECORDED", not an exit and not success. Exit 0 is printed as process exit only; nonzero as FAILED (even when the files show the target); unknown/malformed as not success. The actual exit stays distinct from the qualification line.
- A single snapshot reports no throughput or ETA. `--watch` measures from this tool's own monotonic clock between observations where counters changed; a counter rollback resets the window; poll granularity applies; the in-flight generation is invisible because files update once per generation.
- If history rows ever carry a recognised UTC field (`timestamp_utc`, `finished_utc`, `observed_utc`, `time_utc`, `wall_clock_utc`, `updated_utc`) those stamps are used and labelled; the current writer emits none.
- ETA is scoped to the current chunk target only.
- Missing, torn or malformed files give a PENDING or ERROR state listing each unreadable input (a torn last history line is skipped and counted). Progress falls back to the checkpoint, then the last intact history line. No traceback in normal use.

## Tests

Command: `python -I -m unittest discover -s tools -p "test_watch_safe_tempo.py" -v`

Result: Ran 20 tests, OK (about 0.4 s). The existing `test_supervise_training.py` still passes (4 tests). Coverage: completed chunk snapshot (not campaign/success), work-count derivation and mismatch warnings, raw-development-best diagnostic label, infeasible center, missing/empty directory pending, torn progress with checkpoint and history fallback, error state naming missing fields, CLI exit codes, single snapshot with no ETA, observed rate and ETA math (counts; unchanged polls do not dilute; rollback resets), no ETA at target or without progress, history wall-clock fields, bounded watch and Ctrl-C, interval below 1 s rejected, supervisor nonzero/zero/unknown/missing exits, and a byte+mtime read-only check. All fixtures are tiny temp directories.

## Smoke against the real completed example (read-only)

Command: `python -I tools/watch-safe-tempo.py runs/ach-996-retry1 --supervisor-dir runs/ach-996-retry1/orchestrator-process --campaign-generations 128 --chunk-size 32`

```text
ACH safe-tempo progress (read-only)
Directory: runs\ach-996-retry1\training\safe_tempo
State: OK (source: safe-tempo-progress.json; history entries: 27)
Optimizer: native ES with constraint-ranked ordinal fitness, mode safe_tempo_v1; population 16, sigma 0.01, learning rate 0.003, hidden 8, seed 73, workers 2
Data: train and development are optimization/regression data; no held-out validation
Generation: 27 / 27 current-run target (100.0%)
  The run/resume CHUNK target is reached in the files. That is a chunk boundary only: it is not process exit, campaign completion, success or policy qualification.
Campaign (user-declared, not recorded in files): generation 27 / 128; 101 generation(s) remain
Chunk size 32: generation 27 is not on a chunk boundary; campaign has 4 chunk(s)
Safe incumbent: generation 23, feasible; eligible (Raid/Withdraw) first-success ticks: baseline 11,206 -> best eligible 10,729 (477 ticks fewer, 4.26% faster)
  generations since last safe improvement: 4
Current center constraint violations: case violations 0, excess loss units 0, casualty-violating cases 0 (feasible); eligible ticks 11,209 (+3 vs baseline)
  last population: 4/16 candidates fully feasible
Counted work: 5,520 episodes, 7,389,971 native ticks; candidate evaluations 432, center evaluations 27
  derived: 12 reference episode(s) once + 27 generation(s) x (16 population + 1 center) x 12 cases = 5,520 expected; counted matches
  recent native ticks per generation (history, last <=5): 272,693
Throughput / ETA: unavailable - single snapshot: no wall-clock evidence, so no throughput or ETA is invented (history has no timestamps; use --watch to measure observation deltas)
Raw development best: DIAGNOSTIC ONLY, possibly UNSAFE (may violate constraints; not the safe policy): score 1020.862626 at generation 9. Use safe-policy.json, never this, as the feasible incumbent.
Supervisor (runs\ach-996-retry1\orchestrator-process):
  exit: code 0 (status='exited', pid 74316, finished 2026-10-21T22:42:40.106481+00:00). This is the child process exit only; it does not mean the chunk target or campaign was reached and is not policy qualification.
Policy qualification: NOT ASSESSED by this tool. Tick gains here are training-data (optimization) numbers, not held-out qualification.
```

Observations: 12 cases and 17 evaluations per generation reproduce the counted 5,520 episodes exactly (12 + 27 x 17 x 12). Eligible ticks went 11,206 -> 10,729 (4.26%), yet the final center sits at 11,209 and only 4/16 last-population candidates were feasible; the safe incumbent last improved at generation 23. The supervisor exit 0 belongs to that orchestrator process only. A `--watch --interval 1 --max-polls 3` smoke on the same directory printed one full snapshot plus two no-change heartbeats and exited 0.

## Limitations

- Safe-tempo files hold no timestamps, so a single snapshot has no throughput or ETA by design. `--watch` needs two distinct generation observations, and the first measured interval has up to one poll interval of phase error.
- Liveness is never inferred from the files. Only an optional supervisor `final-process.json` supplies an exit; its absence is reported as unknown. A start receipt is echoed but is not liveness evidence.
- The target in the files is the current run/resume target. Right after a resume starts and before its first generation completes, the files still show the previous target. The campaign total is known only if the caller passes `--campaign-generations`.
- History is re-read fully per poll (about 0.3 MB for 27 generations); fine for 128-generation campaigns.
- The recognised history timestamp field names are a guess about a possible future writer; root may adjust after integration.
- Policy qualification, held-out assessment and promotion are out of scope and always printed as not assessed.
