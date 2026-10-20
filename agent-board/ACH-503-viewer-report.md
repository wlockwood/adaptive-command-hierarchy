# ACH-503 platoon-plan inspector

Added offline inspector support for the side-tagged `platoon_plan` event. The model parses only the expected report shape, stores valid reports under their mission key, and selects the latest event at or before the scrubbed tick for the selected side and active mission revision. Malformed and legacy events are ignored; plan IDs remain strings.

The mission detail panel now shows the current plan and stage, start ticks, requested and pending requests when present, rationale, and a role/anchor/mode/target/unit-count line for each squad. All recorded values enter the DOM through text content. Native report IDs remain strings; `SquadPlanReport.units` is rendered and validated as a nonnegative integer count.

Verification passed:

```text
node --test crates/ach-runner/viewer/model.test.js  # 16 passed
node --check crates/ach-runner/viewer/model.js
node --check crates/ach-runner/viewer/app.js
git diff --check -- <four viewer files>
```

The tests cover backward scrubbing, mission revision changes, side isolation, malformed details, large squad/target identifiers, and the actual native raid replay report shape. The final browser inspection is left to the root integration pass.
