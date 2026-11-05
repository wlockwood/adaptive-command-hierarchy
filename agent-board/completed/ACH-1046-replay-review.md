# ACH-1046: scaled replay review

Status: visual review complete for the two default-executor examples. These are bounded observations from one seed per mission, not evidence of general competence at scale. No native calls, Cargo commands or source edits were added by this reviewer.

- [20 versus 20 Raid](../../runs/ach-1046/native/20v20-raid-a-default-full/replay.html): destroys the target, but loses 12 of 20 attackers. Eight survive; 19 of 20 enemy combat units are lost. Recording ends at tick 2485.
- [10 versus 40 supported Withdraw](../../runs/ach-1046/native/10v40-supported-withdraw-a-default-full/replay.html): nine of ten survive, but the mission fails its tick 3600 deadline. One surviving Rocketeer remains outside the actual arrival circle.

Both standalone replays contain the new red health-loss pulse. Each ran in its own sequential headless Chrome process to limit memory. Ordinary Play at 8x reached the actual end, with zero captured JavaScript/log errors. Owned browser processes were terminated and awaited (SIGTERM, exit code null), and CDP sockets closed. [Raid browser receipt](../../runs/ach-1046/browser/raid-browser-receipt.json), [Withdraw receipt](../../runs/ach-1046/browser/withdraw-browser-receipt.json). Both screenshots and legal actor/referee views were actually inspected.

## Raid: real support fire, substantial close-combat losses

Review [tick 600 /00:20](../../runs/ach-1046/browser/screenshots/raid-t600.png), [1200 /00:40](../../runs/ach-1046/browser/screenshots/raid-t1200.png), [1800 /01:00](../../runs/ach-1046/browser/screenshots/raid-t1800.png), and [final 2485](../../runs/ach-1046/browser/screenshots/raid-t2485.png).

At 600 the attacking force has a rear support group and a forward group already intermingled with the defense. At 1800 the surviving attackers and defenders form a dense front around the target area, with visible red and gold pulses. The result is a real battle rather than motion without fire: attacker native launch totals are artillery 48, Rocketeer 25, Warrior 218, Flash 129 and armpw 28. These counts do not identify victims, hits or useful damage per shot.

All eight fast attackers are lost: four armpw and four Flash. Two Warriors and two Rocketeers also die; all four artillery survive. The first fast loss occurs after tick 564, and the final attacker casualty after 2216. Thus the target-destruction win comes with 60% attacker losses. Human review should assess whether the frontal contact and support arrangement justify that cost, rather than equating target completion with a good raid.

The formations look crowded at this map scale. Recorded closest attacker-center distances at selected frames are 86.8 at 600, 99.5 at 1200, 113.7 at 1800 and 65.9 at 2400. These sampled positions show concentration, not proof of physical overlap or a collision bug. Marker and pulse sizes remain fixed in pixels on a 6144 by 3072 map, so overlapping drawn rings exaggerate some apparent clumping. Continuous path crossings, splash exposure and collision gates require additional examination.

[Side 0 actor view at 600](../../runs/ach-1046/browser/screenshots/raid-actor-t600.png) differs materially from the referee view: many defenders are radar diamonds or remembered contacts rather than disclosed enemy units. The exact enemy positions, health and losses cited above are referee review evidence; they are not claims about what the controller knew.

## Withdraw: one stranded survivor prevents arrival

Review [tick 600 /00:20](../../runs/ach-1046/browser/screenshots/withdraw-t600.png), [1200 /00:40](../../runs/ach-1046/browser/screenshots/withdraw-t1200.png), [final 3600 /02:00](../../runs/ach-1046/browser/screenshots/withdraw-t3600.png), and [actor view at 1200](../../runs/ach-1046/browser/screenshots/withdraw-actor-t1200.png).

Arrival is centered at (1200,1536), radius 420. At the deadline eight surviving combat units are inside, at distances about 107 to 222. Rocketeer `4294967302` remains at (1863.36,1560.96), distance 663.8, with 614/720 HP. Its position is unchanged in the selected frames from 1200 through 3600. The lost unit is artillery `4294967303`, last seen at 192; surviving artillery finishes at 602/620 HP.

[Stranded-unit command evidence](../../runs/ach-1046/browser/withdraw-stranded-unit.json) shows exactly one issued movement for this Rocketeer, at tick 0 toward (1422.03,1536), and no later reissue. Late actor reports show `execution_drift`, progress 0.8889, then `deadline_exceeded`. An own static HLT stands at (1880,1536), about 30 units from the stopped Rocketeer. Its initial straight route crosses this defensive line. **Hypothesis:** the static defense or local movement around it may block progress. The recording does not establish the native collision/pathfinding cause; source/native movement tracing is needed before attributing the failure to that tower.

Support participates early: the two own Rocketeers launch six shots in total, artillery four, one Warrior seven, and static HLT defenses three. The other Warrior and all fast withdrawing units launch zero. Surviving units gather near rally, with minimum sampled own-center distance 53.3 at tick 600 and 107.1 from 1200 onward. There is no coincident-center pileup in those sampled frames, but a static waiting group and one stranded unit are clearly visible.

The 40 attackers do move initially, and six of them ever launch. Their total launches are Flash 56, artillery five and Rocketeer three; enemy Warriors and armpw launch zero. At 600 the nearest enemy is about 1658.5 from rally. By 1200 their force has settled into a dense group whose nearest member is 1738.3 from rally, unchanged through 3600. They do not maintain effective late pursuit into the fallback area. This limits the strength of the nine-survivor result: it does not establish successful withdrawal under sustained pressure from all 40 opponents.

At 1200, side 0 has no current LOS contacts and 11 radar contacts, alongside remembered positions with uncertainty. The actor screenshot therefore contains large uncertainty areas and stale markers that the referee screenshot does not. Those overlays can obscure the scaled map; they are not extra known enemy units or evidence that the controller can see the full pursuing force.

## Interpretation and evidence limits

The Raid engages substantially, wins expensively and warrants casualty-efficiency review. Withdraw preserves most units but fails a concrete reach condition, with weak late enemy pressure. Neither replay demonstrates qualified tactical performance simply because it contains more units. These default-executor cases do not validate the experimental adapters, larger force ratios, other seeds, or transfer to the game engine.

[Frame/unit analysis](../../runs/ach-1046/browser/20v20-raid-a-default-full-analysis.json), [Withdraw analysis](../../runs/ach-1046/browser/10v40-supported-withdraw-a-default-full-analysis.json), and [pursuit measurements script](../../runs/ach-1046/browser/pursuit.py) retain the observations. Counts of launches and net HP loss do not provide attacker/victim attribution. Sample stride is two world ticks, so position sampling does not prove every intervening movement was safe. Root separately verified canonical raw full-versus-compact summaries and final hashes for both captures; a presentation-ID comparison was corrected in root's `analysis-index-v2.json`. This review makes no new native parity claim from prettified viewer identifiers.

Review outputs use approximately 15.83 MiB, including screenshots and separate browser profiles. Root owns the numeric scorecard, build and native provenance. Human tactical review remains open.
