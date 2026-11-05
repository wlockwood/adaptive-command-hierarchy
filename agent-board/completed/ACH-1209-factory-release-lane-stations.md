# ACH-1209 Keep owner-controlled waiting stations out of factory release lanes

Status: DONE (bounded delivery reviewed by root, November 2, 2026). Historical notes follow.

The completed ACH-1208 curriculum qualification exposed a real dynamic release obstruction in orientation05: a full-work Pawn remains inactive behind an active Pawn, while static factory corridors pass. The frozen20-case verdict and inputs stay unchanged. See [mechanical diagnosis](../../runs/ach-1208/curriculum-v2-mechanical-diagnosis.md) and [reviewed source proposal](../../runs/ach-1208/factory-release-lane-source-proposal.md).

Implement current own-factory release capsules from the existing public `FactoryEgressCheck` geometry. Thread them into the existing combat owner and reserve Hold station choices, retaining actual owner/epoch/mission, fixed peers, region, terrain, body and threat constraints. Include the owner's stopping tolerance. Never issue quartermaster commands over a Combat lease. Empty/stale/destroyed-factory context must not preserve a stale reservation. Unknown geometry is unavailable proof, never invented clearance.

Agent claims: new core `factory_release_lanes.rs` and focused tests; `combat_positioning.rs`; TeamRuntime and narrow core runtime setter; new opening `release_lanes.rs`. Root registers modules and adds the pre-team-step adapter call in opening `runner.rs`. Root separately owns the explicit continued-production control and fresh-trainer output preflight.

Required checks: actual positioner and reserve owner regressions, all lane orientations, fixed/engaged/scout/reset cases, cached/stopped station handling, current authority and body/terrain constraints, removed/stale context, legacy empty-context parity. No-proposal/settled recovery remains outside the prevention claim unless implemented through a real owning-controller API.

Native qualification is not authorized by this page alone. Root may prospectively register at most two compact comparison calls after source review and passing checks, within the existing48-slot total and with no captures. No old qualification ledger is reused; no heldout fitness or promotion claim.


## Root scoped closure, November 2, 2026

Paired compact comparison qualified exact target job14 release at tick4932 versus baseline live full-work/no release at9000. A later job18 is still physically blocked; no all-jams claim. See the native audit and live ACH-1214 diagnostics follow-up. Owner ingress preserves final leash/token/mission and proves each current route; no engaged/scout/held/no-proposal takeover.

See [combined results](../../design-docs/ACH-Board-Takeover-Results.md) and [execution ledger](../../runs/ach-1208/progress.md). Completion records this bounded delivery, not runtime activation or production promotion.
