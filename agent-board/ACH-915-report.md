# ACH-915 first-case TurnChecked qualification

Status: **first pair completed; TurnChecked fails the fixed casualty gate. No broader matrix executed.**

| C1 ringed43 separated | Nominal control | TurnChecked |
| --- | ---: | ---: |
| Retained objective success | yes | yes |
| First native objective success | 1508 | 1505 |
| Episode end | 1513 | 1507 |
| Friendly losses, including scout | 3 | **4** |
| Pre930 global minimum pair gap | 42.990 | 58.230 |
| Blitz7297 / Shell7301 minimum | 42.990 | 64.396 |
| Named pair frames <=75 | 99 | 48 |
| Native rejects / completion disagreements | 0 / 0 | 0 / 0 |

Nominal summary, **every native state hash**, and first objective clock match ACH-905 exactly despite copied resource paths. This closes control behavior parity. Candidate geometry improves but does not clear75: named-pair exposure remains ticks422..469; its minimum is tick445. Global candidate minimum is Pawn7296/Rocketeer7298 at tick706. Other candidate exposures are that pair694..715 (22 frames) and Rocketeer7298/Pawn7300 at712..725 (14 frames). Nominal corresponding exposures are99,103 and45 frames, with the103-frame window interrupted rather than continuous.

First native divergence is tick376. Tick375's first changed native command is Shell7301's Move: nominal destination `(1503.9624,1192.4387)`, TurnChecked `(1414.792,1048.4435)`. The other three Moves at that tick are identical. First positioning phase/focus difference is tick855: Nominal `formation`/no focus versus candidate `surround`/factory7306. These are measured ordering facts, not a claim that one isolated waypoint explains all later casualties.

All six original main units launch in both runs. Launch counts, Nominal -> TurnChecked: Pawn7296 **50 ->25**, Blitz7297 **63 ->76**, Rocketeer7298 **5 ->4**, Centurion7299 **17 ->37**, Pawn7300 **65 ->17**, Shell7301 **5 ->5**. Both lose the scout at155. Nominal loses Pawn7296 at1344 and Pawn7300 at1413; candidate loses Pawn7300 at1204, Pawn7296 at1263 and additionally Blitz7297 at1483. The earlier objective clock therefore does not qualify as a casualty-safe speed gain.

Native motion occurred: pre930 observed path lengths (Nominal -> candidate) for Shell7301 are1333.64 ->1350.64, Blitz7297 1369.54 ->1519.81; all other original main units also move more than1000 units. Whole-episode native commands are261 ->281 Moves and9 ->12 Cancels, zero explicit Attacks; actual automatic firing is established by native shot counters. No station-arrival or globally safe physical corridor is inferred from these totals.

Execution used frozen runner SHA256 `e24625227c8704d690e80fafeb989d740489267df69a30c44e21802314f96093`; root supplied isolated source archive SHA256 `18e56f3c915bc18b733868db6a8558a0cb6c7e3c615ec137644a684cdcd72632` with144 files revalidated after build. Runner and frozen inputs passed post-run hash checks. Both full captures, invocations, native actions, decisions and replays are preserved under `runs/ach-915/full`; quantitative artifacts are `analysis.json`, `first-case-detail.json`, `full-matrix.json`, and `execution-receipt.json`. Only the authorized two native episodes ran.

## Historical preparation record

The following records the state before root supplied the executable; the completed result and rejection above supersede that preparation status.

`runs/ach-915/pilot.py` prepares exactly two full captures: production C1, ringed-nest seed43, side0 separated transit, Stable stations, Assigned formation, All plan mask, paired Nominal versus TurnChecked prediction. Opponent, stats, resources, mission, goals and execution cadence are unchanged. No broader matrix is authorized by this harness.

Frozen copies under `runs/ach-915/frozen`:

- C1 model SHA256 `c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`.
- Catalog SHA256 `7fe015b5d22c26afd409c7526a0156cb0ac018d01f5e60322f027a9ab8d75acc`.
- Map SHA256 `a6cfe2c14378c44ab693187b71931591662ea45f5c6167d8b45a543de4449a12`.

The preparation receipt verifies copied resource bytes and the ACH-905 baseline's original ACH-882 scenario bytes. Removing the paired `bots[0].travel_prediction` difference makes both JSON configurations exactly equal to that original scenario. Identical relative resource filenames resolve to these byte-identical local copies. Absolute resolved paths can change configuration fingerprints; semantic resource equivalence and native behavior parity are the checks, not a false claim of path fingerprint identity.

Execution requires explicit `--execute --runner PATH --runner-sha256 HEX`; the binary is hash-checked and frozen locally. At most two workers, a 1 GiB free-space guard, no overwrite of existing capture directories, and post-run runner/input hash checks are enforced. Free space at preparation was approximately1.24GiB, before any executable was supplied or launched.

`analyze.py` reads existing full artifacts only. It computes every alive friendly combat pair's minimum and <=75 exposure ticks over the common pre930 window, named Blitz7297/Shell7301 spacing, observed path length, per-unit native launch counts/ticks, first native state hash difference and first positioning phase/focus difference. Actual action JSONL and full decisions remain available for command attribution after capture. It compares Nominal summary, all native hashes and objective clock to ACH-905 before considering candidate gates.

The unchanged baseline analysis confirms pre930 minimum **42.9902** at tick468 for Blitz7297/Shell7301, retained objective first success1508, episode1513, three friendly losses. Objective-clock extraction from the unique opposing initial factory's first native death was checked against the recorded native metrics clock1508. This is analysis of existing ACH-905 evidence, not a new evaluation.

First-case gates were fixed before outcomes: exact Nominal control closure, better early global spacing, retained objective success, no additional friendly casualty and no slower retained objective first-success clock. Preparation and Python syntax checks passed. The later two-episode execution failed the casualty gate, so no expansion followed.
