# ACH-1211 report: offline factory-release review view

Written for: root and the Operations agent working the factory ingress fix, who need to inspect a real capture's bodies, commands and ownership without opening a 111 MB replay. Status: delivered for review. Files (all NEW): `tools/factory-release-review.py`, `tools/test_factory_release_review.py`, `runs/ach-1211/review.json` and `review.html`, this report. Tools-only Python with embedded HTML/JS: no Rust, shared viewer, Cargo, native process, preview, World, optimizer or network; no existing input, result or frozen artifact was edited; the shared index was not touched. This is a review aid, not proof of native release, of any source fix, or of tactical benefit.

## Command and hashes
`python -I tools/factory-release-review.py --capture runs/ach-1208/guard-qualification-v4/guard-hold-local-distant/result --side 0 --from 2540 --to 2570 --factory 4294967306 --asset-leash 256 --out runs/ach-1211`

Options: `--capture` (the capture `result` directory), `--side`, `--from/--to` (at most 1200 ticks), `--factory` (adds own units within `--radius`, default 160, unless `--unit` is given), repeatable `--unit` (at most 32 units in all), optional `--asset-leash` (a label-only radius stated by the caller). It writes a NEW directory only.

| Artifact | SHA256 | Bytes |
|---|---|---|
| `tools/factory-release-review.py` | `315e5293ca2f149a8c94bee1e1cdf5666421acb323bafe0bb6e85a1744565d50` | 25,641 |
| `tools/test_factory_release_review.py` | `56f7c2aa7d3bc9dd872c88fb1b13b80e9a759363186fe941c2599d06d9efdd41` | 18,078 |
| `runs/ach-1211/review.json` | `e4e0350c26b58d7bb2be4fd0fa58612c05aaddd4fb98e34f33745f659f215e44` | 66,903 |
| `runs/ach-1211/review.html` | `caa7d632e8830efecb45ab7c9eb6d92ed3f318b93fb9204f549ccce7d85bef51` | 49,088 |
| consumed `replay.json` (not copied; embedded in the review's provenance) | `99ad21ffb67e1cdc1901089fcbd11dc67f0355388f38ab4bec5b58d6d45004a3` | 115,974,431 |

## What the view shows
A slider and step buttons over the exact recorded ticks of the interval (stride 1 here, 31 frames). Per unit, from the actor's own recorded frames: id, definition, role, active flag, exact position, **body heading and weapon heading as separate fields**. Body footprints are drawn at catalog radii; the factory's prepared release corridor (prefix, release radius, apron) is overlaid. A side panel lists, per tick, the **final top-level issued commands** (id, owner, epoch, mission, command) and, separately, any **child-proposal commands that did not reach the final issued list**; the combat-positioning report's recorded blocked units, stations and travel waypoints; and the ownership timeline (owner and epoch, changes only). The mission region and defended asset as recorded, actor-known contacts, and the original qualification verdict (quoted unchanged) are included.

Provenance labels, shown in the page itself:
- **Recorded**: positions, headings, active flag, commands, ownership, mission region, stations, blocked units, recorded travel waypoints.
- **SOURCE-DERIVED**: body radii (pinned catalog `simulation.radius`) and the factory release corridor (prepared static layout, not a recorded route).
- **STATED by the caller**: the asset leash, drawn only if the option is given, and described as not recorded and not verified here.
- **Unavailable**: per-tick factory power and release state, per-tick project progress, a recorded collision reason. The referee block is deliberately unused, so no shooter is claimed.

## What the real review confirms (tick 2550, side 0)
Read directly from the recorded frames and decisions, not asserted from the diagnosis: Pawn 4294967318 at (1195.8756103515625, 736.0), active; the Armrock 4294967319 at (1172.8756103515625, 736.0), **inactive**; separation exactly 23.0, equal to the catalog radii 11 + 12 (tangent). The Pawn is owned by controller 1030, epoch 2 (from tick 2550 in the decision record); the final issued list at 2550 contains `cancel_orders` id 35 for the Pawn under mission 1 revision 1; the recorded combat-positioning report lists the Pawn as blocked; the recorded travel waypoints are empty at every decision in the interval. The quoted original verdict is `unsuitable` with `failures=[]`. These are consistent with `runs/ach-1208/guard-v4-diagnosis.md`; the view adds nothing about why, and does not assert that the physical blockage is the only cause.

## Verification
`cd tools && python -m unittest test_factory_release_review`: **18 tests OK** (about 3 s). They cover: unit selection, bounds and refusals; exact recorded positions and separate headings with missing values kept missing; the referee block changing nothing; final versus child-only commands; changes-only ownership timeline; transit waypoints shown only when recorded; source-derived and stated labels; the verdict quoted unchanged or marked unavailable; provenance hashes; the HTML being standalone (no network, link, src, autoplay, timers, `innerHTML`, `eval`); embedded data round-tripping with a `</script>` inside a string unable to break out; LF-only deterministic output and new-directory-only writing; the page script executing for every tick under a small DOM shim in Node; and two read-only checks against the real capture.

A mutation check of 13 deliberate breakages (referee used for tactical data, child proposals reported as final, radii label unmarked, weapon heading dropped, script-close escape removed, autoplay added, interval bound removed, verdict altered, waypoint invented, ownership recorded at every decision, leash always shown, CRLF output, unit cap removed) is **13 of 13 killed**. Two mutants initially survived (the ownership timeline and the unit cap); I added a test for each. My first run of the check also had three patterns that did not match the CRLF source and were reported as such rather than counted; I corrected the harness and reran.

## Limits
- **The page has not been rendered in a real browser.** Its script is exercised only under a minimal DOM shim that counts drawn elements; layout, colours, dark-mode appearance and interaction are unchecked by eye.
- The view is bounded (at most 1200 ticks, 32 units, 6 MB of embedded data). Only the quiet-tick heartbeat decisions the capture retained are available; a tick with no decision shows none rather than an inferred one.
- Contacts shown are those within 400 units of recently selected positions and capped at 16 per tick.
- Tangent separation is computed by the reader from catalog radii; the engine's own collision test, release state and power state are not retained and are not reproduced.
