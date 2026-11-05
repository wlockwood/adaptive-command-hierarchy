# ACH-1150 Frozen pressure-fixture causal diagnosis

Status: DONE. Owner: Codex / opening allocation audit. Parent: [ACH-1150](ACH-1150-pressure-diagnosis.md). Offline diagnosis on October29 after2AM. No native episode, Cargo, capture, source/fixture edit, training, or commit. Existing failed evidence remains unchanged and unsuitable. Qualification remains exhausted at8/8 native calls and3/3 captures.

The fixture did not create construction under actual harassment. The main cause is a mismatch between the fixture's proposed dependency graph and the runner's effective plan: rolling economy removes the expansion used to delay the planned LLT. The first produced raider is committed to home defense before a legal target exists; the second starts a raid too late for that LLT, then is retasked to construction security. It eventually fires on a completed solar, outside every risk-assessed construction window. There is no missed later successful pressure job hiding behind the selected target.

## Evidence and provenance

Primary evidence is `runs/ach-1136/weak-raid-enabled/{scenario.json,manifest.json,result.json,replay.json}` and `runs/ach-1136/weak-pressure-evidence.json`. Source diagnosis uses the **first frozen** `runs/ach-1136/frozen/source.zip`, bound by `runs/ach-1136/build-source.json`, rather than later ACH-1161 source behavior. Archive contents for opening runner/economy/energy/operations/protected_sites were hashed and matched their build-source receipt entries. The frozen executable hash also matches its receipt. No executable was launched.

SHA256 bindings:

| Artifact | SHA256 |
| --- | --- |
| Original1133 acceptance-criteria.md | bc6fafdc4f5a20d797895b0e955c81aa0e4f2a06d2b1c55f8f7f2fb75961f997 |
| Original1133 weak-raid-enabled.json | 09056481a244f05deeb1ea1ec0347456296ce1a18d575bf744c6c132dbf2e98d |
| Original1133 qualification-proposal.json | 071f2da3a86ed188d97e83ba6c51946f880b05a611c10f202e09664c0fbcba58 |
| First build-source.json | 151da93e5d290e5b6f25999ce9264b9a8c2a06b1cc862e77e344ccf094045a79 |
| Frozen ach-opening.exe | c98258020dc235268c7b610501183ab639ea3563a32e59f904398fd09e145d78 |
| Frozen source.zip | bec58a5d5166d04667c33dabb2041aa955e89e433bec848ae6e3dbc6a8562735 |
| Actual result.json | bd8c5aaeea5a99f0e3e15a172e563ab0d854d77167476b1a968059415e6f90c1 |
| Actual replay.json | 467588d9b700981b4041617b7b72471b93c6cb425118000f74313f044bc30eb2 |

The derived-config provenance in `runs/ach-1136/weak-raid-enabled.provenance.json` preserves the original1133 config hash and records derived hash `3e8a3c396691e62543592ffac9ab9158a4db43c2cf62e942cd2159ad472151a5`. The frozen map/catalog/wind inputs are enumerated there and in the actual manifest. Its preparation-time `not_yet_simulated` text is not the run completion receipt; actual result/process receipts establish9000 ticks, zero rejected actions and zero per-side rejected/unresolved jobs.

## The intended late LLT became early planned job10

Original side0 plan index8 is the only planned LLT. It depends on later power index6 and constructor expansion index7. That expansion depends on constructor production index4 and requests the public mex at768,1920. The proposed1133 timing assumed this expansion physically happened first.

Frozen `opening/runner.rs:1703-1721` applies adaptive energy preparation, then `rolling_bootstrap` when adaptive economy is enabled. Frozen `opening/economy.rs:317-340` deliberately removes every scripted mex after the first and substitutes its predecessor aliases. Consequently the LLT loses the expansion-construction delay: after energy rewriting and stripping, it depends on completed constructor job6 and final bootstrap wind job9. The constructor completes1990 and wind1775; the LLT is dispatched1990, placed1991, completed2230, active2231. This is **planned job10**, not an adaptive LLT that stole the planned slot. Compact energy planning relocates it to656,832; original requested1008,960 is not the actual site.

Adaptive energy also replaces the nominal solar scheme with one solar plus five winds (early solar/wind/wind, later three winds), verified in `result.json#/sides/0/energy_opening`. `builder_work=true` appends24 combat products after the declared production queue in frozen runner construction. Thus side0 actually produces war2918, rock3850, pawn4585 and more, despite the1133 design description saying side0 produces no combat. These are explicit configured controller behaviors, but the original fixture analysis did not account for them.

`max_defenses=3` permits later adaptive LLTs. Actual job38 is one: its economic decision at6480 says "offered: protect an economic asset with current disclosed opposing pressure". It is not the delayed planned LLT. The important fixture failure is not simply that an early discretionary turret replaced a late scripted turret.

## Every risk-assessed job

There are five risk **rows**, not five LLTs: two LLTs, two winds, one mex. All are on side0. Exact lifecycle events come from result events; nearest-position bounds below use replay samples every6ticks and referee geometry solely for outcome diagnosis.

| Job / frame | Placed → terminal | Risk decision | Actual pressure during construction |
| --- | --- | --- | --- |
| 10 LLT /4294967318 | 1991→completed2230 | 2205 Continue(Priced), progress.89583, remaining.8333s, anonymous, lease2205 | Only flea4294967311 nearby; nearest sampled distance to builder/site560.69 versus flea range140. No qualifying fire/hit. |
| 35 wind /4294967320 | 2111→canceled2206 | 2205 withdraw survival bound, progress.15833, remaining18.605s, anonymous | Closest flea distance490.43 versus140. No fire/hit. This frame was the first legal raider target, then canceled. |
| 36 mex /4294967323 | 3346→canceled3361 | 3360 withdraw survival bound, progress.02222, remaining22s, uncertain | Pawn4294967317 is now LOS identified, but another anonymous radar flea is also present. Closest pawn distance to constructor/site290.78 versus pawn range180. Its first recorded shots occur3372, after cancellation. |
| 38 LLT /4294967330 | 6548→canceled6631 | 6630 withdraw survival bound, progress.34583, remaining6.6205s, anonymous | Only flea nearby, closest sampled distance465.70 versus140. Flea never fires. |
| 39 wind /4294967331 | 6571→canceled6631 | 6630 withdraw survival bound, progress.10, remaining18s, anonymous | Only flea nearby, closest distance684.39 versus140. No fire/hit. |

Adding the reporter's32-unit margin still leaves gaps388.69/318.43/78.78/293.70/512.39 respectively; ordinary source body margins cannot bridge them. These are actual disclosed unit ranges, not the actor's conservative1270 anonymous-threat bound. The actor cannot legally identify a radar-only flea as harmless short-range equipment. The conservative anonymous decision is therefore not refuted by later referee identification.

At2202 side0 sees flea7311 as anonymous radar at931,1365; actual flea is937,1353. At3360 side0 has LOS pawn7317 at867,1048 and a separate anonymous radar contact7311. At6546/6552 the flea retains a previously seen identity on radar, still outside actual range; by6630 it is anonymous radar again at306,1432 (actual329,1421). Identity on earlier tracked radar is not current LOS and does not authorize inventing its identity once disclosure is lost. Both late aborts are driven by that conservative anonymous warning, not actual late gunfire.

## What the raiders actually did

Full ids below share prefix429496 except where shown otherwise.

1. Flea7311 completes1456 and receives explicit reconnaissance over the public starting prior. It surveys the opponent, produces legal contacts, and fires zero shots throughout9000. It remains a scout; it should not be recast as a failed damage raider.
2. Pawn7314 completes1790 before side1 has a current enemy target. It is allocated to oldest home mex Defend1, source value69 against desired70. It stays home and fires zero shots. A future Raid does not steal units already committed to ordinary defense.
3. At2175 the scout discloses side0's wind frame7320 in LOS, creating Raid3 on that exact current contact. Pawn7317 completes2198, is allocated to Raid3 and starts travelling after the normal reset. This is already too late to reach the planned LLT before2230; at2202 the pawn is still3155,3360. Its raid target wind7320 is canceled2206, so it does not remain an available live construction target.
4. At2971 side1's proposed own center mex job1000037 needs an escort. Construction priority retires Raid3 and returns the pawn through reserve;2973 allocates it to new Hold guard4, priority220, site2048,2048, radius320, deadline8071. The pawn is1638,1818 in sampled2970, still far from side0's LLT. Its reported transfer ETA2.498s is admission geometry, not recorded arrival.
5. Guard4's coordinated Screen planner uses current contacts elsewhere inside the broad authority. At2974 its plan is engaged Charge, target side0 solar7300, anchor861,951;2982 targets wind7308;3330 targets war7319. These anchors are well outside guard4's OccupyUntil circle at2048,2048. The pawn continues toward side0's base instead of occupying its guard site. At3360 it is867,1048, health145. This is distinct from simply following its old Raid target.
6. First sampled pawn shot counter increase is3372 (0→2), then3378 (2→4). The completed solar7300 loses health340→331 at3378,313 at3384,295 at3390, consistent with that harassment window. No constructor or progressing target frame loses health then. The completed LLT fires five shots; pawn7317 is destroyed3383, the sole casualty (54metal+900energy, referee pre-step platoon4). Recorded construction job36 was already canceled3361.
7. Later war8589934616 goes to guard4 at3459, but its economic offer expires undispatched4620 and the guard retires4621. War is reallocated to home defense4623; rock8589934619 goes to factory defense4652. They fire zero shots. Subsequent empty Raids and construction requests do not yield additional target-site fire; the next pawn does not complete until8920. Therefore no harasser is available near job38's6548–6631 window apart from the non-firing scout.

The Screen planner's out-of-sector pursuit is a separate concrete controller concern: frozen `brains/platoon_plan.rs` treats generic Hold as Screen and can choose contacts inside broad `order.region`, while the Hold occupation region is narrower. The actual plan/command trace substantiates the mismatch. A separate bounded follow-up should constrain Hold tactical focus/anchors to its OccupyUntil sector and regress a distant observed contact, without narrowing transit authority or creating a second controller. This audit makes no source edit and does not claim that correcting that issue would produce the desired fixture pressure; it may instead remove the only incidental solar harassment.

## Target selection and verdict

The reporter's declared selector is armcom-built armllt. `_select_target` collects both jobs10 and38 by definition/builder and sorts placement time. `_choose` analyzes every candidate and prefers the first whose pressure-after-start gate is met; it falls back to the first only when none meets it. This is faithful to1133's evidence-defined target selection. It is not merely choosing the earliest LLT while ignoring another qualified project.

For job10, reported `not_created` is correct: owned progress and anonymous Continue occurred, but G2 actual pressure, identified-threat requirement and G4 fire fail. Job38 also cannot rescue the case: no actual envelope/fire in its window, anonymous abort, no completion. A pure exploratory analysis pinned to job38 confirms those failures without modifying or replacing frozen criteria/report. Its reporter additionally cites pre-placement solar fire from3372/3378 near the future site, thousands of ticks earlier. That conservative whole-history gate is not proof of pressure on job38; the explicit window inspection above is the relevant causal finding. Scope/attribution of historical fire is worth clarifying in future reporting, but changing it cannot make either actual LLT pass.

Actual solar damage is not construction-under-fire evidence: solar7300 completed441. Pawn contact on a canceled wind or mex is also not a progressing-project continuation. No reporting fix can turn those events into successful weak-pressure construction.

## Cost/time reporting, even though the fixture failed

| Recorded metric | Side0 | Side1 |
| --- | ---: | ---: |
| Completed / canceled / lost / still progressing jobs | 17 /4 /0 /1 | 16 /0 /1 /1 |
| Canceled abandoned spend metal /energy | 40.8403 /291.4861 | 0 /0 |
| Completed-job spend metal /energy | 2038 /15105 | 1634 /11125 |
| Total spent metal /energy | 2109.7676 /17346.2408 | 1732.0182 /14390.5365 |
| Generated metal /energy | 1521.5335 /35609.0914 | 1687.9335 /35397.9247 |
| Generated-time integrals metal /energy | 203515.6956 /4856305.3250 | 207735.9764 /4810137.2504 |
| Usable-time integrals metal /energy | 203495.6956 /2907428.1706 | 207715.9764 /2726016.6580 |
| Builder seconds productive /travel /unassigned /assigned nonproductive | 127.60 /27.03 /376.73 /2.33 | 112.80 /15.50 /374.87 /.37 |
| Recorded idle-builder seconds | 650.4334 | 639.8334 |
| Combat DPS-seconds /HP-seconds | 76549.2908 /632293.0000 | 75333.3673 /517243.8144 |
| Recorded temporal score total | 15.0290 | 14.0144 |

Both side0 builders remain at3700/3700 and760/760; the completed LLT remains620/620. Referee damage totals45.0577 and370.0348, with one side1 pawn casualty and no builder losses. Builder-utilization `health_repaired=45.0050` accounts for repaired asset damage; it does not imply builder damage. Combat time above is source-power/HP availability integrated over time, not firing duration. These totals support no benefit comparison: the paired control was not run after pressure conditions failed.

## Smallest clean future experiment proposal

Do not retune/reseed/relabel this failed run. A new prospective contract should pin a unique planned LLT after **effective-plan preparation**, not merely inspect the raw JSON plan. Before any new native call, a pure preflight must show the exact surviving LLT dependency graph, producer role and real placement, ordinary initial resources/catalog, and no pre-existing pressure at admission.

For an isolated future fixture, disable discretionary adaptive additions (`max_defenses=0`, `max_expansions=0`, `max_power_topups=0`) and automatic builder-work production (`builder_work=false`), while retaining the risk continuation opt-in. A scripted expansion cannot serve as the delay while rolling_bootstrap strips it. Use a dependency on real source-valid work that survives both transforms, with timing derived prospectively from catalog build work, source speed, streaming resources, public distance and scout survey requirements. The harasser's first produced damage unit must finish after a legal observed target exists or the preflight must explicitly account for home-defense allocation. Keep the flea in reconnaissance and genuine raiders in Combat roles.

This is a proposal, not a runnable qualified case. Dependency repair alone cannot guarantee raid target choice, arrival or a shot during an8-second commander LLT build. If the existing schema cannot produce the required overlap reliably, report that capability gap rather than introduce hidden target positions, inflated sight/stats, fictitious turret cover or arbitrary damage credits. A new finite native budget and independently preregistered acceptance manifest are required before execution. Stop and retain the new failure if G1–G4 are absent; do not run the control or claim economic benefit merely because authority checks pass. No new fixture file or native invocation was created here.
