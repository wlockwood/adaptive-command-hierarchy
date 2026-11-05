# ACH-873: formation-selection visible playback

Status: DONE read-only playback review, 2026-10-21. Owner: Codex campaign-results helper. No new native episodes, source edits or builds.

Watched the existing formation-232 nominal favorable-open-road seed-7 replay continuously at 4x and compared the existing fa41 seed-7 replay the same way. The formation selection advances and finishes sooner, with substantially shorter physical pauses by its three front units. It still makes close passes and local turns during combat; this is not a clean-line or collision-free result.

The formation run wins at tick 997 (33.23 seconds), versus fa41 at 1,351 (45.03 seconds): 354 ticks, or 11.8 seconds, earlier. Both lose only the detached Flea; all four original main units survive. These are the existing ACH-870/872 outcomes, not new simulations. The candidate uses default Assigned and All, with nominal prediction. Its weights were trained in the older formation-v8 campaign, not by the new time-reward campaign; neither Line nor NoScreen causes this result.

## What was visibly checked

Captured 26 sequential formation playback samples from tick 31 through 997 and 34 fa41 samples from tick 30 through near the end; then inspected fa41's exact terminal frame at 1,351. Viewed five representative formation screenshots and five fa41 screenshots with the image viewer. Capture labels can precede the actual screenshot tick by several ticks because playback continues during capture; the visible header is authoritative.

Representative views:

- [Formation early advance, visible tick 75](../../runs/ach-873/formation-favorable7/0069.png): four main units move east in two offset groups, with the detached scout already near the objective.
- [Formation approach, visible tick 353](../../runs/ach-873/formation-favorable7/0347.png): three faster units lead, with the Rocketeer clearly behind; this is not a rigid row.
- [Formation combat, visible tick 633](../../runs/ach-873/formation-favorable7/0627.png): the leading three have reached enemy contact and recorded-launch rings appear; the slower Rocketeer is still approaching.
- [Formation close combat, visible tick 833](../../runs/ach-873/formation-favorable7/0827.png): two main units converge very closely near the northern contact, with differing hull/weapon directions. Local turning and crowding remain.
- [fa41 waiting approach, visible tick 629](../../runs/ach-873/fa41-favorable7/0621.png): three front units remain far short of the factory while the Rocketeer catches up. Its physical pause is also confirmed by the per-tick data below.

Both runs converge around targets rather than preserving their initial lateral order as a line. Formation commits its faster units sooner; fa41 shows a lengthy front-group stop before the later approach. Station/plan stage labels alone do not measure arrival: the detached scout makes early contact and the plan reports Engaged very early in both runs.

## Actual physical timing and stops

Computed from every existing referee frame; the four original main units are the population, excluding the Flea. Physical milestones are observer-defined geometric thresholds, not a new mission objective or proof the whole force assembled.

| Measurement | Formation 232 | fa41 |
| --- | ---: | ---: |
| First main centroid x >= 1,800 | tick 455 | tick 640 |
| First main member within 300 units of the original factory center | tick 485 | tick 990 |
| Pawn 1 longest idle stretch in common 0..997 | 51 ticks | 420 ticks |
| Pawn 2 longest idle stretch in common 0..997 | 43 ticks | 480 ticks |
| Blitz longest idle stretch in common 0..997 | 36 ticks | 470 ticks |
| Rocketeer longest idle stretch in common 0..997 | 0 ticks | 1 tick |
| Sum idle main-unit intervals in common 0..997 | 158 | 1,380 |

Idle means actual displacement <=0.1 world unit over one tick, with 30 ticks per second. The longer fa41 front-unit pauses last approximately 14-16 seconds each; formation's longest front-unit pauses are approximately 1.2-1.7 seconds. These are measured motion pauses, not assumptions from CancelOrders. Initial objective damage occurs at tick 99 in both because of the detached scout, so that clock cannot represent main-force arrival.

## Spacing and actual firing

The common 0..997 observer audit finds formation minimum alive combat-unit center separation 26.50 units versus fa41 78.33. Formation has two centers inside one radius-37.5 disk for 2.8 seconds; fa41 has none in that same window. Maximum disk occupancy is two, not a whole-force pileup. This is center geometry, not a prediction of actual splash damage, collision legality or continuous exposure. Formation's faster win therefore comes with worse close-pass geometry on this replay, despite equal casualties.

Native counters verify all four original main units launch weapons. Formation observed launches are Pawn 104, second Pawn 121, Blitz 65 and Rocketeer 1; first launch ticks are 533, 568, 544 and 917 respectively. The launch rings visible during playback agree with recorded firing, but arrows alone were not used as evidence. Fa41's Rocketeer first fires at 911, followed by Blitz/Pawns at 1,030/1,038/1,050. Formation does not improve Rocketeer first-fire time, and greater firing counts are not attributed to particular hits or kills.

## Scope

This is a visually and numerically supported faster-win example with fewer long pauses, equal losses, surviving original main force, late Rocketeer participation and a clear close-spacing drawback. It supports neither uniform casualty safety nor a new-reward training claim. The root's unpromoted model/metadata review artifact remains separate from changing the default model.

Evidence: [formation capture log](../../runs/ach-873/formation-favorable7/playback.json), [fa41 capture log](../../runs/ach-873/fa41-favorable7/playback.json), [physical milestones and per-unit idle measures](../../runs/ach-873/physical-milestones.json), [formation common-window audit](../../runs/ach-873/formation-audit-0-997.json), [fa41 common-window audit](../../runs/ach-873/fa41-audit-0-997.json), [physical measurement script](../../runs/ach-873/measure.py). Audit files retain source and analyzer hashes. All full replays remain in their original ACH-870/872 directories.
