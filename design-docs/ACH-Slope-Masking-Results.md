# Slope-based movement masks

Flat elevated ground now stays locally passable. Fresh maps block steep approach cells according to movement class, rather than blocking the entire raised shelf. Both map generators use the same portable helper. Historical maps, recordings and frozen campaign inputs retain their original bytes.

The procedural generator is now `ach-procedural-ground-v3-slope`. It retains the finite weapon-energy funding introduced by v2. The normal overnight configuration keeps experimental terrain positioning off; corrected slope masks apply to every fresh map regardless of that option.

## Geometry and access

The pinned source profiles account for BAR's Lua slope preprocessing and Recoil's conversion. The qualified tank classes allow 27 degrees, ordinary bot classes 54 degrees, and TBOT3 uses the native default of 90 degrees. These are movement-class facts, not unit-level `max_slope`. The profile fixture records source commits, paths, hashes and conversions. The synthetic `BOT` fallback explicitly aliases BOT2.

Each cell compares its conservative corner height gradients, measured over physical grid spacing, with the class limit. Raising the whole map leaves its masks unchanged. Flat plateau interiors are valid stations even when all their surrounding edges are blocked.

Experimental `tactical_high_ground` can now recognize that distinction. A current identified ground enemy must have an exact, valid starting position before a failed route can prove restricted access. Only `NoRoute` qualifies; uncertainty, invalid origins, missing classes, search limits and budget exhaustion provide no route proof. Endpoint blockage remains independently useful. Actual enemy route queries are limited to eight per own unit per pass, with a shared cache. An open ramp removes the restriction. The default Off and old MobilityRefuge modes retain their behavior.

New opt-in procedural shelves use `tactical_high_ground`. Their access follows their actual gradients; they are no longer described as TBOT3-only volumes.

## Verification

All nine predeclared isolated native movement cases matched their expected arrivals, with matching actor/referee results and zero rejected actions:

| Approach to a flat top | Tank: armstump | Bot: armwar | All-terrain: legsrail |
| --- | --- | --- | --- |
| 40-degree edge | Cannot reach | Reaches | Reaches |
| 60-degree edge | Cannot reach | Cannot reach | Reaches |
| Gentle west ramp, about 19 degrees | Reaches | Reaches | Reaches |

These are movement diagnostics with a remote idle control, not combat wins or training evidence. Three full captures were played in a browser, with no page errors. Screenshots confirm that tank blockage surrounds the plateau instead of filling its interior; changing the selected class changes edge access.

- [Bot climbing the 40-degree shelf](../runs/ach-1075/native-v2/result-cliff40-armwar/replay.html): select `tank3`, then `bot3`, in the movement mask control.
- [All-terrain unit climbing the 60-degree shelf](../runs/ach-1075/native-v2/result-cliff60-legsrail/replay.html): compare `bot3` with `tbot3`.
- [Tank taking the gentle ramp](../runs/ach-1075/native-v2/result-ramp20-armstump/replay.html).
- [Tank mask screenshot](../runs/ach-1075/native-v2/screenshots/cliff40-armwar-tank3-t900.png), [bot mask screenshot](../runs/ach-1075/native-v2/screenshots/cliff40-armwar-bot3-t900.png).

The corrected frozen generator also constructed its first 24 sampled scenarios successfully in MiniBAR, using two-tick checks with zero rejected actions. Two historical default controls and the previous MobilityRefuge control retained exactly their old final state hashes and summaries. Full results are in [the evidence ledger](../runs/ach-1075/results.json).

The first nine construction calls rejected a diagnostic setup whose remote control side lacked whole-map authority. Those inputs and receipts remain under `runs/ach-1075/native`; no outcomes were read. Corrected inputs were frozen separately under `native-v2`. There were 45 subsequent successful native calls: nine construction checks, nine movement cases, 24 first-batch construction checks and three historical controls. No training was launched.

Verification: 214 Python tests; 863 Rust tests passed, one ignored; strict workspace Clippy, formatting and release builds passed. Four Rust plateau tests cover sealed access, open ramps, uncertain/invalid origins, search exhaustion, bounded queries and current-origin cache revalidation. Python coverage includes altitude invariance, class sensitivity, plateau interiors, deterministic layer ordering and portable frozen dependencies.

## Overnight launch

The corrected campaign is prepared and idle at `runs/slope-overnight-2026-10-24`. Its executable, scripts, slope helper, source profiles, catalog, pools and initial policy are frozen and hash-verified. The previous `runs/funded-overnight-2026-10-24` is superseded, with its frozen inputs and state unchanged. Both still have zero updates.

From this repository in PowerShell:

```powershell
python -B tools/run-procedural-training.py --resume runs/slope-overnight-2026-10-24
```

Leave the terminal open and keep the computer awake. This specific prepared job stops at **7 AM Pacific, October 25, 2026**. It uses eight workers, fresh randomized encounters and the original bootstrap with fresh optimizer state. To monitor after launch:

```powershell
Get-Content runs/slope-overnight-2026-10-24/status.json
```

The retained 12-case review anchor uses its historical geometry. It is for a consistent retention comparison, not qualification of the corrected masks. Automatic anchor evaluation remains off; batch-best scores do not establish general improvement. Nothing is automatically promoted.

## Remaining limits

This is a binary cell-slope approximation. It does not reproduce Recoil terrain resampling, continuous slope speed penalties, water constraints or native MoveDef footprints. Body clearance and static blockers are checked separately. Native and actor routing use grid approximations; a grid `NoRoute` is not a proof about every possible continuous path. Dynamic occupancy, threat and time-to-access are outside the enemy protection proof.

Terrain positioning still scans candidate height data and has a known artillery survival regression. General terrain learning remains experimental, and the [native cannon elevation-range correction](../agent-board/completed/ACH-1073-elevation-range-mechanics.md) is still needed. The prepared run trains existing platoon-plan selection, not construction, sensor rewards or learned terrain tactics.
