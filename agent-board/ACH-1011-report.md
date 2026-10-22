# ACH-1011 report: evasive scouting, explicit reconnaissance and chaff jobs

Owner: Claude (sub-agent). Date: 2026-10-21. Main tree base: `dc3336f` (qualified 995 product source; 1008/1009 untouched). Everything below was built and measured in an isolated copy under `runs/ach-1011/` (git-ignored). The main tree is unchanged except this report and my own `index.md` row.

## Verdict

An opt-in, default-off role-aware scouting layer is implemented, tested and delivered as a portable patch. In the six curriculum raids that already contain a Tick scout (`recon-side-0`), the current controller loses that scout in 30/30 runs (dead by tick 115-364, mean of case means 180). With an explicit reconnaissance job the scout survives 30/30 runs with 0 HP lost, never enters a direct/fast weapon's reach, keeps surveying for the whole episode (1.6-3.4x more ground covered, 1.6-4.5x fewer orders per minute) and finds about the same share of the enemy roster. The price is lower continuous observation (the dying current scout watches 76-100% of its short life, the evasive scout 17-59%) and no consistent gain in contact freshness. Jitter is NOT shown to help: a fixed-radius, fixed-direction orbit inside the same safe set survives equally (no scout was hit in either) and observes equal or longer in 9 of 12 non-corner cases. A scout starting inside a pincer in a map corner dies in 5/5 runs under every variant (retained failure). No training, reward, default, mission-goal or referee-knowledge change was made; nothing is promoted.

Deliverable status: all four stages are complete and verified (trace + proposal, opt-in implementation with identity/disclosure, TDD tests, matched native comparisons with replay inspection). Known scope gaps are listed in section 9; most important are that the core has no terrain/passability facts (confinement is map bounds plus mission region) and that the safety result rests on MiniBAR units needing line of sight to fire.

## 1. Trace of the existing scout path (HEAD `dc3336f`)

There is no scout concept in the product. What exists is positional special-casing of "detached" units:

| Where | What it does |
| --- | --- |
| `crates/ach-core/src/observation.rs:33` | `UnitRole` is `Combat/Factory/Builder`. A Tick is just Combat. `OwnUnit` (121-131) and `UnitProfile` (38-52) carry range and speed but no sight radius; `Contact` (12-21) carries visibility, age and position error. |
| `runtime.rs:788-801` | Every Combat unit is put into a squad at the first step, in pairs by spawn order (`SquadId(len/2+1)`, line 792). Role, cost and speed play no part. |
| `runtime.rs:590-615` | Mission report/progress counts every member, so a lone scout drags force-loss and Reach progress. |
| `runtime.rs:1148-1421` | Execution tier: squad formation (`UnitExecutor.propose` 1196), Defend bound (`bound_defense_commands` 1209, `brains/platoon.rs:193`), assault navigation 1223, withdrawal navigation 1247, `CombatPositioner.process` 1348, scheduler submit 1402, drain 1456. A scout rides this same pipeline. |
| `brains/platoon_plan.rs:790`, `brains/sync_approach.rs:118`, `combat_positioning.rs:435` and `:1443` | Only position-based "detached" tolerances (near-tie margin for a distant unit, median-position cohort, comments). Nothing is role-aware and nothing keeps a scout out of weapon reach. |
| `combat_positioning.rs:501-520` | Own units not in the allocation are stationary reservations, so a moving scout would perturb stations. |
| `scheduler.rs:59-64` | `drain` rejects any mission-scoped destination outside the mission region; this is the authority backstop. `ach-minibar/src/commands.rs` maps `CombatIntent` to a native `Move` (no hold-fire). |
| `examples/bar-platoon-curriculum/provenance.json` | Each named raid spawns a Tick `recon-side-0` behind the enemy asset. The current controller treats it as a squad member. Measured: it runs west into the defenders and dies (section 6). |

Findings that shaped the design: (a) no role distinction exists to hang chaff on; (b) a scout in a squad is steered by formation code that knows nothing about weapon reach; (c) the snapshot has no sight radius, so observation geometry cannot be computed legally without a new fact; (d) the core has no terrain or passability input, and external-map scenarios must give authority over the whole map (`ach-minibar/src/runner.rs` validate), so confinement is map bounds plus mission region; (e) earlier reports 874/878/886 warn about stationary-ally assumptions and chord crossings, which is why scouts are removed from the platoon's view rather than steered inside it.

## 2. Proposal (bounded, role-aware, at the right level)

- Assignment is a parent decision at the platoon/operations tier: an explicit, time-bounded `ScoutJob { unit, Reconnaissance | Chaff, from, until, area }` (config, scenario spawn name, or `HierarchyBot::assign_scout_job/release_scout_job`). No definition, cost, speed or id rule infers a scout or chaff.
- Authority comes from the mission: a job is live only while the mission is active, non-terminal, before deadline/expiry, not Withdraw, and permits Reposition. Otherwise the unit returns to its squad.
- Execution is one shared unit-tier controller (`ScoutController`, owner `ControllerId(4)`), seeded per unit id; no per-scout learned brain, no unit-ID rule, no scenario coordinates.
- The platoon pipeline is given a snapshot with scouts removed, so scouts neither charge nor perturb stations, and the platoon is not held back.

## 3. Design (files in `runs/ach-1011/work`, lines refer to that tree and the patch)

- `crates/ach-core/src/scouting.rs`: `ScoutingPolicy`(Off/Evasive), `ScoutJob` (76), `ScoutingConfig` (101, `is_off` default, validated), `ScoutJitter`(On/Off control), `ScoutController::step` (466), `decide` (729), `build_threats` (643), `orbit` (945), `begin_peek`/`continue_peek` (1028/1073), `escape_with` (1180), `search` (1307), `survey_area` (588).
- `runtime.rs`: `BotConfig.scouting` (260, omitted when off), `SCOUT_OWNER` (356), `assign_scout_job` (465), `release_scout_job` (476), `sync_scouts` (492: ownership transfer with epoch bump, home squad, authority, `scout_assignment` events), initial-owner gate (956), platoon snapshot filter (1320), scout orders through the unchanged scheduler (1586).
- `observation.rs:85,89`: new optional `CombatProfile.sight_range` and `shot_flight_seconds` (skipped when zero). `ach-minibar/src/observation.rs:98,157`: filled from the BAR catalog (sight; fastest damaging shot's launch-to-impact time, ballistic high arc for artillery, 0 for hitscan/guided/unknown).
- `ach-minibar/src/runner.rs:23,68,595-723`: `ScoutAssignmentSpec` by stable spawn name (validated; policy must be Evasive; names must exist on that side).
- `ach-runner/src/artifacts.rs:129-175,290-`: `SCOUTING_CONTRACT = "evasive-scouting-v1"`, `scouting_overrides` in `manifest.json` and `metrics.json`; identity is bound by the serialized config; executor/bundle ids unchanged.

Decision ladder per scout, per execution tick (inputs: legal snapshot only):
1. Threats = every contact that is armed or unidentified. Keep-out = reach + both radii + position error + margin (24 + 12% of reach, x1.5 when wary) + threat speed x (1 s + cadence). Stale contacts add their reported error, capped at half own sight; mobile ones expire after 90 s, static ghosts never. Unidentified contacts get the longest known reach.
2. Escape when inside a keep-out or just damaged: least-exposure route to clear ground, dead-end avoidance, time-aware against a closing threat, never a token step, breakout instead of waiting when cornered.
3. Bounded peek then withdrawal only when safe sight cannot exceed the reach AND the threat is an identified slow unguided shell (flight at least 1 s) AND the scout is not damaged; hard (fast/hitscan/unknown) envelopes are never entered.
4. Orbit the most useful contact on a ring inside own sight (90%) and outside every keep-out with a clear straight route; seeded irregular radius (outer half of the band), leg 1.5-3.5 s, rare dwell-gated reversal; turn cost respected; per-contact dwell budget of 600 ticks, doubling rests, so no irrelevant target is orbited forever.
5. Else another target, then search (coverage grid, survey area = job area, mission goal region, or the neighbourhood of known contacts), then hold. Command throttling: at least 30 ticks between non-emergency orders, no leg under 48 units, one waypoint persists until reached/expired/unsafe.
6. Logs: `scout_assignment` (job, previous, from/until, authority, `inferred_from_definition:false`), `scout_report` (new/identified contacts), `scout_action` (mode, contact, ring, waypoint, persistence, clearance, nearest threats with reach/keep-out/age, fallback reason, area coverage).

## 4. Tests (isolated copy, TDD)

27 new tests: `ach-core/tests/evasive_scouting.rs` (15 controller), `evasive_scouting_bot.rs` (5 through `HierarchyBot`), `ach-minibar/tests/scouting.rs` (5), `ach-runner` identity (2).

| Required case | Test |
| --- | --- |
| lone defender | circles outside 245 (180 reach + radii + margin) for 2400 ticks, observed 90% of the dwell window, sweeps more than half a turn, radius varies, no pair of leg orders under 30 ticks, no hop under 48, order count bounded; seeded variation reproducible and seed-dependent |
| overlapping threats | every route of every order stays outside the union of both keep-outs |
| slow artillery vs fast/direct | Shellshocker numbers: bounded peek then withdraw, cooldown respected, time inside the envelope bounded; 700-reach hitscan-class sniper: never peeks, never re-enters; observable contact preferred over the unobservable one |
| insufficient safe sight | `insufficient_safe_sight` fallback logged in both of the above |
| contact loss | stale zone keeps the scout out of the last-known area, search resumes; mobile contact expires after 90 s, static turret ghost never, unidentified contact uses the longest known reach |
| map/terrain confinement | all waypoints inside map and mission region; cornered cases logged; corner pincer leaves at once with real legs. Terrain itself is not testable: the core has no terrain input |
| chaff assignment and release | chaff 0-300 stays squad-owned, label chaff then none; identical cheap unit with no job never touched; recon 0-300 then chaff 300-600 transitions logged; parent `assign/release` API; Withdraw mission suspends reconnaissance. Native: chaff 0-60 then recon is byte-identical to the current controller until tick 60 in 30/30 runs, first difference at tick 61 |
| mixed platoon | 1500 ticks: platoon orders and plan events are identical with and without the scout; scout orders never inside enemy reach, never pursue; the unassigned control unit does charge into reach, so the contrast is real |
| defaults | default `BotConfig`/`EpisodeConfig`/`CombatProfile` JSON unchanged; Off + jobs rejected; Evasive with no assignments equals the current controller; catalog facts (Tick sight 600, Shellshocker 4.67 s shell, Rocketeer 2.5 s, Pawn 0.3 s, beams 0) |

RED then GREEN. Honest sequence: I drafted the controller before the full test set. RED was recorded two ways: (a) on the unmodified tree the new test files do not compile (36 errors: types absent); (b) with the plumbing in place and `ScoutController::step` stubbed to a no-op, 15 of 27 fail (13/15 controller, 1/5 bot, 1/5 minibar; the 2 identity tests and the default-parity tests correctly pass). With the real controller: 27/27 pass. Full existing suites in the copy: `ach-core`+`ach-minibar`+`ach-runner` 572 passed, 0 failed, 1 ignored (pre-existing); `ach-train` compiles (`cargo check --tests`). `rustfmt --edition 2024 --check` clean on all touched files; `cargo clippy -p ach-core -p ach-minibar -p ach-runner --all-targets -D warnings` clean. Logs: `runs/ach-1011/red-final.log`, `green-final.log`, `full-tests-final.log`.

Default parity: a HEAD build and the patched build were run on all 21 curriculum scenarios (seed 7, full evidence). `summary.json`, `actions.jsonl`, `referee.json` state hashes, `decisions.jsonl`, `replay.json`, configuration fingerprint, bundle, executor version and manifest keys are identical in 21/21.

## 5. Matched native comparisons (MiniBAR, BAR catalog and flat curriculum map)

Method: `runs/ach-1011/gen_scenarios.py`, `run_eval.py`, `summarize.py`. 225 episodes, seeds 7/19/31/43/53, debug-profile runner. Unit statistics are the frozen BAR-derived catalog (Tick 60 hp, 132 u/s, sight 600; Pawn 87 u/s range 180; Blitz 101/180; Centurion 45/325 beam; Rocketeer 50.7/475 2.5 s rocket; Shellshocker 54/710 4.67 s shell, sight 364). Metrics are computed from the referee replay for evaluation only; the controller never sees them. All 225 runs had 0 rejected commands. A second build (after format/clippy edits) reproduced the identical state-hash sequence in all 225 runs.

- Variants: `current` (unchanged controller), `evasive` (scout has a reconnaissance job), `nojitter` (same, fixed orbit), `chaffrelease` (family B: chaff 0-60 then reconnaissance).
- Family B: the six curriculum raids (training open-road and crossfire, development ringed-nest, assessment two-lane-breach, transfer northwest-insertion and southeast-approach), scout = the existing `recon-side-0`. This is the meaningful baseline: the current controller sends the Tick in with the platoon.
- Family A: passive platoon (Defend home asset, 2 Centurions) plus one Tick starting mid-map, one authored defender set per case: A1 lone Pawn, A2 Pawn+Pawn+Blitz, A3 two Shellshockers, A4 two Centurion beams, A5 two Rocketeers, A6 Tick in the south-east corner pocket against two Pawns, A7 two Blitz raiders that leave (contact loss). Here the current scout is recalled/idle at home, so its 5/5 survival is NOT a comparison for survival; family A is about behaviour and intelligence.

Caveat on variance: seeds only change MiniBAR's combat randomness; geometry is identical, so many cells repeat exactly (for example death tick 115 in 5/5). Treat each cell as 5 replicates of one geometry, not 5 independent scenarios; no confidence intervals are claimed.

### 5.1 Family B scout results (mean of 5 seeds; "uptime" = share of the scout's alive time with at least one enemy in its 600 sight; "age" = mean seconds since a living enemy was last in scout sight, capped 60)

| case | variant | survived | alive ticks | HP lost /60 | ticks inside enemy reach (direct / slow shell) | enemies seen | uptime | contact age s | area covered | orders/min | tiny orders | rejected |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| crossfire | current | 0/5 | 146 | 60 | 5 / 0 | 0.83 | 1.00 | 30.3 | 0.27 | 86 | 0 | 0 |
| crossfire | evasive | 5/5 | 1981 | 0 | 0 / 303 | 0.93 | 0.24 | 26.6 | 0.84 | 28 | 0 | 0 |
| northwest-insertion | current | 0/5 | 175 | 60 | 49 / 119 | 1.00 | 1.00 | 16.8 | 0.24 | 83 | 0 | 0 |
| northwest-insertion | evasive | 5/5 | 2162 | 0 | 0 / 9 | 1.00 | 0.31 | 21.2 | 0.56 | 26 | 0 | 0 |
| open-road | current | 0/5 | 115 | 60 | 10 / 0 | 1.00 | 1.00 | 29.6 | 0.28 | 78 | 0 | 0 |
| open-road | evasive | 5/5 | 1801 | 0 | 0 / 0 | 1.00 | 0.59 | 15.7 | 0.72 | 30 | 0 | 0 |
| ringed-nest | current | 0/5 | 178 | 60 | 55 / 0 | 0.80 | 1.00 | 28.6 | 0.29 | 75 | 2 | 0 |
| ringed-nest | evasive | 5/5 | 1981 | 0 | 0 / 283 | 0.80 | 0.19 | 27.4 | 0.46 | 46 | 0 | 0 |
| southeast-approach | current | 0/5 | 160 | 60 | 12 / 84 | 0.80 | 1.00 | 30.3 | 0.25 | 79 | 0 | 0 |
| southeast-approach | evasive | 5/5 | 2162 | 0 | 0 / 469 | 0.76 | 0.17 | 33.6 | 0.84 | 20 | 0 | 0 |
| two-lane-breach | current | 0/5 | 304 | 60 | 76 / 228 | 0.83 | 0.76 | 28.9 | 0.29 | 98 | 8 | 0 |
| two-lane-breach | evasive | 5/5 | 2162 | 0 | 0 / 409 | 0.90 | 0.23 | 28.3 | 0.87 | 22 | 0 | 0 |

Reading: survival and coverage are the clear gains; discovery is about equal; freshness is better in open-road (15.7 vs 29.6) and worse in northwest-insertion (21.2 vs 16.8) and southeast-approach (33.6 vs 30.3); continuous observation is much lower. The "slow shell" exposure counts time inside a Shellshocker/Rocketeer reach, where the scout was not hit: those shooters have sight 364/380, so they rarely see a scout that keeps 400-600 away. That is a MiniBAR line-of-sight property; it is the reason peeks were survivable here and must not be generalised (section 9).

Closest approach (seed 7, referee distance divided by the shooter's weapon range, evasive): never closer than 1.09 of any weapon's reach except peeks (Rocketeer 1.09-1.25, Centurion 1.4-1.5, Pawn 2.3-2.5, Blitz 2.2); peeks into Shellshocker reach came down to 0.59-0.83 of it. A6 reached 0.34.

### 5.2 Family A scout results (mean of 5 seeds)

| case | variant | survived | HP lost | enemies seen | uptime | contact age s | area covered | orders/min | reversals >120deg (5 seeds) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A1 lone defender | current / evasive / nojitter | 5/5 all | 0 | 0.00 / 1.00 / 1.00 | 0.00 / 0.69 / 0.70 | 60 / 6.9 / 6.2 | 0.43 / 0.64 / 0.64 | 1 / 30 / 31 | 0 / 11 / 14 |
| A2 overlapping | current / evasive / nojitter | 5/5 all | 0 | 0.00 / 1.00 / 1.00 | 0.00 / 0.36 / 0.46 | 60 / 16.9 / 14.1 | 0.43 / 0.62 / 0.62 | 1 / 27 / 28 | 0 / 28 / 22 |
| A3 slow artillery | current / evasive / nojitter | 5/5 all | 0 | 0.00 / 0.67 / 0.67 | 0.00 / 0.13 / 0.15 | 60 / 35.0 / 34.2 | 0.43 / 0.76 / 0.74 | 1 / 20 / 18 | 0 / 20 / 20 |
| A4 direct beams | current / evasive / nojitter | 5/5 all | 0 | 0.00 / 1.00 / 1.00 | 0.00 / 0.36 / 0.48 | 60 / 21.0 / 15.1 | 0.43 / 0.69 / 0.61 | 1 / 26 / 28 | 0 / 25 / 20 |
| A5 Rocketeers | current / evasive / nojitter | 5/5 all | 0 | 0.00 / 0.80 / 0.80 | 0.00 / 0.18 / 0.16 | 60 / 26.5 / 27.0 | 0.43 / 0.66 / 0.63 | 1 / 21 / 22 | 0 / 27 / 30 |
| A6 corner pincer | current / evasive / nojitter | 0/5 all | 60 | 1.00 all | 1.00 all | 0.1 all | 0.12 all | 58 / 70 / 70 | 0 / 0 / 0 |
| A7 contact loss | current / evasive / nojitter | 5/5 all | 0 | 1.00 all | 0.10 / 0.61 / 0.60 | 22 / 4.2 / 6.8 | 0.53 / 0.75 / 0.73 | 1 / 30 / 26 | 0 / 19 / 21 |

A6 is a retained failure: all 15 runs die (alive 53-99 ticks evasive, 54-77 current); the scout starts inside both Pawns' conservative keep-out with the only way out past them. Escape logic was reworked after an earlier version hugged the corner and died later; it now leaves at once, but a pincer geometry with near-equal closing speed has no damage-free exit, and the test asserts decisive motion, not survival.

### 5.3 Combat results (reported separately; no claim)

| variant (6 raids x 5 seeds) | platoon losses excl. scout /run | red losses /run | blue mission success |
| --- | --- | --- | --- |
| current | 3.60 | 1.53 | 7/30 |
| evasive | 3.33 | 2.10 | 11/30 |
| nojitter | 3.50 | 1.60 | 6/30 |
| chaffrelease | 3.63 | 1.73 | 6/30 |

`evasive` and `nojitter` differ by 5 mission successes although both only change how the scout moves; that is the noise floor from chaotic perturbation, so the evasive-vs-current difference (7 vs 11) is not attributed to scouting. What the data supports: the platoon is not worse off for having its scout detached (losses and red losses move within noise), and it still engages in every variant (red losses and mission successes in all). Per-case platoon losses and engine-action counts are in `runs/ach-1011/summary-v3.md`.

### 5.4 Chaff then release

Chaff 0-60 then reconnaissance, 30 runs: the state hash sequence equals the current controller through tick 60 in 30/30 and first differs at tick 61. The scout (alive at 60 in the current controller, which kills it at 115+) then survives 30/30. This demonstrates that the chaff exception is exactly the current behaviour and that release takes effect at once. Recon-then-released and the reverse transitions are covered by the core bot test, not by a native run. Reconnaissance is auto-suspended (`reconnaissance_suspended` logged) when the mission deadline passes, as seen in 6 of the 225 runs.

### 5.5 Jitter ablation

`nojitter` keeps the same safe set and fixes radius, leg length and direction. Survival and HP are identical (0 lost except A6). Uptime is equal or higher without jitter in 9 of 12 non-corner cases (lower in A5, A7 and crossfire; largest gains open-road 0.80 vs 0.59, A4 0.48 vs 0.36, A2 0.46 vs 0.36), and coverage differs by case in both directions (crossfire 0.84 with jitter vs 0.43 without). No scout was hit in either variant outside A6, so these runs cannot show whether unpredictability defeats prediction; the honest summary is "jitter cost some observation and showed no survival benefit in these MiniBAR scenarios". It stays an option (`scouting.jitter`), not an assumed counter.

## 6. Replay observations (existing recording and inspector)

Every episode writes the verified recording and `replay.html`; `ach-runner --inspect runs/ach-1011/eval/a3-slow-artillery__evasive__s7` regenerated the inspector HTML (the new events are present). Replays kept: 17 seed-7 runs under `runs/ach-1011/eval/*/replay.json` with `decisions.jsonl`; path plots in `runs/ach-1011/figs/*.png` (path colour = time, pale rings = enemy reach at t=0). Observed:

- Open-road, current: Tick leaves (2860,866) toward the platoon, runs through the defenders and dies at tick 115. Evasive: same start, survives 1801 ticks with 0 HP lost at about 30 orders/min; never inside reach.
- A1 lone Pawn: the path is a polygonal ring at 425-540 around the Pawn and its lab (2.4-3.0x reach), varying radius, then (after the dwell budget) searches near the known contacts; 0 damage, 27 orders in 1620 ticks.
- A3 Shellshockers (seed 7): first sighting is inside the 710 reach (sight 600): immediate escape, then a bounded peek to 421 (0.59 of reach), a withdrawal, and later repeats under the 600-tick cooldown. Flaw seen: for long stretches the stale-contact zone (about 930-1230 radius) pushed searches far west; the scout survives but gathers little (uptime 0.13).
- A6: breakout along the open edge then caught in the converging pincer.
- Record contents, for example tick 1260 of A3: `scout_action` mode withdraw, fallback `cornered_breakout`, two Shellshockers at 424 and 544 with keep-out 927.7 and reach 710 (soft, identified, fresh).

## 7. What changed in behaviour and what did not

Default is unchanged (tests and 21/21 byte parity). With the option on and no jobs it is also identical to the current controller. Opt-in changes only: the assigned units (leave squad, own owner/epoch, own orders), the platoon's snapshot (scouts removed), mission progress (counts the platoon only), and the new logs.

## 8. Patch and receipts

- `runs/ach-1011/ach-1011.patch`, sha256 `57985ea99275298e72dd67a08fe99b1feb91956d54bfda1b86c7a86ae13e0eec`, 12 files, +3412/-5: `ach-core` (`scouting.rs` new, `runtime.rs`, `observation.rs`, `lib.rs`), `ach-minibar` (`runner.rs`, `observation.rs`), `ach-runner` (`artifacts.rs`, `main.rs`), tests `evasive_scouting.rs`, `evasive_scouting_bot.rs`, `ach-minibar/tests/scouting.rs`, and one added `..Default::default()` line in `surround_transit_separation.rs` (a literal `CombatProfile` needs the two new fields).
- `git apply --check runs/ach-1011/ach-1011.patch` succeeds on the main tree (read-only). Applying it to a plain copy of the main `crates/` reproduces the verified work tree exactly (151 files, CRLF-normalised).
- `runs/ach-1011/source-receipt.json`: base head, per-file sha256, test and parity counts.
- Conflict note: on top of the archived 1008 patch, two small hunks in `runtime.rs` do not apply mechanically (both add a `BotConfig` field after `shared_fire_target` and a default for it): add `scouting` next to `station_recovery` in the struct and in `Default`. Nothing else overlaps. I did not stack-test the two options.
- Evaluation tools (not in the patch): `runs/ach-1011/gen_scenarios.py`, `run_eval.py`, `summarize.py`, `plot.py`, `parity.py`; tables `summary-v3.md`; per-run `eval/*/metrics.json`.

## 9. Limitations and gaps

1. No terrain or passability reaches the core. Confinement is map bounds + mission region + radii; native pathing resolves terrain; unit footprints are only the radius. The curriculum map is flat, so terrain was not exercised.
2. Safety evidence is MiniBAR-specific: shooters need line of sight (Shellshocker sight 364 against reach 710), so peeks into slow-shell reach cost nothing here. The slow-shell rule (flight at least 1 s, unguided) is a stated hypothesis, not a proven counter; it is the only way the controller enters an envelope.
3. Jitter benefit is not demonstrated (section 5.5); orders can only be positional `Move`, so speed variation is approximated by leg length; incidental native fire is not suppressed.
4. Stale-contact conservatism can leave the scout wandering or holding for long stretches near large-reach threats (A3 uptime 0.13; `stale_zone_relaxed` and `insufficient_safe_sight` appear often). Freshness did not improve consistently.
5. A side whose only Combat units are scouts has no platoon: mission progress counts the platoon only, so the mission fails as LostForce by design.
6. Runtime `assign/release` calls are appended to the config but are not part of the original config identity; replays are explained by the logged `scout_assignment` events.
7. Scenario family A is authored by me (7 geometries); family B is six frozen curriculum raids that were previously inspected, not held out. Seeds do not give independent samples.
8. Parity and tests cover `ach-core`, `ach-minibar`, `ach-runner`; `ach-train` was only compile-checked, not tested. No release builds, training or native qualification were run.

## 10. What root must do

1. Review and, if wanted, apply `runs/ach-1011/ach-1011.patch` (read `source-receipt.json`); refresh Rust mtimes before reusing a shared cache. If 1008 is applied first, resolve the two `runtime.rs` hunks described above.
2. Run the merged gates in the root tree: workspace tests (including `ach-train`), strict Clippy, rustfmt, and the default-parity check against the product build.
3. Decide on scenario use: add `scouting` and `scout_assignments` to a reviewed scenario family only after deciding who issues jobs (config, scenario, or an operations-tier rule). Do not infer jobs from definitions.
4. Native qualification before any promotion: held-out raids, a terrain map, and shooters that share vision with the unit that sees the scout. Keep default off; do not train against these metrics until the freshness and uptime tradeoff is accepted.
5. Keep 1008/1009 evidence as is; this patch does not touch it.
