# ACH-833: recorded weapon launches in the replay viewer

Implemented only the five viewer source files under `crates/ach-runner/viewer/`; no Rust, core, or native changes.

Selected owned/referee units now show **Weapon launches**, the cumulative total and per-weapon native launch-event counters. Help text explains that an event may contain multiple projectiles. Missing telemetry shows **Not recorded**; an empty recorded vector shows **0 cumulative · no weapons**.

A subtle warm outline flashes only after comparable counters increase between consecutive recorded frames in the displayed perspective. It lasts through six playback ticks after the recorded increase and is deterministic when seeking in either direction. Counts use the preceding world sample; future samples cannot trigger an early flash. Initial positive counters, unavailable counters, changed weapon-slot counts, and counter decreases do not invent an increase. Directions, commands, and health never trigger the flash.

Actor launch history uses actor units only. Referee history uses referee units. Contacts remain redacted and receive neither counters nor flashes.

Validation: `node --test crates/ach-runner/viewer/model.test.js` passes all 23 tests, including timing before/at/after a launch, sparse-frame flash expiration, repeated forward/backward seeks, missing/empty counters, baseline/reset behavior, and actor/referee/contact separation. `node --check` passes for `app.js` and `model.js`; scoped `git diff --check` passes (only Git line-ending notices).

Raw replay probe: `runs/ach-830/probe-2/raid-ringed-nest-31-learned/replay.json` has 1,748 frames, final tick 1,747, stride 1. First side-0 launch flash is tick **102**, unit **4294967307**, count `[1]`; first side-1/referee flash is tick **102**, unit **4294967305**, count `[1]`. The root agent will build the exported viewer and validate it visibly in Chrome; that visual check is not claimed here.
