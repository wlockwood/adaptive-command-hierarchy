# ACH-892 isolated shooting-yield candidate

Status: source/core/identity GREEN; returned to root for native qualification. Implementation exists only in `runs/ach-892/wt`, restored from the exact frozen ACH-882 v1 source. No main-checkout product files, MiniBAR physics, model, mission goals, native source, release binaries, commits or staging were changed by this task. The worktree's parent MiniBAR junction was read as a dependency only.

## Change and causal scope

`TravelRequest.fixed` now means an actual stop/cancel reservation. New `may_steer` separately protects a continuing station Move from detours. In the opt-in normal Raid surround, in-envelope, held and otherwise protected moving units reserve their actual outgoing station goal rather than an invented stationary point. Outside this transit mode the prior request construction and motion-prediction scope remain unchanged.

Before detours, the positioner can choose an individual shooting yield for an engaged, unheld Combat member with a live owned mission proposal, a current in-range focus, a non-front-limited weapon profile and complete legal own ground kinematics. Deterministic sorted-unit selection forecasts actual outgoing station commands, then tests the candidate's real `None`-goal braking curve against every other reservation. The candidate must stop within the existing 1.25-second forecast, remain inside effective range, authority, map/body margins, movement/forward/exclusion constraints, and resolve every predicted spacing conflict. A counterpart must retain a progressing station command. After one yield clears a pair's conflict, the passing member is not also stopped.

Accepted yields become actual `CancelOrders` and physical stop reservations before detour selection. They never alter the allocated station, station stopped latch, owner or epoch. `travel_holds` lists the actual canceled units in positioning evidence; it is omitted entirely when empty so Off/no-focus report schema bytes retain their prior form.

The separate conservative gate permits outside-range detours only for an identified armed `Combat` focus. An unarmed factory cannot authorize those detours, while an already useful factory-focused firing yield remains possible. Existing detour angles, standoff rings, authority guards and the station allocator are retained.

## Revised hold persistence

The initial fixed 38-frame hold timer was disproven before delivery: physically stopping Pawn 1 at 915 and blindly resuming at the recorded tick-960 other-Pawn pose forecasts only **67.676 units** of clearance. Root explicitly rejected blind expiry and a replacement duration formula.

The delivered implementation has no stored timeout or indefinite hold latch. Every decision recomputes utility, physical stop, passing-command progress and spacing from fresh legal observations. A useful individual firing hold can renew while those checks succeed; it releases when the nominal station path is clear or current target/range/engagement/authority/lifecycle no longer authorizes it. The 960 regression now retains exactly one safe useful hold instead of resuming the known conflicting chord or canceling the passing member. Persistence is bounded by repeated current safety/utility and mission checks, not a fitted wall-clock duration. Station arrival remains independently governed by the existing 8/20-unit stopped latch.

## Motion and evidence limits

Global Nominal behavior is not switched to physical forecasting. Only the new yield safety check uses existing `GroundMotion` for all outgoing station trajectories; the accepted CancelOrders then carries that same physical braking reservation into steering. Ordinary detour scoring keeps its configured nominal/physical mode. Protected nominal moving reservations necessarily change some detour bearings; root must recheck the original **106.87-unit native Pawn/Blitz gain**, not infer it from the core fixture.

The collision-free forecast does not model terrain, collision drive state, impulses or a stuck passing member. A legal observed velocity is not private drivetrain speed. Predicted progress can therefore differ from native progress near the factory. No additional elapsed-time or nonprogress threshold was fitted. Repeated native useful-yield/stall behavior and actual launch continuity remain qualification gates. Effective range and an armed profile alone do not establish firing.

## Tests and artifacts

Initial RED (`runs/ach-892/red.log`) reproduces both source-proven failures: the exact two-Pawn 915 state continues both crossing Moves, and an unarmed factory still authorizes outside-range detours.

Focused final checks, offline with `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_INCREMENTAL=0`, and the existing shared `runs/ach-809/target`:

- **71 core library tests pass**, including exact-915 single physical yield, deterministic permutation, actual moving protected reservations, unknown/unsafe/out-of-range stop rejection, held/unengaged/front-limited/Off/non-Raid/expired/authority controls, clear-path release, established-hold current-target-loss release, and unsafe-960-resume/renewal (`core-lib-final.log`).
- **11 public transit tests pass** (`public-final.log`). Their closed loops remain separated with bounded arrival and unchanged stations. The former tick-750 static-Pawn oracle was corrected to compare both actually issued moving commands; its restored-clearance requirement is now >=0.999 of the original 96-unit spacing rather than the old static-point >=0.95 check. Existing closed-loop native-independent distances before final formatting were 96.4, 96.9, 104.8 and 105.8; these are not native results.
- **Public runner identity test passes** (`identity-final.log`), and **both focused contract identity tests pass** (`contract-final.log`). Contract is `surround-transit-v2`, with updated scope and explicit freshly revalidated shooting-yield disclosure. Default configuration identity remains unchanged.
- Strict core library Clippy passes (`clippy.log`). Owned Rust files were formatted. The worktree has only five source files changed relative to the exact frozen baseline; `candidate-source.json` records their hashes.

Ownership returned to root for freeze/build/native qualification. Root should measure both distinct crossings, useful launches during holds, station progress and release, goal/time/loss outcomes, and the ringed-nest casualty cases with unchanged controls. No native success or casualty reduction is claimed here.
