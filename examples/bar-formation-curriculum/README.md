# BAR formation curriculum

Run from the ACH repository root with the native MiniBAR turret-yaw-limit patch installed:

```powershell
cargo run --release -p ach-train --locked -- --config examples/bar-formation-curriculum/campaign-hidden8-seed1.json --out runs/my-bar-formations
```

This is a new facts snapshot of [the BAR platoon curriculum](../bar-platoon-curriculum/README.md). Its 21 scenarios, starting forces, positions, objectives, orders, deadlines, sensor settings, map, four campaign configurations and two gradient configurations are byte-identical to that baseline. Their relative paths resolve to this directory's new catalog. The [provenance](provenance.json) records SHA256 hashes for all 29 preserved JSON artifacts. Existing frozen inputs were preserved.

The [exact catalog diff](inputs/catalog-diff.json) contains one added fact: Shellshocker (`armart`) weapon zero has `turret_yaw_limit_degrees: 90.0`. Every existing catalog value, including health, movement, weapon range, damage, reload and splash radius, is unchanged. The property describes a symmetric yaw half-width about hull-forward, distinct from the mount's existing three-dimensional targeting cone.

BAR source revision `138018b6b2005cac07b4389d750c9d1f0273c0a4`, `scripts/Units/armart.bos`, `AimWeapon1`, rejects heading values below -16384 or above 16384 before turning the turret. With 65536 heading units per revolution, the accepted horizontal arc is -90 through +90 degrees. The source script SHA256 is `7a3a6daf19efc7fccd3a740ba73d151b86e5663eee1b77afe4861c93e06dc7ab`. Current-source MCP checks, the canonical exporter hash, the patched converter hash, source-unit hashes and all seven script hashes are retained in [provenance](provenance.json), [source manifest](inputs/manifest.json) and [MCP records](inputs/unit-db-records.json).

Reproduce into a fresh output directory using the qualified scratch converter:

```powershell
python -B tools/build-bar-curriculum.py --out runs/new-bar-formations --baseline examples/bar-platoon-curriculum --converter-overlay runs/ach-819/native-qualification/native/scripts/make_catalog.py
```

The builder loads the selected converter alongside the existing canonical MiniBAR exporter and database without editing that checkout. The converter recognizes explicit symmetric script rejection guards; other units receive no inferred yaw restriction. Runtime consumes the frozen JSON and does not need the exporter or BAR source.

This snapshot is ready for comparative evaluation. Existing scores do not qualify the new formation behavior or native physics, and no model is promoted by creating these inputs. The baseline's authored geometry, supply limits and documented simulator approximations still apply.
