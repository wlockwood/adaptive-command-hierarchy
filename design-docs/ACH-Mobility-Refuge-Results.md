# ACH-1068 mobility-specific high ground

The opt-in `mobility_refuge` executor now gives slow all-terrain units useful high-ground choices using their actual movement class. The funded singleton legsrail capture reaches an elevated station on an ordinary-ground exclusion shelf and keeps firing while preserving actor-confirmed target destruction. This is a mechanics qualification, not evidence of improved tactical performance. No training started and no model was promoted.

[Play the singleton capture](../runs/ach-1068/direct-qualified/result-ridge-single-mobility_refuge/replay.html), especially ticks 1500–2137. [Mixed-class capture](../runs/ach-1068/direct-qualified/result-ridge-mixed-mobility_refuge/replay.html). [Machine results](../runs/ach-1068/direct-qualified/qualification-results.json).

## Implementation

The catalog already gives legsrail TBOT3 and speed 42. Procedural masks previously gave all classes identical access. Explicit `differential_terrain` now authors elevated rough shelves in ridge/choke encounters: TBOT3 can use them, ordinary classes keep a connected bypass, and absolute walls remain blocked to every class. This is authored MiniBAR geometry, not verified BAR/Recoil slope conversion. Defaults and flat maps remain unchanged.

`BotConfig.terrain_positioning: mobility_refuge` is opt-in. The positioner checks actual own class, circular-body clearance, bounded routes and travel time, useful mission/range geometry, exclusion zones, authority, spacing, occupancy and deadline. It does not use unit names or assume a height damage bonus. Approach waypoints advance toward a current disclosed requested target and release on arrival; combat stations remain stable while useful. Unsafe allocation restores the ordinary transaction. A strictly clear direct segment can prove a short route without a coarse grid center overshooting into the minimum firing ring; global routing is unchanged.

Terrain moves preserve the sole current observer's geometric sight margin. Radar cannot substitute for LOS. This guard does not establish arbitrary terrain-occlusion parity. Actor-facing inputs remain public terrain and legal contacts; no referee positions enter the selector. No neural input or model schema changed.

## Final frozen comparison

All four ridge runs retain actor/referee agreement, zero combat-unit losses and zero rejected commands.

| Case | Ordinary positioning | Mobility preference | Interpretation |
| --- | ---: | ---: | --- |
| Singleton legsrail | 2,125 ticks | 2,137 ticks | +12 ticks / 0.4 seconds |
| Legsrail with ordinary legrail | 1,939 ticks | 2,191 ticks | +252 ticks / 8.4 seconds |
| Flat singleton | 2,125 ticks | 2,125 ticks | Exact final-state hash parity |

The singleton reaches within 5.54 world units of selected station (2688, 1024). Its last three shots fire at sampled elevation 167.28, versus 145.44 in the ordinary control. Both use the same source weapon statistics. Every sampled native position in both final opt-in ridge captures passes a circular-body audit for its actual class, including the ordinary peer's bypass. These facts show selection, actual movement and firing; they do not prove a useful win-rate or value-preservation gain. Mixed-force time cost remains a reason to keep this experimental.

The funded and legacy historical default controls reproduce exact final-state hashes. Final runner SHA256: `4ce6ccc4464d316534cddcf0d784defb34a7bea4b3a11cc5219d6de7a914a041`.

## Verification and retained failures

847 Rust tests pass, one existing test ignored; strict workspace Clippy, formatting and release build pass. All 32 procedural Python tests pass, including unchanged default map hashes, flat identity, capability masks, spawn clearance and connected bypass. Both final browser playbacks and twelve captured inspection frames complete without browser errors.

There were 38 finite native calls across separately declared probe plans, including four preserved setup rejections and two short construction checks. Initial captures showed no intervention; a rear radar could not disclose the named objective across the ridge. A forward radar was then destroyed because armart's source range is 710. The corrected setup records a range certificate with minimum initial enemy distance 1,027 and a 300-tick observation check. A later captured hill move lost the only LOS observer and failed actor confirmation despite the referee kill; that failed evidence remains intact. Observer and coarse-route regression tests failed before their fixes. Final qualification replaces none of those artifacts.

Artifacts use 761 MiB in the existing run workspace; the shared Cargo cache was reused. The old overnight recordings, policies, anchors and disabled next-campaign recipe remain untouched.

## Remaining work

[ACH-1071](../agent-board/completed/ACH-1071-terrain-value-qualification.md) covers detour cost and wider composition/size qualification before default enablement or terrain learning. Static tactical height selection is only a first slice of ACH-1054: learned terrain inputs/actions, pressure validation, choke decisions and extractor-outpost construction remain open. The next campaign remains launch-disabled.
