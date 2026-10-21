# Blocked ground targets and projectile lead

ACH-818/819 corrects MiniBAR publishing navigation drive speed for a stationary blocked ground target. Artillery could lead its aim beyond its own weapon range while the target stayed still. Local Recoil source confirms that `CGroundMoveType::OwnerMoved` nullifies the unit's published velocity after movement/collision if displacement is within its horizontal `1e-4` tolerance, while the movement type keeps its separate drive speed.

The [portable native patch](../patches/minibar-blocked-velocity.patch) records this stationary verdict after movement and collision in both native execution paths. Weapon prediction and exact contacts use zero velocity while that verdict holds. Movement drive, acceleration, braking, ordinary moving-target lead, aircraft and firing constraints retain their existing behavior. The new simulation-affecting flag is hashed and reset; external relocation clears stale suppression. This is a bounded horizontal stationary-target correction, without a claim of sliding-vector, vertical-motion or complete BAR physics equivalence. It applies to both sides.

Bootstrap now verifies four patches and supports `-ApplyVelocityPatch`. Reconstruction from original `8994234` plus routing, splash, witnessed destruction and velocity patches matches the actual sibling's relevant source files byte for byte. The final source identity differs from the completed PPO campaign; its original executable, checkpoints and evidence remain preserved. Old weights can be evaluated explicitly, but that campaign must not be resumed with new physics.

The predeclared comparison uses six training families at seeds 7/19 and three development families at seeds 31/43: 18 encounters, each with scripted Coordinated versus selected best640, and evidence Off versus Witnessed on both sides. Both sides use Coordinated execution. This is 72 rows per native version, 144 total, with identical frozen fixtures, catalog, map and model. No assessment or transfer inputs are used.

| Side-0 policy / evidence | Qualified goals, before → after | Losses, before → after | Actor/referee disagreements, before → after |
|---|---:|---:|---:|
| Scripted / Off | 10/18 → 10/18 | 27 → 27 | 5 → 5 |
| Scripted / Witnessed | 10/18 → 10/18 | 25 → 25 | 0 → 0 |
| Learned best640 / Off | 10/18 → 10/18 | 15 → 15 | 5 → 5 |
| Learned best640 / Witnessed | 10/18 → 10/18 | 15 → 15 | 0 → 0 |

All raw and qualified goals, survivors and rejections are retained; there are zero rejected actions. The two learned/Witnessed ringed-nest raids finish 36 ticks sooner. Twenty final state hashes change. This is a simulation correctness gain without a demonstrated mission or casualty gain. Diagnostic ordinary fixed-horizon raids also show more blue HP lost after correcting both sides' prediction; faster friendly fire alone is not a tactical improvement. The hard raid and original withdrawal failures remain failures, and the selected model stays unpromoted.

Twelve ordinary development runs agree with the compact matrix on goals, actor completion, duration, losses, survivors and final state hash. The current [raid playback](../runs/ach-819/ordinary/raid-ringed-nest-31-witnessed/replay.html) is hash verified through 1903 ticks: legal target destruction and rule-based actor completion occur at 1902, and the referee agrees. Chromium checks confirm no early event or opponent leak and no JavaScript exceptions.

Final checks pass 393 Rust workspace tests, 528 native library plus 2 binary tests, formatting, strict Clippy and release builds. One fresh [review](../agent-board/completed/ACH-819-review.md) found a minor inclusive-threshold mismatch; root corrected it with a failing-then-passing boundary test and repeated final qualification. [Resolution](../agent-board/completed/ACH-819-resolution.md), [paired harness report](../agent-board/completed/ACH-819-harness-report.md), and [machine receipt](qualification/2026-10-20-blocked-velocity.json) retain identities and results. The next step is a fresh bounded training experiment and diagnosis of the retained raid execution failures; higher hierarchy learning and full BAR hosting remain later work.

The subsequent [bounded PPO experiment](../agent-board/completed/ACH-821-report.md) completed 256 iterations, 4,662 native episodes and 7,639,120 ticks from a frozen `018d3b4` build with witnessed evidence on both sides. No update beat the initial score 686.24857; final development score was 345.84190. The selected checkpoint is byte-identical to the initial best640 model. No defaults or weights were promoted. [Completion receipt](qualification/2026-10-20-witnessed-velocity-training.json); ACH-820 now targets the retained raid execution/headroom failures.
