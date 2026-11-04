"""Source catalog export and lossless native map acquisition for defense research.

This module never runs a simulator or writes the sibling MiniBAR source DB.
Real maps require full visigoth native MapSource and acquisition sidecars; replay
surface captures and reduced MiniBAR captures are deliberately refused.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import shutil
import struct

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_UNITS = ("armmex", "armllt", "armbeamer", "armhlt", "armdrag", "armpw",
                 "armrock", "armart", "armstump")


def decode_smf(raw, *, min_height, max_height, max_metal):
    """Read source-exact native grids; this is not an engine movement capture."""
    if len(raw) < 80:
        raise ValueError("truncated SMF header")
    header = struct.unpack_from("<16s7i2f7i", raw)
    magic, version, mapid, nx, nz, square, texels, tile = header[:8]
    if magic.rstrip(b"\0") != b"spring map file" or version != 1 or square != 8 or texels != 8 or tile != 32:
        raise ValueError("unsupported SMF format")
    if nx <= 0 or nz <= 0 or nx % 128 or nz % 128 or nx * nz > 64000000:
        raise ValueError("invalid SMF dimensions")
    if any(not isinstance(v, (int, float)) or not math.isfinite(v) for v in (min_height, max_height, max_metal)) or max_height < min_height or max_metal < 0:
        raise ValueError("invalid map height/metal literal")
    heightptr, metalptr = header[10], header[14]
    count, metal_count = (nx + 1) * (nz + 1), nx * nz // 4
    if heightptr < 80 or metalptr < 80 or heightptr + count * 2 > len(raw) or metalptr + metal_count > len(raw):
        raise ValueError("truncated SMF grids")
    encoded = struct.unpack_from(f"<{count}H", raw, heightptr)
    # CSMFReadMap::InitHeightMap: map override, then (max-min)/65536.f.
    f32 = lambda v: struct.unpack("<f", struct.pack("<f", v))[0]
    scale = f32(f32(max_height - min_height) / 65536)
    heights = [f32(f32(v * scale) + min_height) for v in encoded]
    metal = [f32(v * f32(max_metal)) for v in raw[metalptr:metalptr + metal_count]]
    return {"width": nx * 8, "depth": nz * 8, "map_id": mapid,
            "heights": {"cols": nx + 1, "rows": nz + 1, "origin_x": 0, "origin_z": 0,
                        "step_x": 8, "step_z": 8, "values": heights},
            "continuous_metal": {"density": {"cols": nx // 2, "rows": nz // 2,
                "origin_x": 8, "origin_z": 8, "step_x": 16, "step_z": 16, "values": metal},
                "extraction_scale": 1.0},
            "simulation_ready": False}


def opening_helpers():
    spec = importlib.util.spec_from_file_location("ach_opening_sources", ROOT / "tools" / "prepare-opening.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def positive(value, name):
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or value <= 0:
        raise ValueError(f"{name} must be finite and positive")
    return value


def export_catalog(out_dir: Path, *, bar_root=None, scripts=None, extractor_radius=None,
                   radius_provenance=None, units=DEFAULT_UNITS, qualified_physics=False):
    """Export completed defense/attacker units, with explicitly sourced map radius.

    For a synthetic fixture pass its deliberate radius and a description. For a
    native map pass the imported manifest's extractor_radius and acquisition hash.
    No implicit 500-elmo fallback is permitted.
    """
    positive(extractor_radius, "extractor_radius")
    if not isinstance(radius_provenance, str) or not radius_provenance.strip():
        raise ValueError("radius_provenance is required")
    opening = opening_helpers()
    bar = Path(bar_root or opening.DEFAULT_BAR_ROOT).resolve()
    helpers = opening.load_helpers(scripts)
    make, db = helpers["make_catalog"], helpers["unit_db"]
    sources = opening.locate_sources(bar, units, scripts)
    # canonical_record checks fresh movement, sensors, scripts, weapons and costs.
    # A selected fresh DB avoids stale sibling DB records without editing them.
    fresh = db.build_db(str(bar), only=set(units))
    if fresh["errors"] or set(fresh["units"]) != set(units):
        raise ValueError(f"fresh selected source database failed: {fresh['errors']}")
    old_load, old_make_bar, old_db_bar = db.load_db, make.BAR, db.BAR
    db.load_db = lambda *args, **kwargs: fresh
    make.BAR = db.BAR = str(bar)
    entries, records, approximations, unsupported = {}, {}, [], []
    elevation = {"unresolved_sources": [], "cannon_gravity_defaulted": []}
    physics_dependencies = set()
    if qualified_physics:
        import defense_source_physics as physics
    try:
        armor = helpers["prepare_from_replays"].armor_classes(bar)
        for name, path in sources.items():
            raw = helpers["bar_lua"].parse_unit_file(path)[name]
            entry = opening.native_entry(helpers, bar, name, raw, set(units), armor)
            if entry.get("is_building") and raw.get("maxslope") is not None:
                entry["max_slope"] = opening.native_build_slope(raw["maxslope"])
                approximations.append({"unit": name, "field": "max_slope",
                    "source_degrees": raw["maxslope"], "value": entry["max_slope"],
                    "note": "tan(source degrees); native footprint-height-span check approximates BAR placement and does not level terrain"})
            if entry["extracts_metal"] > 0:
                entry["extract_range"] = float(raw.get("extractrange", extractor_radius))
            if name == "armdrag":
                # Explicit role rule: this selected dragon's-teeth definition
                # is a stationary, weaponless barrier. BAR calls its group util.
                if not entry["is_building"] or raw.get("weapons"):
                    raise ValueError("armdrag source no longer describes a stationary weaponless barrier")
                entry["is_wall"] = True
            mounts = []
            script = db.find_script(str(bar), raw.get("script"), name)
            text = Path(script).read_text(encoding="utf-8", errors="replace") if script else ""
            opening.mount_findings(name, raw, text, mounts, approximations)
            if qualified_physics and name == "armguard":
                # The qualified contract has mutually exclusive modes and a
                # shared cooldown, so retain the real backup, never the probe.
                mounts = [m for m in mounts if m["mount"] != 2]
                approximations[:] = [a for a in approximations
                    if not (a.get("unit") == name and a.get("field", "").endswith(".smart_select"))]
            dropped = {m["mount"] for m in mounts}
            entry["simulation"]["weapons"] = [w for w in entry["simulation"]["weapons"]
                                               if w.get("source_mount") not in dropped]
            unsupported.extend(mounts)
            physics_report = None
            if qualified_physics:
                physics_report = physics.qualify_unit(name, raw, entry, bar, script_text=text)
                approximations.extend(physics_report["approximations"])
                physics_dependencies.update(physics.GADGET_DEPENDENCIES)
                if physics_report["smart_select"]:
                    physics_dependencies.update(physics.SMART_DEPENDENCIES)
            make.apply_elevation_range(name, entry, elevation)
            opening.validate_unit(name, entry)
            for field, (action, reason) in opening.UNMODELED_FIELDS.items():
                if field in raw:
                    unsupported.append({"unit": name, "field": field, "value": raw[field],
                                        "action": action, "reason": reason})
            deps = [opening.file_record(path, bar)]
            if script:
                deps.append(opening.file_record(script, bar))
            deps.extend(opening.file_record(p, bar) for p in opening.corpse_models(raw, bar))
            if physics_report:
                by_path = {d["path"]: d for d in deps}
                by_path.update((d["path"], d) for d in
                    (opening.file_record(p, bar) for p in physics_report["dependencies"]))
                deps = list(by_path.values())
            entries[name] = entry
            records[name] = {"source_file": deps[0]["path"], "source_sha256": deps[0]["sha256"],
                             "dependency_files": deps, "catalog_entry_sha256": opening.content_hash(entry)}
    finally:
        db.load_db, make.BAR, db.BAR = old_load, old_make_bar, old_db_bar
    if elevation["unresolved_sources"]:
        raise ValueError(f"unresolved elevation source: {elevation['unresolved_sources']}")
    options = {k: opening.lua_literal(v) for k, v in db.modoption_defaults(str(bar)).items()}
    opening.check_modoptions(options)
    commit = opening.git(bar, "rev-parse", "HEAD").strip()
    dirty = opening.git(bar, "status", "--porcelain", "--untracked-files=no", "--", *opening.RELEVANT_PATHS).splitlines()
    catalog = {"type": "hello", "protocol": 1, "catalog_version": 2,
               "game_version": f"source-derived approximations BAR {commit}; defense template export",
               "required_capabilities": ["elevation_range_v1"], "elevation_range": elevation,
               "starting_resources": {"metal": 0.0, "energy": 0.0}, "unit_catalog": entries}
    if qualified_physics:
        catalog["required_capabilities"].append(physics.CAPABILITY)
    provenance = {"format": "ach.defense_template_sources", "version": 1,
                  "bar": {"root": str(bar), "commit": commit, "relevant_paths_dirty": dirty},
                  "units": records, "unit_database": {"mode": "fresh selected source records in memory",
                    "record_hash": opening.content_hash(fresh["units"]),
                    "note": "unit_db.build_db(only=selected); temporary load_db override restored in finally; sibling DB untouched"},
                  "extractor_radius": extractor_radius, "radius_provenance": radius_provenance,
                  "wall_rule": "explicit armdrag dragon's-teeth barrier role; require stationary weaponless source -> is_wall=true (source unitgroup=util)",
                  "modoption_defaults": opening.check_modoptions(options),
                  "source_dependencies": [opening.file_record(bar / p, bar) for p in
                    ("modoptions.lua", "gamedata/armordefs.lua", "gamedata/alldefs_post.lua", "gamedata/unitdefs.lua")],
                  "exporter_sha256": {str(p): opening.sha256_file(p) for p in
                    (Path(__file__), ROOT / "tools" / "prepare-opening.py",
                     *(helpers["dir"] / n for n in ("unit_db.py", "make_catalog.py", "prepare_from_replays.py", "bar_lua.py")))},
                  "elevation_range": elevation,
                  "approximations": approximations + [{"field": f, "note": n} for f, n in
                    opening.GLOBAL_APPROXIMATIONS if f != "catalog.starting_resources"] + [
                    {"field": "*.weapons.range_model", "note": "Recoil height-aware envelope; one native firing origin rather than distinct BAR aim/muzzle origins"}],
                  "unsupported_mechanics": unsupported,
                  "scope": "completed defenses; no constructor, special mex behavior, or construction learning",
                  "catalog_sha256": opening.digest(opening.dump(catalog))}
    if qualified_physics:
        provenance["qualified_physics"] = {"capability": physics.CAPABILITY,
            "scope": "source export for candidate barrier collision; source validation is not native runtime qualification"}
        provenance["source_dependencies"].extend(opening.file_record(bar / p, bar)
                                                for p in sorted(physics_dependencies))
        helper_path = ROOT / "tools" / "defense_source_physics.py"
        provenance["exporter_sha256"][str(helper_path)] = opening.sha256_file(helper_path)
        provenance["wall_rule"] = "source objectify stationary weaponless barriers retain owner and receive neutral/stealth/sonar-stealth plus physical blocking"
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "catalog.json").write_text(opening.dump(catalog), encoding="utf-8", newline="\n")
    (out_dir / "provenance.json").write_text(opening.dump(provenance), encoding="utf-8", newline="\n")
    return {"catalog": catalog, "provenance": provenance}


def validate_native_map(source, acquisition, *, required_classes=()):
    """Validate the complete, unreduced native map contract without changing data."""
    if source.get("source_version") != 1:
        raise ValueError("MapSource source_version 1 required")
    provenance = source.get("provenance") or {}
    for record in (provenance, acquisition):
        if record.get("format") != "visigoth.native_map" or record.get("format_version") != 1:
            raise ValueError("native acquisition provenance is required; replay coarse maps are unsupported")
        if record.get("minibar_approximation"):
            raise ValueError("coarse/reduced native maps are unsupported")
    if acquisition.get("order") != "row_major_z_outer_x_inner":
        raise ValueError("native row-major order required")
    if provenance.get("identity") != acquisition.get("identity") or source.get("content_hash") != acquisition.get("content_hash"):
        raise ValueError("map identity/content hash differs from acquisition")
    identity = acquisition.get("identity") or {}
    for key in ("map_name", "map_checksum", "game_name", "game_version", "mod_checksum", "engine_version"):
        if not isinstance(identity.get(key), str) or not identity[key]:
            raise ValueError(f"native identity missing {key}")
    frames = acquisition.get("frames") or {}
    if frames.get("begin") != 0 or frames.get("end") != 0:
        raise ValueError("capture must remain paused at frame zero: original heights and terrain masks must agree")
    geometry = acquisition.get("map") or {}
    width, depth = positive(source.get("width"), "width"), positive(source.get("depth"), "depth")
    if (geometry.get("size_x"), geometry.get("size_z")) != (width, depth):
        raise ValueError("map dimensions disagree with acquisition")
    square, metal_square = geometry.get("square_size"), geometry.get("metal_square_size")
    if square != 8 or metal_square != 16:
        raise ValueError("native 8-elmo heights/masks and 16-elmo metal required")
    if width % 16 or depth % 16:
        raise ValueError("native dimensions must contain whole metal squares")

    def grid(data, cols, rows, step, origin, name):
        if not isinstance(data, dict):
            raise ValueError(f"missing {name}")
        if (data.get("cols"), data.get("rows"), data.get("step_x"), data.get("step_z"),
                data.get("origin_x"), data.get("origin_z")) != (cols, rows, step, step, origin, origin):
            raise ValueError(f"{name} does not have full native resolution/coverage")
        values = data.get("values")
        if not isinstance(values, list) or len(values) != cols * rows:
            raise ValueError(f"{name} values do not match dimensions")
        if any(isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v) for v in values):
            raise ValueError(f"{name} contains invalid samples")
        return values

    grid(source.get("heights"), int(width / 8) + 1, int(depth / 8) + 1, 8, 0, "heights")
    metal = source.get("continuous_metal")
    if not isinstance(metal, dict):
        raise ValueError("continuous metal grid required; node-only approximation refused")
    values = grid(metal.get("density"), int(width / 16), int(depth / 16), 16, 8, "continuous metal")
    if any(v < 0 for v in values):
        raise ValueError("negative metal")
    radius = positive(metal.get("extractor_radius"), "extractor_radius")
    if radius != geometry.get("extractor_radius") or radius != provenance.get("extractor_radius"):
        raise ValueError("extractor radius does not match acquisition")
    if metal.get("extraction_scale") != 1 or provenance.get("extraction_scale") != 1:
        raise ValueError("native metal must retain raw sums and extraction_scale=1")
    masks = source.get("passability")
    if not isinstance(masks, list) or not masks:
        raise ValueError("native movement masks required")
    names = set()
    for mask in masks:
        name = mask.get("movement_class")
        if not isinstance(name, str) or not name or name in names:
            raise ValueError("missing or duplicate movement class")
        names.add(name)
        if (mask.get("cols"), mask.get("rows"), mask.get("cell_size_x"), mask.get("cell_size_z")) != (width / 8, depth / 8, 8, 8):
            raise ValueError(f"movement mask {name} is coarse/incomplete")
        bits = mask.get("passable")
        if not isinstance(bits, list) or len(bits) != int(width / 8) * int(depth / 8) or any(type(b) is not bool for b in bits):
            raise ValueError(f"movement mask {name} has invalid samples")
    declared = {md.get("name") for md in acquisition.get("movedefs", [])}
    if declared != names or {md.get("name") for md in provenance.get("movement_schema", [])} != names:
        raise ValueError("movement declarations differ from native masks")
    missing = set(required_classes) - names
    if missing:
        raise ValueError(f"missing requested movement classes: {sorted(missing)}")
    for field in ("metal_nodes", "geothermal_nodes", "static_blockers"):
        if not isinstance(source.get(field), list):
            raise ValueError(f"missing native {field}")
        for item in source[field]:
            for axis in ("x", "z"):
                value = item.get(axis)
                if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or not 0 <= value <= (width if axis == "x" else depth):
                    raise ValueError(f"invalid {field} {axis} coordinate")
            if field == "metal_nodes":
                worth = item.get("yield_value")
                if isinstance(worth, bool) or not isinstance(worth, (int, float)) or not math.isfinite(worth) or worth < 0:
                    raise ValueError("invalid native metal node yield")
    return {"extractor_radius": radius, "movement_classes": sorted(names),
            "metal_units": "raw sum; extracts_metal 0.001 multiplies yield",
            "fidelity_limits": acquisition.get("fidelity_limits", [])}


def import_native_map(source_path: Path, acquisition_path: Path, out_dir: Path, *, required_classes=()):
    """Copy a validated complete native capture losslessly; never synthesize data."""
    raw = Path(source_path).read_bytes()
    source = json.loads(raw)
    acquisition = json.loads(Path(acquisition_path).read_bytes())
    sha = hashlib.sha256(raw).hexdigest()
    if acquisition.get("map_source_sha256") != sha:
        raise ValueError("MapSource SHA256 does not match acquisition")
    manifest = validate_native_map(source, acquisition, required_classes=required_classes)
    manifest.update({"format": "ach.defense_native_map_import", "version": 1,
                     "map_source_sha256": sha, "acquisition_sha256": hashlib.sha256(Path(acquisition_path).read_bytes()).hexdigest(),
                     "source_path": str(Path(source_path).resolve()),
                     "acquisition_path": str(Path(acquisition_path).resolve()),
                     "identity": acquisition["identity"], "map_content_hash": source["content_hash"],
                     "native_engine_parity_claimed": False})
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "map.json").write_bytes(raw)
    if Path(acquisition_path).resolve() != (out_dir / "acquisition.json").resolve():
        shutil.copyfile(acquisition_path, out_dir / "acquisition.json")
    (out_dir / "map-import.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    export = commands.add_parser("export-catalog")
    export.add_argument("--out", type=Path, required=True)
    export.add_argument("--extractor-radius", type=float, required=True)
    export.add_argument("--radius-provenance", required=True)
    export.add_argument("--bar-root", type=Path)
    export.add_argument("--scripts", type=Path)
    native = commands.add_parser("import-map")
    native.add_argument("--source", type=Path, required=True)
    native.add_argument("--acquisition", type=Path, required=True)
    native.add_argument("--out", type=Path, required=True)
    native.add_argument("--movement-class", action="append", default=[])
    args = parser.parse_args()
    if args.command == "export-catalog":
        result = export_catalog(args.out, extractor_radius=args.extractor_radius,
                                radius_provenance=args.radius_provenance, bar_root=args.bar_root, scripts=args.scripts)
        print(f"Exported {len(result['catalog']['unit_catalog'])} units to {args.out}")
    else:
        result = import_native_map(args.source, args.acquisition, args.out, required_classes=args.movement_class)
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
