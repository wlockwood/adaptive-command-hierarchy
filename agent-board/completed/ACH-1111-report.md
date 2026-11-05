# ACH-1111: Dynamic opening team contexts

Implemented opening-only team lifecycle APIs without changing `TeamConfig` serialization or supplied-force validation.

## Interfaces and behavior

- `TeamRuntime::new_opening(config)` permits zero initial combat units and zero to 32 active Raid/Defend contexts. Ordinary `new` still requires two to 32 nonempty platoons. Opening `all_terminal()` remains false: the opening horizon governs economic measurement.
- `add_opening_platoon(spec, snapshot)` creates persistent exact-asset objectives from legal current observations. Empty contexts wait for produced reserves. Explicit initial members must already be reserves; existing active objectives cannot lose units implicitly. Each new objective receives a monotone mission identity. Retired platoon IDs cannot be reused.
- `update_opening_platoon(spec, snapshot)` preserves mission identity, increments revision, retains members, controller owners and epochs, and revises target, priorities and operating regions through the existing mission book. Terminal missions cannot reopen. An empty member list preserves membership; a nonempty list must match the existing assignment.
- `retire_opening_platoon(id, tick)` explicitly returns this context's live members to reserve with new ownership epochs and native movement/fire reset requirements. It supersedes stale pending resets. Reserve holding and allocation cannot command those units until reset acknowledgments arrive. Defend retirement records failed protection with `ProtectionAbandoned`; Raid retirement records cancellation with `Superseded`. Already-terminal outcomes remain intact.
- `quartermaster_proposal(command, epoch, valid_until)` uses owner 3, the sole team roster and the same global proposal allocator as tactical/reset/reserve commands.
- `register_opening_project` and `forget_opening_project` delegate project cancellation authority to the sole roster. That authority survives builder loss.
- `retired_opening_missions()` archives retired outcomes. `opening_mission_closures()` retains parent revision/retirement outcomes, including revisions followed by retirement before another tactical step. Pending revision closures also appear in the next normal platoon decision. Lost members remain in assignment accounting after retirement.

The existing synchronization path already enrolls newly observed combat into reserve and noncombat builders/factories/structures under owner 3. Opening initialization now accepts these without requiring a supplied army or fabricated objective, and does not reinitialize when there are zero contexts.

A narrowly scoped subordinate flag changes only opening lost-force reports: an empty Raid context is blocked pending reinforcements until its finite deadline. Actual target loss, witnessed success and prior terminal outcomes remain authoritative. The default flag remains false for all existing standalone and supplied-force workers.

## Integration order

Call `step(snapshot, feedback)` first to synchronize the team's legal observation. Add/update/retire APIs require that same current tick and identity. Then request Quartermaster proposals. Explicit same-tick membership changes can invalidate commands already returned by `step`; reauthorize those proposals against the current roster before native emission, or add empty contexts and allow the next allocator pass to assign reserves.

Do not infer completion or productive income from these contexts. The construction bridge retains that evidence independently, using the same team roster/project authority.

## Files

Owned changes: `team/runtime.rs`, `team/config.rs`, new `team/opening.rs`, new `tests/opening_teams.rs`. Root additionally authorized the minimal opening-validation wrapper in `team/qualification.rs` and narrowly scoped subordinate flag, parent revision/retirement methods and report guard in `src/runtime.rs`. No existing `TeamConfig` fields changed. No changes to platoon/unit learned observation dimensions.

## Verification

Seven focused public-API tests were authored before implementation or as additional regressions. Root observed the initial missing-API failure and authorized implementation. Tests cover zero-context persistence; supplied validation; fresh owner 3 and combat enrollment; post-construction exact-asset defense; empty Raid waiting and finite failure; legacy empty-force failure; asset loss; global proposal identities; orphan cancellation authority; revision/member/epoch preservation; retirement resets; active-objective theft rejection; and revision closure publication.

Direct rustfmt passed on owned team files/tests. Root confirmed all seven original pure opening-team tests green. This task made no Cargo or native calls and consumed no qualification episodes.

### Reconnaissance handoff regression

Root requested a pure Stage C bootstrap regression: a produced reserve scout joins an exact-own-mex defense context, with an explicit evasive reconnaissance job surveying public opponent-start coordinates. No enemy contact or hidden target identity is needed.

The new eighth test exposed a real ownership race. Root reproduced receiving owner epoch 2 becoming scout-owner epoch 3 before acknowledgment of the epoch-2 native reset proposals. An opening-only guard now excludes blocked handoff units from scouting ownership synchronization. After both reset acknowledgments, the existing scout detachment can advance the epoch and emit legal reconnaissance movement normally. Supplied-force and standalone scouting retain their prior behavior.

The first post-fix run passed the reset/epoch assertions but correctly held position in the tiny generic fixture: the existing scouting controller requires 64-unit search legs, while the generic fixture had speed 10 and a 100-unit map. The regression now uses a 1,000-unit map, speed 100 and disclosed sight 300; no search behavior changed.

Root confirmed **85 pure checks passing**, covering the budget suite, all eight opening-team tests and existing team allocation, assignment, mission, operation, qualification, route and runtime suites. This qualifies the source APIs and regression behavior only; native Stage C qualification remains root's responsibility.
