# Formation baseline comparison results

The next training-workflow step now has a runnable comparison: each applicable fixed formation versus the existing heuristic, with the same scenario, seed, opponent configuration and executor rules. Claude implemented the core selector controls (ACH-401); Codex implemented the CLI, comparison report and qualification (ACH-402). No weights are trained.

These results record the six-policy checkpoint `bfd789c`. Subsequent S1 development adds a seventh `tactical` candidate and a separate varied suite; see the [headroom plan](ACH-S1-Headroom-Plan.md). Commands below now include that candidate when run with the current binary; the historical measurements and receipts below remain the original six-policy qualification.

The user-requested native parallel training path is tracked as **BACKLOG, ACH-410**, in [TODO](../TODO.md). This comparison uses the ordinary native episode runner sequentially inside one process and exports one compact report. It still retains internal episode traces; worker pools, optimization and checkpoints are future work.

## Run it

```powershell
cargo run --release -p ach-runner --locked -- --compare-formations examples --out runs/my-formation-baselines
```

Choose a new output path. Defaults: learner side 0, seeds 7 and 19, all top-level JSON scenarios in the directory, six selectors (`heuristic`, `charge`, `hold`, `orbit`, `encircle`, `kite`). `--seed N` selects one seed; `--learner-side 1` changes the evaluated side. The opponent configuration remains unchanged across each matched comparison. Parents are the same scripted policies but may react differently to execution outcomes.

Open the qualified ENCIRCLE reinforcement example:

```powershell
Start-Process .\runs\formation-selected-encircle-reviewed\replay.html
```

Reproduce it with full evidence in another directory:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/reinforcement.json --seed 7 --selector encircle --out runs/my-encircle-reinforcement
```

## Initial development results

Side 0, 13 synthetic scenarios × two seeds = 26 cases per selector:

| Selector | Requested mission retained and successful | Final mission successful | Combat losses |
| --- | ---: | ---: | ---: |
| Heuristic | 14/26 | 16/26 | 36 |
| CHARGE | 14/26 | 14/26 | 36 |
| HOLD | 10/26 | 10/26 | 36 |
| ORBIT | 10/26 | 10/26 | 40 |
| ENCIRCLE | 16/26 | 16/26 | 40 |
| KITE | 14/26 | 16/26 | 26 |

ENCIRCLE preserves the reinforcement factory in both seeds where the heuristic loses it, but fails the revised DELAY mission in both seeds where the heuristic succeeds. The final-mission pairing exposes both gains and regressions, rather than presenting a free improvement. KITE retains the same outcomes with fewer combat losses over the suite. These are different diagnostics: fewer losses are not automatically better at the stated goal. All 78 scenario/selector groups on each learner side have identical reported behavior across seeds 7 and 19. The report's seed-sensitivity block identifies this; 26 evaluated cases are not 26 independent trials.

The requested-mission metric is conservative: success requires the final mission kind to equal the configured original kind. The delay fixture intentionally starts as HOLD under sacrifice doctrine and revises to DELAY; that is recorded as a mission change, even when the final authorized delay succeeds. Final mission outcomes are preserved separately. This does not reconstruct a counterfactual original objective after revision.

The development evaluation loop took about 1.2 seconds per learner side (156 episodes each). Final exact timings are in the receipt. Those times exclude compilation, scenario preflight, provenance collection and final report serialization. This is small-fixture throughput rather than measured parallel scaling. The report is about 0.4 MB, without per-episode HTML/JSON exports.

## Report semantics and qualification

`baseline-report.json` retains each starting configuration and external map/catalog fingerprints, per-case summaries and effective configuration/opponent fingerprints, requested/accepted/reported execution counts, switches within an assignment, separate requested/final-mission pairings, and hindsight successful fixed modes for both outcomes. Counts are squad reports rather than elapsed time. `reported_executing` names the existing accepted-mode report rather than measured physical execution. `named_mode_request_share` measures requests whose label matches the configured mode, including coincidentally identical scripted lifecycle requests; it is not a causal fraction of time under fixed control. Hindsight choices are diagnostics rather than a deployable policy or an optimal-switching upper bound.

Fixed controls respect the existing mission authority, selection cadence, dwell and scripted WITHDRAW/expiry/terminal behavior. CHARGE can approach a mission anchor without a contact. ORBIT/ENCIRCLE/KITE use scripted approach or holding behavior without a current contact; remembered/ghost contacts do not satisfy that prerequisite. Default/explicit heuristic serialization omits the new field so old recording fingerprints remain valid.

| Check | Qualified result |
| --- | --- |
| Locked/offline Rust workspace | 160 tests passed |
| Explicit Rust/JavaScript serialization integration | 1 passed separately |
| JavaScript model | 11 tests passed |
| Formatting and strict all-target Clippy | Pass |
| Comparison runs | 312 episodes: both learner sides, 13 scenarios, seeds 7/19 and six selectors; zero engine rejections |
| Ordinary release regression | 26 scenarios/seeds passed all existing evidence, pressure, asset and production checks |
| Offline Chromium UI | Seven checks passed using the selected ENCIRCLE replay plus radar/combat fixtures; screenshot inspected |
| Legacy inspection | Original ach-demo reconstructs and its five original artifacts remain unchanged |
| Provenance | One qualified executable; embedded and recorded worktree source fingerprints match |

The [portable receipt](qualification/2026-10-19-formation-baselines.json) retains exact identities and aggregate comparisons. Final local reports after the review corrections are in `runs/formation-baselines-reviewed/` and `runs/formation-baselines-side1-reviewed/`; ordinary release cases are in `runs/baseline-reviewed-qualification-20261019/` and browser evidence in `runs/baseline-browser-reviewed/`. These generated files are ignored by Git. Earlier `*-development` and `*-qualified` comparison files predate the review corrections and are not the final receipt.

Claude's [one-pass runner review](../agent-board/completed/2026-10.md#ach-403) found the missing revised-mission regressions and missing seed-sensitivity disclosure. The coordinator reproduced both and verified corrections with native CLI regressions, also covering uppercase JSON extensions, external-source content fingerprints and directory error paths. Report labels and named-mode shares now disclose applicability. Claude's core implementation was reviewed/integrated by Codex; the runner review does not independently certify Claude's own implementation, and no second review pass is implied.

This is the initial S1 comparison infrastructure and development evidence. A stronger qualified heuristic, broader compositions/maps, separate training/development/test families, actual-engine fidelity checks and a selector observation/checkpoint contract still precede learning/promotion claims. The user TODO items for additional starts, awareness and later-game snapshots remain intact. MiniBAR remains read-only; changes are uncommitted.
