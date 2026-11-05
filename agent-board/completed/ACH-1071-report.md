# ACH-1071 report: what the mobility-refuge choice actually costs and buys

Author: Claude, 2026-10-25. Analysis and a proposal only. Read-only use of the preserved ACH-1068 captures (`runs/ach-1068/direct-qualified`): no ach-workspace Cargo build, no native call, no source edit, nothing written under `runs/`, no training. Labels: **proven** (read from the recorded runs), **computed** (derived from recorded data by the script), **unproven**.

Reproduce every number: `python -I agent-board/completed/ACH-1071-evidence.py` from the repository root.

## 1. Summary

1. **The accepted high-point choice did not cost travel time in these pairs (proven).** With mobility positioning the railgun unit fired its first shot 10 ticks earlier in the singleton (832 versus 842) and 9 ticks earlier in the mixed run (832 versus 841). Path length is comparable in the singleton (2,155 versus 2,187) and 329 units longer in the mixed run, which did not delay the first shot.
2. **Kill time is set by shot cadence, not travel (proven).** The railgun needs 8 shots at a steady ~210-tick cadence: 4 to remove the defenders and 4 to bring the 2,900-health `armlab` down (each hit does about 851). One extra or missing shot moves the finish by one reload cycle; tens of ticks of travel are invisible.
3. **The singleton +12 ticks is cadence noise; its real difference is damage taken (proven, n=1).** The unit lost 292 health at the elevated station and 585 at the baseline station (the `armstump` fired 4 shots versus 7), and spent 230 versus 336 ticks inside a live enemy's weapon range.
4. **The mixed +252 ticks is an interaction, not a terrain cost (proven for the mechanism, n=1 for generality).** The idle ordinary peer ended 74 units further south, which put the armstump at the peer's range limit at tick 960 and then permanently outside the peer's ±105° mount arc from tick 1024. The peer fired once instead of twice, the armstump lived about 210 ticks longer (removed at 1274 instead of 1064), the railgun needed an 8th shot and absorbed 6 armstump shots (525 health lost versus 97).
5. **"No casualty savings" holds only for unit counts.** Health lost moved by -50% (singleton) and +440% (mixed). A qualification must report resource and health loss, shots per unit and exposure separately; unit-loss counts alone hide all of it.
6. **Every cell is one deterministic run.** A 74-unit difference in where an idle unit stopped flipped the mixed result, so one pair cannot qualify or disqualify the feature. The proposed comparison (section 5) is built around that.

## 2. The four preserved runs

| Run | Final tick | Railgun first shot | Railgun shots | Armart removed | Armstump removed | Lab removed | Railgun health lost | Armstump shots | Ticks inside a live enemy's range |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| singleton, off | 2,125 | 842 | 8 | 848 | 1,274 | 2,122 | 585 of 2,200 | 7 | 336 |
| singleton, mobility | 2,137 | 832 | 8 | 838 | 1,286 | 2,136 | 292 of 2,200 | 4 | 230 |
| mixed, off | 1,939 | 841 | 7 | 847 | 1,064 | 1,935 | 97 of 2,200 | 1 | 133 |
| mixed, mobility | 2,191 | 832 | 8 | 840 | 1,274 | 2,188 | 525 of 2,200 | 6 | 296 |

All four: actor completed, requested success, zero unit losses, zero rejected orders, no actor/referee disagreement. Peer (`legrail`) shots: 2 in mixed-off (ticks 766 and 960), 1 in mixed-mobility (766). The lab's health steps (2,900, 2,049, 1,198, 347, removed) are the same four hits in every run; they land after the armstump is gone.

## 3. Findings

**F1 Travel is not on the critical path (proven).** The railgun keeps moving until ticks 1,606 to 1,786, long after its first shot at about 832 to 842, and its path is 55% and 66% longer than the straight line in the singleton off and mobility runs (both pay a ridge detour). The mobility station (2,692, 1,021 at ground height 167.3, versus 2,764, 820 at 145.4 for the baseline) was reached with no measurable delay to the first shot.

**F2 The finish is cadence-bound (proven).** Railgun shots land at ~210-tick intervals once the defenders are down (singleton off: 1,272, 1,482, 1,694, 1,904, 2,116; mobility: 1,284, 1,496, 1,706, 1,918, 2,128). The singleton difference of 12 ticks is the armstump dying 12 ticks later (1,286 versus 1,274), so the fourth shot, and every shot after it, shifts by 12.

**F3 What the elevated station bought in the singleton (computed, n=1).** The armstump first fires at tick 1,160 against 1,048, fires 4 shots against 7 (health lost 292 against 585, so most or all landed), and the railgun spends 106 fewer ticks inside any live enemy's weapon range. Health lost halves. That is consistent with the elevated station delaying the defender's engagement, but one pair cannot separate "higher ground" from "a different position": the stations also differ in distance to the target (665 versus 689). It is not evidence of a general benefit.

**F4 Why the mixed pair got slower (proven mechanism).**
- The peer's orders are identical in both runs up to tick 810 (a `cancel_orders`), then differ: the baseline peer gets one more order and is canceled at 870; the mobility peer gets five orders (840 to 900) and is canceled at 915. I did not trace why the orders differ; the likeliest source is the squad station logic reacting to the railgun's different position, which is an inference. The peer therefore stops at (2,540, 1,304) in the baseline and (2,539, 1,378) with mobility.
- The peer's mount is a turret with `max_angle_difference` 210 (half-arc 105 degrees), range 650, hull facing 90.6 degrees. In the baseline the armstump bears 92.9 degrees off the hull at tick 960 and 98.3 at 1,040: inside the arc and in range, so it fires at 960. With mobility the armstump is 650 away at 960 (exactly at the range limit) and from tick 1,024 on its bearing is 109.5 to 113.6 degrees off the hull: **in range but outside the arc** until it dies at 1,274. An idle unit's hull does not turn, so it never fires again.
- **Terrain blocking is ruled out (computed):** the peer's firing line to the armstump clears the ridge crest at (2,564, 1,303) by about 6 units in both runs, and the mobility peer was in range with a clear line at ticks 1,040 to 1,260.
- Consequence: armstump removed at 1,274 instead of 1,064, one extra railgun shot, 6 armstump shots fired at the railgun instead of 1.

**F5 The world layer does not turn a cone-limited idle unit (source-verified).** The hull-alignment fallback in `world.rs` (the `KeepPointingTo` branch) triggers for a mount that is not a turret or that has a script yaw limit; it does not consider `max_angle_difference`. A turret with a 210-degree arc and a canceled order is left facing wherever it stopped. Recoil's auto-targeting also refuses targets outside a mount's angle constraint, so the engine side may be faithful; the gap is that nothing in the hierarchy orients an idle cone-limited unit toward a known threat in range.

**F6 What this means for the earlier ACH-1068 reading (stated carefully).** The result doc says completion times went 2,125 to 2,137 and 1,939 to 2,191 "with no casualty savings", and keeps the feature experimental. Both statements stand, but the second ordering's cause is not the high-point choice's cost, and "no casualty savings" is true only of unit counts. The decision to keep it experimental is still right: n=1, one family, one peer pattern.

## 4. Candidate follow-ups (small, measurement first)

1. **Record `target_in_arc`** per armed unit per tick, plus idle ticks with a live known target in range but outside the mount arc. Measurement only; it would have exposed F4 immediately.
2. **Idle orientation for cone-limited units** (a declared opt-in, not an edit to existing behavior): when an own armed unit with `max_angle_difference` below 360 is idle and a known threat is within its range, issue a zero-throttle hull alignment toward it. This closes a gap that is independent of terrain choice and affects `off` and `mobility_refuge` alike, so it must be tested as its own arm and not folded into the terrain comparison.
3. **Station-stop sensitivity control:** every cell gets a perturbation twin (the ordinary unit's spawn shifted by a small declared offset, for example 16 units) so the noise floor of each metric is measured, not guessed.

## 5. Proposed frozen paired comparison (not run)

**Goal:** decide, with declared rules, whether `mobility_refuge` has useful headroom before any terrain learning. No training, optimizer, promotion or E3 change; frozen captures are not reused or overwritten.

**Families** (each reported separately; unsuccessful ones recorded unchanged): ridge shelf with ordinary bypass (the ACH-1068 family); choke with bypass; rough route with cliffs; and a flat control with identical force and objective (expected exact parity of final-state hash).

**Sizes and mixes:** seeded random sizes stratified over 1, 2 to 4, 5 to 16, 17 to 64 and 65 to 256 units; seeded faction mixes from the ACH-1059 pools; usual resource parity plus explicit disadvantaged cases. Fixed sizes are diagnostics, not curriculum boundaries. Each cell includes at least one unit whose movement class can use the differential terrain and one that cannot.

**Arms and pairing:** `terrain_positioning: off` versus `mobility_refuge`, identical seed, spawns, unit IDs and catalog; plus the perturbation twin from section 4.

**Staging and budget:** Stage 0 = one cell per family and size stratum (16 cells), 2 seeds, 2 arms, plus twins: 128 compact native calls, to measure the noise floor and confirm flat parity. Stage 1 expands to 8 seeds per cell only if Stage 0 shows a signal above the noise floor: 16 cells x 8 seeds x 2 arms = 256 further calls. No retries. The per-call wall time is not recorded in the preserved material, so the total time is **unknown**; I have not estimated it.

**Metrics, always separate, never merged:** own resource value lost (metal and energy separately); health lost by role; kill time and each unit's time to first shot; shots per unit and enemy hits taken; observer continuity (ticks with a legal line-of-sight contact on the objective, and sole-observer ticks); accepted versus reached terrain stations and travel time to them; ticks inside live enemy weapon range; per-unit `target_in_arc` coverage and idle-in-range-outside-arc ticks; actor/referee agreement.

**Proposed decision rules (root to confirm or replace before any call is made):** a family shows useful headroom when the paired difference in resource value lost is negative for the large majority of paired seeds in at least two size strata, the paired kill-time difference is not worse than one reload cycle of the slowest damaging unit, no cell loses actor-confirmed success, and the flat controls match exactly. Thresholds are placeholders for root to set; I have not tuned them on the preserved data. Terrain learning needs headroom in at least two families.

## 6. Unknowns and limits

- Each preserved cell is one deterministic run; nothing here estimates variance.
- Whether the singleton's halved damage comes from elevation or from station position is not separated by these data.
- The peer-arc mechanism is proven for these runs; how often it occurs in other forces is unmeasured.
- Per-call native cost, and therefore the wall time of the proposed comparison, is unmeasured.
- Observer continuity was not re-derived here; the preserved summary and the earlier failed-evidence note in the ACH-1068 results cover it.
- No recommendation here changes any frozen input, result, label or default.
