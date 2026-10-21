# ACH-939: ACH-935 coordinated Screen-search casualty diagnosis

Status: read-only native evidence diagnosis. No source, build, or episode was changed or rerun.

## Finding

The three excess main-force losses in the coordinated probe occur during the new current-contact handoff, after the force focuses on enemy artillery 4294967302. The deaths are Flash 4294967297 at tick 538, Pawn 4294967296 at tick 614, and Pawn 4294967300 at tick 654. The leading units are inside one or more known enemy weapon envelopes before long-range support has joined the fight. The evidence supports this chain: coordinated Screen/Engaged membership enables combat focus and per-unit firing stations on a current target; the positioner measures aggregate force strength and stages units according to their own weapon ranges; the forward short-range units enter close contact before the long-range units are firing. It does not support attributing each fatal shot to a particular enemy.

The controlled comparison isolates the handoff as the relevant changed behavior. `probe-advance` and `probe-coordinated` have the same physical state and positions at ticks 396 and 405, with the same analytic policy and returned current contacts. At tick 405 both have the same Screen/Engaged plan and the same six-unit cohort. Advance reports `focus:null`, phase `formation`; Coordinated reports `focus:4294967302`, phase `surround`, and the aggregate `enemy_to_own_power` is 0.1083. Coordinated emits six current-contact station preferences and six combat-intent proposals. Advance remains in formation positioning. The trajectories diverge after those commands are applied.

The coordinated replay first records health loss on Flash 7297 at tick 446 (730 to 716 HP); it first fires at tick 485 and is last seen with 1.86 HP at tick 537, then absent at tick 538. Pawn 7296 first loses health at tick 552 (370 to 356 HP), first fires at tick 557, and is last seen with 11.51 HP at tick 613, then absent at tick 614. Pawn 7300 first loses health at tick 598 (370 to 361 HP), first fires at tick 564, and is last seen with 4.43 HP at tick 653, then absent at tick 654. The locations below are their last recorded positions; distances to current enemy contacts show the danger without identifying the damage source:

| Friendly death | Closest current enemies at death | Interpretation |
|---|---|---|
| Flash 7297, last at tick 537, at (2259, 744) | Enemy Flash 7304 at 84, range 180; artillery 7302 at 148, range 710; Pawn 7305 at 161, range 180 | Multiple enemy weapons can reach it. |
| Pawn 7296, last at tick 613, at (2235, 479) | Artillery 7302 at 152, range 710; Warrior 7303 at 202, range 325; Flash 7304 at 219, range 180 | It is inside artillery range and near other combatants. |
| Pawn 7300, last at tick 653, at (2138, 606) | Flash 7304 at 144, range 180; artillery 7302 at 177, range 710; Warrior 7303 at 301, range 325 | It is inside artillery and Flash ranges. |

The support lag is visible in the native frames: at tick 599 Pawn 7296 is at (2235, 479), while Rocketeer 7298 is at (1582, 565), about 655 units behind, and Shellshocker 7301 is at (1781, 965), about 500 units away. Shellshocker first fires at tick 581; Rocketeer first fires at tick 859. The two Pawns and Flash are short-range units (180), compared with the Shellshocker's 710 and Rocketeer's 475. This is consistent with an exposed vanguard, not a coherent line waiting for its long-range members.

By comparison, Advance has two total losses (the same scout loss at tick 155 and Warrior 7299 at tick 1708), five surviving main units, and target damage fraction 0.963774 at tick 1980. Coordinated destroys the target at tick 1219 with six main units having fired, but has four losses. The qualified ACH-905 learned C1 is not a direct full-trajectory control for this analytic-policy probe; its main-force losses occur much later (ticks 1344 and 1413) after a different learned policy trajectory. The valid causal contrast here is Advance versus Coordinated under the same ACH-935 fixed analytic policy and initial setup.

## Source mechanism

The frozen ACH-934 source archive is `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`; the candidate patch SHA256 is `20181bbc78b7b4d52931e6477437282eadf8e9858f711f22e61dce4d2482b299` (`runs/ach-934/wt`). The exact-current-contact handoff is gated in `crates/ach-core/src/runtime.rs`: Coordinated mode, coordinated execution, active Raid, before deadline/expiry, exact ordered Destroy target, Reposition and ChangeFormation permission, and a current contact inside the mission region. At the Screen/Engaged stage it sends the affected squads through the existing Engage path.

The existing `CombatPositioner` then selects a legal in-scope current focus and computes own power over the full engagement membership. Its enemy power estimate aggregates known combat profiles around that focus; `superior` is set only when the aggregate enemy/own ratio exceeds 2.0. The observed 0.1083 ratio is therefore not a per-unit threat-range or arrival-cohesion guarantee. In the non-superior path, normal firing stations are placed using each unit's own range (for a ranged member, nominal reach is about 0.82 of its own range, subject to other guards). Here the selected focus is an artillery unit with 710 range, while the two Pawns and Flash have 180 range. That combination makes the existing per-unit own-range station objective materially different from a policy that keeps those short-range units screened until support arrives.

The replay's combat-positioning event at tick 405 confirms focus, aggregate ratio, phase, and all six station preferences. Commands may be adjusted by travel waypoints and other runtime guards; the report treats station preferences as source intent rather than claiming every unit followed an unobstructed straight path.

## Bounded recommendation and limits

Do not accept Coordinated as-is based on this probe. A next experiment can test the source-owned synchronized arrival/pacing mechanism already being reviewed: retain Screen/non-Engage behavior while advancing and admitting units to combat positioning as the existing pacer observes a support-aware release condition. Preserve current-contact legality and per-unit firing-envelope checks. Compare Off, Advance, and the paced handoff on the same analytic-policy probe before considering the learned C1 pair.

This diagnosis does not establish that a particular pacing threshold will pass the casualty, deadline, all-six-firing, or target-damage gates. It also does not establish that artillery alone caused the deaths: at each loss, other current enemy combatants are also within their catalogued range. The evidence identifies a plausible handoff-and-arrival mechanism and a bounded next test, not a proven repair.

## Evidence

- Coordinated native capture: `runs/ach-935/evidence/probe-coordinated/{replay.json,decisions.jsonl,actions.jsonl,summary.json,manifest.json,referee.json}`.
- Advance native capture: `runs/ach-935/evidence/probe-advance/{replay.json,decisions.jsonl,actions.jsonl,summary.json,manifest.json,referee.json}`.
- Frozen source report and mechanism: `agent-board/ACH-934-report.md`; source snapshot: `runs/ach-934/wt`.
- Qualified learned-policy context only: `runs/ach-905/full/01-raid-ringed-nest-nominal-separated-C1-43/{replay.json,summary.json,manifest.json}`.
- ACH-935 runner SHA256: `a109876aab9743cec96caea4c62ea1e4d8ca0d1bc438182e2f7bd3787a7366f7`; frozen source archive SHA256: `d22748dd0e1f38cf65f82e77ea3538284f5160a14ef4eea90c56d6a2d201fe13`; `phase2_authorized` was false.
