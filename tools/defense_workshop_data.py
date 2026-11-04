"""Prepare isolated, source-backed defense workshop catalogs and terrain inputs.

Existing campaigns, BAR files and sibling databases are read-only inputs. The
workshop's stationary artillery are explicit aliases, never attacker mutations.
"""
from __future__ import annotations

import copy
import hashlib
import json
import math
from pathlib import Path
import shutil

from defense_template_sources import export_catalog, opening_helpers
from defense_template_archive import project_catalog_for_map

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUTPUT = ROOT / "runs" / "defense-workshop-inputs-v1"
DEFAULT_PLAN = ROOT / "runs" / "defense-budget-execution-plan-v4" / "plan.json"
DEFAULT_BAR = Path("D:/code/BAR/Beyond-All-Reason")

# (native definition ID, faction, public role). Aliases are added after map
# projection because the source projection correctly requires real BAR IDs.
PALETTE = (
    ("armllt", "armada", "llt"), ("armbeamer", "armada", "mlt"),
    ("armhlt", "armada", "hlt"), ("armguard", "armada", "mrpc"),
    ("armdrag", "armada", "teeth"), ("armfort", "armada", "wall"),
    ("stationary_armart", "armada", "artillery"),
    ("corllt", "cortex", "llt"), ("corhllt", "cortex", "mlt"),
    ("corhlt", "cortex", "hlt"), ("corpun", "cortex", "mrpc"),
    ("cordrag", "cortex", "teeth"), ("corfort", "cortex", "wall"),
    ("stationary_corwolv", "cortex", "artillery"),
)
RECIPES = {
    "armada": {"raiders": ["armpw"], "assault": ["armstump"],
                "mixed": ["armpw", "armstump", "armrock"], "artillery": ["armart"]},
    "cortex": {"raiders": ["corak"], "assault": ["corraid"],
                "mixed": ["corak", "corraid", "corstorm"], "artillery": ["corwolv"]},
}
EXTRACTORS = {"armada": "armmex", "cortex": "cormex"}
DEFAULT_BUDGET = {"resource_value": 2591.6666666666665, "build_work": 56500}
LIMITATIONS = [
    "Source-derived native approximations; this is not a full BAR/Recoil match or production balance qualification.",
    "Terrain and metal maps are byte-identical frozen 4096-elmo source crops; movement masks are source-derived approximations, not live engine captures.",
    "Stationary artillery aliases preserve source weapons, health, costs, footprint and target categories; body movement is disabled and source slope degrees become native building slope ratios.",
    "Ranges are nominal; elevation, firing arcs, projectile obstruction and source-mechanics omissions affect actual fire.",
    "Construction, QRF, bombers, repair, terraforming, map-option changes and model promotion are outside this completed-layout workshop.",
    "Metal income is raw source deposit yield multiplied by extractor rate; no hidden equal-richness assumption.",
]


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def dump_json(path, value):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n",
                          encoding="utf-8", newline="\n")


def stationary_catalog(catalog):
    """Copy a projected catalog, retaining mobile originals and audited aliases."""
    result = copy.deepcopy(catalog)
    conversions = []
    for source_id in ("armart", "corwolv"):
        if source_id not in result["unit_catalog"]:
            continue
        alias_id = "stationary_" + source_id
        if alias_id in result["unit_catalog"]:
            raise ValueError(f"stationary alias already exists: {alias_id}")
        original = result["unit_catalog"][source_id]
        if not original.get("is_mobile") or original.get("is_building"):
            raise ValueError(f"{source_id}: expected original mobile artillery")
        alias = copy.deepcopy(original)
        alias.update(is_mobile=False, is_building=True, movement_class=None,
                     max_slope=math.tan(math.radians(original["max_slope"])))
        for field in ("max_speed", "reverse_speed", "acceleration", "braking", "turn_rate"):
            alias["simulation"][field] = 0.0
        alias["simulation"]["turn_in_place"] = False
        result["unit_catalog"][alias_id] = alias
        changes = {k: {"before": original.get(k), "after": alias[k]}
                   for k in ("is_mobile", "is_building", "movement_class", "max_slope")}
        changes["simulation"] = {k: {"before": original["simulation"].get(k), "after": v}
                                  for k, v in alias["simulation"].items()
                                  if original["simulation"].get(k) != v}
        conversions.append({"definition": alias_id, "source_definition": source_id,
                            "changes": changes,
                            "note": "Workshop stationary emplacement; all non-mobility/building source fields preserved exactly, including weapons, health, costs and corpse."})
    return result, conversions


def copy_registered_map(source, destination, expected_sha256):
    """Verify frozen bytes before making an exact copy, with no map mutation."""
    source, destination = Path(source), Path(destination)
    if sha256(source) != expected_sha256:
        raise ValueError(f"frozen source map hash mismatch: {source}")
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, destination)


def export_workshop_source(output, bar_root, units, radius, radius_provenance):
    """Extend the existing smart-artillery contract to COR's same-script MRPC.

    The frozen source helper explicitly accepts only armguard by ID. corpun
    has the same script and three mode roles, so validate those conditions and
    reuse its source checks locally. The source exporter's own files and BAR
    inputs stay untouched. Both receipts are retained alongside the merge.
    """
    output, bar_root = Path(output), Path(bar_root)
    regular = tuple(u for u in units if u != "corpun")
    exported = export_catalog(output / "qualified", bar_root=bar_root, units=regular,
                              extractor_radius=radius, radius_provenance=radius_provenance,
                              qualified_physics=True)
    catalog, provenance = copy.deepcopy(exported["catalog"]), copy.deepcopy(exported["provenance"])
    if "corpun" in units:
        import defense_source_physics as physics
        cor = export_catalog(output / "corpun-source", bar_root=bar_root, units=("corpun",),
                             extractor_radius=radius, radius_provenance=radius_provenance,
                             qualified_physics=False)
        opening = opening_helpers()
        helpers = opening.load_helpers()
        paths = opening.locate_sources(bar_root, ("armguard", "corpun"))
        raw = helpers["bar_lua"].parse_unit_file(paths["corpun"])["corpun"]
        arm_raw = helpers["bar_lua"].parse_unit_file(paths["armguard"])["armguard"]
        definitions = {str(k).lower(): v for k, v in raw["weapondefs"].items()}
        roles = opening.smart_select_roles(raw, definitions)
        if raw["script"].casefold() != arm_raw["script"].casefold() or roles != {1: "priority", 2: "backup", 3: "checker"}:
            raise ValueError("corpun no longer shares armguard script and exact smart trajectory roles")
        script = helpers["unit_db"].find_script(str(bar_root), raw["script"], "corpun")
        script_text = Path(script).read_text(encoding="utf-8", errors="replace")
        entry = copy.deepcopy(cor["catalog"]["unit_catalog"]["corpun"])
        complete = opening.native_entry(helpers, bar_root, "corpun", raw, set(units),
                                        helpers["prepare_from_replays"].armor_classes(bar_root))
        entry["simulation"]["weapons"] = complete["simulation"]["weapons"]
        report = physics.qualify_unit("armguard", raw, entry, bar_root, script_text=script_text)
        # Native projectile gravity is still projected from each actual map.
        elevation = {"unresolved_sources": [], "cannon_gravity_defaulted": []}
        helpers["make_catalog"].apply_elevation_range("corpun", entry, elevation)
        if elevation["unresolved_sources"]:
            raise ValueError(f"corpun unresolved elevation source: {elevation}")
        for weapon in entry["simulation"]["weapons"]:
            weapon["exclusive_group"] = "corpun:smart_trajectory"
        opening.validate_unit("corpun", entry)
        catalog["unit_catalog"]["corpun"] = entry
        record = copy.deepcopy(cor["provenance"]["units"]["corpun"])
        record["dependency_files"].extend(opening.file_record(p, bar_root) for p in report["dependencies"])
        record["catalog_entry_sha256"] = opening.content_hash(entry)
        provenance["units"]["corpun"] = record
        provenance["approximations"].extend(cor["provenance"]["approximations"])
        provenance["approximations"].extend(json.loads(json.dumps(report["approximations"]).replace("armguard", "corpun")))
        provenance["unsupported_mechanics"].extend(r for r in cor["provenance"]["unsupported_mechanics"]
                                                   if r.get("mount") not in (2, 3))
        provenance["approximations"] = [a for a in provenance["approximations"]
            if not (a.get("unit") == "corpun" and str(a.get("field", "")).endswith(".smart_select"))]
        adapter = {"format": "ach.workshop_corpun_shared_script_adapter", "version": 1,
                   "source_definition": "corpun", "reference_contract": "armguard",
                   "shared_script": opening.file_record(script, bar_root),
                   "roles": roles, "retained_mounts": [1, 2], "excluded_probe_mount": 3,
                   "note": "Same source script and exact mode roles checked; existing qualify_unit verifies shared reload clauses. Native mutually exclusive modes share cooldown; BAR hysteresis/gadget aggro remain approximations.",
                   "adapter_sha256": sha256(__file__)}
        dump_json(output / "corpun-adapter.json", adapter)
        provenance["corpun_adapter"] = adapter
    provenance["catalog_sha256"] = hashlib.sha256((json.dumps(catalog, indent=2, sort_keys=True) + "\n").encode()).hexdigest()
    dump_json(output / "catalog.json", catalog)
    dump_json(output / "provenance.json", provenance)
    return {"catalog": catalog, "provenance": provenance}


def _public_units(catalog, bar_root):
    language_path = bar_root / "language" / "en" / "units.json"
    language = json.loads(language_path.read_bytes())["units"]
    units = []
    for definition, faction, role in PALETTE:
        entry = catalog["unit_catalog"][definition]
        source_id = definition.removeprefix("stationary_")
        metal, energy, work = (entry[k] for k in ("metal_cost", "energy_cost", "build_time"))
        units.append({"id": definition, "name": language["names"].get(source_id, source_id),
                      "description": language["descriptions"].get(source_id, ""),
                      "source_definition": source_id, "faction": faction, "role": role,
                      "cost": {"metal": metal, "energy": energy, "build_work": work,
                               "resource_value": metal + energy / 60},
                      "footprint": entry["footprint"],
                      "range": max((w["range"] for w in entry["simulation"]["weapons"]), default=0),
                      "radius": entry["simulation"]["radius"], "health": entry["health"],
                      "max_slope": entry["max_slope"], "max_water_depth": entry["max_water_depth"],
                      "min_water_depth": entry.get("min_water_depth"),
                      "is_static_artillery": definition.startswith("stationary_")})
    return units, {"path": str(language_path), "sha256": sha256(language_path)}


def prepare(output=DEFAULT_OUTPUT, *, plan_path=DEFAULT_PLAN, bar_root=DEFAULT_BAR):
    """Write a fresh isolated bundle. A completed bundle is never overwritten."""
    output, plan_path, bar_root = Path(output).resolve(), Path(plan_path).resolve(), Path(bar_root).resolve()
    if (output / "bundle.json").exists():
        raise ValueError(f"completed workshop bundle already exists: {output}; select a fresh --out")
    plan = json.loads(plan_path.read_bytes())
    source_ids = {u[0].removeprefix("stationary_") for u in PALETTE}
    source_ids.update(EXTRACTORS.values())
    source_ids.update(unit for faction in RECIPES.values() for ids in faction.values() for unit in ids)
    cases = plan["cases"]
    first_map = json.loads(Path(plan["map_paths"][cases[0]["id"]]).read_bytes())
    source = export_workshop_source(output / "source", bar_root, tuple(sorted(source_ids)),
                                   first_map["continuous_metal"]["extractor_radius"],
                                   f"Per-map radius projected from frozen map bytes registered by {plan_path}; sha256 {sha256(plan_path)}")
    maps, public_cases, projections, conversions = {}, [], {}, {}
    for case in cases:
        map_id = case["family"]
        if map_id not in maps:
            original = Path(plan["map_paths"][case["id"]])
            expected = plan["input_sha256"].get(str(original))
            if not expected:
                raise ValueError(f"map is not hash-registered in source plan: {original}")
            map_dir = output / "maps" / map_id
            destination = map_dir / "map.json"
            copy_registered_map(original, destination, expected)
            world = json.loads(destination.read_bytes())
            projected, projection = project_catalog_for_map(source["catalog"], world, bar_root=bar_root)
            derived, conversion = stationary_catalog(projected)
            dump_json(map_dir / "source-projected-catalog.json", projected)
            dump_json(map_dir / "catalog.json", derived)
            dump_json(map_dir / "catalog-projection.json", projection)
            dump_json(map_dir / "stationary-conversion.json", conversion)
            maps[map_id] = {"path": str(destination), "catalog_path": str(map_dir / "catalog.json"),
                            "projection_path": str(map_dir / "catalog-projection.json"),
                            "source_path": str(original), "source_sha256": expected,
                            "catalog_sha256": sha256(map_dir / "catalog.json"),
                            "width": world["width"], "depth": world["depth"]}
            projections[map_id], conversions[map_id] = projection, conversion
        world = json.loads(Path(maps[map_id]["path"]).read_bytes())
        rates = {f: source["catalog"]["unit_catalog"][d]["extracts_metal"] for f, d in EXTRACTORS.items()}
        if len(set(rates.values())) != 1:
            raise ValueError("faction extractor rates differ; case income must become faction-specific")
        income = [{"node_index": i, "raw_deposit_value": world["metal_nodes"][i]["yield_value"],
                   "metal_per_second": world["metal_nodes"][i]["yield_value"] * rates["armada"]}
                  for i in case["protected_nodes"]]
        map_title = "Supreme Isthmus" if map_id.startswith("supreme") else "All That Glitters"
        mission_title = "Protect extractors" if case["mission"] == "protect_extractors" else "Deny the region"
        public = {k: copy.deepcopy(case[k]) for k in
                  ("id", "mission", "anchor", "region", "attack_goal", "attackers", "protected_nodes", "extractor_radius")}
        public.update(title=f"{map_title} · {mission_title}", map_id=map_id,
                      max_ticks=3600, budget=copy.deepcopy(DEFAULT_BUDGET),
                      bounds={"min": [0, 0], "max": [world["width"], world["depth"]]},
                      metal_income=income, display_metal_per_second=[v["metal_per_second"] for v in income],
                      total_metal_per_second=sum(v["metal_per_second"] for v in income),
                      extractor_rates=rates, frontage=case.get("frontage"),
                      defender_facing=case.get("defender_facing", "west"),
                      prompt=("Protect the marked metal extractors against increasingly expensive fresh attack waves."
                              if case["mission"] == "protect_extractors" else
                              "Prevent attackers from entering the marked region against increasingly expensive fresh attack waves."))
        public_cases.append(public)
    first_catalog = json.loads(Path(next(iter(maps.values()))["catalog_path"]).read_bytes())
    public_units, language = _public_units(first_catalog, bar_root)
    files = {str(p.relative_to(output)): sha256(p) for p in sorted(output.rglob("*.json"))}
    bundle = {"schema_version": 1, "cases": public_cases, "maps": maps,
              "units": public_units, "recipes": copy.deepcopy(RECIPES), "extractors": dict(EXTRACTORS),
              "provenance": {"format": "ach.defense_workshop_inputs", "version": 1,
                 "source_plan": {"path": str(plan_path), "sha256": sha256(plan_path)},
                 "source_catalog": {"path": str(output / "source" / "catalog.json"),
                                    "sha256": sha256(output / "source" / "catalog.json")},
                 "source_provenance_path": str(output / "source" / "provenance.json"),
                 "bar": source["provenance"]["bar"], "language": language,
                 "derived_files_sha256": files, "map_projections": projections,
                 "stationary_conversions": conversions, "approximations": LIMITATIONS,
                 "exporter_approximations": source["provenance"]["approximations"],
                 "unsupported_mechanics": source["provenance"]["unsupported_mechanics"],
                 "preparation_sha256": {str(p): sha256(p) for p in
                    (Path(__file__), ROOT / "tools" / "prepare-defense-workshop.py")}}}
    dump_json(output / "bundle.json", bundle)
    return bundle
