# ACH-851: bounded advancing-line source review

Status: review complete, one P2 finding, 2026-10-21. Owner: Codex campaign-results helper. Read-only source review; no source/build changes or native tests performed by this reviewer. Coordinator owns additional tests and native qualification.

## Finding

**P2: Screen combat is indistinguishable from precombat staging at the new lane gate.** In `runtime.rs`, `plan_intents` maps the Screen plan to `ExecutionIntent::Hold`, and the construction of `engagement_units` includes only Assault, Engage or Support for nonlegacy plans. Consequently a Screen force has an empty engagement set. In `combat_positioning.rs`, `main` derives from that set, and every possible `focus` is filtered through `exchanging`, which searches `main`. Thus `focus` is always absent for Screen, even with a current visible combat unit exchanging fire at point-blank range. The new line condition treats that absence as precombat and rewrites Screen destinations during combat.

The transformation itself is a real lateral destination change: `shift = cached_lane - project(preferred)` and `candidate = preferred + lateral * shift`. For example, an eastward advance with a member initially at z=500 and a Screen station at z=1000 rewrites that station to z=500, regardless of a nearby current combat contact, whenever the engagement set is empty. The existing allocator/exclusion constraints still apply, so this is a behavior-scope error rather than a demonstrated authority escape. It can also turn a valid Screen station into a constrained or unplaceable request.

Keep support for empty-engagement Screen staging: requiring membership in `engagement_units` would remove the intended wide-front behavior demonstrated by the public Screen test. Instead distinguish actual nearby current combat contact from the engagement-only surround focus, using legal observations and a coherent main-force range/proximity criterion. Add paired tests proving that empty-engagement/no-contact Screen staging preserves lanes, while empty-engagement/in-range-contact Screen combat does not receive the lane rewrite.

## Other checks

No additional confirmed safety, authority, identity or default-parity defect found in the inspected diff.

- Formula: `forward` is normalized rally-to-region direction; `lateral` is its perpendicular. Adding only `lateral * shift` preserves the raw station's forward projection algebraically, including diagonal axes. Allocator and travel avoidance may subsequently change the final station/waypoint, so preservation describes this transformation rather than a hard guarantee on issued commands.
- Authority: the new path requires Raid, live/nonterminal order, Reposition and ChangeFormation, mobile combat membership and the proximity gate. Existing region/map margins, spacing, exclusion, movement and held-forward guards remain downstream. It does not create proposals or alter owner, epoch, mission or validity.
- Cache: lane entries carry owner/epoch; mismatches reseed from current legal own position. Mission and configure changes clear lanes. Regroup disables the feature through runtime configuration. Cache survival through partial proposal absence deserves the coordinator's lifecycle tests, but I did not establish a reachable violation from the reviewed source.
- Defaults: `Assigned` is the enum/default config value, and serializing that value omits the field. The line branch stays inactive and configure's old physical/approach behavior is preserved when line remains false. Historical execution rejects opt-in line configuration.
- Identity: explicit line configurations select distinct executor v20-v27 identities across synchronized/turn-aware/approach combinations. Effective manifests include `travel_formation`, and serialized nondefault config contributes to configuration identity.

This review supports no uniform tactical gain, less stopping, successful native deployment or model promotion claim. Those require the coordinator's matched qualification evidence.
