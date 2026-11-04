"""Prepare a separately exposed real-map study; never launch native evaluations."""
from __future__ import annotations

import copy
import json
import math
from pathlib import Path
import shutil

from defense_templates import enumerate_templates, sha256, validate_catalog, write_json
from defense_template_sources import validate_native_map


def finite(value):
    return type(value) in (int, float) and math.isfinite(value)


def tactical_mask(source, movement_class, cell=16):
    """Match MiniBAR's centre-sampled tactical_passability_mask, without World."""
    layer = next((m for m in source["passability"] if m["movement_class"] == movement_class), None)
    if layer is None:
        raise ValueError(f"missing movement mask {movement_class}")
    cols, rows = int(source["width"] / cell), int(source["depth"] / cell)
    bits = [layer["passable"][int((z + .5) * cell / layer["cell_size_z"]) * layer["cols"] +
                              int((x + .5) * cell / layer["cell_size_x"])]
            for z in range(rows) for x in range(cols)]
    return cols, rows, bits


def body_clear(mask, position, radius, cell=16):
    """Match Terrain::is_passable_with_radius against tactical cells."""
    cols, rows, bits = mask
    x, z = position
    if x - radius < 0 or z - radius < 0 or x + radius > cols * cell or z + radius > rows * cell:
        return False
    if radius <= 0:
        return 0 <= int(x / cell) < cols and 0 <= int(z / cell) < rows and bits[int(z / cell) * cols + int(x / cell)]
    for iz in range(int((z - radius) // cell), min(rows, math.ceil((z + radius) / cell))):
        for ix in range(int((x - radius) // cell), min(cols, math.ceil((x + radius) / cell))):
            if not bits[iz * cols + ix]:
                dx = x - min(max(x, ix * cell), (ix + 1) * cell)
                dz = z - min(max(z, iz * cell), (iz + 1) * cell)
                if dx * dx + dz * dz <= radius * radius:
                    return False
    return True


def validate_archive_shape(source):
    width, depth = source.get("width"), source.get("depth")
    if not finite(width) or not finite(depth) or width <= 0 or depth <= 0 or width % 16 or depth % 16:
        raise ValueError("invalid source dimensions")
    height = source.get("heights", {})
    metal = source.get("continuous_metal", {})
    for grid, cols, rows, step, origin in ((height, width / 8 + 1, depth / 8 + 1, 8, 0),
            (metal.get("density", {}), width / 16, depth / 16, 16, 8)):
        if (grid.get("cols"), grid.get("rows"), grid.get("step_x"), grid.get("step_z"), grid.get("origin_x"), grid.get("origin_z")) != (cols, rows, step, step, origin, origin):
            raise ValueError("source must retain full8-elmo heights and16-elmo metal")
        values = grid.get("values", [])
        if len(values) != cols * rows or not all(finite(v) for v in values):
            raise ValueError("missing or nonfinite native grid samples")
    if any(v < 0 for v in metal["density"]["values"]) or metal.get("extraction_scale") != 1:
        raise ValueError("raw nonnegative continuous metal with scale1 required")
    if not finite(metal.get("extractor_radius")) or metal["extractor_radius"] <= 0:
        raise ValueError("positive source extractor radius required")
    masks = source.get("passability", [])
    if not masks or len({m.get("movement_class") for m in masks}) != len(masks):
        raise ValueError("movement masks missing or duplicated")
    for mask in masks:
        if (mask.get("cols"), mask.get("rows"), mask.get("cell_size_x"), mask.get("cell_size_z")) != (width / 8, depth / 8, 8, 8):
            raise ValueError("movement mask is incomplete/coarse")
        bits = mask.get("passable", [])
        if len(bits) != width / 8 * depth / 8 or any(type(v) is not bool for v in bits):
            raise ValueError("invalid movement mask samples")
    if not any(m.get("movement_class") == "bot2" for m in masks):
        raise ValueError("study requires bot2 movement mask")
    for node in source.get("metal_nodes", []):
        if not all(finite(node.get(key)) for key in ("x", "y", "z", "yield_value")) or node["yield_value"] < 0 or not 0 <= node["x"] <= width or not 0 <= node["z"] <= depth:
            raise ValueError("invalid source node")


def validate_cases(cases, source, catalog):
    if not isinstance(cases, list) or not cases:
        raise ValueError("cases must be a nonempty JSON list")
    width, depth = source["width"], source["depth"]
    nodes, radius = source["metal_nodes"], source["continuous_metal"]["extractor_radius"]
    seen = set()
    masks = {}
    def point(value, name):
        if not isinstance(value, list) or len(value) != 2 or not all(finite(v) for v in value) or not 0 <= value[0] <= width or not 0 <= value[1] <= depth:
            raise ValueError(f"invalid/out-of-bounds {name}")
    for case in cases:
        required = {"id", "family", "split", "map", "mission", "protected_nodes", "anchor", "frontage", "attack_goal", "attackers", "region", "extractor_radius", "seeds", "max_ticks"}
        if not isinstance(case, dict) or not required <= case.keys():
            raise ValueError("case lacks required fields")
        cid = case["id"]
        if not isinstance(cid, str) or not cid or Path(cid).name != cid or cid in seen:
            raise ValueError("case IDs must be unique plain filename stems")
        seen.add(cid)
        if case["split"] != "train":
            raise ValueError("new independent exposed map study uses train; never heldout qualification")
        if not isinstance(case["family"], str) or not case["family"]:
            raise ValueError("case family required")
        if case["mission"] not in ("protect_extractors", "deny_region"):
            raise ValueError("unsupported mission")
        if type(case.get("enhanced_attacker", False)) is not bool:
            raise ValueError("enhanced_attacker must be a boolean")
        if case["map"] != "map.json":
            raise ValueError("case map must be map.json; no silent map-path corrections")
        if case["extractor_radius"] != radius:
            raise ValueError("case radius differs from source map")
        if not finite(case["frontage"]) or case["frontage"] <= 0:
            raise ValueError("positive finite frontage required")
        for key in ("anchor", "attack_goal"):
            point(case[key], key)
        selected = case["protected_nodes"]
        if not isinstance(selected, list) or not selected or any(type(i) is not int or not 0 <= i < len(nodes) for i in selected) or len(set(selected)) != len(selected):
            raise ValueError("invalid or duplicate protected node indices")
        for offset, i in enumerate(selected):
            a = nodes[i]
            if min(a["x"], a["z"], width - a["x"], depth - a["z"]) < radius:
                raise ValueError("protected extraction disk clips map edge")
            for j in selected[:offset]:
                b = nodes[j]
                if math.hypot(a["x"] - b["x"], a["z"] - b["z"]) < 2 * radius:
                    raise ValueError("protected extractor disks overlap; ownership approximation unqualified")
        seeds = case["seeds"]
        if not isinstance(seeds, list) or not seeds or any(type(s) is not int or not 0 <= s < 2**64 for s in seeds) or len(set(seeds)) != len(seeds):
            raise ValueError("finite unique u64 seeds required")
        if type(case["max_ticks"]) is not int or not 1 <= case["max_ticks"] <= 18000:
            raise ValueError("max_ticks must be in1..18000")
        region = case["region"]
        if not isinstance(region, dict) or set(region) != {"min", "max"}:
            raise ValueError("region requires min/max")
        point(region["min"], "region min")
        point(region["max"], "region max")
        if any(region["min"][axis] >= region["max"][axis] for axis in (0, 1)):
            raise ValueError("region requires positive area")
        attackers = case["attackers"]
        if not isinstance(attackers, list) or not attackers or len(attackers) + len(selected) > 128:
            raise ValueError("nonempty bounded attackers required")
        for attacker in attackers:
            if not isinstance(attacker, dict) or not {"definition", "position"} <= attacker.keys() or set(attacker) - {"definition", "position", "facing"}:
                raise ValueError("invalid attacker fields")
            if attacker["definition"] not in catalog["unit_catalog"] or attacker.get("facing", "west") not in ("north", "south", "east", "west"):
                raise ValueError("invalid attacker definition/facing")
            point(attacker["position"], "attacker")
            definition = catalog["unit_catalog"][attacker["definition"]]
            movement_class = definition.get("movement_class")
            radius_body = definition.get("simulation", {}).get("radius")
            if not movement_class or not finite(radius_body) or radius_body <= 0:
                raise ValueError("attacker requires source movement class and body radius")
            if movement_class not in masks:
                masks[movement_class] = tactical_mask(source, movement_class)
            if not body_clear(masks[movement_class], attacker["position"], radius_body):
                raise ValueError(f"attacker spawn lacks body clearance: {attacker['position']}")
            if all(region["min"][axis] <= attacker["position"][axis] <= region["max"][axis] for axis in (0, 1)):
                raise ValueError("attackers must start outside the defended region")
    return cases


def prepare_transfer(map_path, catalog_path, cases_path, out_dir, *, allow_archive_approximation=False,
                     acquisition_path=None, template_base_rotation=0):
    map_path, catalog_path, cases_path, out_dir = map(Path, (map_path, catalog_path, cases_path, out_dir))
    if not finite(template_base_rotation) or not -180 <= template_base_rotation <= 180:
        raise ValueError('template base rotation must be finite and in [-180, 180] degrees')
    if out_dir.exists():
        raise FileExistsError("transfer output must be a fresh directory")
    source = json.loads(map_path.read_bytes())
    catalog = validate_catalog(json.loads(catalog_path.read_bytes()))
    cases = json.loads(cases_path.read_bytes())
    archive = source.get("ach_provenance", {}).get("format") == "ach.smf_archive_approximation"
    acquisition = None
    projection_path = None
    if archive:
        if not allow_archive_approximation:
            raise ValueError("archive movement approximation requires --allow-archive-approximation")
        if source.get("provenance"):
            raise ValueError("archive approximation must not impersonate native provenance")
        validate_archive_shape(source)
        projection_path = catalog_path.with_name("catalog-projection.json")
        if not projection_path.is_file():
            raise ValueError("archive catalog requires its sibling catalog-projection.json provenance report")
        projection = json.loads(projection_path.read_bytes())
        provenance = source["ach_provenance"]
        expected = {"format": "ach.map_catalog_projection", "version": 1,
                    "catalog_sha256": sha256(catalog_path),
                    "source_archive_sha256": provenance.get("archive_sha256"),
                    "gravity": provenance.get("gravity"),
                    "extractor_radius": source["continuous_metal"]["extractor_radius"]}
        if not isinstance(projection, dict) or any(projection.get(key) != value for key, value in expected.items()):
            raise ValueError("catalog projection provenance does not match source archive, gravity, radius or catalog bytes")
        if not isinstance(provenance.get("archive_sha256"), str) or not provenance["archive_sha256"] or not finite(provenance.get("gravity")) or provenance["gravity"] <= 0:
            raise ValueError("catalog projection requires source archive hash and positive map gravity")
        kind = "archive_approximation_transfer"
    else:
        default_acquisition = (map_path.with_name(map_path.name[:-len(".map_source.json")] + ".acquisition.json")
                               if map_path.name.endswith(".map_source.json") else map_path.with_name("acquisition.json"))
        acquisition_path = Path(acquisition_path) if acquisition_path else default_acquisition
        acquisition = json.loads(acquisition_path.read_bytes())
        if acquisition.get("map_source_sha256") != sha256(map_path):
            raise ValueError("native MapSource SHA256 differs from acquisition")
        validate_native_map(source, acquisition, required_classes=["bot2"])
        kind = "native_capture_transfer"
    validate_cases(cases, source, catalog)
    extraction = catalog["unit_catalog"]["armmex"]["extracts_metal"]
    for case in cases:
        derived = [source["metal_nodes"][i]["yield_value"] * extraction for i in case["protected_nodes"]]
        if "display_metal_per_second" in case and case["display_metal_per_second"] != derived:
            raise ValueError("display metal/second differs from source node yields times extracts_metal")
        case["display_metal_per_second"] = derived
    if catalog["unit_catalog"]["armmex"].get("extract_range") not in (None, source["continuous_metal"]["extractor_radius"]):
        raise ValueError("catalog extractor radius differs from transfer map")
    # Every invalid input fails above, before the output directory exists.
    out_dir.mkdir(parents=True, exist_ok=False)
    (out_dir / "maps").mkdir()
    shutil.copyfile(map_path, out_dir / "maps/map.json")
    shutil.copyfile(catalog_path, out_dir / "catalog.json")
    shutil.copyfile(cases_path, out_dir / "cases-source.json")
    if projection_path:
        shutil.copyfile(projection_path, out_dir / "catalog-projection.json")
    if acquisition:
        shutil.copyfile(acquisition_path, out_dir / "maps/acquisition.json")
    for case in cases:
        write_json(out_dir / "scenarios" / f"{case['id']}.json", case)
    templates=enumerate_templates()
    for template in templates:
        template['rotation']+=template_base_rotation
    manifest = {"schema_version": 1, "fixture_kind": kind,
                "catalog_path": str((out_dir / "catalog.json").resolve()), "catalog_sha256": sha256(out_dir / "catalog.json"),
                "map_sha256": {"map.json": sha256(out_dir / "maps/map.json")},
                "cases_source_sha256": sha256(cases_path), "cases": copy.deepcopy(cases),
                "templates": templates, "template_base_rotation": template_base_rotation,
                "template_rotation_note": "Base rotation added to every source recipe; per-case defender_facing sets initial unit direction.",
                "smoke_case_ids": [c["id"] for c in cases if c["split"] == "train"],
                "split_contract": "New independent exposed map study; train labels are local to this bundle and confer no heldout qualification.",
                "source_metadata": source.get("ach_provenance", source.get("provenance", {})),
                "native_calls": 0}
    if acquisition:
        manifest["acquisition_sha256"] = sha256(acquisition_path)
    if projection_path:
        manifest["catalog_projection_sha256"] = sha256(projection_path)
    write_json(out_dir / "manifest.json", manifest)
    return manifest
