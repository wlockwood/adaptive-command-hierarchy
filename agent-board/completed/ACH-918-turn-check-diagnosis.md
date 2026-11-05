# ACH-918: why the first stationary-peer turn-check case failed

The principal measured failure is **loss of the physical check at the next decision**, not an inaccurate local turn/braking forecast. Tick375's checked braking goal is replaced at390 by a longer nominal goal. The checker refuses to reconsider that goal because its instantaneous nominal chord is already unsafe. Its physical path is unsafe too, while the same observed stationary teammate remains present. Removing that misleading first conjunct is the smallest source-backed next experiment; preserve the existing all-peer score/progress/authority constraints and native mission gate.

No source was edited and no native episode/build was run for ACH-918. ACH-913 stays frozen. Read-only inputs are `runs/ach-915/full/nominal`, `full/turn_checked`, `analysis.json` and `first-case-detail.json`. Extracted evidence, full hashes and approximate source-model calculations are in `runs/ach-918/trace.json`, `390-candidate-estimates.json`, and `close-pass-390-fixture.json`.

## Measured native result and correct pair scope

The rerun nominal control is exact against frozen905. First native state divergence is376, immediately after changed Shellshocker Move375. TurnChecked retained Raid success and improved the factory death clock1508→1505, but own losses grew3→4. Summary completion was1513→1507.

- Named Blitz297/Shellshocker301 minimum42.9902 at468 becomes **64.3958 at445**, still below75. Its ≤75 exposure drops99→48 frames.
- **Global pre930 minimum is58.2295 at706**, Pawn296/Rocketeer298; its baseline was55.8064 at715. This is lower than the named64.40, and must remain in the gate. Its ≤75 exposure drops103→22 frames. Rocketeer298/Pawn300 exposure drops45→14. Total pair exposure247→84 frames; the case still fails clearance and casualty gates.
- First focus/phase divergence855: TurnChecked enters surround on factory7306, while Nominal stays formation until930. Direct's Approach→Commit occurs696 instead of756. These are downstream state-dependent decisions from unchanged parent code, not newly configured cadence or parent policy.

## Actual goal replacement and forecast agreement

Blitz7297 remains settled at `(1503.5062,993.8699)` with zero observed velocity and an outgoing stop. Its native original Move can remain logged because it is already settled; the current positioner proposal's stop and observed pose are the relevant reservation. Both stations stay fixed and226.43 apart through this pass.

| TurnChecked decision | Actual emitted Shellshocker goal | Speed at decision | Physical minimum against parked Blitz if this goal were retained | Actual gap now |
|---|---|---:|---:|---:|
|375|`(1414.7920,1048.4435)`|54.00|90.02|136.96|
|390|`(1532.2867,1189.5448)`|45.04|74.94|113.65|
|405|`(1566.9779,1193.9058)`|54.00|68.60|91.01|
|420|`(1600.6412,1201.2574)`|54.00|65.57|75.98|
|435|`(1634.9945,1205.4315)`|54.00|64.39|66.58|
|450|`(1669.8632,1206.1721)`|54.00|65.11|65.11|

The projected375 goal really brakes the unit54→45.04 before390. The390 replacement removes that short-goal braking bound, reaccelerating it to54 by405. The hull continues its bounded turn toward the parked Blitz; the resulting native closest approach is445. Long nominal detours continue through480 before turning back toward the station.

For each emitted command, the approximate Python port of the frozen collision-free ground forecast was compared against every recorded pose over the **next15 ticks**, before the following replan could change the command. Maximum position error is <0.001 unit across these375–510 intervals, including the initial braking and subsequent acceleration. This supports the local physical mechanism on these unobstructed trajectories; it does not establish complete native parity or correctness under collisions/terrain.

The station distance decreases342.44 at375→319.92 at390→304.88 at405→293.20 at435→259.67 at510. Thus this local failure is **not terminal-station overshoot or a native arrival bug**. The problematic change is replacement of a physically evaluated short avoidance goal by unchecked long nominal goals, while the unit is still far from its terminal station. Endpoint progress alone does not establish safe intervening motion.

## Exact390 activation rejection

Frozen913 `travel_separation::check_stationary_turns` requires both:

```text
nominal proposed chord closest approach >= desired clearance - 0.001
physical actual outgoing path closest approach < desired clearance - 0.001
```

At actual390, all own motion/command facts are present, the Blitz remains stationary with an outgoing stop, and cadence15 fits the existing1.25-second horizon. Desired clearance is96. The current nominal emitted chord predicts **83.14**, while its physical turn predicts **74.94**. The first conjunct is false. This alone prevents the candidate search, allowing the unsafe nominal goal to replace the previous checked goal. At405 the current gap is already91.01; from then on the t=0 term itself can keep every nominal closest-approach estimate below96. A timer or side-change hysteresis would obscure this source predicate failure.

All-peer counterfactual at the **recorded390 legal state**, with the same ten angles, original stations, length/projection bounds and actual outgoing reservations:

- Existing baseline all-peer minimum74.9373; normalized score0.78060.
- Existing+75° projected candidate `(1436.8569,1042.6173)` gives minimum83.3122; score0.86784 and lower future deficit exposure0.10279→0.03227. It preserves each peer's existing deficit and makes strict station progress. It is blocked by activation, not by the later all-peer guard.
- The tempting−75° candidate clears the Blitz to95.11 but introduces another peer's deficit and is rejected. Two-unit clearance alone is insufficient.

These are offline source-model estimates, not a new native trajectory. The candidate remains below96 and says nothing by itself about a successful multi-decision pass. ACH-919 should reproduce this exact390 rejection in the actual positioner, then remove only the nominal-clearance activation requirement. Current physical conflict with the stationary outgoing stop, complete legal motion/commands, already proposed no-focus nominal detour, supported cadence, all-peer nonworsening, existing Score improvement, strict station progress and all legal guards must remain. No new angles, thresholds, horizon, persistence timer, masks or parent-plan changes are needed to test that hypothesis.

Follow-up: ACH-919's actual Rust positioner regression reproduces the old390 rejection and chooses the same point after the single predicate removal. Its physical clearance improves74.93734→84.178345; this source result supersedes the approximate83.31 estimate above. No new native result is implied. The owned390 fixture provenance records actual913 source and915 runner, SHA256 `31b396d8b82ee059f30c6bc90809eb85d1be4e27954c752d9ab656f9c40ed8e7`.

## Extra casualty and combat consequence

TurnChecked loses scout7307 at155, Pawn300 at1204, Pawn296 at1263, and **the additional Blitz297 at1483**. Nominal loses scout155 and the same Pawns at1413/1344, while Blitz survives with370.79 health at its terminal frame.

There is no recorded main-body health loss during the early close pass. The extra death is later combat exposure, so the evidence does not support “the64-unit pass caused splash death.” TurnChecked's Blitz first fires1226 versus1147, while Shellshocker first fires899 versus974 and Rocketeer1046 versus960; own Centurion first fires1063 versus1169. Launch totals shift: Pawns50/65→25/17, Blitz63→76, Rocketeer5→4, Centurion17→37, Shellshocker5→5. The local motion change has altered approach order, contact timing and engagement geometry.

At1482 the candidate Blitz has5.48 health at `(2446.73,720.67)`, within about122 units of the hostile Centurion at `(2363.41,631.30)`. Its health has been falling in sustained beam-like sequences (17–18 damage per tick late), and the hostile Centurion uses a55-damage BeamLaser with0.12-second damage duration,325 range and5.5 splash radius in the frozen catalog. This is consistent with direct Centurion beam exposure. Captures contain unit counters/health, not per-impact attacker/target provenance, so the precise killing impact cannot be assigned conclusively from these artifacts. The tiny5.5 radius and absent early damage do not substantiate a group-AoE explanation for this death.

The next predicate repair is justified as a bounded causal experiment, **not a casualty fix already proved**. The first native case must still reject added casualties or slower retained objective, and report all-friendly minima rather than only the named pair. If the narrow repair improves the pass yet keeps the extra death, further diagnosis must use its actual approach/engagement evidence rather than broaden global TurnAware or tune parent timing.
