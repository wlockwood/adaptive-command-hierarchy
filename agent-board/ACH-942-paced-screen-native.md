# ACH-942 Paced Screen mechanism pair

Status: **phase1 completed and rejected: Paced retains four losses, exceeds the original cap, and adds344 objective ticks. No phase2 executed.** No source/build or prior evidence was changed.

| Analytic probe, ringed43 | Coordinated control | Paced |
| --- | ---: | ---: |
| Retained goal / actor agreement | pass | pass |
| First objective success | 1218 | **1562 (+344)** |
| Episode end | 1219 | 1567 (+348) |
| Total friendly losses including scout | 4 | **4, cap3** |
| Original main shooters | 6 /6 | 6 /6 |
| Alive-friendly global pair minimum | 95.688 | 96.273 |
| Native rejects / completion disagreements | 0 /0 | 0 /0 |

The new Coordinated control reproduces ACH-935 **every native tick, full summary and objective clock exactly**. Both new modes match all native hashes1..60 of original ACH-905 C1; Paced first diverges61, immediately after the initial Direct dwell. No final-hash-only fallback or relaxed control comparison was used. Paced finishes within the unchanged1980 deadline but does not reduce casualties, so the mechanism gate fails and the real-C1 interaction remains unrun. This is not a learned speed improvement.

## Holds, participation and support arrival

Pacing actually activates: reported cohort6/held5 at60; held4 at90; held3 at195; only Blitz7297 held525; none615. Pawns7296/7300 issue native Cancel60 and Move525, traversing only4.70 units each while reported held. Rocketeer7298 Cancel60/Move90 traverses1.43; Shell7301 Cancel60/Move195 traverses12.58. These are measured commands and motion, not assumed instantaneous stops.

Blitz is not perfectly stationary during its reported60..615 hold: Cancel60, Move75, Cancel165, Move615, actual path80.71 units but net forward only5.56. The hold/allocator interaction therefore permits measured lateral/rear displacement; its cause is not inferred solely from the hold label. `hold-motion.json` preserves every command and endpoint in these intervals. The pacer's internal individual release reason is not logged, so no unsupported ETA/watchdog/exposure attribution is made.

| Main unit | Control first damage / first fire / death | Paced first damage / first fire / death |
| --- | --- | --- |
| Pawn7296 | 552 /557 /614 | 1062 /1023 /1105 |
| Blitz7297 | 446 /485 /538 | 1073 /1064 /1176 |
| Rocketeer7298 | none /859 /survives | none /841 /survives |
| Centurion7299 | 1061 /925 /survives | 1036 /906 /survives |
| Pawn7300 | 598 /564 /654 | 1183 /1186 /1245 |
| Shell7301 | none /581 /survives | none /886 /survives |

Paced support fires841/886/906 before the fast units' damage, unlike control's Blitz damage446 preceding Shell581 and Rocketeer859. The first legal-current-contact geometric own-range ticks are840 for Rocketeer/Shell and898 for Centurion; actual launches above remain the stronger participation evidence, without claiming yaw/weapon authority from distance alone. Paced still loses both Pawns and Blitz plus scout138 (control scout155). Delaying exposure restores support timing but does not meet the casualty budget.

`range-exposure.json` additionally records first possible/certain observed armed-range entry and exposed ticks for all six units. It uses only current identified contacts and the catalog's maximum positive-damage weapon range: possible means distance−contact error<=range, certain means distance+error<=range. This geometric exposure measure does not assert line of fire, yaw, a successful enemy firing gate or hidden threat knowledge. `causal-summary-with-exposure.json` preserves the initial receipt and binds this read-only supplement; no extra native episode was run.

Main launch totals, control -> Paced, are17/16/4/30/27/4 ->24/20/6/53/9/6 (same table order). Native Moves/Cancels are96/7 ->122/12; neither uses explicit Attack actions. Common305..765 idle/no-launch counts become221/334/0/0/221/0 versus20/19/0/0/58/43; these include deliberate pacing and are censored by earlier control deaths, so they are not a standalone efficiency score.

## Physical reversal and spacing

Paced's only later current-contact return is840. All three plan anchors then shift752 units backward, while the actual next60 ticks move **every main unit forward14.78..199.12 units**, with zero backward-axis path. The anchor jump is not a whole-cohort physical reversal.

There are later actual backwards movements under changing combat focuses/stations: Rocketeer1439..1531 retreats142.12 units along the objective axis; Centurion1445..1567 retreats110.04; earlier Centurion994..1090 retreats74.89. Whole-episode backward-axis path totals are0.11/36.51/228.35/184.93/87.65/0 for Paced versus0/0/4.37/0/0/46.10 for control. These later movements occur after pacer holds have cleared and during `surround` combat; they cannot be identified as contact-return anchor reversals from the observed timing. `physical-reversals.json` includes native intervals and contemporaneous focus/phase. No universal no-reversal claim is made; casualty rejection already prevents continuation.

Every alive-friendly pair stays>75 in both captures; candidate minimum96.273 is Pawn7296/Rocketeer7298 at968. Better spacing cannot excuse the four deaths. Full pair minima/exposures, motion, damage, launches, hold/cohort notes and positioning reports are retained in `analysis.json`.

## Execution closure

Exactly two native full episodes returned0 using root-authorized runner SHA256 `375a6d3d91dd41e281231f0a857193fcb24eeb00bf3b74bc69aad520981b02b3`. Root supplied146-source post-build archive `d26ffb9050b150a3d9e4b2a18ef418b0d0c0e98a80967991602c51d58ee79033`; independent source review remains separately owned. Declared manifest, prelaunch pilot, runner and every original/frozen input passed SHA closure. `execution-handshake.json`, `execution-receipt.json` and `causal-summary.json` bind results and the phase2 prohibition. No new constants, timers, variants, training or broader cases were introduced by this task.

## Frozen preparation record

The declared pair uses ACH-935's exact analytic Direct-then-Screen policy (SHA256 `639d72d613f9c28c17e8af4e437147c215ae532e64df04bcbfe566fca4032215`), original ringed43 scenario, seed43, catalog/map, opposition, stats and Raid/Destroy goal. Locally frozen copies preserve nominal stable Assigned All with v3 separated transit. Only side0 `raid_screen_search` differs: **Coordinated versus Paced**. The policy is an explicit analytic probe, not learned/improved weights.

Manifest SHA256: `82e28ecfd7aa50b6f6423e9597f92a6ee7e294663905e6a5b9d8e2573ce3cdbf`. It binds every original/frozen input and old ACH-935 Coordinated replay, referee hashes, summary, actions, decisions and manifest. The planned control check is **every native tick** against that old full replay, plus exact full-summary and first-objective-clock1218 equality. No final-hash-only fallback is planned.

The first mechanism gate remains unchanged: retained Raid and actor/referee agreement by the original1980 deadline, <=3 total friendly losses, all six main shooters participating, zero native rejects, no harmful repeated physical reversal and useful all-pair spacing. Parent plans, action mask, model, authority, firing rules and pacer constants are not changed by this harness. A faster analytic win alone is not a learned timing result.

`analyze.py` is prepared to record every unit's first damage, actual launch ticks and deaths; geometric first current-contact-in-own-range as an explicitly limited support-arrival indicator; native movement/backtracking; contact-return anchor shifts alongside15/60-tick actual motion; every pair minimum/<=75 exposure; positioning focus/stations; and raw native approach-pacing hold/cohort events. Actual actions remain preserved so reported holds can be checked against physical orders. Anchor jumps do not count as physical retreats, and geometric range does not prove firing yaw or authority.

`pilot.py` defaults to preparation only and requires explicit `--execute --runner PATH --runner-sha256 HEX`. Maximum two full-capture workers, >=1GiB before each episode, no output-directory overwrite, and post-run input/binary SHA closure remain enforced. Two full captures forecast140MiB conservatively; preparation free space1.315GiB leaves about1.178GiB under that forecast. Root may reclaim cache if needed; this task will not delete other evidence.

Python syntax/input-parity checks passed; `preparation-cost.json` and `readiness.json` bind manifest, pilot, analysis and resource identities. Source941 implementation/review and native mechanism efficacy remain unverified here. A real-C1 phase2 is **not authorized or launched**; only a passing mechanism gate followed by root review can declare that separate interaction pair. No broader scenario matrix, training or promotion is included.
