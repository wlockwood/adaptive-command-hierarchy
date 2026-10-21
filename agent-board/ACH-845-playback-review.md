# ACH-845 candidate playback review

Viewed the candidate `runs/ach-845/default/raid-ringed-nest-31/replay.html` through continuous4x Chromium playback, captured with `python runs/ach-823/watch.py ach845-candidate ...`. Playback covers tick30 through1327 in34 samples; I inspected the approach/staging/engagement sequence and paused1200,1280 and1320 frames with the image viewer. Evidence is under `runs/ach-823/ach845-candidate/`; displayed screenshot ticks can be a few ticks ahead of the filenames because playback continues during capture. No source changes, builds, training or promotion.

The candidate looks substantially more coherent than the earlier user-reported engagement. Around displayed ticks194–475, six main units retain separate positions while gathering; the artillery moves around the formation rather than all units chasing one point. Around679–959, the group advances from a recognizable spread with distinct hull/weapon directions. By1079–1320, short-range members attack from upper and lower approaches while the artillery remains farther back. Launch indicators appear across the group. The persistent central pile visible in `runs/ach-823/old/exact-1542.png` is absent from these inspected candidate engagement frames.

The candidate wins at1327 with six survivors and one loss, target damage1.0, zero rejected orders and zero completion disagreements. It has already ended215 ticks/7.17 seconds before the old1542 image. The helper's requested “exact1542” image therefore shows the clamped terminal frame, not an actual candidate1542 state; I did not treat it as a same-tick comparison.

The Shellshocker visibly stays behind the assault during the late engagement. Replay measurements confirm position `(1884.4924,669.5613)` and hull heading19.7899° remain exactly unchanged from1100 through1327; its cumulative launch count rises from1 to3 over that interval. Its weapon direction remains plausible relative to the body, with zero sampled violations of the explicit90° physical yaw bound. No persistent near-goal orbit is visible in that inspected late sequence. Earlier staging still includes real turning/repositioning, especially the artillery's move to the upper side; this is not uniformly smooth straight-line motion.

Remaining behavior is worth tracking: the plan stays Screen from198 to858—22 seconds of gathering/waiting before the final Commit. Some members wait while others complete their approach. Two short close passes remain; screenshots alone should not certify AoE safety.

The observer-only audit, `runs/ach-845/default/raid-ringed-nest-31/ach845-playback-audit.json`, checks every recorded frame through1327:

| Measure | Candidate |
| --- | ---: |
| Maximum own centers in one radius37.5 disk |2 |
| Multiple-occupancy intervals |26 /0.867 seconds |
| Minimum own center separation |69.4344 |
| Warrior7299/Peewee7300 close interval |527–541; minimum73.8749 at535 |
| Peewee7296/Flash7297 close interval |894–904; minimum69.4344 at900 |
| Own units with observed native launches |7/7 |
| Observed native launch events |185 |
| Shellshocker launch events |3 |

All six main-force members survive and fire; the seventh observed shooter is the earlier scout. The center-disk metric ignores collision radius, damage and terrain and does not imply zero exposure. Launch counters establish participation, not hit quality or target attribution. Both bots' manifest settings are `travel_prediction=nominal`, `station_ordering=stable`; these observations do not qualify the rejected experimental predictors/orderings or establish broader model strength.
