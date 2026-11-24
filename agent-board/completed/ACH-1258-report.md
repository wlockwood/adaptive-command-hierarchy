# ACH-1258 report: affordable existing-pressure reserve opportunity

Task page: [ACH-1258](ACH-1258-affordable-pressure-opportunity.md). Parent: [ACH-1103](ACH-1103-operations-pilot-followup.md). Packet: `runs/ach-1258/` (identity in `runs/ach-1258/MANIFEST.json`).

## Verdict: RECORDED NEGATIVE plus a review-ready screening packet

No lawful, affordable reserve opportunity under genuine existing pressure exists in any retained evidence, and none can be shown to exist from public source alone. This packet does not manufacture one.

- The only executed pressure delivery (ARM, `native-v8`) is price-short. Re-derived from its complete 2,401-frame Core trace: the largest effective demand is 27.703853646914183 at tick 634, so the unchanged 2x cap is 55.407707293828366, below the cheapest live free reserve (armpw, 69). Zero frames can afford any reserve even if every route were granted.
- The two other prepared pressure inputs (CORE medium, LEGION rare) were never executed. Their nearest retained proxy (the fixed-allocation control recordings) reaches the price floor only after the protected asset is destroyed, and the Defend guardian then refuses every reserve (`GuardUnknown`). That is a strong negative indication, not an observation of those delivery arms (see the proxy limit below).
- The packet's positive content is a necessary-condition model, a provable-impossibility filter for candidate families, a recording screen, matched controls, a bounded capture/accounting contract and portable refusal tests with mutation checks.

Status for Root: review-ready as a recorded negative with prospective tooling. Nothing here qualifies tactical benefit, and no native allowance is requested.

## 1. Price and demand arithmetic (public source)

Seams: `reserve_runtime.rs:199-234` (value = (metal + energy/60) * f64(f32(health/max))), `reserve_delivery.rs:569-678` (gap = max(0, desired - J), effective = max(0, gap - P)), `reserve_policy.rs:177` (effective below 0.5 * cheapest qualified candidate is MinimumGap), `:213/:241` (cap 2 * effective; a candidate beyond it is skipped), `reserve_delivery_types.rs:8,11` (4 units, 1e-7 dust), `reserve_runtime.rs:1011-1014` (admission is planned only on `tick % operations_interval == 0` (30 in all inputs) or a wake).

For one reserve of value v the floor and the cap coincide: it is affordable exactly when effective demand E >= v/2. Largest possible E is the Defend desired value (every member dead).

| Prepared input (pinned) | Actual live reserves | Floor E >= | As fraction of Defend desired | Largest possible E, cap | Landed shots to floor |
| --- | --- | --- | --- | --- | --- |
| ARM feature-mixed (executed, v8) | armrock 136.667, armpw 69 | 34.5 | 0.107254 (170.5 of armwar's 1590 HP) | 321.667, 643.3 | 5 corak shots (7.4853 each) |
| CORE medium (never run) | 3 x corak 56.667 | 28.3333 | 0.25 | 113.333, 226.667 | 1 armrock shot (31.7738) |
| LEGION rare (never run) | 2 x legrail 300 | 150 | 0.416667 (1062.5 of leggat's 2550 HP) | 360, 720 | 7 corstorm shots (22.1647 each) |

Every prepared input has zero authored under-fill (initial effective demand exactly 0), so no reserve can be admitted before pressure. ARM's Raid can never afford its cheapest reserve (2 x 26 = 52 < 69). `outputs/family_arithmetic.json` holds the full tables, `outputs/price_ladder.json` the catalog-wide ladder.

### Retained ARM negative, re-derived (`outputs/retained_arm_v8_screen.json`)

Streamed from the pinned Core trace (sha256 `4dabdf7b...`, 67,491,091 bytes): 2,401 pairs and the terminal `"complete"`. Matches `operations-scale/actual-audit.json` field for field: max effective 27.703853646914183 at 634, cap 55.407707293828366, least live free reserve 69.0, 0 price-ok frames, first armed current contact 544, first positive demand 600. Required E was 34.5; the delivery arm reached 8.61% of Defend value where 10.73% was needed.

### Where it would be affordable, and why it is not lawful

- ARM needs a 10.73% Defend loss. Fixed-allocation control reaches E = 31.680777370929718 at 703 (9.85%, cap 63.36), still short of 34.5. The v4 replay normalizer and the v8 control Core trace agree exactly on this value.
- CORE would be affordable after one landed armrock shot on a Corak: loss 157 * 56.6667/280 = 31.7738 >= 28.3333, cap 63.5476 >= 56.6667 (synthetic witness `outputs/witness.json`). In the retained CORE control, E first turns positive at 743 (31.832) and reaches 113.333 at 947, so 608 frames are price-ok. The protected asset (armsolar, 340 HP) takes its first hit at 658 and is gone at 665, 78 ticks before E turns positive. All 608 price-ok frames are `GuardUnknown`, because a Defend authority requires a live active target (`reserve_runtime.rs:419-425`).
- LEGION needs 41.67%. In its control, E = 172.98 at 1154 and price-ok holds for 1,247 frames, but the asset is destroyed at 700. All 1,247 frames are `GuardUnknown`.
- At first enemy fire in the CORE and LEGION controls the nearest attacker is 377.8 and 378.2 units from the asset but 470.7 and 440.0 from the Defender centroid: the attackers (armrock/corstorm, range 475, sight 380) engage the asset first.

## 2. Guardian band and why long-range sight-limited attackers close it

Unchanged guard: exclusion ring around every current armed contact = range + 48 + position error (`reserve_runtime.rs:412`); threat disk = range + splash + error + body (`reserve_delivery_geometry.rs:184`); Defend asset cap 256 with origin recovery only (`terrain_route_guards.rs:162`). Rendezvous endpoints are the anchor plus 8 bearings at r = 64 and 112 (`reserve_delivery_geometry.rs:559-575`). An endpoint can clear the ring only if the attacker is at least range + 48 + error - 112 from the anchor: 151.0 for corak (aligned; 156.0 worst bearing), 411.0 for armrock/corstorm. The usable band below the attacker's range is at most 64 units wide (`outputs/shell_table.json`).

Catalog screen (37 armed mobile units as attackers, reserve body 12): 15 are standing `GuardUnknown` refusals (primary ballistic Cannon or height-dependent range envelope: armart, armfast, armfido, armflash, armham, armpw, armstump, corlevlr, cormort, corraid, corthud, corwolv, legaskirmtank, leglob, legmrv); 9 have a band but their own sight ends before it (armmanni, armrock, corban, corstorm, corsumo, legavroc, legmed, legrail, legsrail); 13 pass (armflea, armwar, corak, corcan, corfav, corpyro, legaheattank, legcen, leggat, leggob, legkark, legscout, legstr). The sight rule is an inference (side-limited views in the minibar engine; supported by the two first-fire geometries above), not a mirrored source predicate. Any remembered or ghost armed contact anywhere in the snapshot also refuses every authority (`reserve_runtime.rs:402`). Model widths are upper bounds: terrain, bodies and the native motion-envelope spread narrow them.

## 3. Requirements a new family must satisfy (not tuned, not a proposal to run)

R1 no authored under-fill; R2 twice the largest possible demand covers the cheapest reserve; R3 every attacker type armed, non-ballistic, no range envelope; R4 each attacker's sight-limited reach reaches its guard band. `ach1258_family.paper_check` evaluates R1-R4 as provable-impossibility filters. ARM passes all four (and is price-short in fact); CORE and LEGION pass R1-R3 and fail R4. Passing does not show an opportunity: the protected asset outliving the floor crossing, the attackers' target choice, the planning cadence and the physical route are dynamic and are decided only by a delivery arm's own trace.

## 4. Controls, witness, capture contract

- `outputs/witness.json`: SYNTHETIC predicate witness on the pinned CORE geometry (computed, not observed). Positive: effective 31.7738, three qualified reserve candidates, one reserve admitted, pressure Genuine. Matched negatives, each refused for its named reason: below floor (MinimumGap), reserve above the 2x ceiling even with both defenders dead (MinimumGap), attackers inside the band (NoQualifiedRendezvous), one remembered attacker (GuardUnknown), ballistic attacker (GuardUnknown), missing asset (GuardUnknown), quiet control (Quiet, effective 0), authored-timing-only control (AuthoredOnly).
- `outputs/controls.json`: for each prepared family, the pinned fixed-allocation control (differs from delivery only in name and allocation), a quiet transform (drop attacker spawns) and a price-negative transform (reserves swapped to the cheapest armed unit worth more than 2x Defend desired), each with a canonical hash of its result. No derived input file was written and none is a native candidate; engine compatibility of the swapped definition is unverified.
- Authored vs observed: attacker spawn/arrival ticks, ETAs and assembly arrival are authored fields. `classify_pressure` requires a current armed contact, an observed enemy-fire increment and a member HP decrease within 120 ticks (inclusive), positive observed demand and a live Defender and asset. Absent fire evidence is `PressureUnknown`, never true. `join_credit` needs an owner and epoch advance, reset ACK before the first Move, a stop ACK before two own-pose confirmations at least 15 ticks apart within 128; authored assembly arrival never counts. `support_fire_credit` counts only a Joined unit's launches at or after tactical eligibility with a current enemy.
- `outputs/capture_contract.json`: proposal only. Per-tick row schema, outcome taxonomy (CAPTURE_INCOMPLETE overrides; then NO_PRESSURE, PRESSURE_NOT_PRICED, PRICED_NOT_LAWFUL, LAWFUL_NOT_PLANNED, ADMITTED_NOT_JOINED, JOINED_NO_SUPPORT_FIRE, JOINED_WITH_SUPPORT_FIRE), at most 2,401 rows of 256 bytes per case, caps inherited unchanged from the ARM window, stop on first process/capture/pin failure. No allowance is requested.

## 5. Files written (all new)

`agent-board/ACH-1258-report.md`; under `runs/ach-1258/`: `ach1258_model.py` (rule mirror and 32 mutations), `ach1258_family.py`, `ach1258_screen.py`, `test_refusals.py`, `mutation_check.py`, `prepare.py`, `manifest.py`, `MANIFEST.json`, `outputs/` (15 files: 10 JSON - pins, family_arithmetic, price_ladder, shell_table, retained_arm_v8_screen, control_screens, witness, controls, capture_contract, mutation_report - and 5 row CSVs). Nothing else was edited.

## 6. Commands and results

All from the repository root (`d:\code\BAR\adaptive-command-hierarchy`), `python -B`, Python 3.10.11:

| Command | Result |
| --- | --- |
| `python -B runs/ach-1258/test_refusals.py` | 56 tests, OK. Also OK when copied with only the four module/test files into an empty directory and run with `-I` (portable) |
| `python -B runs/ach-1258/mutation_check.py --out runs/ach-1258/outputs/mutation_report.json` | baseline passes (56); 32 of 32 loosened-guard mutations fail the suite by assertion (zero survivors, zero import/usage errors) |
| `python -B runs/ach-1258/prepare.py` | exit 0, about 8 s; embedded constants verified against the pinned catalog and inputs; retained ARM checks all true; two consecutive runs produced byte-identical outputs |
| `python -B runs/ach-1258/manifest.py` then `--verify` | writes and checks MANIFEST.json (hashes every `runs/ach-1258` file and this report as last read); the verify result is stated in the hand-off, not here, to avoid a self-referential hash |

Mutations loosen one guard each: cap 2x to 3x, floor 0.5 to 0.25, batch 4 to 8, asset cap 256 to 512, exclusion margin 48 to 0, anchor reach 128 to 192, 120-tick pressure window to 240, Join confirmation interval to 0, Join radius to 512, millimetre recovery tolerance widened, f32 health division to f64, Unknown member as 0, pending value ignored, minimum-range exclusion skipped, ballistic/envelope attackers allowed, non-current contacts ignored, disk ignoring splash/error, protected holdback skipped, authored timing as observed, remembered contact as current, unknown fire as true, Join without reset ACK/epoch advance/on authored arrival, pre-join support fire, pin check skipped, windows ignoring the planning tick, asset cap skipped, Defend without asset, unknown damage as unarmed.

## 7. Not run

No Cargo, World, native process, training or optimizer; no commit or push; no edit to `crates/**`, board index, task pages, frozen artifacts or existing run directories. No native allowance was requested or reused. Pure Python only; the only file reads outside `runs/ach-1258` were the pinned artifacts listed in `outputs/pins.json` (the ten crate sources are clean against git HEAD `81585c43`).

## 8. Limits and failures stated plainly

- Control is a proxy, not the delivery world. A first reading treated a fixed-allocation control as sharing the delivery arm's world until admission. The retained ARM v8 pair disproves that: with zero admissions the arms differ from tick 1 (reserves move differently, maximum unit displacement 90.9 units, health differs from tick 600), and the delivery arm's max effective demand is 27.70 against the control's 31.68. The screen, contract and `controls.json` wording were corrected. A control window can refute but never confirm, so the CORE and LEGION conclusion is a strong proxy negative, not an observation of those unrun arms.
- The rule mirror is necessary-only: terrain, physical bodies, building footprints, native motion-envelope spread, requalification, ACK transport, ownership transfer and mission-status transitions are not modeled. Asset death turning the Defend mission terminal is not verified; only the source-verified `GuardUnknown` is claimed. Floating point: f32 where Rust is f32, but f64 `cos` rounded to f32 can differ by one ulp.
- Sealed-outcome handling: no threshold, price, spawn, sensor, health, guardian or route budget was changed or chosen from an outcome. The retained recordings were read only to screen pre-existing prepared inputs; every result is negative, so nothing was fitted. R1-R4 mix public arithmetic with observed failure modes (asset death, sight limit, price shortfall), so any family built from them needs fresh prospective registration and its own pure preflight.
- Replay normalizers rely on unit-id order equal to side-0 spawn order (checked) and treat a member that disappears after being seen alive as lost, which the live Core would require as an explicit validated loss. Native enemy fire exists only in replays; the Core trace gives `PressureUnknown`.
- Board-doc pins (`pins.json`, group `board_doc`) record pages as read; other agents edit them. They feed no number.

## 9. Recommendation

Do not register a native pair on the CORE or LEGION pressure inputs as prepared: the proxy shows the floor is crossed only after the protected asset is lost. Any next attempt should start from `paper_check` and a control-recording screen on a new candidate, and treat a surviving, durable protected asset and attackers whose sight reaches their guard band as design hypotheses to test, not as established facts. ACH-1103 stays blocked on a lawful affordable context.
