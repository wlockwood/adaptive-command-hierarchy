# ACH-1133 report: construction pressure qualification fixtures

Written for: root, who will choose the next native budget and run (or decline) these cases.

Fixture-only task. New files only, all under [examples/bar-opening/risk-pressure/](../../examples/bar-opening/risk-pressure), plus this report. No Cargo, native World, episode, capture, training, outcome reading or edit to the runner, risk policy/facts, existing examples, MiniBAR source, models or the live campaign. I did read the field names of one ACH-1131 risk row to learn the schema; no number from an ACH-1131 outcome was used to shape a case. Timing scale for the unchanged plan prefix comes from the immutable pre-risk baseline `runs/ach-1126/open-protected-qualified` (job completion ticks only), disclosed below.

## Delivered

| File | Purpose |
| --- | --- |
| [acceptance-criteria.md](../../examples/bar-opening/risk-pressure/acceptance-criteria.md) | Gates G1-G6 and case gates, written before any config was built |
| `weak-raid-control.json` / `weak-raid-enabled.json` | Case 1 / 2: matched pair, differ only in `name` and `adaptive_economy.risk_priced_continuation` |
| `anonymous-outrange-enabled.json` | Case 3: anonymous-pressure control (risk on) |
| `fragile-builder-enabled.json` | Case 4: unsafe fragile-builder arm (risk on), same plans as case 2 except the LLT builder is an `armck` |
| `risk_pressure_fixtures.py` | `build` regenerates the configs and manifest; `check` runs 868 pure checks; `table` prints the analytic estimates |
| `qualification-proposal.json` | Immutable prospective manifest proposal: 4 calls, 2 captures, config/criteria/catalog/map hashes; executable and source hashes left null for root |

`python -I risk_pressure_fixtures.py check` passes 868 checks with 0 failures. It verifies: config keys equal the frozen example; starts, map, catalog (the real closed `wind-inputs/catalog.json`), resources, investment limit and scoring are identical to `open-protected.json`; the two matched pairs differ only where declared; every plan step is a legal builder/product pair, acyclic, in bounds, non-overlapping, mex steps sit on public metal nodes, the LLT is inside the 700 home radius; side 0 has no radar tower; and the manifest matches the files by hash. These are static checks. They do not show the scenario will run.

File hashes (sha256, first 16 hex): criteria `bc6fafdc4f5a20d7`, case 1 `6416760e5b7d9d9b`, case 2 `09056481a244f05d`, case 3 `7ca5ee7c43f8d7f3`, case 4 `997cfa225c83e829`, helper `edc35deba76d63a1`, manifest `071f2da3a86ed188`.

## Design: what the fixtures can and cannot control

Plans are the only lever (no new schema). Side 0 (pressured) builds mex, four solars, a lab, an `armck`, an `armck` mex expansion at (768,1920), then the planned `armllt` at (1008,960); the LLT waits for the expansion so it starts well after the base is up. Side 0 produces no combat unit and no radar tower. Side 1 (harasser) builds mex, two solars, a lab, one `armflea` scout, two harassers (`armpw` in cases 1, 2, 4; `armrock` in case 3), then an `armck`. Operations raids are created only from a **current legally observed contact** (`operations.rs:177-180`), and side 1's scout surveys a 700-radius region around side 0's start (`runner.rs:553-556`), so the flea has to find side 0 before any raid forms. Raid timing is therefore emergent, not scripted.

### Sensor semantics that decide what can be "seen"

- Detection is LOS first, then radar (`sensors.rs:126-175`). LOS needs an observer that is not a frame under construction, within its sight, with terrain clear. The open map is flat at height 10 with no blockers (checked), so ranges are plain circles.
- A first radar contact is anonymous: identity comes only from earlier LOS memory while tracking stays continuous (`world.rs:2179`). Radar positions carry bias error (`sensors.rs:180`). Fire is not claimed for radar-only contacts anywhere here.
- Commander: sight 450, radar 700. So **every approach has an anonymous prelude** of `(700-450)/speed`: armpw 2.9 s, armflea 1.9 s, armrock 4.9 s. This cannot be removed by an honest fixture: it would need a larger sight than radar, or a forward LOS observer that outranges every radar, and neither is legal here. A radar tower (sight 680, radar 2100) would lengthen the prelude, so side 0 builds none.
- `armpw` range 180 < 450: it is always identified before it can fire. `armrock` range 475 > 450: it can shoot the commander while visible only on radar. Case 3 uses that, with no sight inflation. Once the LLT completes it sights 500, which ends case 3's anonymity.

### Controller thresholds (derived from the reviewed source, helper `table`)

Host fence: continue only if unsuppressed damage `dps*h + salvo` is below 0.6 of current HP **and** leaves at least the reserve fraction of max HP. Largest tolerated remaining finish time `h`:

| Builder (HP) | anonymous worst case | 1 x armpw | 2 x armpw | 2 x armrock |
| --- | ---: | ---: | ---: | ---: |
| armcom 3700, reserve 0.5 | 6.4 s | 20.3 s | 10.0 s | 18.6 s |
| armcom 3700, reserve 0.65 | 4.1 s | 14.1 s | 6.9 s | 11.9 s |
| armck 760, reserve 0.5 | 0.3 s | 3.9 s | 1.8 s | 0.8 s |

Anonymous worst case = 241 dps (an `armllt` against commander armor) plus 300 alpha (`armguard`), range bound 1270 on this flat map. An LLT by the commander takes 8 s at full rate; by an `armck` 30 s.

Observation: `key_unit` is read in `risk_runner.rs:418` but never set by the catalog or this crate (`minibar/src/catalog.rs:1460` says experiments set it), so the commander's reserve in these runs is **0.5, not the 0.65** stated in the ACH-1131 contract/results text. I used 0.5 as the effective value and show 0.65 for comparison. Worth correcting in the record.

Consequence for case 2: an identified-weak continuation is only possible if the first radar blip arrives when the commander's realized remaining build time is at most about 6.4 s (about 4.1 s if the reserve were 0.65), i.e. after roughly 20% (52%) of an 8 s build, and the blip is inevitably anonymous for 2.9 s before identification. Earlier arrival is a correct withdrawal under this prototype, not a failure of the fixture.

### Case table (all timing is an estimate, not an outcome)

Scale source: baseline `open-protected-qualified` shows the shared prefix finishing the lab at tick 1292 and an `armck` at 1990 (both sides). Catalog arithmetic then gives: flea about 160 ticks after the lab, then about 28.8 s straight-line travel; armpw 11 s each; rock 13.4 s each; straight travel over the 3806-unit start gap: armpw 43.7 s, armrock 75.1 s, armck 105.7 s.

| Case | Arm | Harasser | Pressured builder | Estimated harasser arrival | Estimated LLT window | Overlap |
| --- | --- | --- | --- | --- | --- | --- |
| 1 weak-raid-control | risk off | 2 x armpw | commander | tick 3600-4000 (flea contact about 2300 plus 1311 travel) | start about 3700-3900, done about 3950-4300 | plausible, wide uncertainty |
| 2 weak-raid-enabled | risk on | same | commander | same | same | same |
| 3 anonymous-outrange-enabled | risk on | 2 x armrock | commander | about 4550+ | LLT waits for a second mex expansion, start about 5000 | plausible, wider uncertainty |
| 4 fragile-builder-enabled | risk on | 2 x armpw | armck | about 3600-4000 | start about 4000-4500, 30 s build | possible; the commander may kill the raiders first |

Case 3's extra expansion step is an analytic travel-time offset (rock about 1.7x slower than armpw), not tuned to any simulated outcome, and is recorded in the manifest as `llt_waits_for_second_expansion`.

## Honest risk assessment for root

- **Probability the conditions are created is moderate to low.** Raid formation depends on a scout contact and squad assembly, and the commander (187 dps, range 300) will kill an armpw within about 2 s of entering its range. A case that produces no shot at the target job fails G4 and stays unsuitable, by the criteria. Expect that this can happen for cases 2 and 4 without any controller fault.
- The two fixture-level risks I could not remove without new schema: (1) no start-delay or loiter control for the harassers; (2) the adaptive economy adds its own mex/solar/LLT jobs, so the planned LLT may not be the job that is pressured. The criteria define the target job by evidence, not by plan index, to allow for (2).
- Because the anonymous prelude is unavoidable, a successful identified-continuation record needs the blip to land in the middle-to-late part of the commander's build. Four calls is a small sample for that window. Consider spending the first call on case 2 alone and stopping if G1-G4 are not created, rather than running all four.
- No cover credit is assumed anywhere; the observer gives finite-slew guns none, and these cases say nothing about it.

## Not done, by design

No simulation of any case; no claim that any arrival estimate is right; no edit to any shared source or to the live campaign; no new schema or sight inflation. To re-run the static checks: `python -I examples/bar-opening/risk-pressure/risk_pressure_fixtures.py check`.
