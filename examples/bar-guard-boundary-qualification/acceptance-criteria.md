# ACH-1197 guard-boundary acceptance criteria (written before any native observation of these cases)

These criteria classify what a run produced. They never retune a case. A case that does not create its conditions
stays recorded as `unsuitable` and is not renamed, reseeded, re-planned or re-run. Static inputs and this pure gate
support no pressure, success, benefit or training claim. Old ACH-1179/1184/1168 cases and contracts are untouched
and unreused.

## Why this host

Only the opening construction-security path creates a Hold whose occupation circle (radius = min(escort_radius,
authority headroom) = 320 at the forward node) is narrower than its movement authority (map-centre circle, radius
hypot(4096, 4096) = 5792.6). Platoon scenarios use occupation == region, so they cannot exercise the ACH-1164
boundary. Host: `ach-opening --scenario CASE --out DIR` of a NEW frozen build, `capture_replay` true and
`full_rate_replay` true. Root independently qualifies capture-on/off parity before spending the finite case budget.

## Cases (registered in qualification-proposal.json; seed 1197, horizon 6000)

1. `guard-hold-local-distant`: side 0 guards the forward node (1920,768) with armpw (range 180) and armrock (475). Side 1
   fields armpw and armrock (local threat outranging the short guard). Distant team-known target: side 1's base,
   learnable only through the armflea scout's line of sight.
2. `guard-mirror-crowded`: the point-reflected map and plans; side 1 requests armpw, armpw, armrock at (2176,3328).
   Its guard-value floor is the largest two source `metal+energy/60` values plus half the smallest, requiring all
   three healthy escorts rather than allowing two Pawns to satisfy the request. Actual selection and boundary
   occupancy still require the native gate; side 0 is the harasser.
3. `raid-pursuit-control`: case 1 with `max_expansions = 0`: no forward project, so no narrow Hold guard exists, and a
   Raid on a legal contact must remain free to pursue.

## Prospective checks (`guard_boundary.py check`, before any call)

Source-backed numbers come from the frozen BAR catalog: armpw 180, armrock 475, armflea 140, sight 429/380/600.
Scope radius = occupation radius + max(longest guard weapon, 90) (`platoon_plan.rs guard_scope`, MIN_LEASH 90):
mixed escorts = 320 + 475 = 795, short-only = 320 + 180 = 500. Checks: mixed weapon ranges (>= 2 distinct), a local
threat that outranges the shortest guard, the enemy base farther than the widest scope, the enemy base outside every
own start sight (so contact needs the scout, a legal LineOfSight source; the referee is never a source), forward node
outside the home radius, case relations (case 3 differs from case 1 only in name and `max_expansions`). Declared metal
slack is reported only. Explicit `continued_production=false` preserves builder work while disabling queue augmentation.
Root must still verify the exact effective program with `--preview` (`guard_boundary.check_preview`: host jobs == bootstrap jobs,
effective production census == declared, no defense structure, acyclic jobs, one scripted extractor). This author ran
no preview, so effective-plan feasibility is UNKNOWN until root does. Every declared plan must also have the shape adaptive_energy
demands (`preparation_shape`, from `opening/energy.rs`): mex first, a lab, a power step before it AND one listed after
it; a plan without the later slot is refused by shared preparation before any guard could exist.

## Native gates (`guard_boundary.py gate CASE RUN_DIR`, reading `result.json`, `replay.json`, `manifest.json`)

Record shape. Opening decision records have top-level `mission = None`. Missions are read from
`decision.team.platoons[*].decision.mission`; commands are the TOP-LEVEL final `issued` list (child `issued` may hold
superseded proposals and is never used). A proposal counts only if its `owner`/`epoch` equals the record's `ownership`
entry for that unit (`stale` and `unverified` are counted and excluded, never graded). A guard mission is a child
mission of kind `hold` with `success.kind == occupy_until` whose occupation radius is strictly inside its authority.

- **B0 binding and defects.** `manifest.json` must show the registered case (name, seed, horizon, capture flag, ordered
  plan shape) and an `executable_identity`; otherwise exit 4 `malformed`. Missing `rejected_actions`, `rejected` or
  `unresolved` counters are `malformed`, never zero. Nonzero counters are `unsuitable:defect`.
  Result and replay must also have schema 1, the registered name/seed and full registered terminal tick. Full-rate
  replay must retain every ordered tick 0..max_ticks exactly once, with stride 1. Decision sides/ticks must be valid;
  the final observe-only record may exist at max_ticks only with empty issued commands. Root binds output hashes to
  the owned invocation separately: equal metadata alone does not establish process provenance.
- **B1 identity.** A guard mission exists at the registered forward node: else `unsuitable:no_narrow_hold_guard` or
  `fail:guard_site_is_not_the_registered_forward_node`.
- **B2 bound per command tick.** For each command the scope is rebuilt from the CURRENT members: the record's
  `team.assignments` (state assigned, platoon = the guard's) intersected with units seen in the replay, excluding scouts
  and non-armed units; scope = occupation radius + max(longest CURRENT member range, 90). A long-range unit that joined
  later, died, or never emitted a command is handled by membership, not by lifetime union. Range/liveness uses an
  exact command-tick actor frame; an absent frame is unverified_scope, not a retained-lifetime substitute. An unknown member makes the
  command `unverified_scope` (excluded). The prospective 795/500 figures are design facts, never the grading bound.
- **B3 occupation versus transit.** Child `platoon_plan` events retain stage and per-squad role. Carry changed
  reports forward by exact mission key/platoon, join `squad_owners.owner` to final proposal owner. Only Screen/Cover
  roles in screen/engaged stages use the narrow scope. Transit/Regroup/Withdraw keep broad movement authority,
  even after physical arrival. Missing planner/owner evidence is unsuitable, never inferred from position.
- **B4 emitted command scope (verdict).** For occupation commands: any `destination` must lie within the B2 scope (+1).
  An entity `target` needs an EXACT-tick actor snapshot. Replay frames are sampled (stride = ceil(horizon/1500), 4 at
  6000) by default, but these NEW cases request `full_rate_replay=true` (root must prove on/off behavior parity).
  If an exact command-tick actor frame is nevertheless absent, those commands are counted
  `unverified_contact_legality` and are neither violations nor passes. Where a frame exists the target must be a current
  contact (`line_of_sight`/`radar`/`sonar`; ghost and remembered are not current) and its actor-estimated position must
  be within scope (+1 numerical tolerance), as planner `focusable` checks. Position uncertainty does not widen scope,
  else `fail:target_not_current_actor_contact` / `fail:focus_on_distant_contact`. If no failure was found but any
  command was unverified the case is `unsuitable:contact_legality_unverified:N`, never `pass`.
- **B5 conditions, jointly.** At ONE sampled frame inside the active guard interval: simultaneously mixed live ranges
  among present selected members; a current identified opponent with a source-backed weapon range that outranges the
  shortest present guard, lies within scope + its range of the site, and is closer to the site than at the previous
  retained frame (approach); and a current distant contact outside scope + its range. Any component alone is only
  reported (`conditions.parts`). The crowded case additionally requires >=3 selected simultaneous members and a
  pair within 64 world units of their scope boundary and within sum(source body radii)+64 of each other at that SAME
  mixed/threat/distant frame; otherwise joint_boundary_crowding is unsuitable. Also needed: a sampled arrival, one graded occupation command, and
  `selected_members >= selected_members_required` (2, 3, 0). PRODUCED is not SELECTED: the construction demand is 70 and
  two armpw already satisfy it, so a third produced unit need not be a guard. The crowded case is graded on observed
  simultaneous selected members; boundary-adjacent crowding geometry is not asserted. Missing conditions are
  `unsuitable:conditions_not_created:<name>`.
- **B6 physical, reported separately.** Sampled distance minus scope for selected members only, frames above the
  32-unit allowance. A physical excursion is never a command violation. No bound is claimed for samples between frames.
- **B7 shots, reported only.** Intervals with a current identified contact inside a selected member's range and whether
  its cumulative shots rose: co-occurrence only, not proof of targeting, suppression or preserved fire.

Raid control. `pass` only if no child mission is a narrow Hold, a child Raid mission exists, and a FINAL owned `combat_intent`
with `pursuit` targets an entity that is a current contact in the exact-tick frame. Pursuit commands without an exact frame
are `unsuitable:contact_legality_unverified`. A control proves no benefit.

Exit codes: 0 pass, 1 fail, 3 unsuitable, 4 malformed. Root must parse `status`; exit 0 is the only qualification-compatible
code, and the verdict echoes the gate and criteria hashes, the case config hash and the run's executable identity.

## What this cannot establish

The narrow Hold exists only until a real frame is seen: `protected_sites.rs` then converts it to Defend of the builder
(and later the completed asset). Whether local pressure and a distant scout contact coexist inside that window is UNKNOWN
and the harasser has no staging or delayed release; many runs will honestly be `unsuitable`. Exact-tick contact legality
needs a retained exact snapshot that the sampled replay does not provide; root must decide whether a bounded evidence path is
warranted before spending calls, and no extra call may be made just to learn that it was absent.

## Verdict meaning

`pass` = boundary respected in a case that created its conditions with verified evidence. `fail` = a verified violation.
`unsuitable` = conditions or evidence never arose. Three finite calls give a diagnostic, not a distribution; they cannot show
that historical losses are prevented or that guard play is better.
