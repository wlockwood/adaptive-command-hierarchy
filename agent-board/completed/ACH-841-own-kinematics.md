# ACH-841: legal own kinematics and catalog movement facts

Status: data-path implementation complete; focused serialization, ownership, motion-history and catalog tests pass. Root owns the separate turn-aware predictor, caller integration and runtime qualification. This task does not claim improved movement, exact native drive state, a release build, model promotion or changes to frozen training.

## Exact core contract

`ActorSnapshot.own_kinematics` is a `BTreeMap<UnitId, OwnKinematics>` with serde default-empty and omission when empty. `OwnKinematics` has exactly:

- `heading: f32`: current legal own hull heading in radians, with forward `(cos(heading), sin(heading))`; finite but deliberately unwrapped.
- `realized_velocity: Option<Point2>`: signed world-units/second displacement over the preceding adjacent native observation interval. Missing means unknown, distinct from `Some((0,0))`. None is omitted from entry serialization.

`ActorSnapshot::empty` supplies an empty map. Validation requires every kinematic key to refer to an own unit already present in the unique owned-unit list, finite heading and finite vector components when present. Foreign/contact-only IDs and duplicate owned IDs are rejected. Negative vector components and speeds exceeding nominal capability are accepted as observations; no map-coordinate or nominal-speed clamp is applied to velocity. Existing `OwnUnit` fields and the learned policy feature schema remain unchanged.

`CombatProfile` adds `acceleration` and `braking` in world-units/second², `turn_in_place: bool`, and `turn_in_place_angle_limit` in degrees. Old profiles default to zero/false. Each new zero/false field is omitted independently, preserving the prior serialized shape even when the old combat supplement is nonzero. New numeric rates/angle must be finite and nonnegative. Existing turn-rate, reverse-speed, radius, DPS, splash and front-mount fields retain their meaning. A false/zero legacy default is not evidence of a measured movement capability; consumers must use an explicit unknown/fallback policy.

The ACH-842 review follow-up adds `CombatProfile.ground_movement: bool`, default-false and omitted when false. Its meaning is **explicitly known native ground/surface kinematics**; false covers both aircraft and unknown legacy data. The adapter sets it exactly from `UnitDef.flight.is_none()`. Movement rates remain available for aircraft, but they do not make aircraft eligible for the ground-drive forecast. Root owns the required positive ground-eligibility guard before constructing GroundMotion; this field alone does not enforce a caller's choice of model. A synthetic fixed-wing and hovering-aircraft negative test verifies false eligibility while retaining acceleration, braking, turn rate and reverse speed. Legacy default/omission and explicit true serialization are tested. Both tests were observed failing before this follow-up. The four focused profile/data test binaries now pass **13 tests** (core5+3, adapter3+2); movement-history and generic deterministic-host tests were not changed by this follow-up.

Automatic core observation exports expose the new type without an export-module change. Root supplied the three minimal existing ActorSnapshot literal initializers outside this task's ownership.

## Adapter ownership and timing

`ach-minibar::from_observation` inserts a heading only inside the existing `ObservationVisibility::Own` branch, after resolving the entity and checking `entity.owner == observation.side`. Visible enemy and hidden enemy headings are not read for this supplement. The static helper always supplies velocityNone; it does not infer motion or consult native target-prediction velocity. New catalog facts map directly from `UnitDef.movement`, without modifying definitions or native mechanics.

`MiniBarStrategy::supply_snapshot` owns a private previous-own-pose frame and updates before polling. The qualified runner calls it on every native tick, independent of the execution tier's15tick cadence. The host clears any caller-supplied velocity and derives `Some((current_position - previous_position) * 30)` only for a currently active/live own unit with the same full UnitId, same side and exactly adjacent tick. A finite derived vector is retained unchanged. There is no reading of `UnitState::observed_velocity()`, which can remain a drive vector during sliding.

The first observation, clock gap, repeat, rollback or side change yields velocityNone for that observation and establishes a new current baseline. Repeated ticks use the latest legal pose at that tick without treating them as elapsed time; the next genuinely adjacent tick can derive from it. Rebuilding the pose map drops missing/dead/inactive units; a revived or new-generation ID starts without velocity. Invalid snapshots cannot seed the next history frame. A standalone/final-observation helper remains heading-only and does not invent a prior sample.

The fixed30Hz conversion is the qualified episode runner's `World::step()` contract. A generic host using arbitrary-duration `World::step_seconds()` must not assume the same elapsed time merely because tick numbers are adjacent. This vector is realized average displacement, not exact private signed drive speed; a pinned unit's zero displacement does not prove its internal drive speed is zero, and release can invalidate that forecast assumption. Heading and realized velocity need not align during collision response. No predictor/native-equivalence claim is made here.

## Evidence and focused validation

TDD red was captured before implementation: old code rejected `own_kinematics` and new acceleration fields during deserialization; the native adapter test lacked an own-heading supplement. The tests now verify:

- Legacy empty snapshot and nonzero legacy combat-profile JSON round trips preserve the old shape. New maps accept signed motion and unwrapped finite headings.
- Foreign IDs, duplicate owned IDs, nonfinite heading/vector components, and negative/nonfinite new movement rates/angle are rejected.
- An owned heading is exposed while both a visible enemy and an unseen enemy carry deliberately invalid hidden headings; neither enemy appears in the sidecar. Forging an enemy's visibility to Own still fails the owner check.
- Consecutive same-position samples yield observed zero velocity; sideways and reverse displacement preserve their signed components instead of becoming heading-aligned drive vectors. Supplied drive-like velocity is overwritten, not trusted.
- Gaps, repeated ticks, rollback, side changes, absence, death and replacement IDs reset history; genuinely adjacent observations after each reset can resume measurement.
- A small real native World probe observes one idle tick followed by45 ticks of a turning/moving own unit. Every standalone heading equals the owned entity heading; standalone velocity remains absent; supplied host velocity equals exact adjacent legal position delta×30. The probe asserts that actual driven motion occurs, avoiding a stationary-only false pass. It does not claim a native blocked/release or sliding-scene reproduction; those displacement semantics are tested with controlled legal snapshots.
- Synthetic movement values and five BAR-backed catalog roles map all four new facts exactly. Artillery retains acceleration24.543, braking90, turn-in-place enabled and90degree gate; no health/weapon/range changes are involved.

Focused checks used `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_PROFILE_DEV_DEBUG=0`:

| Check | Result |
|---|---:|
| Core own-kinematics tests | 4/4 |
| Existing core combat-profile tests | 3/3 |
| Adapter own-motion host tests | 3/3 |
| Adapter ownership/catalog tests | 2/2 |
| Existing adapter combat-profile tests | 2/2 |
| Extra actor observation preserves native state hash | 1/1 |
| Native tick timeout / deterministic traces | 1/1 |

All **16 focused tests** pass. After root's caller wiring compiled, `cargo clippy -p ach-minibar --all-targets --no-deps -- -D warnings` and the focused core own-kinematics Clippy check pass, as do focused rustfmt and diff whitespace checks. No whole-workspace or release build was run by this task. Source/profile changes require a new runtime identity and new frozen experiment; historical/frozen runs are not rewritten.
