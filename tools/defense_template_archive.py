"""Read SMF archive terrain/metal exactly; movement remains an explicit approximation.

No native engine runs, feature interpretation, Lua evaluation or synthetic metal
clusters. Use native_map captures for engine-grounded movement masks. This path
is a separate ach.smf_archive_approximation input class and never passes the
strict native capture importer.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
from pathlib import Path
import re
import struct
import subprocess

from defense_template_sources import decode_smf, opening_helpers

SEVEN_ZIP = Path("C:/Program Files/7-Zip/7z.exe")
ENGINE_ROOT = Path("D:/code/BAR/RecoilEngine")
BAR_ROOT = Path("D:/code/BAR/Beyond-All-Reason")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def literal(text, key, *, required=True):
    stripped = re.sub(r"--[^\n]*", "", text)
    found = re.findall(rf"\b{re.escape(key)}\s*=\s*([-+]?(?:\d+(?:\.\d*)?|\.\d+))\s*[,;]", stripped, re.I)
    if len(found) != 1:
        if not found and not required:
            return None
        raise ValueError(f"expected one unambiguous literal {key}")
    return float(found[0])


def review_override(entry, raw, reviewed_overrides):
    actual = sha(raw)
    if not reviewed_overrides or reviewed_overrides.get(entry) != actual:
        raise ValueError(f"unreviewed mapinfo override {entry}; native engine acquisition required")
    return actual


def validate_reviewed_defaults(options):
    """Only reviewed neutral defaults; this exporter never executes option Lua."""
    if not isinstance(options, dict) or set(options) - {"dry", "waterlevel", "waterdamage", "roads"}:
        raise ValueError("reviewed override export supports only the known neutral default map options")
    if any(value is not None and value != 0 for value in options.values()):
        raise ValueError("nondefault map options may transform source terrain/metal; native engine acquisition required")


def read_archive(archive, *, seven_zip=SEVEN_ZIP, reviewed_overrides=None, declared_map_options=None):
    """Read an installed archive with literal static mapinfo; record all caveats."""
    archive = Path(archive)
    listing = subprocess.run([str(seven_zip), "l", "-slt", str(archive)], check=True,
                             capture_output=True).stdout.decode("utf-8", errors="replace")
    entries = [p.strip().replace("\\", "/") for p in re.findall(r"^Path = (.+)$", listing, re.M)]
    overrides = [p for p in entries if p.lower().startswith("mapconfig/mapinfo/") and p.lower().endswith(".lua")]
    if overrides and (not reviewed_overrides or declared_map_options is None):
        raise ValueError("mapinfo override scripts require native engine acquisition or exact-hash source review and declared options")
    if overrides:
        validate_reviewed_defaults(declared_map_options)
    smfs = [p for p in entries if p.lower().endswith(".smf")]
    if len(smfs) != 1:
        raise ValueError("archive requires one unambiguous SMF")
    def read(entry):
        return subprocess.run([str(seven_zip), "x", "-so", str(archive), entry], check=True,
                              capture_output=True).stdout
    reviews = {entry: review_override(entry, read(entry), reviewed_overrides) for entry in overrides}
    info_raw, smf = read("mapinfo.lua"), read(smfs[0])
    options_raw = read("mapoptions.lua") if "mapoptions.lua" in entries else None
    info = info_raw.decode("utf-8")
    minimum, maximum = literal(info, "minheight", required=False), literal(info, "maxheight", required=False)
    header = struct.unpack_from("<16s7i2f7i", smf)
    minimum = header[8] if minimum is None else minimum
    maximum = header[9] if maximum is None else maximum
    max_metal, radius, gravity = literal(info, "maxMetal"), literal(info, "extractorRadius"), literal(info, "gravity")
    source = decode_smf(smf, min_height=minimum, max_height=maximum, max_metal=max_metal)
    source["continuous_metal"]["extractor_radius"] = radius
    source["provenance"] = {"format": "ach.smf_archive_approximation", "version": 1,
        "archive_path": str(archive.resolve()), "archive_sha256": sha(archive.read_bytes()),
        "smf_path": smfs[0], "smf_sha256": sha(smf), "mapinfo_sha256": sha(info_raw),
        "map_options_file_sha256": sha(options_raw) if options_raw is not None else None,
        "max_metal": max_metal, "extractor_radius": radius, "gravity": gravity,
        "min_height": minimum, "max_height": maximum,
        "height_conversion": "float32(min + ushort * float32((max-min)/65536))",
        "metal_conversion": "float32(byte * float32(mapinfo.maxMetal)); raw sum times extracts_metal .001 = metal/second",
        "mapinfo_policy": "literal mapinfo values; reject mapconfig/mapinfo Lua overrides; no Lua or gadget execution",
        "reviewed_mapinfo_overrides": reviews, "declared_map_options": declared_map_options or {},
        "omissions": ["map/mod Lua gadgets that alter terrain or metal", "native movement sampling",
                      "static features and wreck occupancy", "terrain-type speed modifiers", "footprint clearance", "directional slope and water movement speed"],
        "engine_sources": {str(p.relative_to(ENGINE_ROOT)): sha(p.read_bytes()) for p in
            (ENGINE_ROOT / "rts/Map/SMF/SMFFormat.h", ENGINE_ROOT / "rts/Map/SMF/SMFReadMap.cpp",
             ENGINE_ROOT / "rts/Map/MetalMap.cpp", ENGINE_ROOT / "rts/Sim/Units/UnitTypes/ExtractorBuilding.cpp")}}
    source["map_name"] = archive.stem
    return source


def extraction_yield(density, x, z, radius):
    """Isolated engine disk sum; metal-square centres strictly inside the radius."""
    cols, rows = density["cols"], density["rows"]
    sx, sz = density["step_x"], density["step_z"]
    ox, oz = density["origin_x"], density["origin_z"]
    total = 0.0
    for iz in range(max(0, int((z - radius - oz) / sz)), min(rows, int((z + radius - oz) / sz) + 2)):
        for ix in range(max(0, int((x - radius - ox) / sx)), min(cols, int((x + radius - ox) / sx) + 2)):
            if (ox + ix * sx - x) ** 2 + (oz + iz * sz - z) ** 2 < radius * radius:
                total += density["values"][iz * cols + ix]
    return total


def patch_nodes(density, *, radius):
    """Connected positive metal patches, retaining actual shapes and variable yield.

    Nodes are labels/placement candidates derived from source pixels, not BAR's
    engine spot finder. The full continuous grid remains the extraction authority.
    Large connected metal fields need native spot-finder candidates and are rejected.
    """
    cols, rows, values = density["cols"], density["rows"], density["values"]
    remaining = {i for i, value in enumerate(values) if value > 0}
    nodes, omitted, large = [], 0, 0
    while remaining:
        start = min(remaining)
        remaining.remove(start)
        stack, component = [start], []
        while stack:
            i = stack.pop()
            component.append(i)
            x, z = i % cols, i // cols
            for nx, nz in ((x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)):
                j = nz * cols + nx
                if 0 <= nx < cols and 0 <= nz < rows and j in remaining:
                    remaining.remove(j)
                    stack.append(j)
        if any(i % cols in (0, cols - 1) or i // cols in (0, rows - 1) for i in component):
            omitted += 1
            continue
        if len(component) > 4096:
            large += 1
            continue
        total = sum(values[i] for i in component)
        centre_x = sum((i % cols * 16 + 8) * values[i] for i in component) / total
        centre_z = sum((i // cols * 16 + 8) * values[i] for i in component) / total
        # Snap a 2x2 extractor's center to BAR's 16-elmo build lattice.
        cx, cz = round(centre_x / 16) * 16, round(centre_z / 16) * 16
        best = max(((extraction_yield(density, x, z, radius), -abs(x - centre_x) - abs(z - centre_z), -x, -z)
                    for x in (cx - 16, cx, cx + 16) for z in (cz - 16, cz, cz + 16)))
        yield_value, _, nx, nz = best
        nodes.append({"x": float(-nx), "y": 0.0, "z": float(-nz), "yield_value": yield_value,
                      "source_patch_id": f"metal-component-{start}", "source_cells": len(component),
                      "source_patch_raw_metal": total})
    return sorted(nodes, key=lambda n: (n["z"], n["x"])), {"boundary_components_omitted": omitted,
        "large_connected_fields_omitted": large,
        "method": "4-connected positive native metal pixels; weighted center then best 3x3 snapped disk sum; not BAR spot-finder"}


def crop_map(source, *, x, z, width, depth, movement_rules):
    """Crop source grids without resampling; create explicitly approximate masks."""
    if any(type(v) is not int or v % 16 for v in (x, z, width, depth)) or x < 0 or z < 0 or width <= 0 or depth <= 0:
        raise ValueError("crop geometry must use positive dimensions and 16-elmo aligned integer coordinates")
    if x + width > source["width"] or z + depth > source["depth"]:
        raise ValueError("crop exceeds original map")
    def crop_grid(grid, step, corner):
        cols, rows = width // step + corner, depth // step + corner
        out = {"cols": cols, "rows": rows, "origin_x": 0 if corner else step / 2,
               "origin_z": 0 if corner else step / 2, "step_x": step, "step_z": step, "values": []}
        for iz in range(z // step, z // step + rows):
            begin = iz * grid["cols"] + x // step
            out["values"].extend(grid["values"][begin:begin + cols])
        return out
    heights = crop_grid(source["heights"], 8, 1)
    metal = source["continuous_metal"]
    density = crop_grid(metal["density"], 16, 0)
    masks = []
    for name, rule in sorted(movement_rules.items()):
        limit = math.tan(math.radians(rule["max_slope_degrees"]))
        values, cols = heights["values"], heights["cols"]
        bits = []
        for iz in range(depth // 8):
            for ix in range(width // 8):
                i = iz * cols + ix
                corners = [values[i], values[i + 1], values[i + cols], values[i + cols + 1]]
                gradient = max(abs(corners[1] - corners[0]), abs(corners[3] - corners[2]),
                               abs(corners[2] - corners[0]), abs(corners[3] - corners[1])) / 8
                bits.append(gradient <= limit and min(corners) >= -rule["max_water_depth"])
        masks.append({"movement_class": name, "cols": width // 8, "rows": depth // 8,
                      "cell_size_x": 8, "cell_size_z": 8, "passable": bits})
    all_nodes, patches = patch_nodes(metal["density"], radius=metal["extractor_radius"])
    nodes = []
    for node in all_nodes:
        if x <= node["x"] < x + width and z <= node["z"] < z + depth:
            node = dict(node, x=node["x"] - x, z=node["z"] - z)
            # A disk clipped by a crop cannot preserve the isolated source yield.
            if extraction_yield(density, node["x"], node["z"], metal["extractor_radius"]) != node["yield_value"]:
                continue
            ix, iz = min(int(node["x"] / 8), heights["cols"] - 1), min(int(node["z"] / 8), heights["rows"] - 1)
            node["y"] = heights["values"][iz * heights["cols"] + ix]
            nodes.append(node)
    provenance = copy.deepcopy(source["provenance"])
    provenance.update({"crop_origin": {"x": x, "z": z}, "crop_size": {"width": width, "depth": depth},
        "movement_fidelity": "approximate source-slope masks", "movement_rules": movement_rules,
        "extractor_radius": metal["extractor_radius"], "patch_candidates": patches,
        "native_engine_parity_claimed": False})
    result = {"source_version": 1, "map_name": source.get("map_name", "archive") + f" crop {x},{z}",
              "width": width, "depth": depth, "water_level": 0.0, "heights": heights,
              "passability": masks, "continuous_metal": {"density": density,
                "extractor_radius": metal["extractor_radius"], "extraction_scale": 1.0},
              "metal_nodes": nodes, "geothermal_nodes": [], "static_blockers": [],
              "ach_provenance": provenance, "wind_min": 0, "wind_max": 0, "tidal": 0}
    result["content_hash"] = "archive-approximation:" + sha(json.dumps(result, sort_keys=True, separators=(",", ":")).encode())
    return result


def movement_rules_from_source(bar_root=BAR_ROOT):
    """Read the small BOT2/TANK3 subset, refusing changed unsupported expressions."""
    path = Path(bar_root) / "gamedata/movedefs.lua"
    text = re.sub(r"--[^\n]*", "", path.read_text(encoding="utf-8"))
    enums = {}
    for name in ("SLOPE", "DEPTH"):
        match = re.search(rf"local {name}\s*=\s*\{{(.*?)\}}", text, re.S)
        enums[name] = {k: float(v) for k, v in re.findall(r"(\w+)\s*=\s*([\d.]+)", match[1])}
    rules = {}
    for name in ("BOT2", "TANK3"):
        block = re.search(rf"\b{name}\s*=\s*\{{(.*?)\}}", text, re.S)[1]
        rule = {"source_path": "gamedata/movedefs.lua", "source_sha256": sha(path.read_bytes())}
        for field, out in (("maxslope", "max_slope_degrees"), ("maxwaterdepth", "max_water_depth")):
            expr = re.search(rf"\b{field}\s*=\s*([^,]+)", block)[1].strip()
            if re.fullmatch(r"[\d.]+", expr):
                rule[out] = float(expr)
            else:
                enum, key = expr.split(".")
                rule[out] = enums[enum][key]
        rules[name.lower()] = rule
    return rules


def project_catalog_for_map(catalog, source_map, *, bar_root=BAR_ROOT):
    """Apply actual map defaults to a copied catalog; preserve explicit mygravity."""
    result = copy.deepcopy(catalog)
    provenance = source_map.get("ach_provenance", source_map.get("provenance", {}))
    gravity = provenance["gravity"]
    radius = source_map["continuous_metal"]["extractor_radius"]
    opening = opening_helpers()
    helpers = opening.load_helpers()
    paths = opening.locate_sources(Path(bar_root), result["unit_catalog"])
    changed = []
    for name, entry in result["unit_catalog"].items():
        raw = helpers["bar_lua"].parse_unit_file(paths[name])[name]
        if entry.get("extracts_metal", 0) > 0:
            entry["extract_range"] = radius
        mounts, defs = raw.get("weapons", {}), raw.get("weapondefs", {})
        for weapon in entry["simulation"]["weapons"]:
            index = weapon.get("source_mount")
            mount = mounts.get(index, mounts.get(str(index)))
            if not mount:
                raise ValueError(f"unresolved source mount {name}/{index}")
            wd = defs[str(mount["def"]).lower()]
            if weapon.get("weapon_type") == "Cannon" and not abs(float(wd.get("mygravity", 0))):
                weapon["projectile_gravity"] = gravity
                changed.append({"unit": name, "source_mount": index, "gravity": gravity})
    report = {"format": "ach.map_catalog_projection", "version": 1,
              "gravity": gravity, "extractor_radius": radius, "changed_weapons": changed,
              "source_archive_sha256": provenance.get("archive_sha256"),
              "catalog_sha256": sha((json.dumps(result, indent=2, sort_keys=True) + "\n").encode()),
              "note": "Map default gravity and radius only; explicit source mygravity preserved; source catalog mechanics/omissions otherwise retained"}
    return result, report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--x", type=int, required=True)
    parser.add_argument("--z", type=int, required=True)
    parser.add_argument("--width", type=int, default=2048)
    parser.add_argument("--depth", type=int, default=2048)
    parser.add_argument("--catalog", type=Path, help="Project this source catalog to the map gravity/radius")
    parser.add_argument("--reviewed-overrides", type=Path, help="Reviewed JSON with scriptpath->SHA256 hashes, declared_map_options and review_notes")
    args = parser.parse_args()
    review = json.loads(args.reviewed_overrides.read_bytes()) if args.reviewed_overrides else {}
    source = read_archive(args.archive, reviewed_overrides=review.get("script_hashes"),
                          declared_map_options=review.get("declared_map_options"))
    if review:
        source["provenance"]["override_review"] = review
    crop = crop_map(source, x=args.x, z=args.z, width=args.width, depth=args.depth,
                    movement_rules=movement_rules_from_source())
    args.out.mkdir(parents=True, exist_ok=True)
    raw = json.dumps(crop, separators=(",", ":"), allow_nan=False) + "\n"
    (args.out / "map.json").write_text(raw, encoding="utf-8", newline="\n")
    report = {"map_sha256": sha(raw.encode()), "width": crop["width"], "depth": crop["depth"],
              "metal_nodes": crop["metal_nodes"], "provenance": crop["ach_provenance"]}
    (args.out / "map-report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if args.catalog:
        catalog, projection = project_catalog_for_map(json.loads(args.catalog.read_bytes()), crop)
        (args.out / "catalog.json").write_text(json.dumps(catalog, indent=2, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
        (args.out / "catalog-projection.json").write_text(json.dumps(projection, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps({"out": str(args.out), "metal_nodes": len(crop["metal_nodes"]), "provenance": crop["ach_provenance"]}, indent=2))


if __name__ == "__main__":
    main()
