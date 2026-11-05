# ACH-927: parent Screen dwell versus useful firing stops

The long early C1 stop is **a learned Screen plan being executed successfully**, followed by a policy-induced no-progress dwell after contact loss. It is not Direct waiting for its slower squads, a v3 firing yield, or a ground-arrival failure. The favorable formation232 run has very different long stops: its Pawns are stationary while actually firing. Those useful holds must remain.

No product/frozen source was edited, no native episode/build was run, and rejected913/919 candidates remain isolated. This diagnosis uses the original qualified905 full captures:

```text
runs/ach-905/full/01-raid-ringed-nest-nominal-separated-C1-43
runs/ach-905/full/06-raid-open-road-favorable-two-defenders-nominal-separated-formation232-7
```

`runs/ach-927/trace.py`, `stop-evidence.json`, and `stop-table.txt` contain exact capture hashes, all stationary intervals, shots, contacts, stations, ownership, parent reports and actions. A stationary tick means unchanged recorded own position from the preceding30-Hz frame. The table lists intervals at least the existing15-tick execution cadence; the JSON also retains shorter intervals and hull-turn counts. Native launch counts are positive shot-counter changes, not range-only firing estimates.

## Earliest causal decision and complete execution chain

Both models start with requested **Direct/Approach at0**. At the first ordinary60-tick plan-dwell boundary, both request **Screen at60**. The manifest says `platoon_policy=learned`, with their respective frozen model. Runtime performs model inference and passes the selected action as the planner's `requested` plan. The report phrase **“requested: fixed plan” means an explicit requested plan instead of the planner heuristic; it does not mean these episodes used a fixed Direct/Screen policy**. Policy logits/traces are not enabled in these full captures, so no claim is made about the model's internal reason or a counterfactual logit.

C1's decisive sequence:

| Tick | Observed parent behavior | Execution consequence |
|---|---|---|
|0|Direct/Approach|Support Hold anchors near2240; spearhead Charge toward2400.|
|60|Learned request Screen; stage Engaged|Cover squads Hold at `(1568,828)` / `(1568,708)`; screen squad initially Kite at `(1648,768)`. This first pulls the destination set back from the raid objective.|
|84|Screen/Engaged retained; screen mode becomes Hold|All principal squads now have holding jobs.|
|155|Scout dies; current contacts disappear; Screen stage becomes Screen, target state hidden|No automatic Raid advance is produced. Screen continues to own the same anchors.|
|305|Blitz settles at its allocated cover station|It remains motionless through765, with no launches and no current contact.|
|750|Shellshocker finally reaches within8 of its allocated screen station|Reported squad3 quality rises0.5→1.0; quality is measured against actual allocated stations.|
|756|Learned request changes to Direct; stage Commit immediately|Target remains hidden; this is not a recovered-contact trigger.|
|765|Next unit execution emits new Charge/station goals|Blitz and other settled members resume, subject to native turning/acceleration.|

Source chain, verified byte-identical to frozen905 for the files cited:

1. `platoon_policy::action_mask` forces the current plan only during its ordinary60-tick dwell, then allows all four plans. It does **not** require Screen to have a live useful threat in an unprotected Raid. Staying Screen after120 is not forced by the minimum dwell. Runtime selects the requested learned action every platoon decision.
2. `PlatoonPlanner::Facts::new` sets platoon `reach` to the **maximum own weapon range**. C1 includes Shellshocker range710. `geometry` puts a screen `max(1.2*reach,100)` behind the legally observed factory/search objective:2400−852=1548. The cover formula adds20 forward, giving1568; screen role adds100, giving1648. These exact source formulas explain the recorded anchors; there is no map- or unit-ID branch.
3. Screen's cover roles use Hold. Its Engaged screen role chooses Kite/Charge only from current known range comparisons, otherwise Hold. In stage Screen all roles Hold. `advance` changes Screen↔Engaged based on current in-scope contacts; unlike Direct/Pincer approach stages, **Screen has no240-tick automatic commit**. No arbitrary timeout explains the756 release.
4. Runtime translates Screen into `ExecutionIntent::Hold`, assigns the planner's anchor/mode to each persistent squad, and forces the squad selector to that requested mode. The captured squad requested/accepted/executing modes agree. `FormationExecutor::Hold` returns its anchor/slot even if a contact exists; UnitExecutor proposes that destination with current ownership/epoch.
5. CombatPositioner legally allocates separated stations around those anchors. For Blitz the station stabilizes at `(1503.9889,994.2960)`; native position becomes `(1503.5062,993.8699)`, distance0.64. Near-station proposals become CancelOrders through the existing8/20 arrival latch. The last necessary native action can remain the original tick90 Move because the unit has already stopped at its goal. Ownership/mission remain active; this is not an authority rejection or engine inability to proceed.
6. Faster members settle while slower members continue toward their own distinct stations. That makes parked units obstacles for the existing nominal route forecasts; Shellshocker passes the parked Blitz, and Rocketeer later passes a parked Pawn. The nominal turn mismatch diagnosed909 is real, but **routing did not choose the strategic parked destination or the600-tick no-contact Screen dwell**.

Runtime recomputes squad quality from members within8 of the actual allocated station and feeds mean quality to the learned policy (`features[30]`). At720/735 squad qualities are1.0/0.5/0.5/0.0; at750 they are1.0/0.5/1.0/0.0. Direct is selected at756. This is a recorded correlation and an available source input, not proof that quality alone caused the model choice. A timer, contact recovery or force-complete hard gate must not be invented to explain it.

## Exact legal contact and target state

| Tick | Actor's legal contact picture | Parent target state / interpretation |
|---|---|---|
|60|Current LOS identified Pawn7305 at `(2218.45,820.67)`, range180,error0; current LOS factory7306 at `(2400,768)`, range0,error0.|`live`. There is a real known armed threat; Screen may be a legitimate conservative staging choice. No own unit is yet exchanging weapon range: closest scout-to-Pawn462.47, scout-to-factory290.18.|
|155|Centurion7303, Blitz7304 and Pawn7305 become `remembered` with age0; factory is `ghost`, health unknown, error0. **Zero current contacts.**|`hidden`. Zero age/error does not make remembered/ghost contacts current. Scout loss removes their current observation.|
|305|Same remembered combat positions; age5s and growing combat errors225/505/435; factory ghost retains its legally observed position.|`hidden`. No current firing or Screen threat target.|
|755|Remembered combat age≈20s/errors900/2020/1740; factory remains ghost.|`hidden`, still Screen.|
|756|Same contact kinds, age advanced1tick; no new sighting.|`hidden`, now Direct. Search resumes because the requested plan changes.|

`Facts::in_scope` and formation targeting use **current contacts only**. A previously observed stationary factory can legally supply `ordered_search=(2400,768)` when hidden, but is not a live firing target or destruction evidence. Screen therefore retains a geometrically meaningful search-relative location while having no current threat to screen against. Direct's existing source fallback can advance toward that same legal search point without fabricating a live target. The Raid objective is still unmet and its active order persists.

At60, the favorable run also has a current identified armed contact but no own unit yet exchanging range. A guard requiring immediate weapon-range exchange would change both original approach states and could erase legitimate screening. By120 its scout is within129.07 of a current armed enemy; the learned policy requests Direct, and shared combat engagement becomes active. When that scout dies/contact disappears143, Direct transitions to Commit and **keeps advancing the hidden objective search**. Its post-loss behavior is the useful contrast with C1's retained Screen.

## Stationary durations and actual usefulness

Major C1 no-contact intervals:

| Unit | Exact stationary interval | Duration | Native launches | Meaning |
|---|---|---:|---:|---|
|Blitz297|305–765|461 ticks /15.37s|0|Settled Screen cover station; zero current contacts throughout.|
|Pawn300|407–777|371 /12.37s|0|Same Screen dwell, then bounded turn-only startup after new plan.|
|Pawn296|452–770|319 /10.63s|0|Same; later moving Rocketeer converges through its area.|
|Centurion299|646–765|120 /4.00s|0|Settled Screen station, no contacts. Earlier571–586 is a16-tick turn/arrival interval.|

These are actual no-fire waits, not useful shooting yields. At305 the Blitz is already within0.64 of its station while Rocketeer is533.14 away and Shellshocker468.45 away from theirs. At750 the settled distances are Pawn2966.80, Blitz0.64, Centurion5.10, Pawn3006.51, Shellshocker7.86; Rocketeer is still44.88 away. Distinct station goals cause force convergence; heterogeneous movement/ranges determine arrival order. After Direct's new goals765, distances jump to roughly794–1022 units, so the few remaining stationary ticks are consistent with turning/acceleration rather than retained strategic waiting.

Useful stops that should be preserved:

| Qualified run / unit | Exact interval | Actual native launches |
|---|---|---:|
|formation232 favorable / Pawn296|811–887,77ticks|21|
|formation232 favorable / Pawn297|826–898,73ticks|22|
|formation232 favorable / Pawn297|902–975,74ticks|22|
|C1 ringed / Shellshocker301|948–1008,61ticks|1|
|C1 ringed / Shellshocker301|1040–1513,474ticks|4|

The favorable902–975 interval includes actual v3 `travel_holds=[4294967297]`/CancelOrders at900,915,930. The Pawn keeps firing while the other actual path passes. This is a useful single-unit firing yield, not the earlier whole-force Screen wait. Both favorable Pawns have current legal in-range contacts during nearly all these intervals; native counters, rather than range alone, establish fire.

Quiet in-range stops are not automatically failures: C1 Rocketeer1113–1155 and1261–1278 contain no launches, but lie between native launches1075→1190 and1190→1305. Its catalog reload is3.8s/114ticks. Favorable Rocketeer976–1015 last launched919, with less than a reload period before the episode ends. These intervals are consistent with reload/arrival and do not establish a targeting bug. C1's long-range Shellshocker delivers all five of its episode launches while stationary. Removing stationary behavior broadly would discard real fire.

## Smallest actionable next mechanism, before another route patch

The demonstrated review problem is **unprotected Raid Screen remaining available after all current contacts are lost**, with no current firing/screening job and an unmet ordered objective that has a legal search waypoint. Screen's valid60 staging and the later v3/Pawn/long-range firing holds are different behavior and should remain.

A bounded next availability/fallback experiment can target the strongest negative proof first: active nonterminal unprotected Raid, retained objective/search information, **no current contacts at all**, and no lifecycle or protected-asset reason to hold. In that state a requested Screen should not indefinitely retain an empty screen job; use the existing Raid search/approach fallback or an explicitly logged shared action-mask rule. Preserve Screen when a live armed threat exists (as at60), when current uncertain contacts could represent a threat, when an actual current target/useful firing position remains, or for Hold/Delay/Defend/protected-asset/lifecycle jobs. Unknown contacts are not evidence of an unarmed safe scene. This is a fresh legal-state condition, not blanket NoScreen, a fitted duration or permission to chase remembered mobile enemies.

If implemented as action availability, the same mask must govern greedy/sample/teacher/trace/PPO and preserve lifecycle/minimum-dwell semantics. If implemented as planner fallback, it must disclose requested versus executed behavior rather than silently changing the policy's action meaning. Root should choose that contract before implementation. The minimal discriminating fixtures are C160 versus155/305/755, favorable60 versus143, current unknown contacts, actual current firing holds, and protected/lifecycle controls. Native validation must still check objective/casualties and all pair clearances; fixing policy dwell can alter contact timing and cannot be promoted from a prettier trajectory alone.

All cited current source files (`runtime.rs`, `platoon_policy.rs`, `brains/platoon_plan.rs`, `formations.rs`, `combat_positioning.rs`, `brains/unit.rs`) were hash-checked against frozen905 and match. The source/runner receipt is `runs/ach-905/source-receipt.json`, runner SHA256 `2e29bdd3c2ff8b0c5500673017ab90d90f14693838d789c2373f3008d6152691`. No new action mask, source change or speculative fixed waiting timer was introduced by this diagnosis.
