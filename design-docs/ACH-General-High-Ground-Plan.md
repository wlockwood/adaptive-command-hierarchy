# General tactical high ground

User correction, October 24: all ground combat units should generally prefer useful higher terrain. Cannons gain offensive and defensive elevation value; high-trajectory artillery should weight height strongly. All-terrain units additionally value positions known enemy movement classes cannot enter. Lasers receive no invented ballistic range bonus.

This extends the approved terrain work with a separate opt-in `tactical_high_ground` mode. Keep `off` and the frozen `mobility_refuge` behavior intact. General hill selection does not require a different movement mask. Elevation value competes with additional travel time; high-trajectory cannon artillery receives the strongest weight, ordinary cannons an intermediate weight, other weapons a modest general height preference. These weights are explicit policy heuristics, not engine range multipliers. Candidate positions must retain mission progress, actual class/body reachability, firing geometry, observation, exclusions, spacing, deadline and authority. Compare height with the ordinary destination so a useful current hill can be retained rather than walking downhill just because no higher peak exists.

Enemy access bonus requires a current identified contact with a legally disclosed movement class and an explicit negative passability result at the candidate. Unknown radar identity, absent masks and a random unrelated movement class do not prove enemy exclusion. Ranged fire can still reach an inaccessible station.

Implementation steps:

1. Add regression tests for accessible hills, flat identity and mode compatibility. Observe failure before selecting accessible terrain.
2. Expose strongest damaging primary Cannon/gravity/high-trajectory facts and known-definition movement classes through legal actor observation. False/empty facts remain omitted for legacy JSON; do not consult hidden enemy entities. Add adapter provenance/non-leak tests first.
3. Rank bounded reachable candidates against the normal station by height gain and extra travel time. Add stronger cannon/high-trajectory weights and evidence-based enemy access value. Cache still obeys identity, useful geometry and observer constraints. Test artillery/general tradeoffs, known versus unknown enemy access, and retaining a current useful high point.
4. Reuse the existing Cargo cache. Run focused and workspace checks, exact old default controls, flat parity and finite paired native captures. Keep all old artifacts. No training, model promotion or implicit runtime physics change.
5. Publish the native range dependency as ACH-1073: MiniBAR currently computes ballistic flight with height but caps engine firing, automatic target selection and attack movement at nominal horizontal range. Source-backed height modifiers/export and all firing gates need independent qualification before terrain learning or extended training can claim ballistic advantages.

Root owns selector/integration, build and native checks. Helpers own actor fact projection and read-only native mechanics audit. Shared dirty work stays in place. No commit or push is requested.
