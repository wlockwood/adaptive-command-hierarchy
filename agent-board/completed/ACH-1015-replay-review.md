# ACH 1015 final selected-policy replay pair

Two ordinary full captures reproduce the preselected westbound rocket-screen seed 31 comparison: original initializer `9ac634f50863079c268c8f2794f207036b6a61e23f1163e320b8d556b6341b17` versus frozen selected seed 83 policy `e450bec6ed780cdf2248d9f21cdb3a0f760cd09031e7ae583d1ee72c4e0c12c1`. These are familiar exposed regression cases, not evaluation. Selection had already been frozen before these captures; no additional selection or training follows from the footage.

Both owned child exits are 0. Full summary, actual expanded configuration/build, embedded model schema/f32 parameters and final native-state hashes exactly match their compact references: initializer `runs/ach-1016/metrics/initializer/raid-westbound-rocket-screen-31/metrics.json`, selected `runs/ach-1015/qualification/seed83/raid-westbound-rocket-screen-31/metrics.json`. Frozen runner SHA256 `b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889`; qualified source archive SHA256 `e5ba44b2d1b348bec300f5338164dcd284b5f7d5a94238924fca533e5dfb0f8c`; actual ACH `5e0963755bd47693`, native `c66ab00f98ca2d39`. No source, runtime, reward, geometry, resource or model changes occurred.

| Measure | Initializer | Selected |
|---|---:|---:|
| Physical objective destruction | 1344 | 1237 |
| First completed actor report | 1344 | 1242 |
| Final episode tick | 1345 | 1243 |
| Own losses / survivors | 3 / 2 | 2 / 3 |
| Final native-state hash | 6913404186850076093 | 9924444277799119541 |

Both goal and actor complete with zero disagreement/rejected actions. The selected model is 107 physical ticks (3.57 seconds) faster and preserves one more pawn. The five-tick gap from selected destruction to actor report reflects the recorded reporting cadence; destruction feedback already arrives at tick 1237.

World states agree through tick 630; first physical divergence is 631. The selected screen/engaged transition occurs at 624 versus initializer 666, and its subsequent direct/engaged transition at 684 versus initializer direct/commit 726. Selected tactical focus returns to enemy pawn7300 at690 versus780, then factory7302 at900 versus1185. Initializer returns to pawn focus1260. Focus labels describe positioning, not proof of projectile victims.

| Own unit | First launch old→selected | Launch maximum old→selected | Death old→selected |
|---|---:|---:|---|
| Pawn7296 | 500→500 | 43→56 | 685→776 |
| Pawn7297 | 506→506 | 123→151 | 1179→survives, 171.183 HP |
| Rocket7298 | 811→718 | 5→5 | survives both, 720 HP |
| Rocket7299 | 815→735 | 5→5 | survives both, 720 HP |
| Scout7303 | 81→81 | 5→5 | 165→165 |

Enemy flash7301 dies673→774, while enemy pawn7300 survives initializer at67.245 HP but dies889 under selected. Factory dies1344→1237. This is mixed combat timing: enemy flash dies later, both rockets start earlier, and selected keeps pawn7297 alive and participating. The record does not isolate which changed decision produces each difference. Recorded launch maxima also depend on episode length.

The selected pawn provides a legal factory witness. Factory LOS is continuous714–1236 for selected, then its witnessed destruction arrives1237. At death pawn7297 is147.805 from the factory, within its429 sight; both rockets are outside their380 sight at393.048 and389.403. Initializer instead retains factory LOS776–1343 and receives witnessed destruction1344, when rocket7298 is340.870 away and rocket7299 is413.008 away. Thus both successful captures preserve event-time visibility, with different surviving witnesses. This distinguishes them from the rejected seed67/73 case whose remaining rockets briefly lost LOS before the factory died. The replay does not serialize native source-projectile/impact attribution, so neither the killing unit nor individual launch victims are claimed.

Factory health is2769.530 in both at900. Initializer is ahead on damage at1000 (2090.130 versus selected2380.384) and1100 (1041.197 versus1277.076), but selected is ahead by1200 (179.226 versus644.716), reaching zero1237 while initializer still has388.407. The improvement is not uniformly earlier damage. Minimum live friendly center spacing is unchanged103.332 at594; this pair is not evidence that inherited close passes elsewhere were fixed.

Quantitative inspection covers all2590 stride1 world frames. Installed headless Chrome loaded each actual replay, used real8x Play controls, and reached exact end ticks1345 and1243 with browser errors=[]; eleven screenshots and a filmstrip were captured. The selected tick1237 screenshot was visually inspected: the surviving pawn remains near the destroyed asset while the two rockets stand farther away. The UI still shows Active at that instant, consistent with the first completed report being1242. Screenshot geometry corroborates the telemetry without supplying projectile attribution.

Evidence: `capture-verification.json`, `initializer-invocation.json`, `selected-invocation.json`, `analysis.json`, `browser-receipt.json`, full `initializer/` and `selected/` artifacts, and `screenshots/`. Replay task footprint approximately63.0 MiB. Exactly two new native calls; no further episodes, builds, training or evaluation were run by this task.
