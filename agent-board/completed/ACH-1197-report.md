> Superseded in part by Codex revision3: retained child planner roles/stages replace arrival inference, exact full-rate evidence is requested, actual selected boundary crowding is required, and consumed bytes/gate source are bound. Current verification:47 pure tests and offline check pass. See [handoff](../../runs/ach-1208/terrain-handoff.md). Historical revision2 evidence below remains historical.

# ACH-1197 guard-boundary native qualification: prepared inputs and gate (revision 2)

Revised November 2, 2026 by Claude after the root review in [review-guard-fixtures.md](../../runs/ach-1195/review-guard-fixtures.md). Pure Python only: no native process, `--preview`, Cargo, World, optimizer or source change. Nothing here claims that the guard boundary helps, that the historical losses are prevented, or that these cases are feasible natively. Revision 1 is superseded; no call was ever charged against it.

## Host and why

A Hold guard whose occupation circle is narrower than its movement authority exists only on the opening construction-security path (`opening/protected_sites.rs:381-448`: site radius = `min(escort_radius, authority headroom)`; authority = the map-centre disk of radius `hypot(map)`, `opening/runner.rs:615`). A platoon scenario gives `OccupyUntil` the order region itself (`brains/operations.rs:30`), so it cannot exercise the ACH-1164 boundary. Host: `ach-opening --scenario CASE --out DIR`. The narrow Hold lasts only until a real frame is seen; `protected_sites.rs:456-478` then converts it to Defend of the builder. Whether pressure and a distant contact coexist inside that window is UNKNOWN.

## Delivered

| File | Role |
| --- | --- |
| `examples/bar-guard-boundary-qualification/guard_boundary.py` | `build`, `check`, `gate CASE RUN_DIR`, `check_preview`, `preparation_shape`, `bind_manifest` |
| `.../{guard-hold-local-distant,guard-mirror-crowded,raid-pursuit-control}.json` | the three case configs (seed 1197, horizon 6000, `capture_replay` true) |
| `.../guard-mirror-map.json`, `acceptance-criteria.md`, `qualification-proposal.json` | reflected map; gates written before observation; pinned hashes, budget (3 calls, 3 captures), root steps |
| `tools/test_guard_boundary_qualification.py` | 39 pure tests with realistic nested-envelope fixtures: `python -B -I tools/test_guard_boundary_qualification.py` is OK |

Frozen ACH-1168, risk-pressure and ACH-1179/1184 files are only read for pinned inputs; none is modified or reused as a contract.

## Review findings and what changed

| Finding | Disposition |
| --- | --- |
| **F1** harasser lacks a later power slot, so shared preparation refuses (`energy.rs` "missing later power slot") | Fixed in the NEW plan: a solar listed after the lab, units depend on the lab. `preparation_shape` replicates the three source requirements (mex first, power before AND after the lab) and `check` refuses any declared plan without them; a regression test reproduces the old shape and its refusal. |
| **F2** gate read a top-level mission that is always None | Missions are read from `decision.team.platoons[*].decision.mission`; commands only from the TOP-LEVEL final `issued` list, joined by exact mission key. Child-only (superseded) proposals are never graded (test). Proposals whose `owner`/`epoch` disagree with the record's `ownership` are counted `stale_owner` and excluded. Fixtures are the nested real shape. |
| **F3** sampled frames cannot give exact command-time contacts | Entity targets are graded only where an exact-tick frame exists. Otherwise `unverified_contact_legality` is counted, and a run with no failure but unverified commands is `unsuitable:contact_legality_unverified:N`, never `pass`. Ghost and remembered contacts are not current (`Contact::current`). Frames come every 4 ticks and commands every 15, so most commands will be unverified: root must decide whether a bounded exact-snapshot evidence path is warranted before spending calls. |
| **F4** lifetime ranges mask the actual bound | Scope is rebuilt per command tick from the record's CURRENT assignments (platoon, assigned, armed, scouts excluded): late join, loss, and a live non-commanding long-range member are all tested. Unknown members make a command `unverified_scope`. Plan stage and role are not retained in records, so occupation versus transit is inferred from the first sampled arrival inside the occupation circle; earlier commands are reported as transit, not graded. This is stated as an inference. |
| **F5** conditions satisfiable without the experiment; produced != selected | The conditions must hold JOINTLY at one sampled frame: simultaneously mixed present members; a current identified opponent with a catalog weapon that outranges the shortest guard, lies within scope + its range, and is closing on the site; and a distant current contact. Parts are reported separately. The crowded case needs three SELECTED simultaneous members (`selected_members_required` 2/3/0); two armpw already satisfy the 70 demand, so a third produced unit need not be a guard. Boundary-adjacent crowding geometry is not asserted. |
| **F6** weak diagnostics | Renamed `opportunity_shot_cooccurrence` with its limits stated; physical samples only while a unit is a selected member; the old "between-frame bound" is gone (no bound is claimed between frames). |
| **F7** exit codes and binding | Exit 0 pass, 1 fail, 3 unsuitable, 4 malformed. Missing result counters are `malformed`, never zero. `gate` requires the run's `manifest.json` to show the registered name, seed, horizon, capture flag and ordered plan shape plus an `executable_identity`, and echoes the gate, criteria and case hashes. `check` also verifies captures against `max_captures`. |

Also corrected: revision 1 claimed both sides keep under one armwar of metal slack. They do not (declared slack 386-440 on the cheaper side). The comment and criteria now say continued production MAY append and that only root's `--preview` gate (`check_preview`: host jobs == bootstrap jobs, effective production census == declared) decides.

## Cases (unchanged intent)

1. `guard-hold-local-distant`: side 0 guards (1920, 768) with armpw (180) and armrock (475); side 1 fields armpw and armrock so a local threat outranges the short guard; the enemy base (2609 away, beyond the 795 scope) is learnable only through the armflea scout's line of sight.
2. `guard-mirror-crowded`: point-reflected map and plans; side 1 guards (2176, 3328) with up to three escorts.
3. `raid-pursuit-control`: case 1 with `max_expansions = 0`; a Raid must keep pursuing a current contact with no narrow Hold present.

Ranges and sight come from the pinned BAR catalog (armpw 180, armrock 475, armflea 140). Scope = occupation radius (320) + max(longest CURRENT member range, 90): 795 mixed, 500 short-only; these are design facts, not the grading bound.

## Root command and limits

Root freezes a NEW `ach-opening` build, pins its hash, registers a fresh contract of at most 3 calls and 3 captures, then per case runs `ach-opening --preview CASE` (requiring `guard_boundary.check_preview` to return `[]`), `ach-opening --scenario CASE --out DIR`, and `python -I examples/bar-guard-boundary-qualification/guard_boundary.py gate CASE_ID DIR` (exit code 0 is the only qualification-compatible result; parse `status`). No case is re-run, reseeded or re-planned after its first observation.

Unknown, not claimed: whether the effective plan matches the declared one; whether the harasser approaches the site during the short Hold window; whether the scout learns the base in time; whether exact-tick contact evidence exists at all in sampled replays. Each is detected and reported `unsuitable`, not hidden. The synthetic captures exercise the gate only.
