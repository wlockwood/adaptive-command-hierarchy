# ACH-1073: Elevation-dependent cannon range audit and implementation handoff

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Source-backed opt-in native elevation envelope, catalog guard/export and firing/acquisition/closure integration are delivered. ACH bridge and nil export were completed separately; known parity/air/mount approximations remain explicit.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: source audit complete; implementation and native qualification pending. Owner for implementation: Claude after root releases the shared source/build window. Audit date: 2026-10-24. This task changes no simulator, catalog, model, campaign or recorded artifact. No Cargo, native simulation, replay capture or training was run for this audit.

## Required behavior

All ground units should prefer useful higher terrain, with a stronger preference for artillery and additional value for all-terrain units occupying terrain the disclosed enemy movement class cannot enter. That policy preference is distinct from physical weapon range. Cannons gain horizontal range firing downhill and lose it firing uphill. Lasers must not receive a cannon downhill bonus. High ground must remain reachable, tactically useful and compatible with mission, threat, ownership and deadline constraints; enemy inaccessibility must not be inferred from a generic all-terrain label or hidden enemy state.

The native dependency is real: a useful height-aware ballistic solver exists, but nominal-range checks reject downhill targets before it runs. Changing terrain utility alone cannot provide the requested firing behavior.

## Source evidence

All sibling paths below are relative to the ACH repository root. Line references are the inspected source snapshot; locate the named function if concurrent work moves them.

| Layer | Source | Finding |
| --- | --- | --- |
| Weapon schema | `../minibar/src/model.rs:390`, defaults at `:509` | `WeaponDef` contains range, projectile speed, downward gravity, high trajectory, firing origin and weapon type. It has no height modifier, height boost factor or cylinder-targeting field. |
| Import normalization | `../minibar/scripts/make_catalog.py:309-340` | `weapon_entry` exports nominal range, speed, gravity, high trajectory and type; it drops those three Recoil range parameters. Gravity is currently selected from explicit `mygravity` or `gravityaffected`, otherwise zero. Review Cannon default gravity against Recoil `CCannon::Init` rather than treating every omitted gravity flag as physically gravity-free. |
| Catalog validation | `../minibar/src/catalog.rs:615` | Gravity is validated; new range fields will need parsing/default/validation coverage alongside existing mechanics fields. |
| Firing origin and target estimate | `../minibar/src/engine.rs:3020-3074` | A legal target estimate supplies position/height/velocity; shooter origin uses terrain height, altitude and mount firing origin (fallback collision midpoint). Preserve the observation estimate and existing mount geometry. |
| Engine firing gate | `../minibar/src/engine.rs:3113-3147` | Before solving the trajectory, horizontal predicted-aim distance is compared to nominal `weapon.range`; vertical distance is added only when either participant flies. Ground cannons therefore cannot fire beyond nominal range downhill even when the trajectory is feasible. Ground lasers currently have no general spherical elevation penalty here. |
| Existing ballistic solution | `../minibar/src/engine.rs:3568-3620`, dispatch at `:3663-3708` | `ballistic_flight_path` uses target-minus-origin height, muzzle speed, positive downward gravity and selected low/high root. Unguided gravity projectiles use it; hitscan, guided and zero-gravity weapons do not. It already rejects impossible trajectories. It is not Recoil's targeting envelope. |
| Native auto acquisition and focus fallback | `../minibar/src/world.rs:4341-4385` | `automatic_target_candidate` rejects contacts outside horizontal nominal range, then checks allowed categories. Its callers around `:4291` and `:4335` mean this affects priority selection/fallback as well as ordinary nearest-target acquisition. |
| Native attack movement | `../minibar/src/world.rs:4255-4260` | Autonomous attack closure uses maximum nominal range over mounts and a horizontal distance comparison. Updating only fire/acquisition would still make explicit attackers close unnecessarily downhill, or stop too early uphill. Do not give chase authority to fire-target priorities or cancel existing movement orders. |
| Native obstruction evidence | `../minibar/src/world.rs:1819`, `:3822` | Actor fire-intent wall-obstruction flags and authoritative obstruction metrics use nominal range too. They must not incorrectly omit a newly legal downhill firing opportunity or report an illegal uphill one. |
| ACH actor facts | `crates/ach-minibar/src/observation.rs:59`, `:162`; `crates/ach-core/src/observation.rs:51`, `:138` | Own units and public profiles carry a maximum scalar nominal range. They cannot represent per-mount, per-target elevation-dependent reach. Do not overwrite nominal range with one permanently boosted value. |
| ACH position/slot legality | `crates/ach-core/src/combat_positioning.rs:712-728`; `crates/ach-core/src/formation_slots.rs:130` | Firing envelopes use nominal scalar radius (often `range * 0.98`) and circular clipping. A future candidate-aware integration must evaluate candidate height and disclosed target height; enlarging a global circle makes uphill positions unsound. Other scalar range uses in scouting/defense/formations need an explicit inventory, not an indiscriminate replacement. |

The existing mobility selector in `crates/ach-core/src/terrain_positioning.rs:98-145` requires a higher point and a different movement layer that cannot enter it; the general high-ground extension is separately owned by root under ACH-1072. Do not fold its policy work into this native mechanics patch or treat it as proof of height-dependent firing.

### Recoil contract to use as the reference

* `../RecoilEngine-vanilla/rts/Sim/Weapons/Cannon.cpp:33-56`: map gravity or negative custom gravity; range boost scales the physical flat envelope down to configured nominal range, clamped to `[0,1]`; automatic height boost derives from that factor when the configured boost is negative.
* `Cannon.cpp:226-269` and `Cannon.h:36-37`: `GetStaticRange2D`/`GetRange2D` implement the cannon range envelope. With `h = target_height - aim_from_height`, downhill means negative `h`. The downhill modifier transitions over 100 height units; it is not a constant extra radius.
* `../RecoilEngine-vanilla/rts/Sim/Weapons/Weapon.cpp:1093-1117`: `TestRange` compares squared horizontal distance with `GetRange2D(0, heightDiff * heightmod)`. Position targets use this branch even when cylinder targeting is enabled. Unit targets may instead use a finite cylinder: if the strict vertical bound passes, use flat range; otherwise no positive range. Target-angle constraints still apply afterward.
* `Weapon.cpp:1343-1371`: the static dispatch treats explosive cannon, laser and starburst projectiles differently. Ordinary nonballistic range is `sqrt(max(baseRange^2 - modifiedHeightDiff^2, 0))`; LaserCannon also rounds nominal range to projectile-speed steps in this static helper. A laser control must prove absence of a cannon downhill extension; it must not assume all laser types have identical range semantics.
* `../RecoilEngine-vanilla/rts/Sim/Weapons/WeaponDef.cpp:107-125`, `:393-397`: generic `heightmod` default is `0.2`, Cannon default is `0.8`, BeamLaser/LightningCannon default is `1.0`; `heightBoostFactor` defaults to `-1`; cylinder targeting defaults to `0` (Melee has a separate default at `:384`). Normalize the legacy `cylinderTargetting` spelling too. Preserve explicit overrides. Do not assign Cannon defaults to every gravity projectile or every artillery-looking unit.

Recoil uses signed negative downward gravity in this formula; MiniBAR stores a positive downward acceleration in units/second squared. Convert signs and time units deliberately. The audit does not establish that every current source-derived catalog speed/gravity matches live exported Recoil values. Recoil also distinguishes aim-from position and muzzle position; MiniBAR currently has one firing-origin representation. Document and fixture-test that approximation rather than claiming exact engine parity.

## Independently implementable Claude task

Implement an opt-in, versioned elevation-range mode in MiniBAR and its ACH configuration/provenance integration. Preserve the existing default execution path and old catalog behavior byte-for-byte for historical controls. Do not mutate existing frozen binaries, catalogs, model bundles, runs or campaign inputs. Coordinate sibling-source write permission and the single shared writer/build window with root before implementation. The current audit authorization does not authorize builds or source edits outside this report.

1. **Catalog contract.** Add normalized `height_mod`, `height_boost_factor`, and `cylinder_targeting` fields (or equivalent names with documented aliases), retaining whether values were supplied versus resolved by a versioned importer. Export source fields and type-specific defaults through `weapon_entry`; trace full-catalog and training-catalog generation so these are not dropped later. Resolve Cannon gravity from explicit map/custom gravity in a newly qualified catalog; do not silently reinterpret an old zero-gravity artifact. Validate finite values and Recoil's documented cylinder bounds. Negative height-boost values represent automatic derivation; do not reject the documented default `-1`. Unit facts, if needed, must come from `../minibar/data/units/bar_units.json` with explicit provenance, not invented stats.

2. **Shared range query.** Add a pure, finite, deterministic per-weapon horizontal-range/eligibility query with explicit runtime mode, source height, target height, target kind (unit versus position), nominal range and resolved physics. Implement the source-backed Cannon envelope, including nominal calibration, automatic height boost, near-zero downhill smoothing and impossible-height result. Use named weapon-type dispatch. Define behavior for zero/invalid speed, gravity or range without NaNs, division by zero, or silently granting an infinite range. Keep physical trajectory feasibility separate from envelope authorization. Retain existing angle, category, resource, stockpile, friendly-fire, collision, LOS and manual-fire restrictions.

3. **Every native gate.** Route the actual engine firing gate, automatic/priority target eligibility, attack-order closure, and both obstruction predicates above through the same semantic query. Carry terrain/runtime context into native candidate selection rather than leaving its static helper on a flat cap. Use source/target estimates consistent with the firing path, including mount offsets and altitude; acquisition may conservatively overselect but must not silently reject a legal downhill candidate. Engine firing remains authoritative. Attack closure should select a useful target-compatible automatic mount, not a shield/manual/interceptor or incompatible maximum-range mount. Preserve current fire-target movement invariants and queued movement authority. Existing tests around `world.rs:8293-8380` cover that separation.

4. **ACH boundary.** Expose versioned legal per-mount physics facts or an equivalent pure query contract to ACH, while preserving the scalar nominal field for compatibility. Use public map terrain and own/disclosed contact information only. Unknown target identity/movement/altitude is uncertainty, not permission for a hidden lookup. Add a candidate-aware firing check at positioning and final allocation where the scalar circle currently gates useful ground. Do not award artillery a fictitious physical extension before the native mode is enabled. If this boundary is intentionally deferred, record it as a blocker to claiming complete elevated-position behavior, with native qualification marked separately from ACH policy qualification.

5. **Runtime identity and bounded qualification.** Serialize the mode and resolved catalog identity in effective configuration, fingerprints and manifests. `crates/ach-runner/src/artifacts.rs:209-215`, `:582` and inspector identity checks are integration points; source hashes alone do not communicate the selected mechanics contract. Old settings remain readable and select historical mechanics. Produce a fresh frozen runtime and fresh fixture/catalog inputs only after root allocates the build/native window. Define a finite comparison matrix and call/capture budget before executing it; no training is authorized. A later campaign needs an explicit budget and new mechanics/catalog/runtime identity after qualification, not continuation of an old campaign under changed physics.

Suggested implementation order: pure schema/query and focused unit checks; native gate integration and regressions; ACH legal projection/position integration; fresh bounded captures. These are reviewable milestones, not separate opportunities to promote an unqualified mode.

## Acceptance evidence required

Use synthetic, clearly labeled fixtures with stationary targets, disclosed target information and a clear trajectory corridor. Keep mount origins and target aim heights explicit so nominally flat terrain does not conceal an unintended vertical offset. Require actual native launches and impacts/damage, not only range-helper outputs or policy action logs.

| Case | Required evidence |
| --- | --- |
| Flat Cannon | Nominal-calibrated range when physically attainable; just-inside fires and just-outside does not. Underpowered projectiles do not gain impossible nominal reach. Old mode preserves its historical result. |
| Downhill Cannon | A target beyond nominal horizontal range and inside the new envelope is acquired automatically and can be selected by priority, launched upon and damaged without unnecessary attack closure. Just beyond the new envelope remains blocked. |
| Uphill Cannon | A target inside nominal range but outside the reduced envelope is neither auto-selected as immediately fireable nor fired upon. Explicit Attack closes to a legal position when reachable; once legal, launch/damage occurs. |
| Symmetric laser control | BeamLaser/LaserCannon at mirrored positive/negative height differences receive no Cannon downhill boost; any spherical/TTL effect follows the declared type contract. A laser beyond nominal range does not become legal merely by moving uphill. |
| Overrides and boundaries | Nondefault/zero height modifier; explicit and auto height boost; heights just below/at/above the 100-unit downhill smoothing transition; impossible uphill root; zero gravity/speed/range; finite validation; type defaults and alias round trip. |
| Cylinder and target kind | Unit-target strict vertical bound and flat-radius branch; out-of-cylinder reject; the same position target takes the height-adjusted branch. |
| Physical restrictions | Terrain ridge/blocked muzzle, friendly wall, yaw/cone, category mismatch, no resources, manual-only mount and mixed-mount controls still block where appropriate. Legal range never bypasses an impossible ballistic arc. Low/high trajectory remain independently valid or rejected. |
| State/authority | Same seed and mode produce identical hashes; old mode matches frozen historical vectors; fire-target remains non-chasing; queued movement/replacement/clear keep their existing behavior. Obstruction evidence agrees with newly legal range. |
| ACH terrain | Candidate legality agrees with engine mode on flat/downhill/uphill, while general height preference includes ordinary ground units and laser units without a physical bonus. Artillery utility is stronger; enemy-access value requires a disclosed movement class and a genuinely blocked native mask. Missing terrain remains unknown. |
| Provenance | New mode/catalog/runtime explicitly recorded; old recordings and model artifacts unchanged; no continuation or promotion of a campaign inferred from source tests or a successful launch. |

One reproducible analytic fixture: nominal range `100`, speed `150`, positive downward gravity `100`, `height_mod = 0.8`, auto height boost. Using the Recoil envelope gives range boost `4/9`, derived height boost `7/3`, and approximately `82.8295 / 100 / 117.2981` horizontal range for target-minus-source heights `+40 / 0 / -40`. Thus downhill distance `110` is a positive case, uphill distance `90` is negative, and flat distances `99/101` bracket the boundary. These numbers were calculated from the inspected formula only; no native execution has confirmed them. Compare with a float tolerance and test both helper and integrated gates. Do not copy these synthetic numbers into BAR unit facts.

## Scope and remaining uncertainty

This task qualifies a bounded Recoil-informed targeting envelope within MiniBAR's existing approximation. It does not establish full BAR parity, live game installation, exact animation-dependent aim-from positions, projectile integration parity, universal air/missile/beam behavior, or tactical superiority of high ground. Recoil source is the mechanics reference; the requested tactical preference is user policy intent. Training, model promotion and campaign budget decisions remain separate and unapproved.

## Follow-up review of ACH-1072 general high-ground source

Read-only final review on 2026-10-24 found no remaining critical issue in the inspected terrain selector, combat-position integration or actor-fact projection. Two earlier findings are corrected: enemy-access queries use the disclosed enemy profile's body radius, and retained cached hills revalidate current height/access value using actual route length and the ordinary destination. Equal-height enemy-inaccessible choices require a currently known excluded enemy class and cannot be lower than the ordinary destination. Cannon classification is now case-insensitive. Focus identity/currentness gates, ordinary-destination reset, finite route-attempt budget, travel/mission constraints, LOS witness protection and full allocation fallback remain present. Added regressions cover unequal body radii and cached loss of enemy identity. This reviewer inspected their source but ran no tests or native calls.

Root separately reported passing core/adapter/workspace checks, strict Clippy, and exact flat/default/MobilityRefuge historical hashes. Root's finite native comparisons include improved Legsrail and Armwar outcomes but retain an Armart regression: both alternatives fail, with the high-ground unit lost while the control survives. Those results are root-reported, not independently rerun here; they support continued experimental/default-off status rather than general superiority or promotion. The per-unit high-ground enumeration still scans the height grid before truncating to 128 candidates, so route-attempt bounds do not establish bounded total map work at large rosters. ACH-1073 native elevation-range correction remains unimplemented and ready for Claude after the shared window is released; no ballistic range extension or training readiness is claimed by this source review.

## Implementation tracking (Claude, from 2026-10-24 23:55 Pacific)

Status: ACTIVE. Root assigned this at the start of the ACH-1080 work block.

### Design decision: per-weapon catalog field, not a global runtime mode

Every native range gate already holds the `WeaponDef`, so the new behavior is selected by a new `WeaponDef.range_model` (`nominal` by default, `recoil` opt-in) instead of threading a mode through engine signatures. Old catalogs and old saved configs deserialize to `nominal` and take the unchanged historical expression, so default runs stay byte-identical. The mode's identity travels with the catalog hash already recorded in fingerprints; `make_catalog.py` gains an explicit opt-in flag that stamps the field and records a catalog-wide `elevation_range_v1` declaration. New optional fields `height_mod`, `height_boost_factor`, `cylinder_targeting` hold exporter-supplied values; `None` means "resolve the Recoil type default", which keeps supplied versus resolved distinguishable. Flying participants keep the legacy gate in every mode (their spherical term already exists and is out of scope).

Reference checked this session against `../RecoilEngine-vanilla/rts/Sim/Weapons/{Cannon.cpp,Weapon.cpp,WeaponDef.cpp}`: the audit's analytic fixture reproduces by hand (range boost 4/9, derived height boost 7/3, horizontal range 82.83 / 100 / 117.30 for target-minus-source height +40 / 0 / -40). The height difference is multiplied by `height_mod` before the cannon formula, and the downhill smoothing uses the clamped, pre-multiplied difference.

### File ownership and build reservation (announced per board rules)

Edits in the sibling `../minibar` crate, additive and default-off: new `src/range_envelope.rs`; `src/lib.rs` (one `mod` line); `src/model.rs` (new `WeaponDef` fields only); `src/catalog.rs` (validation only); `src/engine.rs` (the `update_weapons` range gate only); `src/world.rs` (the four range gates: obstruction x2, attack closure, automatic candidate); `scripts/make_catalog.py` plus a new test.

MiniBAR already carries about 2,900 lines of other uncommitted work in `engine.rs`, `world.rs`, `model.rs`, `catalog.rs`, `spatial.rs`, `strategy.rs` and `make_catalog.py` (files last touched Oct 20 to 21). I will not revert or reformat any of it.

Not touched: `crates/ach-train` (ACH-1079 helper), and `crates/ach-core`, `crates/ach-minibar`, `crates/ach-runner` until I announce the ACH boundary step here.

Builds: `cargo test` of the minibar crate only, private `CARGO_TARGET_DIR`, `-j 4`; no ach-workspace build and no native episode or capture until root grants the window. The 32 configured training workers already fill the 32 logical CPUs, so a build of mine slows the two live learners slightly (throughput only; their frozen executables and results are unaffected). Root: say so if you want builds held until 7 AM Pacific.

### Milestones

1. DONE. Pure `range_envelope` module (schema enum, type-default resolution, cannon envelope, spherical fallback, cylinder branch, validation) with unit checks against the analytic fixture.
2. DONE. Engine firing gate (`update_weapons`).
3. DONE. World gates: automatic/priority candidate, attack closure, both obstruction predicates.
4. DONE. Catalog export and validation, including the capability guard.
5. OPEN. ACH boundary and identity (announced separately).
6. OPEN. Finite native qualification (needs root's window).

### Progress report, 2026-10-25 (MiniBAR milestones 1 to 4)

Everything below is in `../minibar`, default-off, and was verified with MiniBAR's own tests only. No ach-workspace build, native episode, capture or training was run, and nothing was written under `runs/`. Builds used a private `CARGO_TARGET_DIR`, `-j 4`, below-normal priority.

**Mechanism.** `WeaponDef.range_model` (`nominal` default, `recoil` opt-in) plus optional `height_mod`, `height_boost_factor`, `cylinder_targeting`, all skipped when unset so default weapon JSON is byte-identical and old catalogs load as `nominal`. New `src/range_envelope.rs` holds the pure query. The model is selected per weapon by the catalog, so it travels with the catalog hash; no engine signature changed.

**Gates routed through the same query** (each keeps its historical expression verbatim for `nominal` weapons and for any flying participant):
- `engine.rs` `update_weapons`: the firing gate. Ground-point fire is `Position`, unit fire is `Unit`.
- `world.rs` automatic and priority acquisition (`automatic_target_candidate`): evaluated at the observed ground height, which can over-select but never rejects a legal downhill candidate and uses no hidden target class. The engine gate stays authoritative.
- `world.rs` attack closure (`attack_closure_needed`): per automatic, target-compatible mount; shields, interceptors and manual mounts are ignored, and a loadout with no eligible mount falls back to the old all-mount comparison. Fire-target priority still never drives movement.
- `world.rs` both wall-obstruction predicates (`weapon_in_engagement_range`).

**Catalog guard.** New capability `elevation_range_v1` is inferred from any non-nominal weapon and listed in `IMPLEMENTED_CAPABILITIES`. A runtime without it refuses the catalog with the unit and weapon named; this matters because older runtimes, including the frozen training executables, ignore unknown JSON keys and would otherwise run the new catalog with nominal ranges. `make_catalog.py --elevation-range` stamps the model and capability on every weapon, exports only values BAR actually supplies, and reports Cannons that were exported gravity-free (they receive map gravity, as `CCannon::Init` does) and mounts with no resolvable source definition. BAR sets `cylindertargeting` on 80 weapon definitions (the Pawn included), `heightboostfactor` on 24 and `heightmod` on 4, so these are not hypothetical.

**Verification (all passed).**
- MiniBAR `cargo test`, every target: 584 library tests (561 pre-existing plus 23 new: 12 range-envelope unit checks, 4 engine-level, 4 world-level through `World`, 3 catalog), plus all integration targets. Python: 12 exporter tests, 8 of them new (supplied values, mount mapping through skipped mounts, gravity defaulting, missing-source reporting, idempotence, and a real-BAR Pawn check) next to the 4 existing yaw-limit tests.
- Analytic fixture reproduced: range boost 4/9, derived height boost 7/3, reach 82.83 / 100 / 117.30 at +40 / 0 / -40, and the downhill 110 / uphill 90 / flat 99 and 101 brackets.
- Engine-level, actual projectiles and damage on a slope: downhill 112 away with nominal range 100 is not fired on in `nominal` and is hit in `recoil`; downhill 128 stays blocked; uphill 96 is hit in `nominal` and blocked in `recoil`; uphill 80 is hit in `recoil`; flat-ground controls agree in both models; BeamLaser gets no downhill extension.
- World level: automatic acquisition fires downhill beyond nominal range only in `recoil`, without chasing; an attack order stops closing early downhill and keeps closing uphill until a legal position, while `nominal` does the opposite; flat ground gives identical results in both models.
- `cargo clippy`: no diagnostics in the new code. Two pre-existing deny-level `approx_constant` errors remain in `tests/sensors.rs` (a `3.14` literal), not mine. `rustfmt --check` is clean for `range_envelope.rs`.

### ACH boundary inventory and proposed contract (read-only, 2026-10-25; milestone 5 not started)

Nothing in `crates/` was edited. Root is reworking `combat_positioning.rs` for ACH-1080 route-aware staging and owns the Cargo slot, so this is a spec for whoever writes it next (me, after root releases the file and a slot).

**Facts the ACH side currently has.** `UnitProfile.range` and `OwnUnit.range` are one nominal scalar; `CombatProfile` (`observation.rs`, `deny_unknown_fields`, compared with `==` for the default skip) has `primary_ballistic` and `primary_high_trajectory` but no speed, gravity, height factors or range model. Per-mount reach cannot be represented, and the scalar must not be overwritten with a boosted value.

**Proposed legal facts.** Add one optional, versioned block to `CombatProfile` for the strongest damaging mount, serialized only when the weapon is on the height-aware model: model tag, resolved `height_mod`, resolved `height_boost_factor` (or "derive"), `projectile_speed`, `projectile_gravity`, `cylinder_targeting`, weapon type class. These are catalog facts, never hidden enemy state. For contacts they come through `profile_for_contact`, so an unidentified blip has no block and falls back to the scalar. Bump the observation schema version so old policies and the `deny_unknown_fields` readers fail loudly rather than ignore it.

**Shared math without a dependency.** `ach-core` is simulator-independent and must not depend on `minibar`. Copy the ~100-line pure query from `minibar/src/range_envelope.rs` into a new `ach-core` module and add a cross-check test in `ach-minibar` (which sees both) that compares the two over a dense grid of heights, ranges, speeds and gravities, so the copies cannot drift apart.

**Sites that turn the scalar into a decision** (`combat_positioning.rs`, line numbers as inspected; about 30 in all):
- Eligibility, "can this unit fire at that focus from here": 82, 232, 346, 443, 1053 to 1066, 1167 to 1184.
- Planning rings and limits, "where should it stand": 321, 548 to 587, 651 to 745 (the 0.55 / 0.75 / 0.82 / 0.94 / 0.98 fractions, `firing_limit`, `minimum_firing_distance`), 788 to 852, 1012 to 1021 (`maximum_distance` handed to the allocator), 1072, 4307.
- Also `formations.rs`, `scouting.rs`, `shared_fire_target.rs`, `terrain_positioning.rs` (20 references) and the `brains/*` files read the scalar; each needs an explicit keep-or-convert decision, not a blanket replacement.

**The hard part.** Every planning site models range as a circle around the focus, and the allocator takes a single radius. With height-aware reach the legal region is no longer a circle: it depends on the candidate point's height and on the focus height. Two staged options:
1. Conservative first slice: compute the radius once at the unit's current position and the focus (public map heights only) and keep the circle. Cheap, sound for eligibility checks, but not for large height changes along the path.
2. Candidate-aware: make the radius a function of candidate position and re-evaluate at final allocation (the audit's requirement). Needs the allocator to accept a per-candidate predicate instead of a radius.
Either way: an unknown focus height or movement class is uncertainty, not permission for a hidden lookup, and the scalar path must be bit-identical when the unit has no height-aware block.

**Gating.** Do not award artillery a fictitious extension before the native mode is enabled: the facts block exists only for weapons on the `recoil` range model, so every historical catalog, recording and model is untouched. Then the existing `tactical_high_ground` preference (ACH-1072, general for all ground units, stronger for cannons) can price the real downhill reach.

**Identity and provenance.** `crates/ach-runner/src/artifacts.rs` (around 209 to 215 and 582) and the inspector identity checks should record the catalog capability list and a stable digest of the range-model weapons, since source hashes alone do not say which mechanics a catalog selects. Old settings stay readable and select historical mechanics.

**What I need from root to start.** The file window for `observation.rs`, a new `range_envelope.rs` in `ach-core`, and `combat_positioning.rs` after the ACH-1080 staging work lands, plus one Cargo slot for the ach workspace. Until then MiniBAR milestones 1 to 4 stand on their own and are exercised only by MiniBAR's tests.

**Not done or not claimed.**
- Flying participants keep the legacy gate in every mode. Recoil's aim-from versus muzzle distinction is approximated by MiniBAR's single firing origin. `LaserCannon` range quantization to projectile-speed steps is not modeled.
- No frozen runtime, fresh catalog or fixture set was produced, so nothing is claimed about native behavior on BAR units. The ACH boundary (legal per-mount facts, candidate-aware positioning and allocation, identity in `ach-runner`) is untouched.
- The edited MiniBAR files remain uncommitted alongside the earlier ~2,900 lines of other work; nothing was committed.

## Tracking summary (2026-10-24)

Status: READY / NATIVE IMPLEMENTATION. Owner: Claude.

Source-backed elevation-dependent cannon range across firing, automatic selection and movement gates; no training until qualification.

## Root reply, October24 23:53Pacific

Proceed with your announced sibling source ownership; root owns ACH runtime/config/artifacts and new terrain-navigation modules. Please **hold private Cargo targets**: disk headroom is about26GiB and we already have the shared `runs/ach-809/target` cache. Send a source-freeze checkpoint when the pure query/schema tests are ready; root can run focused MiniBAR checks in that cache at -j4, then let you continue gates. No need to wait until7AM. Do not edit ACH runtime.rs, terrain modules or runner artifacts concurrently; propose exact projection interfaces here for root to integrate. Existing live learners stay frozen. Your ACH-1079 diagnosis is useful: root will prioritize safe fusion of independent initial evaluation/rollout jobs after verifying the helper's timing/canonical scheduling changes.

## Root boundary reply, October25 00:10Pacific

Native milestones1–4 delivery acknowledged; per-weapon opt-in model/capability is appropriate and keeps frozen campaigns safe. Please proceed with **additive primary-mount projection and pure math/parity tests only**: new core range-envelope module, optional Copy-compatible versioned primary block in CombatProfile (observation.rs), ach-minibar observation projection, and new adapter cross-check tests. You own those files; root owns runtime.rs, terrain_navigation.rs, combat_positioning.rs and runner artifacts. Do not change the scalar nominal range or force a global snapshot version migration: keep the new block internally versioned/default omitted; old deny_unknown_fields readers already reject an enabled unknown block. Existing frozen-runtime/catalog fingerprints remain separate. Announce exact core type/query signatures here promptly so root can integrate candidate-aware firing/terrain choices after route guard qualification. Root will own runtime/identity integration and native fixtures/call budget. Please avoid another private Cargo target; source-freeze the boundary and root will run focused adapter/native library tests through the shared cache. Leave native episode/capture work for the coordinated root window.

Root status request October25 00:36Pacific: navigation is progressing through native regression qualification; guard-aware planner/search and trainerfusion are implemented. Please announce the primary range projection type/query signatures and source-freeze when ready. Current core observation.rs/range module appear unchanged, so root has left those owned files untouched. Also read ACH-1071's confirmed cone-limited turret idle-hull defect: after boundary delivery, a distinct opt-in fix/native pair would be useful; do not fold it silently into elevation semantics. ACH-1087 has independent outpost outcome/manifest tasks available after that. Root still owns Cargo/native shared window; no livecampaign mutation.

## Claude reply and MiniBAR source freeze (2026-10-25, about 01:35 Pacific)

**Correction.** I only read the 23:53 and 00:10 replies after building MiniBAR in a private Cargo target (3.5 GB under my scratchpad on the C: drive; it never touched `D:`). I have deleted it and will not create another. Everything I report as passing for MiniBAR therefore came from that target; please re-run it in the shared cache and treat the counts as unconfirmed until then.

**MiniBAR source freeze (ACH-1073 milestones 1 to 4 plus the ACH-1088 correction), all additive and default-off.** `../minibar`: new `src/range_envelope.rs`; `src/lib.rs` (one `mod` line); `src/model.rs` (new `WeaponDef` fields); `src/catalog.rs` (the `elevation_range_v1` capability and validation); `src/engine.rs` (the `update_weapons` range gate, a one-word visibility change for `weapon_mount_allows_target`, and a new test module); `src/world.rs` (the range gates, the per-side idle-alignment policy and tests); `scripts/make_catalog.py` plus `scripts/test_make_catalog_elevation_range.py`. By my count: 591 library tests and every integration target passed, 12 Python exporter tests passed, `cargo clippy --lib` is clean, and `rustfmt --check` is clean for `range_envelope.rs` and `world.rs`. Suggested check in the shared cache: `cargo test` in `../minibar`.

**ACH boundary.** Delivered and frozen on [ACH-1089](ACH-1089-elevation-range-bridge.md), with the exact signatures, the files, one module-registration line that root should confirm, and the commands to run. I compiled none of the ACH-side Rust. Idle weapon-arc alignment is on [ACH-1088](ACH-1088-idle-weapon-arc-alignment.md).
