# ACH-997 matched full replay review

Four fresh full native captures finished successfully with the frozen ACH-995 runner. All four full summaries and final referee hashes exactly match their ACH-993 compact qualification cells. Actual embedded model schema and every parameter match the declared actor after f32 conversion. No native reruns, source changes, assessment/transfer reads, or promotion occurred.

| Case | Initializer | Safe incumbent |
|---|---:|---:|
| Ringed nest seed31: first objective success | 1229 | 1096 |
| Ringed: own losses | 2 | 1 |
| Moderate crossfire seed7: first objective success | 1276 | 1276 |
| Moderate: own losses | 1 | 1 |

Termination follows first success: ringed1231/1099, moderate1279. All 1232+1100+1280+1280=4892 recorded world frames were inspected quantitatively, stride1. Moderate has exact equality of **every referee world frame**, summary and final hash. Its decisions differ, including screen timing654 versus660; the entire artifacts are not identical.

## Visual and temporal evidence

Installed headless Chrome loaded each actual replay.html, set ACHInspector to referee view, played from0 through final tick using the actual Play control at8x, then sought seven meaningful stages per capture. All four playback sequences reached their exact final tick; no browser exceptions/log errors were recorded. `runs/ach-997/browser-receipt.json` records temporal progression and28 actual screenshots. I inspected the filmstrip plus full-size baseline/learned ringed944, learned543/1096, and learned moderate942 screenshots. `runs/ach-997/screenshots/filmstrip.png` compares all four captures; individual originals preserve readable UI.

Ringed gain is behaviorally understandable: safe commits708 versus726, returns to engaged894 versus930, and main sustained factory damage begins942 versus971. Flash first fire moves1002 to933 and artillery973 to924. The learned flash avoids the baseline allocation exclusion930..1065; a different short-range unit is excluded later. This is an observed composition/timing tradeoff, not isolated causal proof about one learned decision.

## Participation concern remains

Ringed own-unit maximum native shots and first-fire ticks (ID suffix disambiguates duplicates):

| Unit | Initializer shots / first tick | Safe shots / first tick |
|---|---:|---:|
| armpw7296 |51 /995|27 /1012|
| armflash7297 |57 /1002|51 /933|
| armrock7298 |3 /898|2 /889|
| armwar7299 |22 /971|16 /944|
| armpw7300 |28 /982|0 /none|
| armart7301 |2 /973|2 /924|
| armflea7307 |2 /102|2 /102|

The safe zero-shot armpw7300 has full ID4294967300. It survives at full370 health, while the initializer version dies after last-alive1074. Across its entire1100-frame safe lifetime it never has any live referee enemy within its180 range: nearest338.807. Legal current LOS contacts also never enter its range. Thus no recorded legal in-range firing opportunity is ignored; arc/obstruction cannot explain this particular zero. However, **this does not clear participation**: the allocator reports that exact unit in `blocked_units` at every execution decision960..1095, omits a station, and issues an actual native cancel at960 (sequence195, slot4/generation1). It then stops at(2086.822,911.112) outside range while teammates finish. The frozen source at `crates/ach-core/src/combat_positioning.rs:828` cancels an unallocated unit. This is a remaining placement/allocation limitation, not demonstrated useful support. Earlier its screen station is(1568,708), CancelOrders450, stationary451..730. Squad3 pairs this armpw with artillery under support/hold assignment; its combat intents have target=null,pursuit=false. The complete issued/native traces and LOS/range opportunity intervals are in participation-diagnosis.json.

Moderate participants have identical maximum shots in both arms: flash7296=133, pw7297=124, rock7298=4, pw7299=51, artillery7300=4, war7301=2, flea7306=6. War first fires1257, late but not zero; pw7299 remains stationary796..1119 and allocator-blocked885..1095 in both arms. Every own artillery fires in all four captures, so there is no artillery zero-shot issue in this sample.

## Stalling and close passes

There is no frame with the entire surviving team simultaneously stationary, not firing and not damaging the target. That narrow metric does not clear local inactivity. Ringed longest no-new-own-shot interval remains129..897 baseline versus129..888 safe (25.63 versus25.33 seconds); longest unchanged factory-health interval105..970 versus105..941 (28.87 versus27.90 seconds). These include screen/approach travel and settling, not uninterrupted whole-team paralysis. Moderate longest no-new-shot interval277..667 is unchanged. Per-unit stationary spans are preserved in the diagnosis file.

Ringed minimum live own combat center distance worsens59.145 to45.106 at safe tick543 (war7299/pw7300). Pair-frames below48 increase0 to13; below24 remain0. Pair-frames below96 decrease484 to431. Moderate minimum93.746 and8 pair-frames below96 are unchanged. These are geometry metrics only; they neither establish nor exclude physical collision. Screens show the compact screen formation and later spread, with a remaining close pass.

The outcome gain is reproduced, but a clean claim of no participation/clumping limitation is unsupported. These familiar optimization cases do not establish generalization or day readiness. Root owns that decision.

Receipts: `runs/ach-997/native-capture-receipts.json`, `verification.json`, `analysis.json`, `participation-diagnosis.json`, `browser-receipt.json`. Generated scripts are restricted to this run directory. All four ordinary full captures retain replay.html/replay.json/referee.json/summary.json/manifest.json and decision/action traces.
