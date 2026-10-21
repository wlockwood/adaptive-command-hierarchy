# ACH-963: first shared-focus native interaction

Complete; four authorized captures finished with observed exit zero, and ownership is returned. **The first real interaction fails the C1 safety/time gates: one extra loss and 130 ticks later objective success.** Formation232 improves by 12 ticks with unchanged losses on its one case; that does not qualify the mode generally. No broader evaluation, training or promotion was performed.

| Case | Mode | Goal / actor agreement | First objective success | Episode ticks | Side 0 losses | Native target-preference actions |
|---|---|---|---:|---:|---:|---:|
| C1 ringed43 | Off | Pass | 1508 | 1513 | 3 | 0 |
| C1 ringed43 | CurrentCombatFocus | Pass | 1638 | 1639 | 4 | 23 (19 set, 4 clear) |
| Formation232 favorable7 | Off | Pass | 1014 | 1015 | 1 | 0 |
| Formation232 favorable7 | CurrentCombatFocus | Pass | 1002 | 1003 | 1 | 12 set |

Every capture has zero rejects and zero completion disagreements. Both On goals meet the original scenario deadline, but C1 fails the stricter predeclared matched-control clock/casualty budgets (1508 and 3). Both Off controls pass **all mandatory comparisons against both ACH-905 and ACH-957**: every native hash (2528 total), complete summary, first-objective clock, raw action bytes, and primary `(tick, side, proposed, suppressed, issued)` decisions. Off emitted neither target-preference actions nor `shared_fire_selection` events.

The policy did reach native execution: C1's first request/action is tick 1035, and native hashes first diverge from Off at 1036. Formation232's first request/action is tick 570, followed by first native divergence at 571. Supplemental extraction preserves all **110 C1 and 67 formation `shared_fire_selection` events**, including full details and eligibility reasons. C1's 77 requested unit-decisions became 19 sets and 4 clears across five units; 44 unit-decisions report `front_limited`. The artillery receives no native preference actions. Formation has 62 requested unit-decisions and 12 native sets across four main units. These are event/action counts, not shot counts.

Actual launch counts below come exclusively from replay `shots_fired` increments. All original friendlies, including each scout, launched in every capture. Counts cover each complete episode and therefore have different observation lengths; they do not establish firing efficiency or identify the native target hit by each unit.

| Case / unit suffix / definition | Off launches | On launches | Off death tick | On death tick |
|---|---:|---:|---:|---:|
| C1 / 7296 / armpw | 50 | 50 | 1344 | 1344 |
| C1 / 7297 / armflash | 63 | 76 | Survives | 1573 |
| C1 / 7298 / armrock | 5 | 6 | Survives | Survives |
| C1 / 7299 / armwar | 17 | 29 | Survives | Survives |
| C1 / 7300 / armpw | 65 | 66 | 1413 | 1413 |
| C1 / 7301 / armart | 5 | 6 | Survives | Survives |
| C1 / 7307 / armflea | 3 | 3 | 155 | 155 |
| Formation / 7296 / armpw | 113 | 106 | Survives | Survives |
| Formation / 7297 / armpw | 128 | 127 | Survives | Survives |
| Formation / 7298 / armflash | 46 | 55 | Survives | Survives |
| Formation / 7299 / armrock | 1 | 1 | Survives | Survives |
| Formation / 7303 / armflea | 3 | 3 | 143 | 143 |

The additional C1 loss is Blitz `4294967297` at tick 1573; its Off counterpart survives through Off completion. The measurements show a regression in the paired policy interaction, without attributing that death to any particular preference or launch. Replay does not expose the chosen native shot target.

Root-ready runner SHA-256 is `4c69920666e96b08e3412c7f6c62273d92a530f8a1f09f50f89621feb6164d3f`; source archive is `f3e9e520ac20cd90ca56d564869c168831f1085b8d9f44fec91cad75b26da620`. Binding verified all **223 archive members and actual source files (149 ACH, 74 native)** against the root receipt. This uses the actual installed native manifest/CRLF bytes, with no claim of identical old build/source identity. Reviewed pilot and input-manifest hashes remained unchanged. Execution manifest SHA-256 is `7a7f9be9fbb83e7325e034275f8b50ad837fe1cc897b23e7d5bca750e4489aec`. Post-run and final-audit closure verified all bound inputs, old reference outputs, source files, archive and runner unchanged. Full evidence totals 146,339,810 bytes; completion free space is 1,781,780,480 bytes, above the 1 GiB gate. At most two workers ran concurrently.

Final evidence: `runs/ach-963/results.json`, `selection-and-launch-evidence.json`, `final-audit.json`, `completion-receipt.json`, all four full captures and per-job invocation receipts. Supplemental analysis was added after execution; the reviewed pilot was never changed. Final-audit SHA and report closure are delivered separately to root. Only task-local evidence/scripts and this report were written.

The paragraphs below preserve the original preparation declaration as history; they are not the current execution status.

Declared cohort: exactly four full captures, two unchanged retained cases with Off/On pairs. Models, side 1, stats, goals, nominal travel prediction, Assigned formation, v3 separated transit and All raid mask remain as in the original cases. Off scenarios are copied byte exactly from ACH-882's retained resources and verified against ACH-905's original preparation receipt. Model/catalog/map bytes match that same receipt. Existing ACH-905 and ACH-957 reference output bytes are bound by hashes before new outcomes.

| Case/model | Seed | Off first-success budget | Side 0 casualty budget | On-only parsed change |
|---|---:|---:|---:|---|
| Ringed nest / production C1 | 43 | 1508 | 3 | `bots[0].shared_fire_target = "current_combat_focus"` |
| Favorable road / formation232 | 7 | 1014 | 1 | Same field |

The complete parsed On scenario is compared against the complete parsed Off scenario after removing that one added field; both proofs pass. No other scenario or flag is adapted. The copied model bytes are unchanged. `runs/ach-963/input-manifest.json` declares every job, original/frozen input and reference hash, gates, and a 200,000,000-byte full-output forecast before outcomes. Its SHA-256 is `69e3eafe32153cc16f1b4d8b8ac6e4b960daf6f8654edc522c43b2f9e5a1a2cb`; prepared pilot SHA-256 is `cc35ba6f8fba92612af3ae38881bd6a6eb2960d21173d0f5c40ea97b38fe488d`. These are preparation identities, not a claim that the final binding is ready.

Execution is guarded by a separate root-ready identity receipt and immutable execution manifest. The harness will check each actual source file and every archive member against the supplied source receipt, record the actual ACH/native populations and hashes, freeze the actual runner/source archive/receipts, and verify the supplied runner hash. It assumes neither exact old source membership nor raw-byte equality to the isolated ACH-949 native snapshot: manifests, line endings and build fingerprints may legitimately differ. Source closure will be checked again after execution. At most two workers and a 1 GiB free-space floor apply before each launch. Preparation saw 1,387,257,856 bytes free; space must be checked again after root binding.

Off gates require exact every-tick native hashes, complete summaries, first objective clocks, action-file bytes, and primary decisions `(tick, side, proposed, suppressed, issued)` against **both ACH-905 and ACH-957**, plus zero `SetFireTarget`. On results will retain each goal, actor/referee agreement, casualty count, first objective clock and whole-episode duration against its matched Off. Native fire-target actions and relevant decision events will be extracted separately from per-unit `shots_fired` increments, first damage and deaths. Accepted target preferences are not launches; replay does not expose the native target chosen for each shot, so target attribution will not be inferred.

Validation completed: preparation exited zero, both full parsed input-difference proofs passed, all original input/reference hashes were checked, and Python syntax compilation passed. Only task-local scripts, copied inputs and this report were written. No production source, model, old evidence, native execution, training or promotion was touched. Results and any policy-quality conclusion remain pending.
