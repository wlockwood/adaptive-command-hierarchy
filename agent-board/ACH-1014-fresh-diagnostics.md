# ACH 1014 fresh diagnostics

## Predeclared comparison before execution

Execute only the four frozen `examples/bar-diverse-platoons/diagnostic` scenarios at seeds 101 and 103, with both the immutable old initializer and seed 67 generation 64 policy. These 16 compact runs measure transfer to exposed fresh probes; they do not select or tune a model. Preserve every outcome, including failures. No training, regression or untouched evaluation episode is authorized by this diagnostic task.

Report referee physical goal success, actor completion/status/reason, casualties, surviving units, objective success tick and final tick for each paired cell. Compare physical goals and actor completion first, casualties next, timing only among successful paired goals; retain raw timing for failures without treating truncation as fast completion. Do not invent casualty caps, remove cases, or adjust scenarios/configuration after observing results.

Use qualified frozen ACH 1009 runner, compact metrics, at most four owned subprocess workers, immutable SHA-verified models, schema and f32 transport checks, actual compiled source identity and frozen catalog/map hashes. No runtime/reward/scenario edits or new builds. An optional single full best-policy south-flank diagnostic may inspect actual LOS timing; no other full capture is permitted.

Results were appended after all 16 predeclared diagnostic calls finished. The comparison above was written first.


## Fresh diagnostic results

The old initializer succeeds physically and completes as actor on all 8 cells, with 7 losses. The seed 67 generation 64 policy succeeds and completes on 7/8, with 10 losses. Its new failure is westbound seed 101: 4 losses versus 1, 1 survivor versus 4, no objective-success tick, actor `failed/evidence_unavailable`, and only 0.914510 target damage fraction at final tick 1800. This is a physical goal failure, not merely a completion disagreement. It must not be discarded or converted into a faster-time sample.

| Diagnostic / seed | Initializer goal / actor | Best goal / actor | Losses old→best | Survivors old→best | Objective tick old→best | Final tick old→best |
|---|---|---|---:|---:|---:|---:|
| raid-rocket-pair-probe / 101 | True / True | True / True | 1→1 | 4→4 | 896→896 | 901→901 |
| raid-rocket-pair-probe / 103 | True / True | True / True | 2→2 | 3→3 | 1127→1127 | 1129→1129 |
| raid-south-flank-probe / 101 | True / True | True / True | 1→1 | 4→4 | 1020→1020 | 1021→1021 |
| raid-south-flank-probe / 103 | True / True | True / True | 1→1 | 4→4 | 1024→1024 | 1027→1027 |
| raid-westbound-probe / 101 | True / True | False / False | 1→4 | 4→1 | 1049→None | 1051→1800 |
| raid-westbound-probe / 103 | True / True | True / True | 1→1 | 4→4 | 859→859 | 865→865 |
| withdraw-northeast-probe / 101 | True / True | True / True | 0→0 | 6→6 | 800→800 | 1350→1350 |
| withdraw-northeast-probe / 103 | True / True | True / True | 0→0 | 6→6 | 800→800 | 1350→1350 |

Every successful actor reports `completed/objective_met`. All seven remaining paired cells match final native-state hashes exactly, as well as physical/actor outcomes, casualty counts and timings. There is no measured positive timing transfer in these diagnostics. This is evidence that the familiar Moderate improvements do not reliably generalize to the westbound case, not evidence that either model is universally competent. No loss cap has been created.

All 16 owned children exited 0, each with zero rejected actions; none was truncated. Successful process execution is distinct from mission success. Actual models matched declared schema and every f32 parameter. Runner SHA256 `b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889`; frozen archive SHA256 `e5ba44b2d1b348bec300f5338164dcd284b5f7d5a94238924fca533e5dfb0f8c`; compiled ACH `5e0963755bd47693`, native `c66ab00f98ca2d39`. Both model SHAs match ACH 1012's immutable initializer/candidate. All diagnostic inputs, catalog/map and model bytes remain unchanged; actual Supported / Nominal / Assigned / Separated configuration checks pass. Actual shared fire remains Off. This task ran no optimization/training/evaluation compact cells.

## Actual initially hidden flank timing

The single optional best-policy diagnostic south-flank seed 101 full replay exactly matches its compact configuration/build/summary/final hash. At tick 0 the only own disclosed contact is the legally scouted factory. Flank pawn7300 starts at(1460,1293.800), 935.624 units from the nearest own unit, and is absent from own contacts. First actual LOS is tick146 (4.87 s), then remembered281–472, reacquired473. It first fires560, first takes damage585 and is removed666. Therefore this is an initially hidden approach with later contact and a visibility gap; it is not a sudden spawn or an unseen close-range ambush. No tactical benefit of surprise has been isolated.

Quantitative inspection covers all1022 stride1 frames. Installed Chrome played actual replay0→1021 in referee view at8x with no browser errors; six screenshots were captured, and the tick146 image was inspected. Both diagnostic policies have the same compact final hash for this case, but only the best policy has this new full capture.

## Root-requested westbound rocket-screen evidence investigation

After the diagnostic capture had already completed, root separately authorized one full regression `raid-westbound-rocket-screen` seed31 with the immutable best policy. This section is separate from the fresh diagnostic comparison; no other regression episode was executed by this task. The full replay exactly matches the existing ACH 1015 compact configuration/build/summary/final hash. Owned exit0; zero rejected actions. Physical goal succeeds at1314, while actor remains active and fails `evidence_unavailable` at1800, completion disagreement1, losses3, survivors2.

Factory7302 has309.916 health at1313 and is absent1314. The only friendly survivors are rockets7298/7299, both sight380 and weapon range475. The factory is last in actual LOS1290, becomes a ghost1291, remains ghost through1317, then disappears from contacts1318. At last LOS, rocket7299 is379.749 from the asset; at1291 it is380.341. Immediately before death, own distances are381.854 and385.785; at1314 they are381.725 and385.785. Thus neither own survivor can witness the death. At1318 rocket7298 comes back within379.912 of the old location, four ticks too late. Reaching an empty location is not a legal destruction notification.

Own pawn7296 dies681, pawn7297 dies1030, scout7303 dies165. Surviving rockets have only3/4 launches at the factory kill. Recent launches are rocket7298 at1181 and rocket7299 at1254; no own unit launches at1314. The existing replay does not serialize native projectile source/impact pairs, so it cannot conclusively identify which projectile killed the factory. Attribution to7299's later rocket is plausible but unproved; this report does not invent the victim of any launch.

Actor side0 receives witnessed destruction feedback for enemy flash7301 at673 and enemy pawn7300 at1415, but none for factory7302. Frozen native source `minibar/src/world.rs:533–599` captures destruction only when sensor detection at the death step is LOS; `ach/crates/ach-minibar/src/evidence.rs:39–63` drains and translates those qualifying events; `ach/crates/ach-core/src/brains/platoon.rs:101–149` correctly does not infer death from missing contacts and reports unavailable evidence at the deadline without a target event. Source snippets were read directly from the qualified source archive and saved in `frozen-source-evidence.json`.

The record is consistent with a tactical witness failure: the long-range shooters kill outside their sight after the scout/close units die and briefly leave LOS before impact. It does not demonstrate a fact-transport bug. Maintaining LOS through destruction is an actionable tactical hypothesis, but no counterfactual/runtime fix was executed, so avoid claiming an alternate plan is proven to succeed. Chrome played actual replay0→1800, six screenshots captured, no browser errors; the1314 image was inspected. Legal evidence rules remain unchanged.

## Artifacts and limits

`runs/ach-1014/predeclaration.json`, `diagnose.py`, `results.json`, `verification.json`, all16 owned invocation receipts and compact metrics preserve every diagnostic outcome. `south-flank-best101-full/`, `south-flank-full-invocation.json`, `full-verification.json`, `south-flank-los.json`, `browser-receipt.json` preserve the one diagnostic full capture. `westbound-rocket-best31-full/`, `westbound-rocket-full-invocation.json`, `westbound-full-verification.json`, `westbound-evidence-analysis.json`, `frozen-source-evidence.json`, `westbound-browser-receipt.json` preserve the separately authorized regression investigation. Original screenshots from both replays remain; the latest filmstrip is the regression replay.

No source, native sibling, frozen input, runtime, reward, model, board index or Git commit was changed. No untouched evaluation outcome was generated. These are exposed diagnostics and one directed regression investigation, not untouched evaluation and not a model-selection instruction. Preserve the failing seed and the completion disagreement in the competence report before training.
