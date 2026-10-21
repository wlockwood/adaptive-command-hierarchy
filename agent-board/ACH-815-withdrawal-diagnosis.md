# ACH-815: southbound withdrawal diagnosis

Status: DONE, cheap helper diagnosis with root independently recomputing the arrival/death timeline. Existing recordings only; no product changes or new scenario runs.

## Verdict

The two outcomes have different immediate causes. Direct reaches the 64-unit area only after combat has reduced the six-unit force to two; Reach completes at tick 498, but a later casualty leaves one final survivor. ThreatAware preserves four units, but its live Rocketeer remains 250.8 units from the rally at the deadline, so the living force never satisfies Reach. The evidence points to combat losses in Direct and detour travel time in ThreatAware. It does not show a crowding or wreck-trap failure.

## Provenance

Compared the existing same-seed scenario runs:

- `runs/ach-814/routes/southbound-oblique-pursuit-7-direct/`
- `runs/ach-814/routes/southbound-oblique-pursuit-7-threat_aware/`

Both manifests use ACH fingerprint `c4eea9b6c37a40da`, MiniBAR fingerprint `69a7661a6a4faf5d`, catalog `71b74ac27462c6af`, map `d27335fb5e9a7397`, seed 7, and identical scenario settings except `bots[0].withdrawal_approach` (`direct` versus omitted/default `threat_aware`). I read `replay.html` as strict UTF-8, parsed its `<script id="ach-data" type="application/json">`, and confirmed the embedded object equals adjacent `replay.json` in each run. The external `decisions.jsonl` and side-tagged `actions.jsonl` were also parsed for issued directions. Replay HTML SHA-256: Direct `301426e633af1f30d5b9bc294944e664bf59ffab5de45d57a3ec6e0652838d01`; ThreatAware `3e82b0ce385f50ccd2c80becbdeba4b6738b64655fce9db6c5917847e9ea5a57`.

## Arrival and movement

Distance is from each authoritative referee position to the declared rally (1260,250). `Living-force max` is the farthest currently living blue combat unit at a frame. First arrival is the first frame a unit center is within 64.

| Measure | Direct | ThreatAware |
| --- | ---: | ---: |
| Initial living-force max distance | 1051.2 at tick 0 | 1051.2 at tick 0 |
| Peak living-force max distance | 1051.2 at tick 9 | 1170.5 at tick 218 |
| First frame all living units are within 64 | tick 497, with 2 alive | never |
| Reach completion report | tick 498, `objective_met` | none by tick 1320 |
| Best (smallest) living-force max distance | 14.4 at tick 533, with 2 alive | 250.8 at tick 1320, with 4 alive |
| Final living-force max distance | 755.7 at tick 1320, with 1 alive | 250.8 at tick 1320, with 4 alive |

Per-unit route progress, shown as start distance → closest distance reached → final/last distance:

| Blue unit | Direct | ThreatAware |
| --- | --- | --- |
| Shellshocker `armart` | 892.0 → 0.1 → 473.3; first inside tick 497, died tick 877 | 892.0 → 5.7 → 22.0; first inside tick 822, alive |
| Rocketeer `armrock` | 1020.1 → 264.4 → 264.4; never inside, died tick 457 | 1020.1 → 250.8 → 250.8; never inside, alive and still moving at deadline |
| Centurion `armwar` | 893.2 → 410.4 → 410.4; never inside, died tick 338 | 893.2 → 642.1 → 642.1; never inside, died tick 548 |
| Blitz `armflash` | 1051.2 → 616.7 → 616.7; never inside, died tick 165 | 1051.2 → 0.5 → 11.5; first inside tick 893, alive |
| Pawn `armpw`, ID `4294967300` | 765.3 → 0.1 → 755.7; first inside tick 250, alive; moved away after Reach | 765.3 → 0.5 → 22.5; first inside tick 250, alive |
| Pawn `armpw`, ID `4294967301` | 762.5 → 628.6 → 628.6; never inside, died tick 57 | 762.5 → 628.6 → 628.6; never inside, died tick 57 |

Reach requires every active combat unit to be in the region, as implemented by `all_reached` in `crates/ach-minibar/src/evaluation.rs:110-138`; dead units are no longer members of that check. Thus Direct's Reach was achieved with only two units alive. The tick-498 completion is followed by explicit `post-arrival safety` navigation events at ticks 555 and 570. The remaining Shellshocker later dies at tick 877, and the Pawn moves far from the rally, explaining why the final survivor count and final positions differ from the latched Reach result.

ThreatAware's tick-0 decisions redirect the Rocketeer, Centurion, and Blitz to intermediate points `(703.3,1351.7)`, `(859.6,1370.4)`, and `(989.0,1504.0)`. These are recorded as `rally approach` events in `replay.json`; the Rocketeer is not sent directly to the rally until tick 870. Its position continues changing through tick 1320, when it is still 250.8 away. This is delayed route progress, not a stationary unit. In the ACH source, `WithdrawalNavigator` selects threat-aware waypoints around identified line-of-sight threats (`crates/ach-core/src/brains/withdrawal.rs:150-183,217-350`); Direct clears those pre-arrival waypoints and retains the rally destination (`:150-155`). The replay shows that extra route length trades survival for deadline-limited arrival here.

## Death evidence and alternative causes

Death tick is the first replay frame where an initially present blue unit is absent; last position and health are from the preceding frame.

| Approach | Unit | Death tick | Last position | Last health |
| --- | --- | ---: | --- | ---: |
| Direct | Pawn `4294967301` | 57 | (1554.1, 805.5) | 7.34 / 370 |
| Direct | Blitz | 165 | (1531.3, 803.8) | 130.57 / 730 |
| Direct | Centurion | 338 | (1414.2, 630.4) | 14.21 / 1590 |
| Direct | Rocketeer | 457 | (1319.6, 507.6) | 7.90 / 720 |
| Direct | Shellshocker | 877 | (836.4, 38.8) | 6.95 / 620 |
| ThreatAware | Pawn `4294967301` | 57 | (1554.1, 805.5) | 7.34 / 370 |
| ThreatAware | Centurion | 548 | (1147.0, 882.1) | 3.59 / 1590 |

Both blue actors see opposing line-of-sight contacts at tick 0. At each listed death's last live frame, a live red unit's referee-profile range covers the blue unit's center distance: the repeated Pawn is 249.7 from a red Centurion (range 325); Direct Blitz is 124.6 from red Blitz (range 180); Direct Centurion is 236.5 from red Centurion (325); Direct Rocketeer is 244.8 from red Centurion (325); Direct Shellshocker is 323.3 from red Centurion (325); ThreatAware Centurion is 250.0 from red Centurion (325). The health collapses and losses are consistent with active enemy combat. These replays do not attribute individual hits to a shooter, so the range check is support, not per-shot proof.

The repeated Pawn loss at exactly tick 57 and the same position in both runs is common combat exposure, not an approach-mode-specific movement issue. Direct then loses four more units; ThreatAware loses one more. ThreatAware therefore reduces observed losses from five to two, but leaves its slowest surviving unit outside radius 64. Neither run shows a packing failure: Direct puts both remaining units inside 64 at Reach completion. Neither shows a wreck trap: ThreatAware's surviving Rocketeer continues changing position until the deadline, and its position is more than 250 units from the rally rather than immobilized near a wreck. The side-0 action log has 17 moves and 5 cancels in Direct, versus 41 moves and 10 cancels in ThreatAware. These are movement/cancel commands; no attack order or hit attribution is present in `actions.jsonl`.

This is a bounded diagnosis of these two existing seed-7 runs. It does not propose a new policy, tune the goal, or generalize beyond the evidence.
