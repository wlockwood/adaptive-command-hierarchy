# ACH-1072: general tactical high ground

The new opt-in `terrain_positioning: tactical_high_ground` applies a useful-height preference to all eligible ground combat units. Ordinary accessible hills qualify; movement-class exclusion is an additional benefit rather than an admission requirement. Existing `off` and `mobility_refuge` modes remain unchanged. No training started and no model was promoted.

## Policy and evidence

Height value competes with extra route travel beyond the ordinary destination's straight-line distance. General units use weight 1, primary ballistic cannons weight 2, and enforced high-trajectory cannon artillery weight 4. These are explicit heuristic preferences, not weapon-range multipliers. A known enemy-class exclusion adds 4 utility units. The calculation is `weight * height_gain / 16 - extra_travel_seconds / 2 + known_exclusion_bonus`. Exact route length, deadline and the existing 8-second / 384-unit search bound still constrain the choice.

The adapter derives primary weapon facts from the strongest damaging mount, using native Cannon type, positive gravity, tracking/hitscan state and high trajectory. No definition-name exceptions are used. Known movement classes come only from legally known profiles: own definitions, build options and disclosed enemy identities. Anonymous radar contacts do not disclose a class. Exclusion uses the disclosed enemy's body radius, with zero/unknown radius giving only conservative center-mask evidence. An unrelated blocked layer is insufficient.

A useful current peak can be retained instead of descending toward the normal destination. Cached choices recheck current route cost and current exclusion evidence. Losing identity or the economic value of a detour cannot preserve a stale protection bonus. Existing region, minimum-range/exclusion rings, LOS observation margin, allocation transaction, travel clearance and ownership checks remain authoritative. The preference still acts in the existing tactical focus or disclosed Raid-objective context; anticipatory terrain deployment without contacts remains future work.

## Native diagnostic

[Legsrail playback](../runs/ach-1072/qualified-v2/result-legsrail-tactical_high_ground/replay.html) and [artillery playback](../runs/ach-1072/qualified-v2/result-armart-tactical_high_ground/replay.html) were played and inspected in the browser. Every movement class shares the same open mask in this diagnostic, so it demonstrates accessible hill choice rather than a special all-terrain-only mask. Heights and source unit statistics are identical across each pair. This is a small mechanics diagnostic, not a curriculum boundary or a broad performance assessment.

| Unit | Ordinary positioning | General height preference | Initial combat-unit losses |
| --- | --- | --- | --- |
| legsrail | Timeout, no actor-confirmed goal | Confirmed goal at 1,771 ticks | 0 / 0 |
| armwar, beam laser | Confirmed goal at 1,933 ticks | Confirmed goal at 1,669 ticks | 0 / 0 |
| armart, high-trajectory cannon | Timeout; survives | Timeout; destroyed | 0 / 1 |

The artillery regression is retained and prevents promotion. It selected terrain in 27 decision records and fired 7 shots; legsrail selected terrain in 11 records and fired 6 shots. The Warrior improvement is 264 ticks, or 8.8 seconds. No cannon-versus-laser advantage is inferred by comparing different units.

The flat artillery pair has exact final-state hash parity. The funded and legacy historical default controls and the prior `mobility_refuge` control also reproduce exact final-state hashes. Final runner SHA256: `a679708e3bd1e029def331846a1e50efc815ddba3e13da7a8292b4d8ba654c37`. [Machine results](../runs/ach-1072/qualified-v2/results.json) retain all outcomes and disagreements; all final calls have zero rejected commands and zero completion disagreements.

## Native range dependency: not implemented here

[ACH-1073](../agent-board/completed/ACH-1073-elevation-range-mechanics.md) is ready for Claude. MiniBAR already computes height/gravity trajectories, but firing, automatic selection, attack movement and obstruction gates still use nominal horizontal range. Catalog/export fields for Recoil height modifiers, boost and cylinder targeting are missing. Consequently the full downhill cannon reach advantage is not represented. This policy changes destinations; it does not fabricate ballistic range in ACH or give lasers a cannon bonus. The artillery failure's cause remains unproven; compare it again after the native correction rather than attributing the regression to that gap without evidence.

Source-backed cannon range must be qualified across uphill/downhill/flat firing and automatic acquisition, with laser controls, before a new terrain training campaign. Old campaigns must remain frozen. Full arbitrary Recoil trajectory/terrain parity is outside the present qualification.

## Verification and remaining work

859 Rust tests pass, one existing test ignored. Strict workspace Clippy, formatting and release build pass. Regression failures were observed for accessible-hill rejection, equal-height protected stations, enemy body-size misuse, stale cached protection and mixed-case Cannon classification before their fixes. Five adapter tests cover physical primary selection, source catalog examples, anonymous radar nonleak, legacy defaults and known-class validation. Independent final source review found no remaining critical issue.

Both browser playbacks complete without errors. There were 19 finite native calls: six map-header rejections, one missing BOT fallback-mask rejection, one accepted two-tick construction check and eleven final calls. Rejections are preserved; no historical result was overwritten. Two full new captures and compact controls use about 108 MiB, reusing the existing Cargo cache.

The native range dependency, artillery survival regression, terrain-occlusion guarantees, no-contact deployment, and broad random-size/faction qualification remain open. Candidate enumeration still scans the height grid per eligible unit; only candidate count and route attempts are bounded, so large-roster performance needs measurement. [ACH-1071](../agent-board/completed/ACH-1071-terrain-value-qualification.md) retains the wider value/travel-cost comparison work. The prepared next campaign stays launch-disabled.
