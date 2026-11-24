# ACH-1316 report: reinforcement-pressure witness development case

Task page: [ACH-1316](ACH-1316-reinforcement-pressure-witness.md). Parent: [ACH-1103](ACH-1103-operations-pilot-followup.md). Packet: `runs/ach-1316/` (identity in `runs/ach-1316/MANIFEST.json`). Worker: Claude board_1316. Pure Python, `python -B`, 3.10.11. Nothing native, Cargo, training or optimizer ran.

## Verdict: RECORDED NEGATIVE, no feasible input justified

I could not justify an input that delivers all four ACH-1103 conditions (observed pressure before admission, a surviving objective, a genuinely affordable live reserve, a physically reachable contribution). The concrete obstacle is a timing contradiction, not a price problem:

- **Price is solvable.** A cast of corak (value 56.6667) has floor 28.3333 and one 160-damage salvo removes 32.381, so the unchanged 2x cap is 64.762 against a reserve of 56.667. Affordability is arithmetic, not the blocker.
- **The guardian band closes faster than a reserve can use it.** The Defend anchor is the centroid of the alive tactically eligible members (`reserve_runtime.rs:291-335`), not the asset. An endpoint exists only while every armed current contact is at least `range + 48 - 112` from that centroid (aligned; about 6 units more at the worst bearing) and the endpoint stays within 256 of the asset. For the best-ranked attacker (legkark, range 360, sight 400) that is 296 to 302 units, so the usable band below its range is at most 57.7 units wide. The three retained armrock were **observed advancing at 0.951 of catalog speed while engaged** (48.0, 47.8, 48.9 units/s against 50.7), straight into their targets: 273, 193, 118 and 24 units from the member centroid at ticks 750, 780, 840, 900 against the 411 to 418 the armrock ring needs.
- **Admission needs 30 ticks and Join about 48 to 75** (planning wait up to 29, ACK, travel to within 128 of the anchor, a stop ACK and a second own pose 15 ticks later, eligibility; 48 with reserves already within 128, 75 with reserves 202 away). At the observed advance ratio legkark x1 stays inside its band for about 43 ticks: long enough to admit with no flight delay, not long enough to Join, so the best case modelled is admission without Join. No family in the catalog stays inside its band long enough to Join; the candidate that ranks first (legkark x1) has a break-even advance ratio of 0.547 (no flight delay) or 0.391 (30 tick flight delay) against the observed 0.951. Only a hypothetical half-speed attacker with an instantaneous weapon passes (+7.1 ticks); that corner has no observation behind it.

The retained CORE pair is a second, observed obstacle: the asset died at tick 665, **78 ticks before the first member HP loss (743)**, so the objective was already lost when demand became affordable. Even granting a surviving asset, the guard necessary condition was open at 0 of 7 planning ticks that had an armed contact and an alive member.

Nothing here is a native observation of any candidate. ACH-1103 stays blocked.

## 1. What is observed and what is hypothesis

| Item | Basis | Value |
| --- | --- | --- |
| Catalog prices (metal + energy/60) | SOURCE_FACT | corak 56.6667, armpw 69, legkark 350, armsolar 155; full table in `outputs/price_table.json` |
| Floor/cap/endpoints/ring/asset cap/cadence | SOURCE_FACT | 0.5, 2.0, anchor+8 bearings at r=64,112, range+48+error, 256, 30; asserted against the pinned source text in tests |
| Retained CORE pair (delivery and fixed control) | NATIVE_OBSERVATION (sealed, read only) | see section 2 |
| Armrock engaged speed ratio | NATIVE_OBSERVATION, three units of one type | 0.951 |
| Which target an attacker fires at first | UNKNOWN | all three first shots hit the asset although attacker 04 was nearer a member (416 vs 423) |
| Station of members, attacker firing stand-off, flight and hit rate, guard persistence in transit, planning wake | HYPOTHESIS or UNKNOWN | `outputs/unknowns.json` (U1-U9) |

An earlier draft of this analysis used an advance ratio of 0.544 estimated from x displacement alone. Computing full ground speed from the replay gave 0.951; the preparer now carries the measured value and the 0.5 case only as a labelled hypothesis.

## 2. Retained CORE pair, diagnosed (`outputs/retained_core_diagnosis.json`)

Computed from the complete 2,401-frame replay of `runs/ach-1258-v3/capture-capacity-v1/native-core-pair-v2`, both trace files stream-checked complete (4,804 records, Complete trailer, max record 149,739 bytes).

| Delivery arm tick | Event |
| --- | --- |
| 553 | first armed current contact (control: 559) |
| 598 | first enemy launches (three armrock at 375 to 423 units from the asset) |
| 665 | asset destroyed (two hits by 658, third by 665) |
| 743 | first member HP loss, effective demand 31.830, floor 28.333: affordable |
| 750 | first planning tick with affordable demand |
| 743 to 1350 | 608 affordable frames, equal to the sealed raw audit's `price_ok_frames` list (the sealed audit's own genuine-demand list is empty) |

The witness validator built for this packet returns `OBJECTIVE_LOST_BEFORE_AFFORDABLE` for the real delivery arm and the real control arm, and `CAPTURE_INCOMPLETE` for the first 1,500 rows of the real delivery arm. The control arm's timeline is the same (asset 665, first member loss 743); the sealed audit reports no price-ok frames for it because it reads a delivery ledger the control lacks, while this packet computes the source formula directly from observed HP. No old outcome is reclassified; the sealed `PRESSURE_UNKNOWN` stands.

## 3. Demand, gap and guardian arithmetic for the best-ranked family

`outputs/candidate_L1.json`: one legkark (350 value, 1725 HP, heat ray 160 per salvo every 1.8 s, range 360, sight 400, speed 42) against two corak members, three corak reserves, armsolar asset.

- Desired 113.333, initial gap and effective demand 0 (no authored under-fill), floor 28.333, one salvo gives 32.381 with cap 64.762.
- Guard ring 408; endpoint set clears it only for attacker-anchor distance of at least 296 (aligned) or 302.27 (worst bearing).
- Latency to Join with reserves 202 from the member station: 29 + 2 + 27.4 + 16 + 1 = 75.4 ticks; guard-open window at the observed ratio 43.4 ticks (57.7 units of band at 1.33 units per tick).

| advance ratio | flight delay | all necessary pass | limiting margin | failing check |
| --- | --- | --- | --- | --- |
| 0.95 (observed type) | 0 | no | -32.0 | guard_join |
| 0.95 | 30 | no | -62.0 | guard_admit, guard_join |
| 0.50 (hypothesis) | 0 | yes | +7.1 | none |
| 0.50 | 30 | no | -22.9 | guard_join |

`outputs/family_screen.json` ranks 13 eligible attackers (non-ballistic, no height envelope, sight reaches the band; the other 24 armed mobile types are excluded for ballistic fire or sight, as in the sealed shell table) times 1 to 3 attackers times four reserve distances under a rule declared before ranking: most sensitivity corners passing, then margin. No row passes all four corners and no row passes either observed-ratio corner.

## 4. Matched and negative controls

- **Native, prepared and never run:** quiet (no attacker) and fixed allocation (differs from delivery only in name and allocation; context only, never refutes or confirms). Identities are in `outputs/derived_inputs.json`; every changed field is an authored guess with engine compatibility UNVERIFIED (legkark on side 1, shifted station regions, reserve layout). Each derives from the pinned CORE inputs `4a22c873...6bf` (delivery) and `678c61c2...edf` (control), unchanged on disk.
- **Pure, with real instances:** price-short (retained ARM 55.4077 against 69), objective lost first (retained CORE delivery), truncated evidence (real prefix), plus synthetic premises for missing fire, missing member loss, authored timing without a fire counter, below-floor loss, unaffordable reserve, guard closed, stale and non-current contacts, no look-ahead, inclusive 120-tick window.

## 5. Capture sizing and complete-trace checks

Retained delivery case on disk: 217,822,687 bytes (trace 69.4 MB, replay 80.7 MB, decisions 66.8 MB); control 63,025,331 bytes. The existing fresh-profile ceilings (512 MiB trace, 1 GiB per case, 20 GiB disk floor, 4 MiB record) leave 4.9x headroom per case. A one-attacker or quiet case is expected to be no larger; that is a hypothesis, and exceeding any bound is a failed capture, never a trimmed one. `outputs/trace_checks.json` lists the required checks (header first, strictly alternating records 1..2401, final-observation flag on the last input only, Complete trailer, no Failure or Truncated record, 4 MiB record cap, full-rate replay verified to the horizon, identities hashed before any classification). They were applied to both real traces (pass) and to prefixes and corrupted synthetic traces (fail).

## 6. Finite collection proposal (NOT registered, NOT executed)

`outputs/proposal.json`, status `PROPOSAL_NOT_REGISTERED_HOLD`, requests 0 calls, reuses no old allowance. My recommendation is **do not fund a delivery arm**: at the observed advance ratio nothing passes. Optional Stage A is two serial calls (quiet, then fixed control on the derived world, 600 s native each, 240 s replay and raw audit each, no retry, stop and retire on any failure) to measure U1, U2, U3, U4, U8 for a different attacker class. Stage B (one delivery call) is gated by thresholds declared in advance from the control rows. Maximum three calls; no input edit or threshold change after any outcome. A control world raises hypotheses only.

## 7. Unknowns that remain (all in `outputs/unknowns.json`)

U1 member settle position; U2 attacker advance and firing stand-off for any type other than armrock; U3 first-target choice; U4 engine acceptance of derived inputs; U5 whether guard checks cancel an in-transit reserve; U6 planning wake timing; U7 weapon flight and hit rate; U8 whether Defend retreats or holds; U9 attacker survival (lower bound only). Not yet read: how the side-1 Raid positioner chooses firing stations (`combat_positioning/{maneuver,flanks}.rs`), the most useful next read-only step for U2.

## 8. Files, commands, results

Written (all new): `agent-board/ACH-1316-report.md`; under `runs/ach-1316/`: `ach1316_case.py`, `witness.py`, `prepare.py`, `test_ach1316.py`, `mutation_check.py`, `manifest.py`, `MANIFEST.json`, `outputs/` (13 JSON files plus `derived_inputs/` with 3 never-run scenario files). Nothing else was touched; no board index, task page, sealed evidence, guardian rule or budget was edited.

```text
python -B runs/ach-1316/prepare.py                          exit 0, ~4 s, outputs byte-identical on a second run
python -B runs/ach-1316/test_ach1316.py                     50 tests OK
python -B runs/ach-1316/mutation_check.py --out runs/ach-1316/outputs/mutation_report.json
                                                            baseline 50 pass; 10 of 10 mutations killed, 0 survivors
python -B runs/ach-1316/manifest.py ; ... --verify          manifest written and verified (counts in the hand-off)
```

## 9. Limits stated plainly

- The guardian model is necessary-condition only: no terrain, bodies, threat disks, motion spread or ACK transport; eligibility gating of members is not modelled (all alive members are assumed eligible).
- Time-to-kill and persistence figures assume every salvo hits, sequential focus fire and no overkill; they are hypotheses, not simulation.
- The one passing corner depends on an unobserved half-speed engaged attacker; the one observation says otherwise.
- The mutation suite does not mutate the cap multiplier (equivalent to the floor for a single reserve).
- A sibling checkout claim about engine target choice (nearest contact, `minibar/src/world.rs:4994`) was read but the retained evidence does not match a plain nearest rule, so target choice is carried as UNKNOWN.
- Not run: Cargo, any native or World process, training, optimizer, stage, commit or push.
