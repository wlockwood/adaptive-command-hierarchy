# ACH-403 report: baseline runner and headroom review

Claude, 2026-10-19. One pass, read-only: no product code, test, fixture or `runs/` file was changed. Scratch outputs went to a temporary directory outside the repo, and builds used a private target directory.

**Snapshot reviewed.** `crates/ach-runner/src/baselines.rs` and `tests/baselines.rs` as modified at 21:23:09, `main.rs` at 21:20:10, and the binary built from them at 21:23:44. Codex edited `baselines.rs` while I was reading (the `external_sources` fingerprints appeared mid-review), so I re-read it and re-ran everything against that build. The checked-in `runs/formation-baselines-development/baseline-report.json` (21:21:31) predates that change and lacks `cases[*].external_sources`; a fresh run has it. I did not certify the ACH-401 core changes as independently reviewed.

## Conclusion

The runner does what its brief says: matched configurations, an unchanged opponent, six selectors, honest provenance, safe output handling. It is deterministic and has no Critical defects. **Two Important points concern how the report can be misread**, both reproduced below: the paired gain/regression lists ignore revised-mission outcomes, and the two seeds are not independent. The headroom numbers are a smoke test. On these fixtures they show nothing about learned superiority, little about selection value, and nothing about switching or persistence.

## Findings

### Critical
None found.

### Important

**I1. Paired comparisons and the hindsight diagnostic look only at the original mission, so revised-mission regressions are invisible.**
`paired_comparisons[*].gain_cases/regression_cases` and `hindsight_diagnostic` use `requested_mission_success`. In the two `delay` cases (4 and 5) the learner's HOLD is legitimately revised to DELAY, so `requested_mission_success` is false for every selector and those cases can never be a gain or a regression. Yet the revised mission outcome differs by selector:

| selector | revised DELAY completed | losses (case 4) |
| --- | --- | --- |
| heuristic | yes | 1 |
| kite | yes | 1 |
| charge, orbit, encircle | no | 2 |
| hold | no | 1 |

The report therefore lists `encircle` with gains `[22, 23]` and regressions `[]`, while on final-mission success it gains cases 22–23 and **regresses 4–5**. `charge` is listed with no regressions and `hold`/`orbit` omit cases 4–5 from theirs. The totals already show it (`selectors[*].final_mission_successes` is 16/14/10/10/16/16 against `requested_mission_successes` 14/14/10/10/16/14), but nothing connects it to the pairing.
*Reproduced:* from the checked-in report, final-success gains and regressions per selector versus the heuristic: charge regresses `[4,5]`; hold `[4,5,8,9,10,11]`; orbit `[4,5,8,9,10,11]`; encircle gains `[22,23]` and regresses `[4,5]`; kite none.
*Suggested fix:* report requested and final outcome side by side in each pairing (`gain_cases`/`regression_cases` for both), and say which cases changed mission.

**I2. The two seeds are not independent replicates, but the report counts them as 26 episodes.**
All 78 scenario×selector pairs are **identical across seeds 7 and 19** in outcomes, tick counts, action counts and formation statistics. The fixtures contain no stochastic mechanic, so the seed changes the configuration fingerprint and nothing else. Consequently:
- "14/26" is really 7/13, and "16/26" is 8/13;
- each gain or regression case is named twice (`[22,23]`, `[8,9,10,11]`);
- the evidence that seeds reach a random mechanic end to end is absent, since nothing here varies.
`known_limits` does not mention it.
*Reproduced:* pairwise comparison of `summary` and `formations` for seed 7 versus 19 over all 78 pairs.
*Suggested fix:* add a seed-sensitivity block to the report (identical pairs / total, effective distinct scenarios), and add a fixture with a non-deterministic weapon (accuracy below 1) before treating seeds as replicates.

### Minor

- **M1. `formations.executing` is a copy of `accepted`.** `SquadReport.executing` is set to the accepted mode (`squad.rs`), so the two histograms are equal in all 156 rows. Three counts suggest three independent facts. Drop the field, rename it, or derive it from observed execution quality.
- **M2. Files are skipped silently.** An upper-case `RAID.JSON` beside `hold.json` was ignored: only `hold` ran (6 episodes) with no message. The extension test is case-sensitive, which matters on Windows, and subdirectories are skipped too. Use a case-insensitive match or list the skipped entries.
- **M3. Two directory errors omit the path.** A missing directory reports "The system cannot find the path specified. (os error 3)" and a file given as the directory reports "The directory name is invalid. (os error 267)". Other input errors do name the file (unknown field, non-scenario JSON).
- **M4. Fixed controls are hybrids and the aggregate does not say so.** `orbit`, `encircle` and `kite` request their own mode in only 51.0%, 48.9% and 49.0% of squad reports (the rest is the scripted no-contact or lifecycle fallback); `charge` 89.7% and `hold` 100%. The per-row `formations.requested` shows it, but the `selectors` summary and pairings do not. A `named_mode_share` field per row and selector would keep "encircle gains on reinforcement" honest.
- **M5. The checked-in headroom report is stale relative to the source** (see Snapshot). Regenerate it before it is cited.

## Checks that passed (with how)

| Check | Result |
| --- | --- |
| Matched configuration | Base and opponent fingerprints constant across the six selectors in all 26 cases; effective fingerprints distinct per selector |
| Opponent unchanged | `set_selector` edits only `bots[side]`; opponent fingerprint constant; opponent is the same `raid` bot in all 13 fixtures |
| Requested versus revised mission | Aggregated separately (heuristic requested 14, final 16; the 2 extra are the revised delay cases); `final_mission_changed` set only for `delay` |
| Formation counts | Each fixed control requests its named mode (also asserted by the repo tests); 0 of 16,200 squad reports differ between requested and accepted for heuristic, charge, orbit, encircle and kite across all 13 fixtures (measured from per-report `decisions.jsonl`, so histograms are not hiding any dwell block) |
| Side selection | `--learner-side 1` ran all 78 episodes on the real fixtures; with side 0 deadline 600 and side 1 deadline 900 both learner sides ran to tick 900 and succeeded, so the earlier bot-0-deadline coupling is gone |
| Determinism | Two runs of the same command: rows (minus `episode_ms`), cases, aggregates, pairings, hindsight and provenance identical; only wall-clock timing differs |
| Provenance | HEAD, dirty flags (both ach and MiniBAR dirty), source fingerprints, executable fingerprint and build identity present; fingerprints are FNV-1a 64 and labelled as such |
| Overwrite and inputs | Existing output directory or file refused; duplicate flag, missing value, `--seed -1`, `--seed 1.5`, `--learner-side -1`, `--selector` with `--compare-formations`, `--learner-side` without a mode: all refused with exit 2 and no directory created (the repo tests additionally cover `--learner-side 2`, `--max-ticks`, `--scenario`/`--inspect` mixed with a comparison, and an unknown selector); unknown scenario field and non-scenario JSON refused naming the file; nested `--out` parents are created; failed runs left no output |
| Repo tests | `cargo test -p ach-runner --target-dir target/review-claude`: 3 unit, 5 `baselines`, 8 `cli` (1 ignored) passed |

## Headroom assessment (separate from the code review)

This is development-set smoke evidence only.

**What the 13 fixtures can and cannot discriminate.** Over the 13 distinct scenarios (the second seed adds nothing):
- **5 are saturated:** crossing, developed-base, overtaking, raid and withdraw succeed under all six selectors, so they cannot separate them.
- **5 fail under every selector:** defend, neither-aware, one-aware, radar-contact, and delay for the original mission. No formation choice changes the result in any of them. I did not establish why (sensing, mission design or the executor); in `neither-aware` the actor believes the mission complete while the referee says it failed, which looks like an intentional honesty trap.
- **Only 3 discriminate:** hold and missing-capability (hold and orbit fail, the other four succeed, and the heuristic is already among the successes) and reinforcement (only encircle succeeds, with 2 losses instead of 3).

**So the heuristic is beaten on requested success in exactly 1 of 13 scenarios**, by a single fixed mode, on a 3-versus-3 fight. That is not a basis for a gain claim, learned or otherwise, and it is entirely development data.

**Kite is the most consistent signal, but it is loss efficiency, not success.** Kite matches the heuristic's outcomes everywhere and takes fewer losses in four scenarios (crossing 1→0, developed-base 6→4, raid 1→0, radar-contact 1→0; total 36→26 over two identical seeds, so 5 real losses of 18 base) with no regressions, partly because the forces are small. Note that it is also the only fixed control, with the heuristic, that completes the revised delay mission.

**What is not exercised.**
- **Persistence and switching.** There are about 1 mode switch per episode (heuristic 10 across 26 episodes), no dwell block at all, and the heuristic never requests orbit or encircle (charge 880, hold 4,710, kite 890 reports). The persistence and dwell logic is therefore untested by any end-to-end baseline run.
- **Range matchups.** The learner is always the ranger (range 100) against the foe (range 80), a constant 1.25× advantage, which favors kite. The side-1 sweep I ran (learner is the range-disadvantaged raid bot) already reverses the order: kite and hold 7/13, the others 8/13. Running `--learner-side 1` is a cheap way to add disadvantaged cases.
- **Everything else.** One opponent doctrine (`raid`), flat synthetic maps only, no external catalog, one unit type per side, fixed starting resources, 12 of 13 fixtures at 2v2 or 3v3 (defend and reinforcement are two rangers plus a factory against three foes; only developed-base is larger), and learner doctrine `preserve` in 12 of 13.

**Cases worth inspecting later** (use `--inspect` on a single-episode run of each):
1. reinforcement (22/23): why encircle alone survives, and how much of that run is actually encircle.
2. hold and missing-capability (8–11): why fixed hold and orbit fail where charge, encircle and kite succeed.
3. delay (4/5): why charge, hold, orbit and encircle fail the revised delay that the heuristic and kite complete.
4. developed-base (6/7): the largest loss spread (4 to 8) and the only fixture with many units.
5. neither-aware and one-aware: actor/referee disagreement under limited sensing.

**Missing task diversity, in priority order:** range-disadvantaged and mixed-range matchups, a seed-sensitive weapon, a second opponent doctrine, force-ratio and terrain variation, and a fixture where the right mode changes mid-engagement so that dwell and switching matter. None of this should be added to the current fixtures; they are the development set.

## Commands run

All from the repository root, using `target/review-claude/debug/ach-runner.exe` and a temporary output directory.
- `cargo test -p ach-runner --test baselines --target-dir target/review-claude` (5 passed) and `cargo test -p ach-runner --target-dir target/review-claude` (all crates' suites passed).
- `ach-runner --compare-formations examples --seed 7 --learner-side 1 --out <tmp>`, and the same command twice with the default side to diff results.
- `ach-runner --compare-formations <tmp dir> ...` with: missing dir, empty dir, a file, a non-scenario JSON, a scenario with an unknown field, an upper-case `.JSON`, an existing output, bad seeds and sides, duplicate and missing flags.
- 65 single-episode runs (`--scenario examples/*.json --seed 7 --selector heuristic|charge|orbit|encircle|kite`) to compare requested and accepted per report.
- A synthetic scenario with different bot deadlines for side 0 and side 1, run with `--learner-side 0` and `--learner-side 1`.
- Python analysis of `runs/formation-baselines-development/baseline-report.json` for saturation, seed sensitivity, final-mission differences and mode shares.

I built in a private 1.4 GB directory, `target/review-claude` (gitignored), and removed it when finished.
