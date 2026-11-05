# ACH-1034: Claude read-only replay trace (design step 1 and pacer inspection)

Author: Claude, 2026-10-23, at user request. Read-only: no Rust/Cargo/native/E3, no edits to Codex's task file beyond a link. Source: `runs/ach-1030/candidate/{replay.json,actions.jsonl,manifest.json}` (seed 307, `raid-even-guards-hidden-ahead`, 1633 ticks) and catalog `examples/bar-extended-platoons/inputs/catalog.json`. Distances are measured centre-to-centre from replay frames, not native firing-gate proofs. Scratch scripts were kept outside the repo.

## Headline

The reviewed tick-508 engagement is the second light-unit loss in a chain that began with the **Flea**, which the task file mentions only as "the earlier distant Flea engagement". The Flea (id 4294967305, 60 HP, 21 metal, sight 600, range 140) spawned next to the enemy base, was routed through the enemy envelope by ordinary squad stations, supplied the team's only enemy sight for about 65 ticks, and its death directly triggered the unconditional Commit of the Pawn and Flash. Three facts the task file does not yet state:

1. The Flea was in squad 3 as a one-unit "support/hold" squad. It had no reconnaissance job, only a formation station.
2. Its station orders pulled it west through the enemy base. It died 314 from the enemy Warrior while moving to a station placed inside the Warrior and Rocketeer envelopes.
3. After its death the team lost target-specific enemy knowledge, not all sight: per ACH-1035's measurement, the lab gap is ticks 137-400, Warrior 137-461, Flash 137-440 and Rocketeer 137-509, while enemy Pawn contact persists in portions of that period. The forward Pawn and Flash then committed on a stale, hidden-target picture, and the heavy units were about 1000 behind.

## Flea timeline (frames of side 0)

| Tick | Fact |
| ---- | ---- |
| 0 | Flea at (2860,700), 498 from enemy lab. Squad 3 = {Flea}, role support, mode hold. Combat positioning gives it station (2270,973). Own team (Warrior/Rocketeer/Pawn/Flash) is 1.5k to 2k west. |
| 50 to 80 | Own contacts grow from lab only to Rocketeer (t50), Pawn+Flash (t70), Warrior (t80): all five enemy contacts are `line_of_sight` from the Flea alone. Other friendlies are 1000+ from the Warrior, Flash and Rocketeer, so the Flea is their only observer. From about t100 the Pawn (sight 429) is about 396 from the enemy Pawn and may share that one contact. |
| 60 | Re-planned station (1837,766), far west, so the route crosses the enemy base. Flea is already inside the Rocketeer's 475 range (516 to 465) but the rocket (one shot at t90) never hits it. |
| 97 to 133 | Flea fires at the raid target lab (3 shots, lab 2900 to 2837, about 2% of lab health) from 134 down to 63 distance. |
| 120 | Plan flips to stage Engaged (shared combat engagement, target = enemy Rocketeer 4294967303). New stations for all five units. Flea station (2241,776) is about 201 from the enemy Warrior (2054,701) and about 157 from the Rocketeer (2231,619): inside both envelopes. |
| 128 to 131 | Enemy Warrior (325 range) opens fire; Flea 60 to 5 HP in four ticks at about 314 range. It is dead by 137. |
| 135 | Retreat-style station order (1911,764) arrives too late. |
| 137 | `engagement` vanishes (Flea gone), so the stage is set Engaged to **Commit**. Squads become {spearhead, support} both mode charge, target state `hidden`. |

Enemy Warrior/Flash/Rocketeer positions go to `remembered` at tick 137 and the lab to `ghost`. Remembered position error reaches 95 (t200), 212 for the Flash and 549 (t300), and by tick 400 only a ghost lab remains. Real line of sight on the Flash and lab returns at about 450 when the Pawn and Flash arrive (this trace is side-level; ACH-1035's per-contact gaps (index.md measurement correction) supersede the single 'blackout' reading).

## What the Flea could have usefully provided

Reach advantage is real and large in this scenario. Flea sight 600 exceeds every enemy weapon range (Rocketeer 475, Warrior 325, Pawn/Flash 180) and the other friendly sights (Pawn 429, Flash 350, Warrior/Rocketeer 380). A stand-off band exists: 125 wide against the Rocketeer, about 275 against the Warrior, about 420 against the Pawn and Flash. This is geometric sight reach only. The replay does not show terrain occlusion, and the catalog sight does not by itself say which contacts are unique. Per-observer visibility is not in the replay; the claim that the Flea was the only observer of the Warrior, Flash and Rocketeer rests on the other friendlies being 1000+ away against sights of 350 to 429.

The information it gave was never converted into a team decision: the platoon stayed Direct and Approach until the engagement flipped. The adapter has effective own sight and v2 inputs, but the unit pipeline does not use them for this unit.

## Commit and pacer findings

- `crates/ach-core/src/brains/platoon_plan.rs:574-581` confirms the task's claim: with a previous engagement and none now, Direct or Pincer plans in Engaged are set to Commit with no check of support position, arrival time or hidden target. Here the trigger was loss of the single engaged scout, not a decision to attack.
- The same file's `advance` (line 1052) lets Direct Approach to Commit on `lead_close`, `STAGING_TIMEOUT_TICKS` or `urgent`. `lead_close` is measured on the slot-0 squad only (about 1.5 times reach). Neither path measures whether the slot-0 squad is the *slowest* squad.
- Slots are ranked by squad health, so the Warrior and Rocketeer are slot 0, but the Pawn and Flash are faster (about 2.7 vs about 1.47 units per tick from replay positions). At tick 137 the Pawn and Flash are about 400 and 253 further forward; the first heavy-unit shot is at 624 (Rocketeer) and 881 (Warrior). Pawn dies at 568.
- Approach pacer (`crates/ach-core/src/brains/sync_approach.rs`): disabled in this run. Its design fits the failure (hold fast members until slowest cohort member's remaining time is within `SLACK_S`=1.5 s), but it only fires inside a named-target Raid with `Reposition`, `COHORT_RADIUS` 1000 around the median, never holds a unit that can already fire or is inside a known armed enemy's range, and caps holds at `MAX_HOLD_S`=45 s. In this replay the Pawn and Flash stand inside enemy range from tick 509 and cannot be held after that. A hold would have to start roughly 100 to 300 ticks earlier. It also treats all movers symmetrically and has no notion of a scout, so a Flea in the cohort would be held with the others or excluded as detached, not given its own job.
- The platoon mission report at tick 0 shows `blocker: execution_drift` and `quality: 0.0` for all squads from the first frame. This looks like an always-on field here rather than a diagnosis, but it is a candidate cause of the apparent lack of readiness gating. I did not trace its consumer.

## Outcome context

The Raid succeeded with 2 survivors and 3 losses (Flea, Pawn, Flash). The surviving Warrior ended at 21 of 1590 HP, so the "success" was close and depended on the Rocketeer arriving later. The retained successful Raid is therefore weak evidence that commit-on-scout-loss is acceptable.

## Implications for the design steps

1. **Recon job**: the unit needs a declared job with a stand-off rule tied to catalog `sight_distance` minus enemy weapon range margins, with a hard "do not enter a known armed envelope" rule. In this scenario a Flea held at the edge of the Rocketeer's 475 envelope would have kept the same sight without taking fire; how long it would have survived is not measured.
2. **Commit gating**: the 574-581 fallthrough is the single point where scout loss becomes a collective commit. A readiness predicate there (opening-weapon range arrival or finite release) would also fix the Pincer path, which shares the branch.
3. **Pacer**: the existing pacer is not a drop-in replacement. It ignores scouts, has a 1000 cohort radius, and releases exposed units by design. The new readiness contract should be separate from or built on it, not a flag flip.
4. **Matched replay**: the proposed comparison should use this exact frozen scenario/seed with the Flea assigned a recon job, and record at minimum: first tick any friendly unit is inside an armed enemy envelope, tick of first heavy-unit fire, Pawn/Flash exposure ticks before support fires, unique-contact seconds, and metal lost. Scenarios with a Flea starting near the enemy are required, otherwise the effect is not tested; whether other frozen scenarios include one was not checked.

## Not verified

- Which enemy unit killed the Flea (the Warrior is inferred from range and fire onset).
- Terrain occlusion and per-observer unique visibility; contacts are side-level in the replay.
- Cause of `execution_drift`/`quality 0.0`.
- Generalisation beyond this one seed and scenario.
