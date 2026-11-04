"""Opt-in BAR source fields for the barrier_collision_v1 simulator contract.

This exports a bounded cylinder model, not a claim of complete Recoil parity.
All paths returned as dependencies must be included in the caller's receipts.
"""
from __future__ import annotations

import math
from pathlib import Path
import struct

CAPABILITY = "barrier_collision_v1"
GADGET_DEPENDENCIES = ("luarules/gadgets/unit_objectify.lua",)
SMART_DEPENDENCIES = ("luarules/gadgets/unit_weapon_smart_select_helper.lua",
                      "scripts/Units/smart_weapon_select.h")


def _vector(value, label):
    try:
        result = [float(v) for v in str(value).split()]
    except (ValueError, TypeError):
        raise ValueError(f"invalid source {label}") from None
    if len(result) != 3 or any(not math.isfinite(v) for v in result):
        raise ValueError(f"invalid source {label}")
    return result


def _volume(raw, model_key, bar, label, dependencies, approximations):
    model = (bar / "objects3d" / str(raw.get(model_key, ""))).resolve()
    if not model.is_relative_to(bar.resolve()) or not model.is_file() or model.suffix.lower() != ".s3o":
        raise ValueError(f"{label}: qualified collision requires a source S3O model")
    header = model.read_bytes()[:52]
    if len(header) != 52 or header[:12] != b"Spring unit\0" or struct.unpack_from("<i", header, 12)[0] != 0:
        raise ValueError(f"{label}: malformed source S3O model")
    radius, model_height, mid_x, mid_y, mid_z = struct.unpack_from("<5f", header, 16)
    if any(not math.isfinite(v) for v in (radius, model_height, mid_x, mid_y, mid_z)) or min(radius, model_height) <= 0:
        raise ValueError(f"{label}: invalid source S3O bounds")
    dependencies.append(model)
    offsets = _vector(raw.get("collisionvolumeoffsets", "0 0 0"), "collisionvolumeoffsets")
    scales = _vector(raw["collisionvolumescales"], "collisionvolumescales") if raw.get("collisionvolumescales") else [radius * 2, model_height, radius * 2]
    if min(scales) <= 0:
        raise ValueError(f"{label}: nonpositive collisionvolumescales")
    shape = str(raw.get("collisionvolumetype", "ellipsoid")).lower()
    result = {"collision_mid_y": mid_y + offsets[1], "height": scales[1],
              "radius": max(scales[0], scales[2]) / 2}
    if shape in ("cyly", "cylinder"):
        result.update(collision_radius_x=scales[0] / 2, collision_radius_z=scales[2] / 2)
    else:
        approximations.append({"field": label + ".collision_volume",
            "note": f"source {shape} volume approximated by a vertical circular cylinder; source dimensions {scales}"})
    if abs(mid_x + offsets[0]) > 1e-6 or abs(mid_z + offsets[2]) > 1e-6:
        approximations.append({"field": label + ".collision_offset_xz",
            "note": f"horizontal source midpoint plus offsets {[mid_x + offsets[0], mid_z + offsets[2]]} are not represented"})
    return result


def qualify_unit(name, raw, entry, bar, *, script_text=""):
    """Update an already source-derived entry; return new dependencies and limits."""
    bar = Path(bar).resolve()
    dependencies, approximations = [], []
    simulation = entry["simulation"]
    simulation.update(_volume(raw, "objectname", bar, name, dependencies, approximations))
    objectify = bool((raw.get("customparams") or {}).get("objectify"))
    entry["neutral"] = objectify
    if objectify:
        entry.update(stealth=True, sonar_stealth=True)
        simulation.update(blocks_movement=True, blocks_fire=True)
        if not entry.get("is_building") or raw.get("weapons"):
            raise ValueError(f"{name}: objectify physics currently supports stationary weaponless barriers only")
        entry["is_wall"] = True
        if raw.get("damagemodifier") is not None or "set ARMORED" in script_text:
            raise ValueError(f"{name}: scripted wall armour requires a separate qualification")

    definitions = {str(k).lower(): v for k, v in (raw.get("featuredefs") or {}).items()}

    def feature(key, target, ancestors):
        key = str(key).lower()
        if key in ancestors or key not in definitions:
            raise ValueError(f"{name}: invalid corpse chain at {key}")
        source = definitions[key]
        target.update(_volume(source, "object", bar, name + "." + key, dependencies, approximations))
        # Recoil Feature::Initialize changes only the solid-object state bit;
        # projectile/ray state remains enabled even for nonblocking heaps.
        target.update(blocks_movement=bool(source.get("blocking", True)), blocks_fire=True)
        if source.get("featuredead"):
            heap = target.setdefault("heap_definition", {})
            feature(source["featuredead"], heap, ancestors | {key})

    if raw.get("corpse"):
        corpse = {k[len("corpse_"):]: v for k, v in entry.items() if k.startswith("corpse_")}
        feature(raw["corpse"], corpse, set())
        entry.update({"corpse_" + k: v for k, v in corpse.items()})

    weapondefs = {str(k).lower(): v for k, v in (raw.get("weapondefs") or {}).items()}
    mounts = {int(float(k)): v for k, v in (raw.get("weapons") or {}).items()}
    smart_roles = {}
    for index, mount in mounts.items():
        params = weapondefs[str(mount["def"]).lower()].get("customparams") or {}
        for key, role in (("smart_priority", "priority"), ("smart_backup", "backup"),
                          ("smart_trajectory_checker", "checker")):
            if params.get(key):
                smart_roles[index] = role
    if smart_roles:
        if name != "armguard" or smart_roles != {1: "priority", 2: "backup", 3: "checker"}:
            raise ValueError(f"{name}: unqualified smart weapon group")
        for clause in ("AimingState != AIMING_PRIORITY", "AimingState != AIMING_BACKUP",
                       "get WEAPON_RELOADSTATE(2)", "get WEAPON_RELOADSTATE(1)"):
            if clause not in script_text:
                raise ValueError(f"{name}: shared reload/mode script changed; re-audit required")
        approximations.append({"unit": name, "field": "smart_select",
            "note": "native shared cooldown and immediate low-to-high free-line fallback approximate BAR gadget aggro, hysteresis, misfire recovery and manual trajectory commands"})

    retained = []
    for weapon in simulation["weapons"]:
        index = int(weapon["source_mount"])
        wd = weapondefs[str(mounts[index]["def"]).lower()]
        params = wd.get("customparams") or {}
        if params.get("bogus") or smart_roles.get(index) == "checker":
            continue
        for target, key, default in (("avoid_neutral", "avoidneutral", False),
                                     ("collide_neutral", "collideneutral", True),
                                     ("avoid_feature", "avoidfeature", True),
                                     ("collide_feature", "collidefeature", True),
                                     ("collide_friendly", "collidefriendly", True)):
            weapon[target] = bool(wd.get(key, default))
        if str(wd.get("weapontype", "")).lower() == "beamlaser":
            if wd.get("beamburst"):
                raise ValueError(f"{name}: beamburst requires a separate qualification")
            minimum = float(wd.get("minintensity", 0))
            duration = float(wd.get("beamtime", 1))
            if not math.isfinite(minimum) or not 0 <= minimum <= 1 or not math.isfinite(duration) or duration <= 0:
                raise ValueError(f"{name}: invalid source beam duration/intensity")
            weapon["beam_min_intensity"] = minimum
            weapon["damage_duration"] = max(1, math.floor(duration * 30 + 1e-9)) / 30
            approximations.append({"unit": name, "field": f"weapon[{index}].target_border",
                "note": "beam falloff uses native collision-surface travel distance and nominal range; BAR targetborder-dependent range extension is not represented"})
        if index in smart_roles:
            weapon["exclusive_group"] = name + ":smart_trajectory"
        retained.append(weapon)
    simulation["weapons"] = sorted(retained, key=lambda w: int(w["source_mount"]))
    if objectify and raw.get("crushresistance") is not None:
        approximations.append({"unit": name, "field": "crushresistance",
            "note": f"source resistance {raw['crushresistance']}; crushing is not represented, so attack movement classes must be qualified below this threshold"})
    approximations.append({"unit": name, "field": "firing_origin",
        "note": "native firing origin defaults to collision midpoint; separate animated BAR aim and muzzle pieces are not exported"})
    return {"dependencies": list(dict.fromkeys(dependencies)), "approximations": approximations,
            "smart_select": bool(smart_roles)}
