# ACH-1258 report v2: corrected screening contract and an affordable existing-pressure candidate

Task page: [ACH-1258](ACH-1258-affordable-pressure-opportunity.md) (Claim 2). Parent: [ACH-1103](ACH-1103-operations-pilot-followup.md). Packet: `runs/ach-1258-v2/` (identity in `runs/ach-1258-v2/MANIFEST.json`). Sealed originals (`agent-board/ACH-1258-report.md`, `runs/ach-1258/`) and the review intake are unchanged; this is a separately identified successor, not a reseal.

## Verdict: REVIEW-READY correction plus one prepared candidate; delivery outcome UNKNOWN

- The screening contract is corrected as Root directed (section 1). Every retained-world statement about CORE and LEGION delivery is now Unknown, not a refutation.
- One lawful, affordable existing-pressure candidate is prepared by public arithmetic: the **unchanged pinned `core-medium-delivery.json`** (no byte differs). One landed armrock shot buys the cheapest reserve under the unchanged 2x cap (section 3). Its status is `CANDIDATE_UNTESTED`: this is not an observed opportunity, and a pure screen cannot establish one.
- Honest weaknesses are carried into the plan, not hidden: the control world lost the protected asset before the floor was crossed (hypothesis H_ASSET_FIRST), and a corak reserve cannot reach an armrock from any legal endpoint (heuristic X2, support-fire risk). Admission is the opportunity prepared here; useful support fire is a separate capture stage.
- The executed ARM affordability negative is preserved and re-derived (section 2). Nothing is registered, no native pair is proposed, no allowance is requested.

## 1. Contract correction (Root disposition applied)

`ach1258v2_contract.py` gives every check an evidence class. A pure screen never reports better than `CANDIDATE_UNTESTED`.

| v1 (sealed) | v2 | Class |
| --- | --- | --- |
| A control window can refute but never confirm | A divergent control screen is a **hypothesis source**; it neither refutes nor confirms. `interpret_control` always returns `delivery_outcome: UNKNOWN` and refuses an identical-world relation. It has no way to enter `screen_spec` | hypothesis |
| R4 own-sight reach, labelled provable-impossibility | `X1`, a flag with `gating: False`; allied/radar sight and motion can falsify it | heuristic |
| R2 full-health price, always a failure | `H1`: a short 2x ceiling is `fail` only when the spec states reserve health is full; otherwise `unknown` (a damaged reserve is cheaper) | hard, conditional |
| R1 / R3 | `H3` no authored under-fill; `H2` attackers armed, non-ballistic, no range envelope | hard |
| (implicit) | `H0` public constants unchanged; `H4` the input contains a Defend protected asset (survival is a hypothesis, not a gate) | hard |
| paper_check fail = standing refusal | only a hard failure is `HELD`; `UNRESOLVED` if a hard gate is unknown | status |
| Only the ARM trace was an executed verdict | `executed_delivery_verdict` is issued only from a delivery arm's own complete trace | verdict |

The reviewer's wording patch is not applied to sealed files. Full text and the supersession map are in `outputs/contract_v2.json`. New hypotheses and heuristics added in v2: `X2` (reserve reach to attackers) and the capture outcome `PRICED_NOT_GENUINE` (priced frames but never Genuine, for example the asset was lost) so asset loss is no longer mislabelled.

## 2. Preserved ARM affordability negative (`outputs/arm_negative_preserved.json`)

Streamed from the pinned delivery arm's own Core trace (sha256 `4dabdf7ba407048617734cf7d0e1bb99d32174983f2d54f1e6be785113bcf4ed`, 67,491,091 bytes, terminal `complete`): 2,401 pairs, zero transfers, episodes or admissions. Largest effective demand 27.703853646914183 at tick 634, so the unchanged cap is 55.407707293828366 < cheapest live free reserve 69.0 (armpw); 0 price-ok frames; first armed current contact 544; first positive demand 600. All nine checks, including the match to `operations-scale/actual-audit.json`, pass. This negative belongs to that arm's own trace. It is not relaxed by anything below, and ARM is not re-tuned (a cheaper-reserve variant chosen from this outcome would be tuning from a sealed outcome).

## 3. The prepared candidate: core-medium, unchanged

Selection rule, declared before selecting (`candidate_screen.json`): among never-executed pinned prepared families whose hard gates pass, fewest landed attacker shots to the unchanged floor, then smaller required loss fraction. The preparer had read the sealed v1 report; the ordering uses only catalog arithmetic and is the same without it.

| Family | v2 status | Shots to floor | Required loss | Cheapest reserve | Cap at largest demand | Disposition |
| --- | --- | --- | --- | --- | --- | --- |
| arm-feature-mixed | passes hard gates | 5 | 0.1073 | 69 | 643.3 | executed, price-short in its own trace: preserved negative, not a candidate |
| **core-medium** | passes hard gates | **1** | 0.25 | 56.6667 | 226.67 | **primary** |
| legion-rare | passes hard gates | 7 | 0.4167 | 300 | 720 | secondary, not proposed first (`candidate_legion_rare.json`); guardian unchanged, no widening |

### Demand and gap arithmetic (public catalog, computed not observed)

Defend: two corak (56.6667 each), desired 113.3333, so initial gap and effective demand are exactly 0 (no authored under-fill). Reserves: three corak 56.6667 at full health. Attackers: three armrock, 157 per shot, no armour override in the catalog (`damage_by_armour` empty).

- effective = max(0, max(0, desired - joined) - pending). The unchanged floor is 0.5 x cheapest candidate = 28.3333, equal to half of one corak's value = 140 HP of 280.
- One landed shot on one corak: loss 157 x 56.6667 / 280 = 31.7738 (f32 health division: effective 31.773808896541595). 31.7738 >= 28.3333; cap 2 x 31.7738 = 63.5476 >= 56.6667; exactly one reserve is admitted (credited 56.6667 <= cap). Margin 17 HP (12 percent).
- Boundary: 139 HP refuses (`MinimumGap`), 141 HP admits. Exactly 140 HP misses the floor by one ulp (28.33333333333333 vs 28.333333333333332) and is refused.
- Two shots on one corak (dies): effective 56.6667, cap 113.3333, one reserve. One shot on each: 63.5476, cap 127.0952, one reserve. Every member dead: 113.3333, cap 226.6667, two reserves. Pending value is subtracted after an admission, so a second reserve needs a further 28.33 of new demand.
- Full table: `outputs/candidate_core_medium.json` (`shots_table`, `scenarios_with_boundary_rows`).

### Unchanged requirements (all kept)

Cap 2x and floor 0.5x (`reserve_policy.rs:213`, `:177`), batch 4 (`reserve_delivery_types.rs:8`), Defend asset cap 256 with origin recovery only (`reserve_runtime.rs:425`, `terrain_route_guards.rs:162`), exclusion range+48+error (`reserve_runtime.rs:412`), endpoints anchor plus 8 bearings at r=64 and 112 within 128 (`reserve_delivery_geometry.rs:559-575`), remembered/ghost contacts refuse (`reserve_runtime.rs:402`), body-radius threat disks. Mission obligations: Raid platoon (corstorm, desired 129.1667) retained, protected holdback for Raid (`reserve_policy.rs:244`), Defend needs a live asset. Ownership and ACK: Join credit needs owner and epoch advance, reset ACK before the first Move, stop ACK, two own-pose confirmations at least 15 ticks apart within 128. Pressure means a current armed contact, observed enemy fire and member HP loss within 120 ticks inclusive, positive observed demand and live Defender and asset. All 11 source files are clean against git HEAD `81585c43` (`pins.json`).

### Guard geometry (model upper bounds) and authored timing

armrock ring 523 (range 475 + 48). First anchor distance with an open endpoint: 410.999 aligned, 417.765 worst of nine bearings; usable band 57 to 64 wide. All three reserves start 272 to 288 from the asset, beyond the 256 cap, so they need the radial ingress. Authored straight-line arrival of the attackers at firing range is tick 430 to 432 (spawn x=700, 1,200 from the defenders); reserve ETAs to the defender centroid are 156 to 160 ticks. These are AUTHORED/DERIVED values (no terrain, stopping, target choice or attrition) and are never evidence of pressure, sight, delivery or fire.

### Hypotheses the candidate's own capture must answer (`capture_plan.json`)

H_ASSET_FIRST (control world: asset lost at 665 before demand turned positive at 743; used only as a question), H_TARGET_CHOICE, H_GUARD_BAND, H_PLANNING_CADENCE, H_SIGHT_HEURISTIC (X1 flags armrock sight 380 < 417.8), H_SUPPORT_REACH (X2 flags corak 215 <= ring 523). The control summaries produced `HYPOTHESES_RAISED` and `delivery_outcome: UNKNOWN` for all three families (`control_hypotheses.json`); the retained ARM v8 pair differs from tick 1 in 2,400 of 2,401 frames (max displacement 90.86), which is why a control cannot stand in for the delivery world.

## 4. Matched controls and identities (`controls.json`)

Candidate: `runs/ach-ready-reinforcement-20261103/pressure-inputs-v1/core-medium-delivery.json`, sha256 `4a22c8732aa7cfe80f804d1a8f1eef6f4a498a80b7675452bf872e4a6ae216bf`, 7,109 bytes, canonical `d41c728ee0a643d886bd538ea511d73dd67545b2295b1e9c4b49381dbdf7f73e`. Catalog `96a539b38a47afbccb318093345ac6d2e8b5b11d7c389672993971f6cbdf977b`; map-clear `9cf01242e2ea4646851fd9489f3ff78541ac845255591e96a06b31c3698ad0d3`. All consumed identities, with byte counts, are in `outputs/pins.json`; vendored sealed copies (byte-identical): model `64cd84ce...`, family `63870a79...`, screen `89d9ff2e...`, refusal tests `34fcfcf8...` (full values in `vendor/` and the manifest).

| Control | sha256 | Only difference from the candidate | v2 contract status | Expected if ever executed |
| --- | --- | --- | --- | --- |
| fixed allocation (pinned) | `678c61c2c31b62c317ff0fc57145c55a72e9577c26fe530d2b90865b1b823edf` | `allocation` fixed instead of reserve_by_delivery_v1 (and name) | n/a (divergent proxy world) | no ledger; outcome comparison only |
| quiet | `8fa34ec71d1e9a4e31730c50ff9241002a57621de0d20f0006b814dcc056b9c8` | the three `attacker-*` spawns dropped | HELD (H2: no attackers) | NO_PRESSURE, zero admissions |
| price negative | `7d1a5064cbb7683eff9132fb6ab12020dbb402bee35a7e973134d65fcccab402` | reserves -> corpyro (250, cheapest armed mobile above 2 x 113.33) | HELD (H1: 226.67 < 250) | zero admissions even with every member dead |
| guard negative | `5a05fe5c568461b868834de40104b4192f5a19a50886ce0a735dacff48828cc7` | attackers -> armart (ballistic Cannon) | HELD (H2) | priced frames are GuardUnknown: PRICED_NOT_LAWFUL |
| authored under-fill negative | `e266c5e34cbef85920e371cfbf04158082ef785f1e6842de083f2a93d194f1c3` | Defend desired 113.33 -> 170.00 | HELD (H3) | reserve admitted at tick 0 from the authored deficit; class AuthoredOnly, not pressure |

The four derived inputs are written under `outputs/derived_inputs/` as definitions with identities only: not registered, not native candidates, never run, engine compatibility (movement class, occupancy) unverified.

## 5. Bounded future capture and accounting (planning only)

`outputs/capture_plan.json`: nine-outcome ladder (`CAPTURE_INCOMPLETE` first and never a tactical negative; `NO_PRESSURE`, `PRICED_NOT_GENUINE`, `PRESSURE_NOT_PRICED`, `PRICED_NOT_LAWFUL`, `LAWFUL_NOT_ADMITTED`, `ADMITTED_NOT_JOINED`, `JOINED_NO_SUPPORT_FIRE`, `JOINED_WITH_SUPPORT_FIRE`); per-tick row schema extended with Defender HP, asset HP, pending value, guard reason and attacker anchor distances; counters in which authored-pressure frames are carried for accounting and ignored by classification; bounds inherited unchanged from the ARM window (2,400 ticks, 2,401 rows, 256-byte rows, 256 MiB per case, 20 GiB free, zero retries, stop on the first process, capture or pin failure). The minimum later pair would be the delivery and fixed-control cases; the four derived controls are decided by predicates and optional. Sizing blocker stated plainly: the ARM delivery replay exceeded its case cap and truncated, so without a complete replay the enemy-fire leg is Unknown and the case would be `CAPTURE_INCOMPLETE`. Root's zero-World retained-value count must size this before any registration. This packet selects no case and requests nothing.

## 6. Commands and results

All from `d:\code\BAR\adaptive-command-hierarchy`, `python -B`, Python 3.10.11.

| Command | Result |
| --- | --- |
| `python -B runs/ach-1258-v2/test_contract_v2.py` | 90 tests OK (38 new v2 tests plus 52 sealed v1 refusal tests reused from the vendored copy, minus the superseded PaperChecks class). Also OK from a scratch copy of the five source files with `-I` (portable) |
| `python -B runs/ach-1258-v2/mutation_check_v2.py --out runs/ach-1258-v2/outputs/mutation_report.json` | baseline 90 pass; **45 of 45** mutations fail the suite by assertion (same test count, no import/usage error, zero survivors) |
| `python -B runs/ach-1258-v2/prepare_v2.py` | exit 0, about 1 s; 210 embedded constants re-derived from the pinned catalog and inputs; ARM checks 9 of 9; sealed v1 manifest re-hashed 23 of 23 files with 0 mismatches; two consecutive runs gave byte-identical outputs |
| `python -B runs/ach-1258-v2/manifest_v2.py` then `--verify` | writes and verifies `MANIFEST.json`; the verify result is stated in the hand-off, not here |

Mutations (45): all 32 sealed rule-mirror loosenings (cap 3x, floor 0.25, batch 8, asset cap 512, exclusion margin 0, anchor reach 192, windows 240, Join interval 0 and radius 512, recovery tolerance, f64 health, Unknown as 0, pending ignored, min ranges skipped, ballistic/envelope allowed, non-current contacts ignored, splash/error ignored, holdback skipped, authored as observed, remembered as current, unknown fire as true, Join without reset ACK/epoch advance/on authored arrival, pre-join support fire, pin check skipped, planning ignored, asset cap skipped, Defend without asset, unknown damage as unarmed) plus 13 contract mutations, including the two Root named: `r4_necessary_gate` (R4 re-introduced as a hard gate; killed by 7 tests) and `control_divergence_refutes` (divergent control treated as refutation; killed by 2 tests). The others: reserve-reach re-introduced as a gate, a control window as confirmation, a control reported as an executed delivery, full-health price necessity with no health assumption, ballistic attackers, under-fill or a missing asset allowed, a candidate reported as an opportunity, authored frames counted as observed, an incomplete capture classed as a negative, and an executed verdict from an incomplete trace.

## 7. Files written

`agent-board/ACH-1258-report-v2.md`; under `runs/ach-1258-v2/`: `ach1258v2_contract.py`, `ach1258v2_candidate.py`, `test_contract_v2.py`, `mutation_check_v2.py`, `prepare_v2.py`, `manifest_v2.py`, `MANIFEST.json`, `vendor/` (four byte-identical copies of sealed v1 files, read-only reuse), `outputs/` (pins, sealed_v1_verification, contract_v2, candidate_screen, arm_negative_preserved, candidate_core_medium, candidate_legion_rare, control_hypotheses, controls, capture_plan, mutation_report, and four `derived_inputs/*.json`). Nothing else was edited.

## 8. Not run

No Cargo, World, native process, training or optimizer; no commit or push; no edit to `crates/**`, the board index, task pages, frozen artifacts, the sealed packet or the review intake. No script from another run directory was executed (the sealed model, family, screen and tests are vendored copies; the sealed outputs and manifest were read and hashed as data). A single command that included the sealed packet's own `manifest.py --verify` was denied by the harness before it ran; the check was replaced by the preparer's read-only re-hash. No native allowance was requested or reused.

## 9. Limits and failures stated plainly

- Not an observation. Every candidate number is computed from the pinned catalog; the candidate's delivery outcome, asset survival, target choice, guardian band, planning window, Join and support fire are all Unknown until a delivery arm's own complete capture.
- Selection transparency: the sealed control outcomes were known to the preparer. No input byte, price, threshold, spawn, sensor, health or guardian parameter was changed or chosen from them, and the candidate is the unmodified pinned input; the control findings enter only as named hypotheses. A variant with a more durable asset would be tuning from a sealed outcome and was not made.
- Support fire is likely weak for this candidate: a corak reserve (range 215) at any legal endpoint sits outside every armrock ring (523), so `JOINED_NO_SUPPORT_FIRE` is the heuristic expectation unless units move. LEGION's legrail (ground range 650) out-ranges the ring but needs seven landed shots (41.67 percent of Defend value).
- The ARM family also shows `CANDIDATE_UNTESTED` under the hard gates: the screen cannot see the executed negative, which is a separate verdict from its own trace.
- The rule mirror is necessary-only and inherited unchanged: no terrain, bodies, motion spread, requalification, ACK transport or ownership transfer; f32 cosine can differ by one ulp. Armour-class damage tables beyond the catalog's empty `damage_by_armour` were not read, and `sensors` (4096) is applied only to catalog-less fixture units (`runner.rs:466-481`), so the catalog sight 380 stands for X1. Demand from the Raid mission is not modelled: the Raid member (corstorm at 2790,1050) is far from the attackers' spawn (x=700) and its enemy target is an unarmed armlab, so Raid pressure is assumed absent; that is an assumption, not a verified fact.
- `pins.json` board-doc entries record pages as read; other agents edit them, and they feed no number.

## 10. Recommendation for Root

Accept the corrected contract as the successor screening policy. Treat core-medium as a prepared, untested candidate and the executed ARM negative as final for that arm. No registration follows from this packet: any finite qualification proposal is Root's separate decision and must first size a complete replay, state H_ASSET_FIRST and H_SUPPORT_REACH as expected failure modes, and keep every cap, guard and obligation unchanged. ACH-1103 stays blocked until such a proposal is separately accepted.
