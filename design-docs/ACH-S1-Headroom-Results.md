# S1 headroom development results

The next bounded S1 step is implemented: an optional `tactical` heuristic candidate, eight separate development families, seven-policy comparisons and native map-feature loading. The candidate is **not promoted**. It matches legacy mission outcomes in the new suite and regresses on the original side-0 suite, despite fewer casualties. Full S1 headroom qualification remains open; no weights, optimizer or checkpoint loader are implemented.

Claude implemented the core candidate and 30 tests under [ACH-404](../agent-board/completed/ACH-404-report.md). Codex integrated the runner, scenarios and qualification, then corrected one Important finding from a fresh cheap helper's [integration review](../agent-board/completed/ACH-406-headroom-review.md). A separate bounded helper review caught missing runtime map features. Neither review changed MiniBAR.

## Run the comparison

```powershell
cargo run --release -p ach-runner --locked -- --compare-formations examples/selection-development --out runs/my-headroom-comparison
```

Choose a new output directory. This evaluates eight scenarios × two seeds × seven policies, producing one compact report. Add `--learner-side 1` to evaluate the other side, or `--seed 31` / `--seed 43` for the additional matched seeds. The [suite guide](../examples/selection-development/README.md) describes all families and synthetic inputs. Each row changes only the learner selector; the opponent configuration stays fixed. These are development data, not held-out trials.

The original `heuristic` remains the default. `tactical` uses current legal contacts, identified range, mixed own ranges and mission geometry. Unknown types/ranges stay unknown. HOLD considers threats inside its region; DEFEND considers contacts within defender reach or their known firing reach of the protected asset. RAID approaches without contact and can kite with a range advantage; DELAY retains kiting. Selection cadence, dwell, lifecycle and all five formation executors are unchanged. Tactical currently chooses Charge, Hold or Kite; the fixed controls still exercise Orbit and Encircle.

## Measured outcomes

Final mission success / evaluated cases, with combat losses in parentheses:

| Suite / learner | Legacy heuristic | Tactical candidate |
| --- | ---: | ---: |
| Original 13 fixtures, side 0, seeds 7/19 | 16/26 (36) | 14/26 (30) |
| Original 13 fixtures, side 1, seeds 7/19 | 16/26 (48) | 16/26 (48) |
| Eight new families, side 0, seeds 7/19/31/43 | 17/32 (35) | 17/32 (31) |
| Eight new families, side 1, seeds 7/19/31/43 | 19/32 (37) | 19/32 (37) |

On the original side-0 suite Tactical gains the reinforcement-protection case and regresses on HOLD and missing-capability, in both seeds. It has no mission-success gains or regressions in the new families. Fewer losses do not compensate for abandoning the ordered goal. The report retains separate requested-goal and final revised-goal results: original side-0 requested-goal success is 14/26 for legacy versus 12/26 for Tactical. The authorized HOLD-to-DELAY revision explains the difference from final success.

Across the new side-0 suite, fixed Hold and Kite each score 18/32 final successes; Charge and Orbit 13/32; Encircle 14/32. Side 1 instead favors Charge at 19/32, with Hold 18/32, Orbit 16/32, Encircle 15/32 and Kite 11/32. Mode choice matters in these families, but this is not evidence that a learned selector will generalize or outperform a qualified heuristic.

The original fixtures remain seed invariant: 91/91 scenario-policy groups have identical reported metrics on each learner side across seeds 7/19. In the new suite 49/56 groups are identical; the seven spread-duel groups vary. A controlled test over seeds 7/19/31/43 observes multiple outcome/action/tick signatures with native 0.12-radian spread and one signature after changing only both spread fields to zero. Same-seed full state hashes reproduce exactly. Additional deterministic cases are not independent replicates.

## Qualification and review corrections

The [portable receipt](qualification/2026-10-19-s1-headroom.json) records the qualified working-tree identities after checkpoint `bfd789c`, executable SHA-256, eight comparison batches, policy aggregates, candidate pairings, seeds and report hashes. The exact pre-commit source identity is preserved rather than relabeled as a later commit.

- 199 Rust workspace tests, 11 JavaScript model tests, formatting and strict workspace Clippy pass.
- 812 release comparison episodes cover both suites, both learner sides, and four seeds for the new suite; zero engine rejections.
- All 312 original six-policy outcome/count summaries match the earlier qualified baseline reports. This checks summaries, not complete prior trajectories.
- Two ordinary seven-artifact exports verify full action-log reconstruction for contact transition and cover. Four browser checks confirm the contact-to-Kite hierarchy transition, native combat damage and terminal referee outcomes; no page errors or network requests. The contact-transition screenshot was inspected.
- The review's threat-scope mismatch was reproduced with three failing assertions, then corrected; all 32 tactical tests pass. A long-range enemy threatening the asset can trigger defense beyond defender weapon range; unrelated distant contacts no longer reclassify local threats.
- Map blockers now enter native occupancy/combat through `World::new_with_static_features`. A regression demonstrates first-shot interception, proxy destruction and subsequent target damage. Existing maps without blockers follow MiniBAR's original constructor internally.

Local evidence is under `runs/s1-headroom-final-20261019/`; workspace test output is `runs/headroom-final-workspace-tests.log`. Open a representative replay:

```powershell
Start-Process .\runs\s1-headroom-final-20261019\contact-transition-tactical\replay.html
```

## Remaining S1 work

The candidate remains a baseline experiment, not the required strongest qualified heuristic. Investigate the HOLD-to-withdrawal regressions and determine whether failures come from selection, progress reporting or execution before adding learned complexity. Support relationships, multi-phase adversaries, persistent terrain, held-out families and late-game snapshots remain unqualified. One native contact transition demonstrates switching; it does not establish broad switching value.

External catalogs/maps still require whole-map authority, and these synthetic movers use 15-tick execution updates. Captured map-feature proxies have one HP: offset cover is temporary, not a permanent wall. The current inspector omits neutral map-feature geometry, although native replay hashes include its effects. HOLD's candidate rule does not consider outside-region fire, and RAID can react to contacts other than its assigned target. These remain disclosed limits of the unpromoted candidate. Native parallel training is still BACKLOG [ACH-410](../agent-board/completed/ACH-410-native-parallel-training.md).
