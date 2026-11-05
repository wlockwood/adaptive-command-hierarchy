"""Offline nominal armed-rally support certificate, never a native firing claim.

Accept the pinned BAR catalog's unit_catalog definitions and explicit support
spawn records. No role/name-based weapon inference, external I/O or mutation.
"""
from __future__ import annotations

from collections import Counter
import math


def _number(value, *, positive=False):
    return (isinstance(value, (int, float)) and not isinstance(value, bool)
            and math.isfinite(value) and (value > 0 if positive else value >= 0))


def _point(value):
    if not isinstance(value, dict):
        return None
    coordinates = [value.get("x"), value.get("z")]
    if not all(isinstance(v, (float, int)) and not isinstance(v, bool)
               and math.isfinite(v) for v in coordinates):
        return None
    return {"x": float(coordinates[0]), "z": float(coordinates[1])}


def _distance(a, b):
    return math.hypot(a["x"] - b["x"], a["z"] - b["z"])


def _identity(spawn):
    value = spawn.get("id", spawn.get("name"))
    return str(value) if isinstance(value, (str, int)) and not isinstance(value, bool) and str(value) else None


def _weapon_fact(weapon):
    """Return eligible/rejected/unknown plus range; unknown is never zero."""
    if not isinstance(weapon, dict):
        return "unknown", None, "malformed_weapon"
    for flag in ("paralyzer", "interceptor"):
        if flag not in weapon:
            return "unknown", None, "missing_" + flag
        if (flag == "paralyzer" and not isinstance(weapon[flag], bool)) or (flag == "interceptor" and not _number(weapon[flag])):
            return "unknown", None, "invalid_" + flag
        if weapon[flag]:
            return "rejected", None, flag + "_not_direct_hp_damage"
    for fact in ("damage", "range", "reload", "burst", "projectiles"):
        if fact not in weapon or not _number(weapon[fact]):
            return "unknown", None, "missing_or_invalid_" + fact
        if weapon[fact] == 0:
            armour_damage = weapon.get("damage_by_armour", {})
            if fact == "damage" and isinstance(armour_damage, dict) and any(_number(v, positive=True) for v in armour_damage.values()):
                return "unknown", None, "armour_specific_damage_requires_target_facts"
            return "rejected", None, "zero_" + fact
    for flag in ("manual_fire", "stockpile"):
        if flag not in weapon:
            return "unknown", None, "missing_" + flag
        if not isinstance(weapon[flag], bool):
            return "unknown", None, "invalid_" + flag
        if weapon[flag]:
            return "unknown", None, flag + "_requires_readiness_or_order"
    # Pure air/submarine-only mounts cannot certify ordinary ground pursuit
    # coverage. Other target/armour gates still need native qualification.
    categories = weapon.get("only_target_categories", [])
    if not isinstance(categories, list) or any(not isinstance(value, str) for value in categories):
        return "unknown", None, "invalid_target_categories"
    if categories and set(categories) <= {"VTOL", "AIR", "SUB"}:
        return "rejected", None, "no_ground_target_capability"
    return "eligible", float(weapon["range"]), "positive_nominal_ground_damage"


def _coverage(disks, center, radius, has_unknown):
    if any(_distance(at, center) + radius <= reach for at, reach in disks):
        return True
    # One uncovered witness disproves full coverage. Sampling is used only to
    # disprove coverage; it never certifies a union of partial weapon disks.
    witnesses = [center] + [{"x": center["x"] + math.cos(i * math.tau / 32) * radius,
                            "z": center["z"] + math.sin(i * math.tau / 32) * radius}
                           for i in range(32)]
    if any(not any(_distance(at, p) <= reach for at, reach in disks) for p in witnesses):
        return None if has_unknown else False
    return None  # Union may cover, but no analytic containment certificate.


def validate_armed_support(catalog, support_spawns, withdrawing_ids, rally,
                           arrival_radius, *, side=0, approach=None, entry=None,
                           assembly_stations=None):
    """Return a JSON-safe certificate with covered/uncovered/unknown status.

    `catalog` is a full {unit_catalog: {...}} export or the definition mapping.
    Support records require id (or name), definition, side and position {x,z};
    optional active/health facts are checked when present. Withdrawing IDs use
    the same identity namespace. `approach` derives the near rally-boundary
    entry point; `entry` supplies a point directly, and they are exclusive.

    By default a covered result certifies nominal potential ground coverage of
    the entire assembly disk and optional entry point. Optional nonempty
    assembly_stations [{id, position:{x,z}, radius}] instead certifies each
    declared physical station disk; assembly_covered still separately reports
    the entire circle and assembly_scope identifies the requested certificate.
    It proves no actual launch,
    hit, route, visibility, mount, obstruction, reload or resource readiness.
    """
    center = _point(rally)
    if center is None or not _number(arrival_radius):
        raise ValueError("finite rally coordinates and nonnegative arrival_radius required")
    if not isinstance(side, int) or isinstance(side, bool) or side not in (0, 1):
        raise ValueError("side must be 0 or 1")
    if approach is not None and entry is not None:
        raise ValueError("provide approach or entry, not both")
    entry_point = None
    if entry is not None:
        entry_point = _point(entry)
        if entry_point is None:
            raise ValueError("entry must be a finite {x,z} point")
    if approach is not None:
        source = _point(approach)
        if source is None or _distance(source, center) == 0:
            raise ValueError("approach must be finite and distinct from rally")
        scale = arrival_radius / _distance(source, center)
        entry_point = {"x": center["x"] + (source["x"] - center["x"]) * scale,
                       "z": center["z"] + (source["z"] - center["z"]) * scale}
    station_rows = []
    if assembly_stations is not None:
        if not isinstance(assembly_stations, list) or not assembly_stations:
            raise ValueError("assembly_stations requires a nonempty explicit list")
        station_ids = set()
        for station in assembly_stations:
            if not isinstance(station, dict):
                raise ValueError("station must be {id,position,radius}")
            identifier, at, radius = _identity(station), _point(station.get("position")), station.get("radius")
            if identifier is None or identifier in station_ids or at is None or not _number(radius, positive=True):
                raise ValueError("stations require unique IDs, finite positions and known positive physical radii")
            if _distance(at, center) > arrival_radius:
                raise ValueError("station center must remain inside the unchanged arrival circle")
            station_ids.add(identifier)
            station_rows.append({"id": identifier, "position": at, "radius": radius})
    if not isinstance(catalog, dict):
        raise ValueError("catalog must be a definition mapping or full catalog")
    definitions = catalog.get("unit_catalog", catalog)
    if not isinstance(definitions, dict):
        raise ValueError("unit_catalog must be a mapping")
    if any(not isinstance(spawn, dict) for spawn in support_spawns):
        raise ValueError("support_spawns must contain records")
    withdrawing = {str(value) for value in withdrawing_ids}
    duplicates = Counter(_identity(spawn) for spawn in support_spawns)
    rows, disks, accepted_definitions = [], [], []
    has_unknown = False
    for spawn in support_spawns:
        identifier = _identity(spawn)
        row = {"id": identifier, "definition": spawn.get("definition"),
               "status": "rejected", "reasons": [], "weapon_ranges": []}
        rows.append(row)
        reasons = row["reasons"]
        if identifier is None or duplicates[identifier] > 1:
            reasons.append("missing_or_duplicate_support_identity")
            continue
        if identifier in withdrawing:
            reasons.append("withdrawing_unit_cannot_support_itself")
            continue
        if not isinstance(spawn.get("side"), int) or isinstance(spawn.get("side"), bool) or spawn["side"] not in (0, 1):
            row["status"] = "unknown"; reasons.append("missing_or_invalid_side"); has_unknown = True
            continue
        if spawn["side"] != side:
            reasons.append("not_friendly")
            continue
        if (spawn.get("active", True) is False
                or (_number(spawn.get("health")) and spawn["health"] == 0)
                or (_number(spawn.get("health_fraction")) and spawn["health_fraction"] == 0)):
            reasons.append("inactive_or_dead")
            continue
        if (("active" in spawn and not isinstance(spawn["active"], bool))
                or ("health" in spawn and not _number(spawn["health"]))
                or ("health_fraction" in spawn and (not _number(spawn["health_fraction"]) or spawn["health_fraction"] > 1))):
            row["status"] = "unknown"; reasons.append("invalid_active_or_health"); has_unknown = True
            continue
        at = _point(spawn.get("position"))
        name = spawn.get("definition")
        profile = definitions.get(name) if isinstance(name, str) else None
        simulation = profile.get("simulation") if isinstance(profile, dict) else None
        weapons = simulation.get("weapons") if isinstance(simulation, dict) else None
        if at is None or not isinstance(weapons, list):
            row["status"] = "unknown"; reasons.append("missing_position_definition_or_weapon_facts"); has_unknown = True
            continue
        unknown_weapon = False
        for weapon in weapons:
            status, reach, reason = _weapon_fact(weapon)
            reasons.append(reason)
            unknown_weapon |= status == "unknown"
            if status == "eligible":
                row["weapon_ranges"].append(reach)
                disks.append((at, reach))
        if row["weapon_ranges"]:
            row["status"] = "eligible"
            row["position"] = at
            row["assembly_margin"] = max(row["weapon_ranges"]) - _distance(at, center) - arrival_radius
            accepted_definitions.append(profile)
        elif unknown_weapon:
            row["status"] = "unknown"
        elif not weapons:
            reasons.append("explicitly_unarmed")
        has_unknown |= unknown_weapon
    assembly = _coverage(disks, center, arrival_radius, has_unknown)
    entry_covered = None
    if entry_point is not None:
        entry_covered = any(_distance(at, entry_point) <= reach for at, reach in disks)
        if not entry_covered and has_unknown:
            entry_covered = None
    for station in station_rows:
        station["covered"] = _coverage(disks, station["position"], station["radius"], has_unknown)
        station["support_ids"] = [row["id"] for row in rows if row["status"] == "eligible"
                                  and any(_distance(row["position"], station["position"]) + station["radius"] <= reach
                                          for reach in row["weapon_ranges"])]
    station_requirements = [station["covered"] for station in station_rows]
    stations_covered = (False if False in station_requirements else
                        True if all(value is True for value in station_requirements) else None) if station_rows else None
    requirements = [stations_covered if assembly_stations is not None else assembly] + ([entry_covered] if entry_point is not None else [])
    status = "uncovered" if False in requirements else "covered" if all(value is True for value in requirements) else "unknown"
    values = {}
    for resource in ("metal", "energy"):
        costs = [profile.get(resource + "_cost") for profile in accepted_definitions]
        values[resource] = sum(costs) if all(_number(cost) for cost in costs) else None
    return {"schema_version": 1, "status": status, "side": side, "rally": center,
            "arrival_radius": arrival_radius, "entry": entry_point,
            "assembly_covered": assembly, "entry_covered": entry_covered,
            "assembly_scope": "explicit_station_disks" if assembly_stations is not None else "entire_disk",
            "stations_covered": stations_covered, "station_coverage": station_rows,
            "supports": rows, "resource_value": values,
            "reasons": ["nominal_potential_coverage_only"] + (["missing_facts_or_uncertified_union"] if None in requirements else []),
            "confirmed_fire": False,
            "limitations": ["No native launch/hit or continued survival guarantee.",
                            "Native visibility, mount, reload, target, obstruction and resource gates remain unverified.",
                            "Absent active/health fields use declared scenario spawn defaults, not live observations.",
                            "Entire-disk certification requires one weapon disk containing assembly; unions are conservative unknown."]}
