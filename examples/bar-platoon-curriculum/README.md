# BAR-backed platoon training

Run from the ACH repository root:

```powershell
cargo run --release -p ach-train --locked -- --config examples/bar-platoon-curriculum/campaign-hidden8-seed1.json --out runs/my-bar-platoons
```

This is a new training experiment. The earlier synthetic curriculum and its 24/24 assessment result remain unchanged; they do not qualify these units or encounters. These maps and starting forces are authored exercises using source-backed unit definitions, not extracted BAR matches.

| Role | BAR sample | Health | Speed (elmos/s) | Ground range | Damage per projectile | Reload (s) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Infantry | Pawn (`armpw`) | 370 | 87 | 180 | 9, three-shot burst | 0.3 |
| Raider | Blitz (`armflash`) | 730 | 101 | 180 | 9, three-shot burst | 0.3 |
| Skirmisher / ranged support | Rocketeer (`armrock`) | 720 | 50.7 | 475 | 157 | 3.8 |
| Frontline / anti-swarm | Centurion (`armwar`) | 1,590 | 45 | 325 | 55 | 0.3 |
| Artillery | Shellshocker (`armart`) | 620 | 54 | 710 | 182 | 4.3 |
| Reconnaissance | Tick (`armflea`) | 60 | 132 | 140 | 24 | 0.6 |
| Objective asset | Bot Lab (`armlab`) | 2,900 | 0 | — | — | — |

These are Armada units at BAR source revision `138018b6b2005cac07b4389d750c9d1f0273c0a4`, checked through MiniBAR's unit DB MCP (`get_units` and `check_db_freshness`). The actual imported JSON retains source movement, acceleration, braking, turn rate, collision dimensions, health, costs/build times, sensors, burst/projectile/reload/splash behavior and wreck definitions. See [role mapping](roles.json), [MCP record snapshot](inputs/unit-db-records.json), [export manifest and approximation limits](inputs/manifest.json), and [scenario provenance](provenance.json).

Shellshocker has much longer range, less durability and lower sustained direct damage than Centurion. Its speed is lower than Pawn/Blitz but higher than Centurion; the real values are retained without invented role bonuses. Mixed bot/vehicle forces are intentional. Bot Lab is an objective asset and cannot produce Blitz or Shellshocker; its build list is restricted to imported units it actually builds. Production is not exercised here.

The 21 encounter geometries derive from the original synthetic families, with coordinates and deadlines scaled by three for real ranges/travel times. The flat 3072-by-1536 map includes every imported movement class plus MiniBAR's internal BOT combat layer. Named raids get an actual Tick scout in initial LOS of the designated target; the start placement maximizes clearance from declared initial covering ranges without consulting outcomes. All units use their source sensor radii, not a boosted scenario sight radius. The scenario requests 2,000 metal and 10,000 energy; MiniBAR caps actual starting storage at 1,000 of each, with zero base income. The exporter manifest's separate 1M supply assumption does not apply to ACH episodes.

The four configs compare hidden layers of 8/16 units and optimizer seeds 1/2, with 64 initial generations, population 32, eight workers, training seeds 7/19, and development seeds 31/43. Assessment and transfer cases are excluded from optimization and checkpoint selection. They derive from previously inspected geometries and must not be described as an untouched sealed test. The reward still prioritizes the retained requested goal and requires 75% combat survival for withdrawal. New models remain unpromoted until comparative evaluation.

The catalog is a checked MiniBAR conversion, not exact full-BAR simulation: the exporter uses flat-map gravity 130, averaged missile speed and documented turret/ballistic approximations. Supported fields surviving export do not establish fidelity to all scripts or terrain mechanics.

To build a NEW snapshot against local source checkouts:

```powershell
python -B tools/build-bar-curriculum.py --out runs/my-new-bar-curriculum
```

The generator refuses to overwrite existing outputs, queries the MCP server over stdio, checks freshness, calls MiniBAR's canonical exporter, and cross-checks core values against MCP records. Runtime training needs only the frozen JSON files, not the live DB or BAR source checkout. Validate the integration with `cargo test -p ach-minibar --test bar_curriculum --locked`.

For an unattended deadline-bound campaign, see [supervisor usage](../../agent-board/completed/ACH-602-overnight-supervisor.md). It preserves per-generation checkpoints and stops only its own trainer at the explicit cutoff.
