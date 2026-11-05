# ACH-1234 report: useful-work policy after the early economic handoff

Independent offline review of the ACH-1236 early-economy results against their matched controls. No Cargo, native or preview calls, no production edits, no reopened budgets; the new ceiling/fragmentation questions stay with ACH-1237/1238. Pure helpers and tests: `runs/ach-1234/`.

## Findings in brief

1. **The two remaining delays are mostly the price of high-return investments, and they have different causes.** Normal: the first Warrior is 228 ticks (7.6 s) late because the armck was sent on a far mex trip instead of assisting the lab, a **build-power** effect. Stress: the constructor is 374 ticks (12.47 s) late because a promoted mex took the scarce metal first, a **metal-flow** effect. Assist could not have helped the stress case.
2. **A blanket "assist before build" or "finish the prefix first" gate is wrong in at least one recorded regime and costs more than it recovers in the other.** The far normal mex generated 501.8 metal on a 50 metal cost; the break-even time value of an earlier Warrior is 5.6 metal per second, well above its apparent value (below 1 metal per second averaged over the 300 s game).
3. **The handoff itself is fixed.** Normal commander gap after the last prepared wind: 1,465 ticks (48.8 s) in the control, 1 tick in the treatment. Completion-to-next-dispatch is 1-50 ticks for the chained early commander builds (mex 2140 and 3982: 1 tick; mex 2560: 50 ticks).
4. **The unassigned builder time that remains is late and mostly not a lookahead problem.** After about tick 4700 (normal) and 5400 (stress) the builders sit idle with either blocked candidates (authorization/affordability) or nothing seen. That is the ceiling/category territory of ACH-1237/1238.
5. **Recommendation: no behavioural gate now.** Add telemetry, and keep one opt-in candidate (an assist-versus-far-build break-even) specified and tested but unactivated, to be considered only if a scenario shows the break-even below a justified product time value.

## Evidence

All numbers are from `runs/ach-bootstrap-economy-20261103/qualification-v1/{normal,resource-stress}-{control,early}/result/result.json`, replays `normal-early` and `resource-stress-early`, and the matched V3 event controls in `runs/ach-refill-20261103/comparison-v3/` for control replays (control stocks equal treatment stocks until the first divergence, 1944 normal and 2142 stress, which my tests assert). Controls are not paired by raw ID with treatment jobs; same-run facts only.

### Normal: Warrior 7.6 s later

| Fact | Control | Early |
| --- | ---: | ---: |
| Warrior (armwar, 4200 work, 270 metal) completes | 2558 | 2786 (+228 ticks) |
| armck released | 1990 | 1990 |
| armck next task | assists the Warrior frame from 2029 | dispatched at 2029 to the far node (2048,2048); placed 3308, completed 3982; **never assists the Warrior** |
| That mex's realized yield | n/a | 501.8 metal over 5,018 productive ticks, cost 50 |
| Commander | idle 1776-3240 | mex 2140, mex 2560, wind 2833; promoted 1961-2140 and 2440-2560 |

Fluid check: lab 150 build power alone needs 28.0 s (840 ticks) for 4200 work; lab plus armck 230 needs 18.3 s (548 ticks). Control measured 568 ticks from the armck release to completion, treatment 796. The 228-tick delay is within the 292-tick ceiling the model gives for losing the whole assist, so it is a build-power effect to first order. Metal was not binding at that time: stock 238 at tick 1944, falling to 0.1 only near 2784 in the treatment (25 of 217 frames below 1 metal, against 1 in the control).

Break-even (`useful_work_tradeoff.py`): assisting for the whole 548 ticks would delay the far mex by that time, forgoing `3.0 metal/s * 18.3 s = 54.8` metal, to save 9.74 s on the Warrior: `v_star = 5.6` metal per second of earlier Warrior. The Warrior is worth 270 + 3100/60 = 322 source-value units over a 300 s game, about 1 per second, so build-now is right unless early pressure makes its timing worth five times more. That is a judgement parameter, not an observation. Contact timing in this arm was not examined.

### Stress: constructor 12.47 s later

| Fact | Control | Early |
| --- | ---: | ---: |
| armck (110 metal) completes | 2197 | 2571 (+374 ticks) |
| Commander mex (50 metal) | first rolling mex completes 5865 | dispatched 2001, native work 2187, completed 2562 (**375-tick promoted window 2187-2562**) |
| Metal stock in the window | 0-41 | 0, and below 1 metal in 140 of 184 sampled frames over 1900-3000 |
| Full prepared roster | later | **14.47 s earlier** (Warrior 3887 against 4221) |

The constructor finishes 9 ticks after the promoted mex completes. With income about 4 metal/s, 50 metal takes 12.5 s, matching the 12.47 s delay. This is strict arithmetic: any order of two metal-bound projects delays the later one by the earlier one's cost over income. Mex-first costs the constructor 12.5 s; constructor-first would delay the mex by 110/4 = 27.5 s at 2 metal/s forgone, 55 metal. The stress case also reports a metal-bound stall (13,999 stalled build-power seconds in the treatment against 12,217), so extra build power adds nothing.

## Counterexamples to simple gates

| Proposed gate | Counterexample |
| --- | --- |
| Assist the in-factory product before any builder travels | Stress window 2187-2562 is metal-bound: assisting adds no throughput; it only delays the income that relieves the bottleneck |
| Finish the mandatory prefix before any economic build | Stress: the earlier mex makes the prefix finish 14.47 s sooner overall; normal full prefix is only 3.93 s later |
| Never send a secondary builder on a trip longer than T | The far normal mex returned 10x its cost; the control's late trip (dispatched 3202) was aborted at 4125 for a threat envelope and the control armck was lost at 4280, so lateness is not safer |
| Demote a promoted build after a stall | In a metal-bound window demotion only reorders metal; it moves the delay to the mex and loses its 2 metal/s |

Caveat on the last row of the control: control and treatment diverge, and the treatment armck survived, so survival differences across arms are not a causal result.

## Build versus Assist, Repair, Reclaim

- Repair and reclaim: `health_repaired` and `metal_reclaimed`/`energy_reclaimed` are all 0 in all four runs. No evidence about them; do not infer.
- Assist: the host's rule ("assist an observed unfinished owned frame; source power adds work and the shared marginal resource forecast is funded", `builder_work.rs` 465) is the right shape. Its failure is that it does not compare against a pending far Build; the dispatch path in `adaptive_runner.rs` 506-704 is separate and does not see assist as an alternative.
- Late utility records show `assist_seen 1` with `over_budget 1` or `unaffordable 1`: assist candidates exist but are blocked by remaining authorization, which counts utility spend too.

## Temporary priority

Recorded `build_priority_events`: a build is `Promoted` with an expiry of tick + 900 and `Complete` ends it (`runner.rs` 1298, 1423; `adaptive_runner.rs` 1095). Observed windows: stress 375 ticks (2187-2562) and 170; normal 179 and 120 (promoted 1961-2140, 2440-2560), and a 674-tick window for the far mex (3308-3982). A promoted build holds priority until completion or expiry, including ticks spent waiting for metal (the stress mex needed about 180 ticks of build power at full rate, 375 elapsed). I recommend no stop-condition change: demotion cannot create metal. Cheap telemetry would make the question answerable: record `window_ticks / full_rate_work_ticks` and stock at demotion.

## Completion-to-next-useful-task, tick-based

Definition used by `idle_intervals.py` (ticks only, within one run): for a builder, an interval from `t_c` (its last job completes or its task ends) until its next dispatched job or utility work record; a tick is counted idle only when no job or utility work covers it. Idle is classified from the host's last idle record: `blocked` (candidates seen but all over budget, unaffordable or unreachable), `avoidable` (candidates seen and not all blocked), `no_alternative` (nothing seen), `unknown` (no record yet). It does not judge value.

| Run (commander) | busy | no alternative | blocked | unknown |
| --- | ---: | ---: | ---: | ---: |
| normal control | 2,992 | 69 | 5,800 | 139 |
| normal early | 4,056 | 1,015 | 2,765 | 1,164 |
| stress control | 2,920 | 2,201 | 3,723 | 156 |
| stress early | 3,757 | 3,488 | 1,317 | 438 |

The second builder in the early arms: normal busy 2,674 / blocked 2,790 / no alternative 1,505; stress busy 2,921 / no alternative 3,465. Early arms convert most early idle time into build time; the idle that remains is dominated by `blocked` (normal) and `no alternative` (stress) after the economy is saturated or the ceiling is reached. `no_alternative` here means no utility work was seen; the economic offer path is not in these records and is gated by the strategic allowance (stress: remaining 58 metal, economy headroom 14.5 at the end).

The commander gap named in the task: control, last authored wind at 1775 to next dispatch 3240 = 1,465 ticks; early, 1 tick.

## Narrow follow-up proposal

**P0 (do now, no behaviour change): telemetry.** Record per promotion: `work_ticks_at_full_rate`, `window_ticks`, metal stock at start and end; per far Build dispatch: the break-even `v_star` and the competing assist saving when a bp-bound product exists. Pure fields in the existing decision records, no gate.

**P1 (specified, tested in the prototype, default off, not recommended yet): assist-versus-far-build break-even.** When a non-commander builder is about to take a Build with long travel, a mandatory in-factory product is build-power-bound (stock plus income over the assisted duration funds its remaining metal) and the builder is in assist range, compute `v_star = nominal_income * min(delay, remaining_after) / saving` and assist first only if a configured `v_product` exceeds it. Hooks: `adaptive_runner.rs` 598-704 (dispatch), `economy.rs` 366-644 (offer fields `travel_seconds`, `source_cost`, expected return), `builder_work.rs` ~465 (assist), `strategic_runner.rs` 136-195 (`bootstrap_economy_proof`, mandatory pending cost). It must never create work, never override metal-bound windows (`metal_bound` label over own stock) and never split authority; the builder's current owner dispatches either option.

**Why not activate P1:** with plausible `v_product` it is inert on both witnesses (break-even 5.6 against about 1). It would only trigger for low-yield or very late sites, for which no scenario exists yet. A qualification case would be a deliberate low-yield far node (0.2 metal/s) or an early raid before 3000 ticks, to be paired against the current behaviour; no native call is requested here.

## Tests

`runs/ach-1234/test_useful_work_tradeoff.py` (10 tests): assist saving matches the control's recorded 568-tick timing; break-even for the normal witness; decision flips with time value and site yield; never assists a metal-bound or unfunded product; unknown window is not metal-bound; sites completing after the horizon forgo nothing; zero saving has no break-even; recorded normal windows are not metal-bound; the stress promoted window is; control and treatment stocks match until divergence.

Mutation checks (each killed): remove the metal-bound shortcut; remove the funding check; drop the horizon clamp; remove the assist term from the saving; invert the comparison; change the metal-bound threshold. `idle_intervals.py` has no unit tests; its outputs were checked against the host's own numbers for the one case named in the task (1,465 versus 1 tick) and are bookkeeping, not a verdict.

## Not done / limits

- No Rust, Cargo or native execution; Rust behaviour is read from source.
- Contact timing and escort needs for the far site were not analysed; the treatment armck survival may be luck.
- Repair and reclaim had zero activity; nothing here speaks to them.
- `v_product` is a free parameter; no calibration exists.
- Idle accounting is derived from the host's recorded classification and from dispatch/completion events; the economic offer path is not recorded in those records.

## Next action

Root decides whether to take P0 telemetry. No blocking dependency; P1 stays specified only. ACH-1237/1238 own the late-run ceiling and category effects that now dominate the remaining idle time.
