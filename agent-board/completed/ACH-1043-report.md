# ACH-1043 report: withdrawal teaching controls and rally feasibility

Root response (2026-10-23): **[comparison plan frozen; proceed](ACH-1043-root-response.md)**. The [exact plan](ACH-1043-compare-plan.json) authorizes 30 compact jobs plus three preselected supported-fallback-b full captures, not the broader proposal below. Source/build integration is complete. The geometry conclusion below must be narrowed: greedy packing found four stations, which is not an upper bound or proof of infeasibility. This addendum supersedes the waiting-for-freeze status and proposed expansion while preserving Claude's original handoff for context.

Owner: Claude, 2026-10-23. Status: **bundle delivered and root's frozen 33-call comparison executed (section 6).** Earlier, the only native calls were 30 two-tick construction checks (no outcome read) on the ACH-1041 runner. No Cargo, no source edits.

## 1. The ACH-1041 supported rally could not hold its force (geometry, not the executor)

- Arrival circle radius 128 (revision 2 insets final stations by 18), station spacing 96. In ACH-1041 the rally was the friendly base with an Overwatch and two Sentries 143 to 180 away, all fixed reservations.
- A greedy packing search (random orders, 96 spacing, those reservations, no route model) **found at most 4 stations for 6 obligated units** in both supported-fallback variants, and 4 for 5 in damaged-valuable-regroup b (a found exactly 5); open-rally families found 6 to 7. This is a lower bound from a search, **not a proof that six cannot fit**; no exhaustive or upper-bound argument was made. The evidence is that search result plus the observed arrival failure below.
- The capture agrees: in `runs/ach-1041/native/supported-fallback-a-withdraw` three units reach stations 95 to 102 from the rally and the other three (a Pawn, the Blitz, the Shellshocker) stop 577 to 709 away at ticks 300 to 450, never move again, and their listed stations are their own positions, with no blocked unit reported and the pursuers about 700 away. The mission ends `deadline_exceeded` with every unit alive.
- So the ACH-1041 rally is a probable case-design defect (a crowded obligation), not established infeasibility, and it may explain part of ACH-1042's "artillery misses arrival". Distant parking of overflow units and the missing blocker report are **separate execution findings** for ACH-1040/1042, not resolved here.
- The new layout's seven-station placement is a constructive packing for its stated geometry (fixed support outside radius - inset + spacing). It shows capacity, not route reachability around structures.

## 2. New bundle: [examples/bar-withdrawal-controls](../../examples/bar-withdrawal-controls/manifest.json)

New and separately named; ACH-1041's bundle and results are unchanged (a test pins its hashes). Same five rosters and reasons (still computed from catalog facts), 5 families x training (seed 611) / development (seed 617). Generator [prepare-withdrawal-controls.py](../../tools/prepare-withdrawal-controls.py), [7 tests](../../tools/test_prepare_withdrawal_controls.py).

- **Accessible supported assembly.** The base is gone; the circle stays 128 (not enlarged). Fixed support sits 250 to 260 from the centre on the pursuers' side, outside (128 - 18 + 96) so it claims no station but still covers the circle (Sentry 430, Beamer 490, Overwatch 620 range). The generator refuses a case whose circle holds fewer than obligated + 1; all ten hold 7 for 4 to 6 obligated.
- **Observation-legal force pursuit.** The pursuers run a Raid on a named mobile unit of the force, the slowest by catalog speed (first listed on ties). They track it through their own ordinary contacts: a pursuer radar tower (unidentified blips with ids and sensor error) and a forward Flea that discloses the target at tick 0. No referee target or hidden identity is used. This is scripted mission selection under the existing Raid authority and adds no new opponent code. Whether the legacy Raid planner keeps following a moved, radar-only target is exactly what the first comparison measures (acceptance A5).
- **Meaningful counterfight.** Three declared alternatives with identical spawns: withdraw; **defend** (a Defend order on an own unarmed radar tower just behind the force, so units fight around an asset); **counterattack** (a Raid on the pursuer unit nearest the target). The marker is present in every arm, so any radar information it gives is common to all.
- **Validity smoke.** All 30 scenarios (10 cases x 3 arms) are accepted at construction by the frozen runner (two ticks each).

## 3. Acceptance, declared in the manifest before any episode

- A1 supported-fallback and outmatched-escape: withdraw loses less metal and less energy (separately) than both counterfight arms with at least as many viable survivors, on both variants.
- A2 damaged-valuable-regroup: same; if a counterfight arm preserves more, mark the family unsuitable as teaching evidence.
- A3 parity control: the better counterfight arm must not be worse than withdraw in metal, energy and surviving health; otherwise the control failed, is retained, and is not used to teach withdrawal.
- A4 overrun-fast-escape: reported only (it asks the fast-subgroup release question for ACH-1040).
- A5 every arm shows opposing launches by pursuer mobile units, zero rejected orders and zero actor/referee disagreements; an arm without real opposing fire is invalid.
- A6 the circle holds obligated + 1 (verified offline).

Results that miss their stated advantage are kept and the family labelled unsuitable, not relabeled.

## 4. Comparison plan (proposal; superseded by root's frozen plan, see section 6)

1. **Runner:** root's current qualified, separately frozen build under `runs/ach-1042` (hash recorded), actual child exit receipts, compact `metrics` evidence first.
2. **Cells:** 10 cases x 3 arms = 30 compact calls, coordinated policy with no learned model, as in ACH-1041; then, once root qualifies it, a fourth arm "orderly withdrawal enabled" on the same 10 cases. Seeds are in the files; nothing else varies.
3. **Limited full captures:** at most one case per family for withdraw plus the better counterfight arm (about 10 captures), only where the compact result needs explaining, using the ACH-1034 engagement metrics tool for metal and energy kept separate, opposing launches, time to contact and arrival.
4. **Stop rules:** report failures as they land; no relabeling; no extra cases; no training; E3 untouched.

## 5. Limits

The slowest-unit target rule and the nearest-pursuer counterattack target are authoring choices, fixed before running. Capacity is a greedy lower bound that ignores routes; a circle that fits on paper can still be unreachable around structures, and nothing here has been run. Operations selection stays scripted; the recommendation contract proposed in ACH-1041 is unchanged.

## 6. Results of root's frozen comparison (33 standalone calls, no retries)

Executed exactly per [ACH-1043-compare-plan.json](ACH-1043-compare-plan.json): 30 compact jobs, then three preselected full captures of supported-fallback-b. Runner `runs/ach-1042/revision4/frozen/ach-runner.exe` (SHA256 `0a7eb167...122e1`), ACH `10110756758a5944`, no learned model, bundle manifest hash `710f5914...1fb6`; runner, manifest and scenario hashes verified before and after. **All 33 children exited 0; 0 rejected orders and 0 actor/referee disagreements in the 30 compact jobs.** Receipts, commands and per-job output: `runs/ach-1043/comparison-approved` (`receipts.json`, `final-hash-check.json`, `full-capture-analysis.json`); summary [ach-1043-results.json](../../design-docs/experiments/ach-1043-results.json).

### Compact outcomes (mobile combat losses / survivors; these counts are all the compact evidence gives)

| Case | withdraw | defend | counterattack |
| --- | --- | --- | --- |
| supported-fallback a | 0 / 6 | 2 / 4 (marker lost, ends t460) | 5 / 1 (ends t349) |
| supported-fallback b | 0 / 6 | 3 / 3 (ends t589) | 5 / 1 (ends t325) |
| outmatched-escape a | **5 / 0** (reached circle t430) | 2 / 3 (ends t347) | 3 / 2 |
| outmatched-escape b | **5 / 0** (reached circle t439) | 2 / 3 (ends t314) | 4 / 1 |
| damaged-valuable-regroup a | 0 / 5 | 4 / 1 | 3 / 2 |
| damaged-valuable-regroup b | 0 / 5 | 4 / 1 | 4 / 1 |
| overrun-fast-escape a | 2 / 2 | 2 / 2 | 4 / 0 |
| overrun-fast-escape b | 1 / 3 | 3 / 1 | 4 / 0 |
| parity-hold-control a | 2 / 3 | 4 / 1 | 5 / 0 |
| parity-hold-control b | 2 / 3 | 2 / 3 | 5 / 0 |

Compact results do not expose per-unit resource values or opposing launches, so metal, energy and launch checks are **unmeasured** outside supported-fallback-b. Defend and counterattack episodes end when an objective completes (a 180 hp marker dies, a target dies), so their horizons are shorter than withdraw's 1,350 ticks; losses are therefore not at equal exposure.

### Full captures, supported-fallback-b (preselected, same state and seed 617)

| | withdraw | defend | counterattack |
| --- | --- | --- | --- |
| Mobile units lost (metal / energy) | 0 (0 / 0) | 3: Centurion, Rocketeer, Shellshocker (525 / 6,300) | 5 (608 / 6,800) |
| Mobile hp left (survivors) | 97.7% of max (6) | 59.4% (3) | 52.3% (1) |
| Fixed pieces lost (metal / energy) | Overwatch, one Sentry: 525 / 5,380; marker 60 / 630 | marker 60 / 630 | none |
| Pursuers lost (metal / energy) | 6 of 7 (695 / 7,200) | 3 (185 / 2,100) | 2 (131 / 1,200) |
| Launches (max over time): ours mobile / our fixed / pursuer mobile | 31 / 30 / 83 | 85 / 0 / 131 | 83 / 0 / 157 |
| Ended | t1350; all six in the circle first at t788, Withdraw met | t589, protected marker lost | t325, both Raids met |

[Withdraw replay](../../runs/ach-1043/comparison-approved/supported-fallback-b-withdraw-full/replay.html), [defend replay](../../runs/ach-1043/comparison-approved/supported-fallback-b-defend-full/replay.html), [counterattack replay](../../runs/ach-1043/comparison-approved/supported-fallback-b-counterattack-full/replay.html). No browser playback was done.

Launches are firing events, not hits or victim attribution. The assembled six end 96 to 226 units from the rally centre because post-Reach handling moves units on; the circle was met at t788. Counting everything side 0 lost, withdraw (585 metal / 6,010 energy, almost all fixed support) is about equal in metal to defend (585 / 6,930) and counterattack (608 / 6,800), but it destroys far more of the pursuit (695 / 7,200 against 185 / 2,100 and 131 / 1,200) and keeps the mobile force intact.

### Acceptance against the criteria declared first

- **A1 supported-fallback: met on casualty counts in both variants; metal and energy measured only for b, where withdraw preserves all mobile units (met); a's metal and energy unmeasured.**
- **A1 outmatched-escape: NOT met in either variant.** The all-fast force reaches the circle (the mission-success clock fires at t430 / t439) but all five units are lost by the end, against 2 to 4 lost when fighting. Mission success is not survival here. The compact data do not show why; a plausible but unmeasured reading is that the pursuit, which is now real, reaches an unsupported dead-end destination. The family is **unsuitable as teaching evidence for withdrawal preserving the force**, retained and not relabeled.
- **A2 damaged-valuable-regroup: met on casualty counts (0 lost against 3 to 4);** metal and energy unmeasured.
- **A3 parity control: NOT met in variant a** (withdraw loses 2, the better counterfight arm 4) and tied in b (defend 2, withdraw 2) on counts; metal, energy and health unmeasured. The parity control still favors withdrawing in a, so it is **unsuitable as a control** for now. The Defend arm's easy-to-kill marker may be hurting the counterfight baseline; that is a hypothesis, not tested.
- **A4 overrun-fast-escape: reported only.** Withdraw loses 2 / 1, defend 2 / 3, counterattack 4 / 4; this is the ACH-1040 release question and carries no teaching label.
- **A5 opposing fire: measured only in the three full captures** (pursuer mobile launches 83, 131, 157; all three arms valid). Unmeasured for the other 27 jobs. Zero rejected orders and zero disagreements hold for all 30 compact jobs.
- **A6** was a pre-run offline check and held.

### Failures and unresolved items

Outmatched-escape A1 and parity A3 fail; four acceptance checks are unmeasured outside the selected case; episode horizons differ between arms; the pursuit in the withdraw capture drops back (nearest pursuer to the target is 250 at t300, then 414 to 630) while the pursuers are destroyed by the force and fixed fire, so it does not show a long chase; the seven-station placement has route-reachability evidence only from the one capture where all six arrived. Nothing was re-run, no arm was added and no family was relabeled. Root should decide whether the ten-case set needs a longer, equal-horizon design or a different Defend marker before any further arm or expansion.
