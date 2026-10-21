# ACH-859 report: preparer flag documentation, test and archive link validation

Status: DONE. Not committed (no Git write of any kind was run; commit was not authorized by the user).
Owner: Claude sub-agent. Source HEAD `13e149a` plus the uncommitted working tree.

## Verdict

`--travel-formation` is documented and tested; the preparer behaves as its flag help says and no defect was found.
The board archival renames leave no broken relative links anywhere in the repository (0 of 502 Markdown links,
plus 21 non-Markdown references, checked). Nothing was staged or committed.

## Files written (all new, none previously existing)

- `examples/bar-efficiency/README.md` - documents `--travel-formation`, `success_time_v1` and the unpromoted status of the
  geometric6479 candidate. The directory previously held only `ppo-success-time.json`, so the README is a new file, not an append.
- `tools/test_prepare_motion_experiment.py` - 10 unittest cases, synthetic temp-dir fixtures, no native/cargo code.
- `agent-board/ACH-859-report.md` (this file) and my own ACH-859 row in `agent-board/index.md`.

`tools/prepare-motion-experiment.py` was read only. It is already modified in the working tree (not by me).

## Documentation facts verified against the script

- Flag: `--travel-formation {assigned,line}`, optional. Omitted: scenario value kept (mixed sets stay mixed). `assigned`: pops the
  learner's `travel_formation` key. `line`: sets it to `"line"`. Only `bots[side]` is edited.
- `historical` is rejected when the resulting formation is not `assigned` or a non-nominal `--mode` is chosen; that includes
  `historical` + omitted flag when the source scenario already says `line`. Explicit `assigned` + nominal + historical is accepted.
  The check runs before the exclusive `output.mkdir`, so a rejection leaves nothing on disk (test-confirmed, and via CLI exit 1).
- Receipt: `travel_formation_override` (null/assigned/line) and per-scenario `travel_formation`; `effective_flags` and `chosen_flags`
  do not mention `travel_formation` (ACH-852 L5 note; documented).
- Also verified by real runs into the scratchpad (not `runs/`): the default repository config with `line` gives 11 scenarios all `line`;
  omitted gives all `assigned` with override `null`; `bogus` is an argparse error.
- Doc finding for users: the preparer always rewrites `initial_policy` from `--initial-policy`, whose default is the older
  `geometric-headroom-candidate-2026-10-20.json` (SHA `fa41e63c...`). Using `examples/bar-efficiency/ppo-success-time.json` through the
  preparer therefore needs `--initial-policy models/platoon/geometric-headroom-candidate-2026-10-21.json`; the README says so and carries
  the full example. `reward_profile` and other keys pass through unchanged (verified: `ppo.json` kept `success_time_v1`).
- `--travel-formation line` is written into every scenario, including Defend/Withdraw; the runtime (not the preparer) decides that
  only Raid orders under coordinated/synchronized execution use it (ACH-852 report).
- The 2026-10-21 model has SHA-256 `8b744f4629313b99ff34705e6c55b9a6f1260edbcf6ae3176348cada46591995`, equal to the "Geometric flanks v10
  iteration 6,479" selection in `ACH-848-campaign-results.md`, which is the "geometric6479" candidate.
- Candidate wording: 6/6 development wins (ACH-848, own development scores, not held-out) and the statement that favorable training
  Raids seeds 7 and 19 fail under both Assigned and Line is attributed in the README to root's ACH-859 brief ("reported by root"). I found
  no committed document or report that contains that result, so root may want to cite the run that backs it.
- The README makes no robustness or learned-improvement claim and repeats the ACH-849/853 signal-size caveat (about 7.5e-4 PPO bonus at N=4).

## Tests

Command (repository root, isolated mode):

```text
python -I -m unittest discover -s tools -p "test_prepare_motion_experiment.py" -v
Ran 10 tests in 0.573s
OK
python -I -m unittest discover -s tools      # whole tools directory, includes test_build_bar_curriculum.py
Ran 12 tests in 0.616s
OK
```

Cases: learner-only change with the opponent (including its own `travel_formation`, prediction and execution) unchanged; side 1 learner
selection; omitted preserves mixed scenarios while explicit `assigned` resets and `line` sets all, with byte-identical files where the
source needed no change; `effective_flags` lacks `travel_formation`; historical+line rejected with no output directory (plus
historical+omitted+source-line rejected, explicit-assigned accepted, motion mode with historical rejected); historical opponent does not
block learner line; CLI exit code 1 / `error:` / no output on rejection, success on a good fixture, argparse error on an unknown value;
existing output refused and left intact; relocation of the output tree (`shutil.move`) keeps relative resources resolvable and every
`output_sha256` valid, CRLF map file copied byte-identical under its content-hash name and deduplicated, source hashes recorded;
sources are not modified. The tests did not reveal a defect in the preparer. Python 3.10.11.

## Archive link validation (read-only)

Scope requested: `agent-board/index.md`, `design-docs/`, `TODO.md`. I also checked every other Markdown file outside `runs/`, `target/`
and vendored checkouts, plus non-Markdown tracked/untracked files, because the moves change relative depth for the moved files.
Method: parse inline and reference-style links, strip fragments, resolve against each file's directory; `index.md` decoded as
Windows-1252.

| Check | Result |
|---|---|
| `agent-board/index.md`, `TODO.md`, `design-docs/**/*.md` (34 files) | 191 relative links, **0 broken** |
| All repository Markdown (199 files) | 502 relative links, **0 broken** (includes the moved files' own links, e.g. `../../design-docs`) |
| Prose or code-span mentions of `agent-board/...md` in Markdown | 98 checked; 1 does not resolve (see below) |
| Non-Markdown files mentioning `agent-board/...md` | 21 checked, 0 unresolved |

The single non-link mention that does not resolve is `agent-board/completed/ACH-820-retained-raids.md:3`, which names
`agent-board/ACH-820-report.md` as the planned report path. That file does not exist before or after the move and the text is a plain
code span in a historical task description, so it is not an archive-move regression. Left untouched.

No `index.md` edit was needed for links; I changed only my own ACH-859 row.

## Git state

Read-only `git status/diff/log` only. I ran no `git add`, `commit`, `stash`, `reset` or `checkout`. The archival renames remain staged
and the test file and `examples/bar-efficiency/README.md` are untracked, exactly as the working tree stood. A focused archival commit
(the 100+ renames plus the four modified moved files) is possible later, but note that `index.md`, `TODO.md` and many design docs
have unstaged root edits; a path-limited commit by root/the user must not use `git commit -a`.

## For root

1. `examples/bar-efficiency/` (README, `ppo-success-time.json`) and `models/platoon/geometric-headroom-candidate-2026-10-21.json` are untracked
   (ACH-852 I4). Commit them together with `reward.rs`.
2. `examples/bar-motion-experiments/README.md` still documents only `--mode`. I did not edit it (not an owned path); a one-line pointer to
   `examples/bar-efficiency/README.md#--travel-formation-in-the-motion-experiment-preparer` would close the rest of ACH-852 L5.
3. Cite or link the run supporting "favorable training Raids 7/19 fail under both Assigned and Line" when it is recorded, then replace the
   attribution wording in the README.
4. No preparer defect found. Optional hardening (not done, per instructions): add `travel_formation` to the receipt's `effective_flags`.
