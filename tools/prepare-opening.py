#!/usr/bin/env python3
"""ACH-1109 Armada five-minute-opening source catalog exporter.

Exports an executable NATIVE hello catalog (the schema MiniBAR's catalog loader
reads, not the inspection DB), a provenance record, and an optional open-land
flat map from current local Beyond-All-Reason Lua source. It writes no scenario,
no opening-runner config, no brain and no training input, and it runs no
simulator. New exports default to examples/bar-opening/terrain-inputs;
the original inputs directory is frozen Stage A-C qualification evidence.

    python tools/prepare-opening.py [--out DIR] [--check] [--require-all]
        [--units armcom armmex ...] [--bar-root PATH] [--scripts PATH]

Unit conversion deliberately reuses the already-qualified MiniBAR helpers
(minibar/scripts: bar_lua, make_catalog, prepare_from_replays, unit_db). What
this file adds is what those helpers do not do: source-faithful effective build
menus (implicit and explicit Lua lists, BAR's sparse/unique-array rule), real
menu closure from the commander, refusal of missing/ambiguous source, a check
that BAR's default mod options leave the unit data untouched, explicit
exclusion of weapons with no native mechanic, source and exporter hashes, and a
declared list of every approximation and omission.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BAR_ROOT = os.environ.get("BAR_ROOT", str(ROOT.parent / "Beyond-All-Reason"))
DEFAULT_SCRIPTS = os.environ.get("MINIBAR_SCRIPTS", str(ROOT.parent / "minibar" / "scripts"))
DEFAULT_OUT = ROOT / "examples" / "bar-opening" / "terrain-inputs"
OUTPUT_FILES = ("catalog.json", "provenance.json", "flat-map.json")
SELF_LABEL = "tools/prepare-opening.py"
FORMAT_VERSION = 1

ROOT_UNIT = "armcom"
DEFAULT_UNITS = ("armcom", "armmex", "armsolar", "armlab", "armck", "armflea", "armpw", "armwar",
                 "armrock", "armart", "armllt", "armrad", "armguard")
SCAN_EXCLUDED_DIRS = ("Scavengers", "other")
# Tracked source that feeds the export; a modified file here makes the commit hash a lie.
RELEVANT_PATHS = ("units", "gamedata", "scripts", "objects3d", "modoptions.lua")

# Defaults that must leave unit data untouched, because this exporter does not run
# gamedata/alldefs_post.lua. A different default means the export needs re-review.
NEUTRAL_MODOPTIONS = {
    "multiplier_resourceincome": 1, "multiplier_energyproduction": 1, "multiplier_metalextraction": 1,
    "multiplier_energyconversion": 1, "multiplier_buildpower": 1, "multiplier_builddistance": 1,
    "multiplier_maxvelocity": 1, "multiplier_turnrate": 1, "multiplier_weaponrange": 1,
    "multiplier_weapondamage": 1, "multiplier_losrange": 1, "multiplier_radarrange": 1,
    "multiplier_shieldpower": 1,
    "evocom": False, "comrespawn": "evocom", "releasecandidates": False, "proposed_unit_reworks": False,
    "techsplit": False, "techsplit_balance": False, "experimentalextraunits": False, "air_rework": False,
    "emprework": False, "junorework": False, "skyshift": False, "factory_costs": False,
    "naval_balance_tweaks": False, "experimental_defend_firestate": False, "scavunitsforplayers": False,
    "map_waterislava": False, "experimentalshields": "unchanged",
    "unit_restrictions_nonukes": False, "unit_restrictions_notech2": False,
    "unit_restrictions_notech15": False, "unit_restrictions_notech3": False,
    "unit_restrictions_noextractors": False, "unit_restrictions_noair": False,
}
RECORDED_MODOPTIONS = ("wreck_metal_ratio", "heap_metal_ratio")
START_OPTIONS = ("startmetal", "startenergy", "startmetalstorage", "startenergystorage")

UNSUPPORTED_GADGET_KEYS = ("carried_unit", "cluster_def", "area_onhit_damage", "spark_forkdamage")
# Source fields the native catalog does not carry. "excluded"/"omitted" change behaviour
# versus BAR; "exported-unqualified" are exported as data but nothing here proves the mechanic.
UNMODELED_FIELDS = {
    "explodeas": ("omitted", "death explosion weapon is not exported (native death_explosion_* stay 0): "
                  "a destroyed unit does not damage its neighbours"),
    "selfdestructas": ("omitted", "self-destruct explosion weapon is not exported"),
    "selfdestructcountdown": ("omitted", "self-destruct countdown is not exported"),
    "autoheal": ("omitted", "passive healing is not exported; the unit never regenerates"),
    "damagemodifier": ("omitted", "per-unit damage multiplier is not exported; damage taken is not scaled"),
    "capturable": ("omitted", "capture immunity is not exported"),
    "cancapture": ("omitted", "capturing is not exported"),
    "capturespeed": ("omitted", "capturing is not exported"),
    "terraformspeed": ("omitted", "terraforming is not exported"),
    "canmanualfire": ("omitted", "manual (command) fire is not exported; see excluded weapons"),
    "reclaimable": ("omitted", "unit-level reclaim immunity is not exported"),
    "cancloak": ("exported-unqualified", "cloak fields are exported; cloaking is never commanded by the "
                 "opening baseline and the mechanic is not qualified by this export"),
}
GLOBAL_APPROXIMATIONS = (
    ("*.weapons", "projectile gravity 130 for unset gravity-affected weapons, missile speed averaged over "
     "range, and unresolved unit scripts aiming instantly (make_catalog.py assumptions)"),
    ("*.level_ground", "exported false: BAR levelground requests terrain levelling, which MiniBAR does not "
     "simulate and would read as an exactly-flat constraint"),
    ("*.human_name", "unit files carry no display names; the codename is used"),
    ("*.target_categories", "alldefs_post categories are specialised to the supported non-air land subset "
     "(prepare_from_replays.categories_for), not produced by running alldefs_post.lua"),
    ("catalog.starting_resources", "declares the unmodified 1000 metal / 1000 energy start. BAR resets total "
     "starting storage to 1000 after commander creation; MiniBAR adds commander storage (500/500) to base "
     "storage, so the runner must configure and qualify explicit totals"),
)

FLAT_MAP_SIZE = 4096.0
FLAT_MAP_CELL = 64.0
FLAT_MAP_HEIGHT = 10.0
# Node values are native units: extraction = extracts_metal (0.001) * yield, so 2000 is 2 metal/s.
FLAT_MAP_NODE_YIELD = 2000.0
FLAT_MAP_NODES_A = [(768.0, 768.0), (768.0, 1920.0), (1920.0, 768.0)]


def mirror(nodes, size=FLAT_MAP_SIZE):
    """Point reflection through the map centre, preserving list order."""
    return [(size - x, size - z) for x, z in nodes]


# --------------------------------------------------------------------------- helpers


def dump(value):
    return json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n"


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def content_hash(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()).hexdigest()


_HELPERS = {}


def load_helpers(scripts=None):
    """Import the MiniBAR conversion helpers once; refuse when they are absent."""
    scripts = Path(scripts or DEFAULT_SCRIPTS).resolve()
    key = str(scripts)
    if key not in _HELPERS:
        for name in ("bar_lua.py", "make_catalog.py", "prepare_from_replays.py", "unit_db.py"):
            if not (scripts / name).is_file():
                raise ValueError(f"MiniBAR helper {name} not found in {scripts}")
        if key not in sys.path:
            sys.path.insert(0, key)
        import bar_lua, make_catalog, prepare_from_replays, unit_db  # noqa: E402
        for module in (bar_lua, make_catalog, prepare_from_replays, unit_db):
            if Path(module.__file__).resolve().parent != scripts:
                raise ValueError(f"{module.__name__} was already imported from {Path(module.__file__).parent}")
        _HELPERS[key] = {"dir": scripts, "bar_lua": bar_lua, "make_catalog": make_catalog,
                         "prepare_from_replays": prepare_from_replays, "unit_db": unit_db}
    return _HELPERS[key]


# --------------------------------------------------------------------------- source


def locate_sources(bar_root, names, scripts=None):
    """{name: unit file}; refuses missing, ambiguous or mislabeled definitions."""
    bar_lua = load_helpers(scripts)["bar_lua"]
    units = Path(bar_root) / "units"
    if not units.is_dir():
        raise ValueError(f"no BAR units directory at {units}")
    wanted = {n.lower() for n in names}
    found = {}
    for path in sorted(units.rglob("*.lua")):
        if path.stem.lower() not in wanted:
            continue
        if any(part in SCAN_EXCLUDED_DIRS for part in path.relative_to(units).parts):
            continue
        found.setdefault(path.stem.lower(), []).append(path)
    result = {}
    for name in names:
        paths = found.get(name.lower(), [])
        if not paths:
            raise ValueError(f"unit {name} has no source file under {units}")
        if len(paths) > 1:
            raise ValueError(f"unit {name} is ambiguous: " + ", ".join(str(p) for p in paths))
        if name.lower() not in bar_lua.parse_unit_file(paths[0]):
            raise ValueError(f"{paths[0]} does not define {name}")
        result[name] = paths[0]
    return result


def unit_name_index(bar_root):
    """Every unit-file stem in BAR, for the alldefs_post rule that drops unknown build options."""
    return {p.stem.lower() for p in (Path(bar_root) / "units").rglob("*.lua")}


def read_menu(path, unit, scripts=None):
    """Effective Lua build menu of one unit file, as BAR sees it.

    Lua constructors store positional items after keyed ones, so an implicit
    entry beats an explicit [n] key with the same index. alldefs_post then runs
    table.getUniqueArray: integer keys >= 1 only, sorted, duplicates keep the
    lowest index, gaps vanish. A dict-based reader gets the first rule wrong.
    """
    bar_lua = load_helpers(scripts)["bar_lua"]
    text = Path(path).read_text(encoding="utf-8")
    if "GetModOptions" in text:
        raise ValueError(f"{path}: mod-option dependent unit files are not supported")
    tokens = bar_lua._tokens(text)
    starts, depth = [], 0
    for i, (kind, value) in enumerate(tokens):
        if (kind, value) == ("punct", "{"):
            depth += 1
        elif (kind, value) == ("punct", "}"):
            depth -= 1
        elif (kind == "name" and value.lower() == "buildoptions" and depth == 2
              and tokens[i + 1:i + 3] == [("punct", "="), ("punct", "{")]):
            starts.append(i + 3)
    if len(starts) > 1:
        raise ValueError(f"{path}: {unit} defines buildoptions more than once")
    result = {"effective": [], "collisions": [], "duplicates": [], "entries": 0}
    if not starts:
        return result
    parser = bar_lua._Parser(tokens)
    parser.i = starts[0]
    positional, explicit, collisions = [], {}, []
    while True:
        kind, value = parser.peek()
        if (kind, value) == ("punct", "}"):
            break
        if (kind, value) in (("punct", ","), ("punct", ";")):
            parser.take()
        elif (kind, value) == ("punct", "["):
            parser.take()
            key = parser.value()
            parser.take()
            parser.take()
            option = parser.value()
            if isinstance(key, bool) or not isinstance(key, float) or key != int(key) or key < 1:
                raise ValueError(f"{path}: unsupported buildoptions key {key!r}")
            if not isinstance(option, str):
                raise ValueError(f"{path}: buildoptions[{int(key)}] is not a unit name")
            if int(key) in explicit:
                collisions.append({"index": int(key), "kept": option, "dropped": explicit[int(key)]})
            explicit[int(key)] = option
        elif kind == "name" and tokens[parser.i + 1] == ("punct", "="):
            raise ValueError(f"{path}: named buildoptions entry {value!r} is not a menu index")
        else:
            option = parser.value()
            if not isinstance(option, str):
                raise ValueError(f"{path}: buildoptions entry {option!r} is not a unit name")
            positional.append(option)
    entries = dict(explicit)
    for index, option in enumerate(positional, start=1):
        if index in entries:
            collisions.append({"index": index, "kept": option, "dropped": entries[index]})
        entries[index] = option
    seen = set()
    for index in sorted(entries):
        option = entries[index]
        if option in seen:
            result["duplicates"].append(option)
        else:
            seen.add(option)
            result["effective"].append(option)
    result["collisions"] = collisions
    result["entries"] = len(entries)
    return result


def menu_closure(menus, root, requested):
    """Requested units reachable from root through build menus, in discovery order."""
    requested = list(requested)
    if root not in requested:
        raise ValueError(f"root unit {root} must be in the requested set")
    allowed = set(requested)
    reach, queue = [root], [root]
    while queue:
        for option in menus.get(queue.pop(0), []):
            if option in allowed and option not in reach:
                reach.append(option)
                queue.append(option)
    reason = f"no producer path from {root} inside the requested set"
    return reach, {unit: reason for unit in requested if unit not in reach}


def filter_menu(menu, included, unreachable):
    kept, omitted = [], []
    for option in menu:
        if option in included:
            kept.append(option)
        else:
            omitted.append({"unit": option, "reason": unreachable.get(option, "not in the requested set")})
    return kept, omitted


def lua_literal(text):
    text = text.strip()
    if text in ("true", "false"):
        return text == "true"
    if text == "nil":
        return None
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "\"'":
        return text[1:-1]
    try:
        number = float(text)
    except ValueError:
        raise ValueError(f"unparsed mod-option literal {text!r}") from None
    return int(number) if number == int(number) and "." not in text else number


def check_modoptions(values):
    checked = {}
    for key, want in NEUTRAL_MODOPTIONS.items():
        if key not in values:
            raise ValueError(f"mod option {key} has no default in modoptions.lua; review the export")
        got = values[key]
        if isinstance(want, bool) != isinstance(got, bool) or got != want:
            raise ValueError(f"mod option {key} defaults to {got!r}, not the neutral {want!r}; "
                             "gamedata post-processing would change unit data this exporter does not apply")
        checked[key] = got
    return checked


def git(bar_root, *args):
    out = subprocess.run(["git", "-c", f"safe.directory={Path(bar_root).as_posix()}", "-C", str(bar_root), *args],
                         capture_output=True, text=True)
    if out.returncode:
        raise ValueError(f"git {' '.join(args)} failed in {bar_root}: {out.stderr.strip()}")
    return out.stdout


# --------------------------------------------------------------------------- units


def validate_unit(name, entry):
    def walk(value, path):
        if isinstance(value, bool):
            return
        if isinstance(value, float) and not math.isfinite(value):
            raise ValueError(f"{name}: non-finite {path}")
        if isinstance(value, dict):
            for key, child in value.items():
                walk(child, f"{path}.{key}")
        elif isinstance(value, list):
            for index, child in enumerate(value):
                walk(child, f"{path}[{index}]")
    walk(entry, name)
    for key, positive in (("metal_cost", False), ("energy_cost", False), ("build_time", True), ("health", True)):
        value = entry.get(key)
        if value is None or not math.isfinite(value) or value < 0 or (positive and value <= 0):
            raise ValueError(f"{name}: invalid {key} {value!r}")
    if entry.get("simulation", {}).get("max_speed", 0) < 0:
        raise ValueError(f"{name}: negative max_speed")


# Weapons whose unit script refuses to aim on a land-only map. Curated by reading the script,
# and re-verified against its text on every export so a source change cannot pass silently.
SCRIPT_GATED_WEAPONS = {
    ("armcom", "armcomsealaser"): (
        r'weapons\[weapon\]\s*==\s*"uwlaser"\s*then\s*if\s+isAimingDgun\s*==\s*true\s*then\s*'
        r'return\s+false\s*elseif\s+not\s+BelowWater\([^)]*\)\s*then\s*return\s+false',
        "the unit script's AimWeapon returns false unless the aiming arm is below water level, so this "
        "underwater-combat laser never fires on a land-only map"),
}


def smart_select_roles(raw, definitions):
    """{mount key: role} when BAR's alldefs_post keeps the three-weapon smart-select group, else {}."""
    found = {}
    for key, mount in sorted((raw.get("weapons") or {}).items(), key=lambda kv: float(kv[0])):
        params = definitions[str(mount["def"]).lower()].get("customparams") or {}
        if params.get("smart_priority") and "priority" not in found.values():
            found[key] = "priority"
        elif params.get("smart_backup") and "backup" not in found.values():
            found[key] = "backup"
        elif params.get("smart_trajectory_checker") and "checker" not in found.values():
            found[key] = "checker"
    return found if len(found) == 3 else {}


def mount_findings(unit, raw, script_text, mounts_excluded, approximations):
    """Classify each weapon mount: exclude those with no native mechanic, flag approximations."""
    definitions = {str(k).lower(): v for k, v in (raw.get("weapondefs") or {}).items()}
    roles = smart_select_roles(raw, definitions)
    for key, mount in sorted((raw.get("weapons") or {}).items(), key=lambda kv: float(kv[0])):
        wd = definitions[str(mount["def"]).lower()]
        customparams = wd.get("customparams") or {}
        reasons = []
        if str(wd.get("weapontype", "")).lower() == "dgun":
            reasons.append("weapon type DGun has no native implementation; exporting it as a cannon or beam "
                           "would invent a different weapon")
        if wd.get("commandfire") or wd.get("manualfire"):
            reasons.append("command-fire weapon; no opening policy issues the order")
        if wd.get("paralyzer"):
            reasons.append("paralyzer damage is not exported as a normal weapon")
        reasons += [f"unsupported gadget field {g}" for g in UNSUPPORTED_GADGET_KEYS if g in customparams]
        gate = SCRIPT_GATED_WEAPONS.get((unit, str(mount["def"]).lower()))
        if gate:
            if not re.search(gate[0], script_text or ""):
                raise ValueError(f"{unit}: the script gate on {mount['def']} is no longer in the unit script; "
                                 "re-review this weapon before exporting")
            reasons.append(gate[1])
        role = roles.get(key)
        if role == "checker":
            reasons.append("zero-damage trajectory probe used only by BAR's smart-select gadget "
                           "(luarules/gadgets/unit_weapon_smart_select_helper.lua)")
        elif role == "backup":
            reasons.append("alternate fire mode of a smart-select pair: BAR aims exactly one of priority/backup "
                           "per target and the unit script blocks bonus shots while the other reloads, but "
                           "native has no mode switch, so exporting both would double the fire")
        record = {"unit": unit, "mount": int(float(key)), "weapon_def": str(mount["def"]).lower(),
                  "weapon_type": wd.get("weapontype"), "damage_default": (wd.get("damage") or {}).get("default")}
        if reasons:
            mounts_excluded.append({**record, "action": "excluded from the weapon export",
                                    "reason": "; ".join(reasons)})
        elif role == "priority":
            approximations.append({**record, "field": f"{unit}.weapon[{record['mount']}].smart_select",
                                   "note": "BAR switches to the backup (high-trajectory) mode when this priority "
                                   "weapon has no free line of fire; only the priority mode is exported, so "
                                   "shots that need the lob over an obstruction are unavailable"})
        elif wd.get("waterweapon"):
            approximations.append({**record, "field": f"{unit}.weapon[{record['mount']}].waterweapon",
                                   "note": "waterweapon (projectile may travel underwater) is not modeled; the "
                                   "weapon is exported as an ordinary weapon on a land-only map"})


def corpse_models(raw, bar_root):
    """objects3d files make_catalog.corpse_fields reads for the wreck chain."""
    definitions = {str(k).lower(): v for k, v in (raw.get("featuredefs") or {}).items()}
    paths, key = [], str(raw.get("corpse", "")).lower()
    while key and key in definitions and len(paths) < 8:
        feature = definitions[key]
        if feature.get("object"):
            paths.append(Path(bar_root) / "objects3d" / str(feature["object"]))
        key = str(feature.get("featuredead", "")).lower()
    return paths


def file_record(path, bar_root):
    label = Path(path).resolve().relative_to(Path(bar_root).resolve()).as_posix()
    return {"path": label, "sha256": sha256_file(path)} if Path(path).is_file() else {"path": label, "missing": True}


def native_entry(helpers, bar_root, name, raw, included, armor):
    for key in ("canfly", "transportcapacity", "canresurrect"):
        if raw.get(key):
            raise ValueError(f"{name}: unsupported mechanic {key}")
    entry = helpers["prepare_from_replays"].unit_entry(name, raw, {}, included)
    entry["armour_class"] = (raw.get("customparams") or {}).get("armordef", armor.get(name, "default"))
    return entry


# --------------------------------------------------------------------------- map


def flat_map(catalog):
    """Open-land mirrored map; one all-passable mask per mobile movement class in the catalog."""
    classes = sorted({u["movement_class"] for u in catalog["unit_catalog"].values()
                      if u.get("is_mobile") and u.get("movement_class")})
    if not classes:
        raise ValueError("catalog has no mobile movement class to build a map for")
    cells = int(FLAT_MAP_SIZE / FLAT_MAP_CELL)
    nodes = FLAT_MAP_NODES_A + mirror(FLAT_MAP_NODES_A)
    source = {
        "source_version": 1, "map_name": "ACH opening flat open land", "width": FLAT_MAP_SIZE,
        "depth": FLAT_MAP_SIZE, "water_level": 0.0,
        "heights": {"cols": cells + 1, "rows": cells + 1, "origin_x": 0.0, "origin_z": 0.0,
                    "step_x": FLAT_MAP_CELL, "step_z": FLAT_MAP_CELL,
                    "values": [FLAT_MAP_HEIGHT] * ((cells + 1) ** 2)},
        "passability": [{"movement_class": c, "cols": cells, "rows": cells, "cell_size_x": FLAT_MAP_CELL,
                         "cell_size_z": FLAT_MAP_CELL, "passable": [True] * cells ** 2} for c in classes],
        "metal_nodes": [{"x": x, "y": FLAT_MAP_HEIGHT, "z": z, "yield_value": FLAT_MAP_NODE_YIELD}
                        for x, z in nodes],
        "continuous_metal": None, "geothermal_nodes": [], "static_blockers": [],
        "wind_min": 0.0, "wind_max": 0.0, "tidal": 0.0,
    }
    source["content_hash"] = "synthetic:ach-opening-flat-v1:" + content_hash(source)
    return source


# --------------------------------------------------------------------------- build


def native_build_slope(degrees):
    """Planar approximation: native placement compares height span / diagonal."""
    if isinstance(degrees,bool) or not isinstance(degrees,(int,float)) or not math.isfinite(degrees) or not 0 <= degrees < 90:
        raise ValueError("build maxslope requires a finite angle in [0,90) degrees")
    return math.tan(math.radians(degrees))


def build(bar_root=None, scripts=None, units=DEFAULT_UNITS, require_all=False, allow_dirty=False):
    bar = Path(bar_root or DEFAULT_BAR_ROOT).resolve()
    helpers = load_helpers(scripts)
    make_catalog, unit_db, parse = helpers["make_catalog"], helpers["unit_db"], helpers["bar_lua"].parse_unit_file
    requested = list(dict.fromkeys(units))
    sources = locate_sources(bar, requested, scripts)
    make_catalog.BAR = unit_db.BAR = str(bar)

    options = {k: lua_literal(v) for k, v in unit_db.modoption_defaults(str(bar)).items()}
    neutral = check_modoptions(options)
    start = {k: options.get(k) for k in START_OPTIONS}
    if any(isinstance(v, bool) or not isinstance(v, (int, float)) or v <= 0 for v in start.values()):
        raise ValueError(f"start options are not positive numbers: {start}")
    recorded = {k: options[k] for k in RECORDED_MODOPTIONS if k in options}

    commit = git(bar, "rev-parse", "HEAD").strip()
    dirty = [line[3:].strip() for line in
             git(bar, "status", "--porcelain", "--untracked-files=no", "--", *RELEVANT_PATHS).splitlines()]
    if dirty and not allow_dirty:
        raise ValueError("tracked BAR source differs from the commit: " + ", ".join(dirty))

    known = unit_name_index(bar)
    raws = {n: parse(sources[n])[n.lower()] for n in requested}
    menus, removed = {}, {}
    reads = {n: read_menu(sources[n], n, scripts) for n in requested}
    for n in requested:
        menus[n] = [o for o in reads[n]["effective"] if o.lower() in known]
        removed[n] = [o for o in reads[n]["effective"] if o.lower() not in known]
    reach, unreachable = menu_closure(menus, ROOT_UNIT, requested)
    if unreachable and require_all:
        raise ValueError("requested units unreachable from the commander: " + ", ".join(sorted(unreachable)))
    included = set(reach)

    armor = helpers["prepare_from_replays"].armor_classes(bar)
    catalog_units, unit_provenance, excluded, approximations = {}, {}, [], []
    elevation_report={"unresolved_sources":[],"cannon_gravity_defaulted":[]}
    mounts_excluded = []
    for name in reach:
        raw = raws[name]
        entry = native_entry(helpers, bar, name, raw, included, armor)
        if entry.get("is_building") and raw.get("maxslope") is not None:
            entry["max_slope"] = native_build_slope(raw["maxslope"])
            approximations.append({"unit": name, "field": "max_slope", "source_degrees": raw["maxslope"],
                                   "value": entry["max_slope"], "note": "BAR angle converted with tan(degrees) to native height-span/footprint-diagonal ratio. Native footprint sampling is a coarse planar approximation, not BAR terrain-normal or leveling parity."})
        before = len(mounts_excluded)
        script = unit_db.find_script(str(bar), raw.get("script"), name)
        script_text = Path(script).read_text(encoding="utf-8", errors="replace") if script else ""
        mount_findings(name, raw, script_text, mounts_excluded, approximations)
        drop = {m["mount"] for m in mounts_excluded[before:]}
        entry["simulation"]["weapons"] = [w for w in entry["simulation"]["weapons"]
                                          if w.get("source_mount") not in drop]
        make_catalog.apply_elevation_range(name,entry,elevation_report)
        entry["build_options"], omitted = filter_menu(menus[name], included, unreachable)
        validate_unit(name, entry)
        if entry["extracts_metal"] > 0 and "extractrange" not in raw:
            approximations.append({"unit": name, "field": f"{name}.extract_range", "value": entry["extract_range"],
                                   "note": "the unit file sets no extractrange; BAR takes the extractor radius from "
                                   "the map, so this exporter fallback is an approximation, not BAR provenance"})
        for key, (action, why) in UNMODELED_FIELDS.items():
            if key in raw:
                excluded.append({"unit": name, "field": key, "value": raw[key], "action": action, "reason": why})
        deps = [file_record(sources[name], bar)]
        if script:
            deps.append(file_record(script, bar))
        deps += [file_record(p, bar) for p in corpse_models(raw, bar)]
        catalog_units[name] = entry
        unit_provenance[name] = {
            "source_file": deps[0]["path"], "source_sha256": deps[0]["sha256"], "dependency_files": deps,
            "source_menu_size": len(reads[name]["effective"]), "menu_entries_in_source": reads[name]["entries"],
            "menu_collisions": reads[name]["collisions"], "menu_duplicates": reads[name]["duplicates"],
            "menu_removed_unknown_units": removed[name], "omitted_options": omitted,
            "catalog_entry_sha256": content_hash(entry),
        }
    unsupported = sorted(mounts_excluded + excluded, key=lambda m: (m["unit"], m.get("mount", 0), m.get("field", "")))
    catalog = {
        "type": "hello", "protocol": 1, "catalog_version": 2,
        "game_version": f"source-derived approximations BAR {commit}; ACH-1109 opening export",
        "starting_resources": {"metal": start["startmetal"], "energy": start["startenergy"]},
        "unit_catalog": catalog_units,
    }
    validate_catalog(catalog)
    flat = flat_map(catalog)
    exporter_files = {SELF_LABEL: Path(__file__)}
    exporter_files.update({name: helpers["dir"] / name for name in
                           ("make_catalog.py", "prepare_from_replays.py", "bar_lua.py", "unit_db.py")})
    inputs = [file_record(bar / p, bar) for p in ("modoptions.lua", "gamedata/armordefs.lua",
                                                  "gamedata/alldefs_post.lua", "gamedata/unitdefs.lua")]
    provenance = {
        "format": "ach.opening_inputs_provenance", "version": FORMAT_VERSION, "task": "ACH-1109",
        "bar": {"commit": commit, "relevant_paths": list(RELEVANT_PATHS), "relevant_paths_dirty": dirty},
        "requested_units": requested, "root_unit": ROOT_UNIT, "included_units": reach,
        "unreachable_units": unreachable,
        "modoption_defaults": {**neutral, **recorded}, "start_options": start,
        "exporters": {label: {"sha256": sha256_file(path)} for label, path in exporter_files.items()},
        "input_files": inputs,
        "unit_database_consistency_input": {"path": "minibar/data/units/bar_units.json",
                                            "sha256": sha256_file(unit_db.DB_PATH)},
        "elevation_range": elevation_report,
        "units": unit_provenance,
        "approximations": approximations + [{"field":"*.weapons.range_model","note":"Opt-in Recoil height-aware envelope, with one native firing origin instead of separate engine aim/muzzle origins. Guard remains priority low mode; lob selection is unavailable."}] + [{"field": f, "note": n} for f, n in GLOBAL_APPROXIMATIONS],
        "unsupported_mechanics": unsupported,
        "catalog_sha256": digest(dump(catalog)), "flat_map_sha256": digest(dump(flat)),
        "flat_map": {"nodes": len(flat["metal_nodes"]), "node_yield_value": FLAT_MAP_NODE_YIELD,
                     "note": "extraction = extracts_metal * yield_at(site, extract_range): 0.001 * 2000 = 2 metal/s. "
                     "Nodes are more than 2*extract_range apart so no site sees two nodes. No start positions, "
                     "scenarios or opening-runner config are written; root owns that schema."},
        "not_produced": ["scenarios", "opening runner config", "brains", "training inputs",
                         "million-resource stock", "native qualification"],
    }
    return {"catalog": catalog, "provenance": provenance, "flat_map": flat}


def validate_catalog(catalog):
    units = catalog["unit_catalog"]
    if ROOT_UNIT not in units:
        raise ValueError(f"catalog lacks the commander {ROOT_UNIT}")
    for name, unit in units.items():
        missing = set(unit["build_options"]) - set(units)
        if missing:
            raise ValueError(f"{name} menu names units outside the catalog: {sorted(missing)}")
    stock = catalog["starting_resources"]
    if not all(isinstance(v, (int, float)) and 0 < v <= 10000 for v in stock.values()):
        raise ValueError(f"starting resources {stock} are not a normal single-commander start")


# --------------------------------------------------------------------------- output


def write_outputs(result, out_dir):
    out = Path(out_dir).resolve()
    allowed = (ROOT / "examples" / "bar-opening").resolve()
    try:
        out.relative_to(ROOT)
        inside = True
    except ValueError:
        inside = False
    if inside and out != allowed and allowed not in out.parents:
        raise ValueError(f"refusing to write inside the repository outside {allowed}: {out}")
    if out.is_dir():
        stray = sorted(p.name for p in out.iterdir() if p.name not in OUTPUT_FILES)
        if stray:
            raise ValueError(f"refusing to write into {out}: unrelated files {stray}")
    out.mkdir(parents=True, exist_ok=True)
    written = []
    for name, key in zip(OUTPUT_FILES, ("catalog", "provenance", "flat_map")):
        target = out / name
        handle, temp = tempfile.mkstemp(dir=out, prefix=name + ".", suffix=".tmp")
        with os.fdopen(handle, "w", encoding="utf-8", newline="\n") as stream:
            stream.write(dump(result[key]))
        os.replace(temp, target)
        written.append(target)
    return written


def check_outputs(result, out_dir):
    """Names of expected output files that are missing or differ from a fresh export."""
    out = Path(out_dir)
    return [name for name, key in zip(OUTPUT_FILES, ("catalog", "provenance", "flat_map"))
            if not (out / name).is_file()
            or (out / name).read_bytes() != dump(result[key]).encode()]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bar-root", default=DEFAULT_BAR_ROOT)
    parser.add_argument("--scripts", default=DEFAULT_SCRIPTS, help="MiniBAR scripts directory")
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--units", nargs="+", default=list(DEFAULT_UNITS))
    parser.add_argument("--require-all", action="store_true", help="refuse when a requested unit is unreachable")
    parser.add_argument("--allow-dirty", action="store_true", help="accept modified tracked BAR source")
    parser.add_argument("--check", action="store_true", help="compare a fresh export with --out; write nothing")
    args = parser.parse_args(argv)
    try:
        result = build(args.bar_root, args.scripts, args.units, args.require_all, args.allow_dirty)
        if args.check:
            stale = check_outputs(result, args.out)
            print("up to date" if not stale else "stale or missing: " + ", ".join(stale))
            return 1 if stale else 0
        write_outputs(result, args.out)
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    prov = result["provenance"]
    print(f"wrote {len(prov['included_units'])} units to {args.out}; unreachable: "
          f"{', '.join(prov['unreachable_units']) or 'none'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
