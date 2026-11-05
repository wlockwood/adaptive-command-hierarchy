# ACH-1105 report: opening fitness scorecard and defense-placement baseline

Author: Claude, 2026-10-26. Read-only review: source reading plus arithmetic. No product source, data, Cargo, native run, simulation outcome, training change or old-artifact mutation; this is the only file written. Labels: **verified** (read from BAR/MiniBAR/ACH source this session, not executed), **computed** (arithmetic from verified numbers), **proposal**, **unproven**.

Inputs: [ACH-1104](ACH-1104-five-minute-opening.md), the [opening spec](../../design-docs/ACH-Five-Minute-Opening-Spec.md) and [plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md), the [terrain/outpost plan](../../design-docs/ACH-Terrain-Outpost-Plan.md), [ACH-1052](ACH-1052-report.md), [ACH-1087](ACH-1087-outpost-readiness.md), [ACH-1106](ACH-1106-report.md), [ACH-1073](ACH-1073-elevation-range-mechanics.md), [ACH-1071](ACH-1071-report.md), [ACH-1056](ACH-1056-report.md), the [ACH-1109 catalog export](ACH-1109-report.md), and MiniBAR `engine.rs`, `world.rs`, `score.rs`, `model.rs`.

## 1. Answer in brief

1. **Score a vector, never a scalar, and never from the placement heuristic's own coverage number.** Section 4 lists 17 components in two channels (7 actor-legal, 10 referee): *actor-legal* (what a controller may see and be trained on) and *referee* (omniscient, evaluation only). Coverage and "defensive strength" are diagnostics that explain outcomes; the outcome that counts is what an actual attack does to protected assets.
2. **Cheap local cover is a real competitor, not a strawman.** An `armllt` costs 85 metal / 680 energy and 8 commander-seconds, about 4 percent of the discretionary metal in a plausible 300 s build (section 2.3). A concentrated battery is judged on the same budget, builder time and attacks, and an unattacked outpost is charged its tax.
3. **The commander can build exactly one ground defense: `armllt`.** Beamer, HLT, Dragon's Claw and the plasma `armguard` need a constructor (`armck`). `armguard` is 1,250 M / 12,500 E / 19,300 build time (64 commander-seconds, 241 `armck`-seconds), has 455 sight against 1,220 range, and 12,500 E is 417 s of the commander's own energy. It is a late optional branch, not a five-minute default.
4. **Elevated plasma earns nothing for being high.** Height matters only through three real native paths (height-aware cannon range, terrain clearance of the shot path, sensor line of sight), and the first of those is default-off. The ACH-1109 export also keeps only `armguard`'s low-trajectory mode, so the lob-over-ridge benefit is currently unavailable (section 6).
5. **Three phasing options** (section 7). Recommended: a measurement-first path (scorecard and instrumentation, then an isolated defense-posture tournament against a scripted attack suite on a fixed economy, then fold into the Stage C opening). The tournament is the cheapest honest test of the "1-2 LLT per cluster vs one choke battery" question.

## 2. Verified facts the scorecard must respect

### 2.1 What can be built, and what it costs (verified from BAR source at `138018b6`)

Metal / energy / build time. "Cmdr s" = build time / 300 (commander power); "ck s" = build time / 80 (`armck` power). Computed with the ACH-1109 helpers; see the reproduction note in section 9.

| Unit | Who builds it | M | E | Build time | Cmdr s | ck s | Health | Sight | Reach (nominal) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `armllt` | commander, `armck` | 85 | 680 | 2,400 | 8.0 | 30.0 | 620 | 494 | beam 430 |
| `armbeamer` | `armck` only | 190 | 1,500 | 4,800 | 16.0 | 60.0 | 1,430 | 475 | beam 490 |
| `armhlt` | `armck` only | 440 | 4,700 | 11,300 | 37.7 | 141.2 | 2,600 | 494 | beam 620 |
| `armclaw` | `armck` only | 340 | 1,600 | 4,650 | 15.5 | 58.1 | 1,330 | 440 | lightning 430 |
| `armguard` | `armck` only | 1,250 | 12,500 | 19,300 | 64.3 | 241.2 | 3,050 | 455 | plasma 1,220 |
| `armrad` | commander, `armck` | 60 | 630 | 1,140 | 3.8 | 14.2 | 180 | 680 | radar 2,100 |
| `armdrag` | commander | 8 | 0 | 255 | 0.8 | 3.2 | 2,800 | - | none |
| `armmex` / `armsolar` / `armlab` | commander | 50 / 155 / 500 | 500 / 0 / 950 | 1,800 / 2,600 / 5,000 | 6.0 / 8.7 / 16.7 | | | | |
| `armpw` / `armflea` / `armrock` / `armwar` | `armlab` (lab power 150) | 54 / 21 / 120 / 270 | 900 / 300 / 1,000 / 3,100 | 1,650 / 800 / 2,010 / 4,200 | | | 370 / 60 / 720 / 1,590 | 429 / 600 / 380 / 380 | 180 / 140 / 475 / 325 |

Menus: the commander's source menu has 26 entries (sparse, `[19]` absent). Its ground defenses are `armllt` and `armdrag`; `armrl` (anti-air) and `armdl` (torpedo) are not relevant to a land opening. `armck` adds `armclaw armllt armbeamer armhlt armguard`. **Not every plasma cannon is commander-buildable or useful in five minutes.** Cortex `corpun` also needs `corck`; Legion `legcluster` depends on the cluster-munition gadget MiniBAR rejects (ACH-1106).

Nominal DPS from the export is damage over reload; I do not trust it for beam weapons (`armbeamer` exports 26.6 damage at 0.1 s). Use attack outcomes, not these numbers, to compare weapons.

### 2.2 The economy that limits what any score can mean (verified source, computed bounds)

- Commander: 2 M/s and 30 E/s. Solar: 20 E/s for 155 M and **0 E**. Mex: `0.001 x yield` M/s (2.0 on the ACH-1109 flat map), 3 E/s upkeep. The commander-only no-build control has nonzero income: 1,600 M and 10,000 E of stock plus generation over 300 s.
- **Metal limits structures; energy limits units.** Upper bounds over 300 s assuming 2/4/6 mexes online from t=90 s and 2/3/4 solars from t=60 s, after one lab, one `armck`, a radar and the mexes/solars: about 1,360 / 1,945 / 2,530 M and 14,160 / 16,700 / 19,240 E remain. That buys at most 16-30 `armllt` by metal, but only 15.7-21.4 `armpw` by energy (900 E each) against 25-47 by metal. The bounds ignore storage caps (overflow is lost), builder time, travel and stalls, and one lab (power 150) cannot make more than about 27 `armpw` in 300 s regardless. They are ceilings, not predictions.
- **Builder time is the scarcest resource early.** The commander has 300 build-seconds of capacity per 300 s of game; a lab costs 16.7 of them, a mex 6, a solar 8.7, an `armllt` 8. Any fitness comparison must charge builder-seconds (and idle builder seconds) to defenses and economy alike; the existing `EconomyOutcome` has `idle_builder_seconds` and `stalled_build_power_seconds` for this.
- **Existing "value" functions use a fixed 60:1 energy rate** (`model.rs` `resource_value`, `ach-minibar` `evaluation.rs`, `ach-train` `reward.rs`: `metal + energy / 60`). The spec forbids a fixed exchange, and the opening economy contradicts it (the commander makes 15 E per metal; a solar turns 155 M into 20 E/s). Do not reuse that value for army or defense strength in this milestone; keep metal and energy as separate columns.

### 2.3 What an armed structure can actually do in MiniBAR (verified source)

- **Targets:** automatic acquisition accepts line-of-sight, radar and sonar contacts (`world.rs::automatic_target_candidate`), so structures can fire at radar dots, with the radar position error model in `sensors.rs`. A long-range structure is useful only when something sees its targets: `armguard` sees 455 of its 1,220 reach, `armhlt` 494 of 620. `armrad` is cheap (60 M / 630 E) and reaches 2,100, so a defense plan that omits sensing for a long-reach weapon is miscounted.
- **Terrain:** every shot checks terrain clearance along its flight path (`engine.rs::terrain_clear_for_flight_path`) and counts `blocked_terrain` per side; friendly units also block (`blocked_friendly`). A hill therefore changes real firing opportunity, and it is measurable.
- **Range:** nominal horizontal range is the default. Recoil's height-aware cannon envelope is opt-in per weapon (`range_model: recoil`, ACH-1073) and the ACH-1109 catalog does not enable it. Beams get no downhill bonus.
- **Existing referee counters:** per side `FiringStats` (`armed_units`, `units_fired`, `ready_checks`, `blocked_terrain`, `blocked_friendly`, `blocked_resources`, `shots_fired`) and `SideScore` (`damage_dealt`, `damage_received`, `enemy_value_destroyed`, `surviving_value`, `key_units_*`). They are per side, not per structure, and use the 60:1 value above. Per-structure shots, first-contact tick, and per-extractor generation need new instrumentation (the spec already asks for the last).
- **Sight:** line of sight is sampled terrain every 32 units (ACH-1056). A defense on a plateau is blind to anything below the edge unless a unit looks over it; the same rule makes a hill a good sensor only with real geometry.

## 3. The failure modes the user named, and how the scorecard closes each

| Hazard | How it would be gamed | Rule |
| --- | --- | --- |
| Total-income and rate double reward | Reward integral and rate both: a mex built early pays twice | Reward only the **generated-metal integral** (gross, split by source). Rate is a diagnostic and a held-out predictor of future capacity, never summed into a reward. Report overflow separately; a full store still counts as generated. |
| Free initial bank | Reward stock at the end, or spend the 1,000 start and call it income | Exclude initial stock. Report spent and **idle capital** (banked at horizon) separately; banking earns nothing. |
| Refunds, cancel loops | Build, cancel, rebuild to inflate throughput | No refund channel; cancel charges sunk spend (verified `cancel_project`). Count jobs started per asset; a job that ends canceled or orphaned adds sunk cost to the loser's column. |
| Spam | Reward the number of structures or units | No count-based term. Strength is demonstrated by an attack, never by quantity. |
| Source-cost-only strength | Treat 54 + 900/60 as combat power | Cost is a **budget** column. Army and defense strength are measured outcomes (section 5); a cost proxy may appear as a labeled secondary column only. |
| Overbuilding at quiet outposts | Towers at an outpost nobody attacks look free | Pair every defended case with an unattacked twin. The tax (metal-integral and army lost versus the no-defense control with no attack) is reported next to the benefit; both must clear their gates. |
| Direct hill rewards | A bonus for altitude | None. A hill site is chosen only if a paired same-cost flat site is worse in coverage and in attack outcomes (section 6). |
| Total-loss events | Commander or lab loss hidden | Commander, factory and builder losses are explicit columns; commander loss is a recorded catastrophic event, not a game-end rule (spec). |
| Omniscient oracle | Place defenses using the attacker's real route | The actor sees public terrain, its own assets and legal contacts. The referee may compute true avenues for evaluation only, in a separate channel. |

## 4. The scorecard (proposal): two channels, one record per side per checkpoint

Record at 60 s steps (60 ... 300) plus the horizon, as the spec requires. Metal and energy stay separate in every row.

### 4.1 Actor-legal channel (inputs and training signal source)

Computed only from the controller's own state and legally observed data. No enemy stock, hidden project or occupancy.

| Component | Definition | Notes |
| --- | --- | --- |
| A1 own metal generated | native generated metal integral, split commander / extractors / other | gross; initial stock, refund, transfer excluded; includes overflow, reported apart |
| A2 own energy health | generated, upkeep, overflow, unmet demand, stalled-build seconds | no metal-energy conversion |
| A3 own spend and idle capital | cumulative spend by class (economy, production, defense, army), bank at checkpoint | defense spend is one class, not a bonus |
| A4 builder utilization | busy / idle / traveling / stalled seconds per builder, failed and unresolved jobs | reuses `EconomyOutcome` and opening job states |
| A5 own roster | completed and surviving armed mobile units by role, own losses by role | counts and health, not cost-weighted strength |
| A6 own armed-structure posture | per structure: definition, position, reach, arc, sensor support, ticks with a legal contact in reach | descriptive; not a reward |
| A7 observed contact outcomes | engagements the controller itself saw (enemy seen, own asset hit) | legal only; references actor-visible events |

### 4.2 Referee channel (evaluation, selection gates, never training inputs)

| Component | Definition | Instrumentation status |
| --- | --- | --- |
| R1 productive extractor uptime | per extractor active and powered seconds; first-income tick | requested by the spec; not in native yet |
| R2 asset retention under attack | for each protected asset (extractors, lab, constructor, commander): alive at horizon, productive uptime, time of loss | derivable from events; needs asset ids on the case |
| R3 inflicted trade | enemy value destroyed, split metal / energy, by victim class | `enemy_value_destroyed` exists but uses the 60:1 value; need split columns |
| R4 own losses | metal and energy lost by class: commander, factory, builder, static, mobile | extend `LossLedger`; it currently reports Combat only |
| R5 response and engagement | tick of first hostile contact within each asset's cover, first defender shot, time to local superiority | new per-structure and per-unit first-shot counters |
| R6 firing opportunity | per structure: ready checks, shots, `blocked_terrain`, `blocked_friendly`, no-target ticks | per-side counters exist; need per-structure |
| R7 coverage truth | fraction of the *true* attack route inside any defense's actual firing region (range, arc, terrain clearance) | referee-only diagnostic to compare against the placement heuristic's belief |
| R8 counterfactual deltas | R1-R6 minus the matched no-build, no-defense, local-defense and main-battery controls | computed in the harness |
| R9 stage-conditioned outcome | R2-R5 conditioned on what was true at the checkpoint (assets built, enemy composition seen) | pre-registered conditions, not post-hoc |
| R10 integrity | illegal ownership events, observer leaks, unresolved receipts, duplicate projects | gates, not scores |

Army strength and defensive strength, as the user named them, map to **A5/R3/R4** and **R2/R5/R6** respectively: surviving mobile roster plus its measured trades, and assets and income retained under a real attack. Neither is a cost sum.

## 5. Real attack-based defense qualification (proposal)

Placement quality is shown by attacks it faces, not by its own coverage score.

**Frame.** A fixed economy snapshot (so economy variance does not pollute the comparison) or the full Stage B opening, a defender with a pre-registered budget `B = (M, E, builder-seconds)` spent among postures, and a scripted attacker from the same unit pool. Attacker size is set in metal and energy **separately** (for example 50 / 100 / 150 percent of the defender's defense spend in each resource), not as one combined value.

**Postures, spend-matched in M and E within a declared tolerance, or reported budget-normalized:**

| Id | Posture |
| --- | --- |
| P0 | no defense (control) |
| P1 | one `armllt` per extractor cluster |
| P2 | two `armllt` per cluster, mutually supporting |
| P3 | main choke battery of the same total spend (LLT; Beamer/HLT only if `armck` and budget exist) |
| P4 | mixed: one `armllt` per cluster plus a smaller choke group and a radar |
| P5 | optional: constructor-built `armguard` on an elevated or a matched flat site plus radar (Stage D; section 6) |

**Attack cases** (each also run unattacked as the twin): single-cluster raid; attack through the choke; split attack on both; late attack; a decoy case where the cheap cluster is hit while the battery faces the wrong lane; a fortress-versus-economy-only pairing; and a flat-terrain parity control with identical forces whose final-state hash must match.

**Measure per case:** R2 retention, R3-R5, R6, and the A-channel economy cost. A posture is *useful* only if (a) it improves R2/R4 against attack by more than the no-defense noise floor and (b) its unattacked twin shows an economy tax within the declared margin. Mirrored sides, 2 seeds minimum, perturbation twin for the noise floor (ACH-1071's lesson: one deterministic run per cell cannot qualify or disqualify a feature, and unit-count losses alone hide health and resource effects).

Thresholds are placeholders for root to set before any outcome; I have not tuned them on any data.

## 6. Defense placement without an omniscient oracle (proposal)

### 6.1 Value, avenues, coverage (all computable from legal data)

- **Asset value** is *future contribution*, not source cost: extractor = yield x remaining horizon (metal) and 3 E/s upkeep it consumes; lab = remaining production capacity; builder and commander = their build-seconds and replacement cost. Keep metal and energy apart.
- **Avenues** are routes over public terrain from possible threat origins to the asset, per movement class in the *disclosed enemy catalog* (Armada vs Armada makes the faction pool public). Start positions and map edges are priors; scouting updates them. An inaccessible approach is excluded only for a class that the public mask proves cannot enter it; "all-terrain" is never inferred from a name (terrain plan).
- **Coverage** of an asset on an avenue is the portion of the final-approach segment inside the *effective firing region* of a placed or candidate defense: nominal range, or the height-aware envelope only when that mode is enabled, minus arc limits and terrain-blocked shot paths, minus unsensed ground (needs sight or radar). Use the same `range_envelope` and sampled-terrain rules the native uses so the heuristic cannot believe in shots the engine blocks.
- **Redundancy:** credit coverage multiplicity only up to a small declared cap (a candidate: second defender at half weight), so overlapping towers are not rewarded for existing. The cap is a policy parameter calibrated by the attack results, not a source fact.
- **Marginal value** of a candidate = coverage-weighted asset value gained per marginal (M, E, builder-seconds), compared on the **same footing** with the best alternative use: another mex (payback), a solar, a unit. Report the Pareto set of (coverage gain, economy foregone, builder time), not one number.

### 6.2 Deterministic candidate generator (the bounded baseline)

For each asset cluster: enumerate positions on rings of 120-220 units around the cluster centroid, snapped to the native 16-grid (even footprints to multiples of 16, odd to 16k+8, verified), reject public-occupied or unreachable-for-the-builder sites, and keep the 0, 1 and 2-tower sets with the highest weighted coverage subject to mutual support. For a choke: n towers on the defender's side of the exit covering both lanes with multiplicity 2. All sets enumerate in a fixed order, ties broken by seed, with logged reasons. Native placement stays authoritative; a rejected site yields a coarse non-disclosing failure (spec).

The generator emits candidates and their cost columns; a policy (hand-written first, learned later) chooses among them under the shared budget. It never decides alone.

### 6.3 Elevated plasma / MRPC

- **What is true now:** reaching `armguard` needs an `armck`, a ~65 s commander-equivalent of build capacity (241 s of one `armck`), radar for targets beyond 455, and 12,500 E plus 1,250 M. In the section 2.2 bounds that is 64 percent of the metal and 75 percent of the energy left in the middle case (1,945 M / 16,700 E), before any army, so expect it to be optional and rare inside five minutes.
- **What gives a hill value:** (1) cleared shot paths over ridges (`blocked_terrain` falls); (2) sensor view from the plateau; (3) *only if enabled* the downhill range gain of the Recoil envelope; (4) denial of access to an enemy movement class. None of these is "height".
- **Current export limit:** the ACH-1109 catalog exports `armguard`'s priority (low-trajectory) mode only, because BAR's smart-select fires exactly one of the pair. A lob over an obstruction is unavailable, which weakens the case for elevated plasma specifically; whether to add a native mode switch is a root decision.
- **Qualification:** paired same-cost placements, hill versus a matched flat site at equal or shorter distance to the protected asset. Report coverage of the true route, `blocked_terrain`, shots, and the section 5 attack outcomes for both. A hill earns no credit if its shots are blocked, its construction access is unreachable, or it protects nothing of value.

## 7. Options (root to settle with the user)

| | **Option 1: measurement first (recommended)** | **Option 2: isolated defense tournament** | **Option 3: integrated opening league** |
| --- | --- | --- | --- |
| Scope | Scorecard schema, instrumentation requests, deterministic candidate generator, then the section 5 suite on the Stage A/B economy | Prebuilt fixed-economy fixtures; section 5 postures and attacks only, no opening to build | Both sides run complete controllers (Stage C), versions compete, defenses are one decision among many |
| Pure/Python deliverables first | schema + validator, generator + tests, attack-suite manifest | attack-suite manifest, spend-matching tool, the same schema | league manifest, version identity, pairing tool |
| Native need | per-structure counters, per-extractor generation (spec), asset ids in cases | same counters; no builder pipeline | everything in Stages A to C |
| Acceptance | schema validated by tests; generator reproduces; suite pre-registered; noise floor measured before any claim | posture ranking with noise floor, tax and benefit both reported | Stage C gate plus version-pair outcomes, side swaps, held-out layouts |
| Risk | slower to first answer | ignores builder opportunity cost unless charged explicitly (charge builder-seconds and travel as costs) | any placement signal is confounded by everything else |
| Native calls (proposal, outside the registered 48) | pilot 24 compact: 4 postures x 3 cases (quiet twin, cluster raid, choke push) x 2 mirrors x 1 seed; full 64: 4 postures x 4 cases (quiet + 3 attacks) x 2 mirrors x 2 seeds | same 24 / 64 | per Stage C budget; far more |

The spec's Stage D allocation is 8 calls, which cannot answer the posture question; a pilot beyond it is a **new budget decision** for root and the user. No call count here is authorized. Recommend Option 1 and run the Option 2 suite inside it once Stage B delivers a working economy, with Option 3 reserved for the league.

## 8. Interfaces and the league (proposal)

- `DefenseCandidate { id, kind, asset_ids, site, definitions, cost_m, cost_e, builder_seconds, coverage[], reason }` from public data, versioned.
- `OpeningScorecard v1 { actor_legal{...}, referee{...}, checkpoints[], controller_manifest }`; the manifest freezes economy, Operations, Quartermaster, platoon/unit weights, catalog and map hashes, native build, observation and reward versions (spec).
- Evaluation harness: paired mirrored starts with matched usable resource yield and approach opportunity; whole layouts, opponent versions and attack timings held out; checkpoints and stage-conditioned outcomes registered before outcomes; the league never ranks a version by its own placement score; selection uses cross-version attacks and the counterfactual controls.
- Selection gates (the order matters): integrity (R10) clean; commander survival not below the control; economy not worse than the economy-only control by more than the declared margin when unattacked; against attack, retention and own-loss improvement above the noise floor; no regression in the failure families already on record. Pareto-compare on R1-R5; no scalar weight is chosen here.

## 9. Fidelity and limits

| Aspect | BAR/Recoil | MiniBAR / ACH now | Effect on this scorecard |
| --- | --- | --- | --- |
| Cannon range | height-aware envelope | nominal; envelope opt-in per weapon (ACH-1073) | hill value understated unless enabled |
| `armguard` fire modes | priority/backup smart-select | priority only (ACH-1109) | no lob over obstructions |
| Commander explosion on death | `commanderExplosion` damages neighbours | not exported | commander loss under-penalized in trades |
| Passive heal, damage modifier, capture | present | omitted | structure durability differs slightly |
| Sight | engine LOS | terrain sampled every 32 units | small boundary effects (ACH-1056) |
| Radar | engine accuracy model | `sensors::radar_position` error model | artillery vs radar dots is an approximation |
| Resource value | none | `metal + energy/60` | do not reuse (section 2.2) |
| Extractor radius | map-defined | 500 fallback | node/mex placement is an approximation |
| Assist, repair, reclaim, nano turrets | present | not in the initial opening | excluded from this scorecard |
| One-run-per-cell results | n/a | deterministic | variance unknown without perturbation twins |

**Not verified:** that structures auto-fire as intended in the new opening runner (a Stage B gate), per-structure counters (do not exist), actual native cost of the proposed suite, and the beam DPS figures. No outcome was computed. The section 2.2 bounds are arithmetic and assume stalls never occur.

**Reproduce the section 2.1 and 2.2 numbers (read-only):** import `tools/prepare-opening.py` with `importlib`, call `locate_sources` for the listed names, then `prepare_from_replays.unit_entry(name, raw, {}, set(names))` for each (MiniBAR scripts on `sys.path`). Costs and times are exact; the bounds are `stock + commander + mexes*2*(300-t) ...` as stated.

No implementation is authorized by this report. Root settles scope with the user.
