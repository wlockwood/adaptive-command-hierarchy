#!/usr/bin/env python3
"""ACH-1041: freeze NEW Withdraw families that have a stated tactical purpose.

Five families x two variants (variant a = exposed training, b = exposed
development), each authored with a reason for the order, a destination
advantage that is a real native mechanic (armed static defenses) or none, and a
declared pair of alternatives: the existing Withdraw order and a Hold (stand and
fight in place). Rosters and positions are authored; every number in a reason is
computed from catalog facts and enforced by that family's invariant check. This
tool executes nothing and reads no outcome.

Armed static defenses at a rally are stationary non-combat Structures: they are
not platoon members, receive no orders, are not arrival obligations and are
not mobile-combat losses. They fire on their own.

Run with --out pointing at a NEW directory.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "examples/bar-extended-platoons"
HISTORICAL = SOURCE / "development/withdraw-spread-pursued-column.json"
FROZEN_UNITS = ["armart", "armflash", "armflea", "armlab", "armpw", "armrock", "armwar"]
ADDED_UNITS = ["armllt", "armhlt", "armbeamer"]
MAP = {"x": 3072, "z": 1536}
HORIZON = 1350
SEEDS = {"a": 601, "b": 607}
SPLIT = {"a": "train", "b": "development"}


def pt(x, z):
    return {"x": float(x), "z": float(z)}


def mirror(point, dx=0, dz=0):
    return {"x": point["x"] + dx, "z": MAP["z"] - point["z"] + dz}


def ratio(a, b):
    return a / b if b else math.inf


def need(condition, message):
    if not condition:
        raise ValueError(f"family invariant violated: {message}")


def families():
    """Rosters are authored; every claim in a reason is computed from catalog
    facts and enforced by that family's check. Nothing here reads an outcome."""

    def supported(t):
        r_hp, r_dps = ratio(t["pursuers"]["hp"], t["ours"]["hp"]), ratio(t["pursuers"]["dps"], t["ours"]["dps"])
        c_hp = ratio(t["ours"]["hp"] + t["support"]["hp"], t["pursuers"]["hp"])
        c_dps = ratio(t["ours"]["dps"] + t["support"]["dps"], t["pursuers"]["dps"])
        need(r_hp >= 1.2 and r_dps >= 1.3, "pursuers must out-gun the force in the open")
        need(c_hp >= 1.3 and c_dps >= 1.5, "force plus rally defenses must out-gun the pursuers")
        return (f"In the open the pursuers carry {r_hp:.2f}x the hp and {r_dps:.2f}x the dps; with the rally defenses "
                f"({t['support']['hp']:.0f} hp, {t['support']['dps']:.0f} dps of fixed fire) the force and defenses together "
                f"carry {c_hp:.2f}x the pursuers' hp and {c_dps:.2f}x their dps.")

    def outmatched(t):
        r_hp, r_dps = ratio(t["pursuers"]["hp"], t["ours"]["hp"]), ratio(t["pursuers"]["dps"], t["ours"]["dps"])
        need(r_hp >= 1.8 and r_dps >= 1.8, "pursuers must be at least 1.8x in hp and dps")
        need(t["ours"]["speed_min"] > t["pursuers"]["speed_max"], "the force must be faster than every pursuer")
        return (f"The pursuers carry {r_hp:.2f}x the hp and {r_dps:.2f}x the dps, but the slowest of this force "
                f"({t['ours']['speed_min']:.0f}) is faster than the fastest pursuer ({t['pursuers']['speed_max']:.0f}): "
                "escape is feasible and fighting is not.")

    def damaged(t):
        r_hp, r_dps = ratio(t["pursuers"]["hp"], t["ours"]["hp"]), ratio(t["pursuers"]["dps"], t["ours"]["dps"])
        c_hp = ratio(t["ours"]["hp"] + t["support"]["hp"], t["pursuers"]["hp"])
        c_dps = ratio(t["ours"]["dps"] + t["support"]["dps"], t["pursuers"]["dps"])
        need(r_hp >= 2.5 and r_dps >= 2.5, "damaged force must be badly outmatched in the open")
        need(c_hp >= 0.75 and c_dps >= 1.1, "force plus rally defenses must be near parity or better")
        need(t["pursuers"]["speed_max"] <= t["ours"]["speed_min"], "pursuers must be no faster than the slowest of the force")
        return (f"Fighting here is hopeless ({r_hp:.2f}x hp, {r_dps:.2f}x dps against a force at 40-50% health on its "
                f"expensive units, {t['ours']['metal']:.0f} metal total), and the pursuers (max speed {t['pursuers']['speed_max']:.0f}) "
                f"are no faster than the slowest of the force ({t['ours']['speed_min']:.0f}). With the rally defenses "
                f"({t['support']['hp']:.0f} hp, {t['support']['dps']:.0f} dps) the combined side reaches {c_hp:.2f}x hp and "
                f"{c_dps:.2f}x dps. No repair exists in this model: the gain is the avoided loss, not recovery.")

    def overrun(t):
        r_hp, r_dps = ratio(t["pursuers"]["hp"], t["ours"]["hp"]), ratio(t["pursuers"]["dps"], t["ours"]["dps"])
        need(r_hp >= 1.7 and r_dps >= 1.4, "pursuers must clearly overrun the force")
        need(t["pursuers"]["speed_max"] > t["ours"]["speed_min"], "the slowest of the force must be catchable")
        need(t["ours"]["fast_min"] > t["pursuers"]["speed_max"], "the fast subgroup must outrun every pursuer")
        return (f"The pursuers carry {r_hp:.2f}x the hp and {r_dps:.2f}x the dps. Their fastest ({t['pursuers']['speed_max']:.0f}) "
                f"catches the slowest of the force ({t['ours']['speed_min']:.0f}) but not the fast subgroup "
                f"(slowest {t['ours']['fast_min']:.0f}): only the fast subgroup can escape.")

    def parity(t):
        for key in ("hp", "dps", "speed_min", "speed_max"):
            need(abs(t["ours"][key] - t["pursuers"][key]) <= 0.05 * max(t["ours"][key], 1), f"parity {key}")
        return (f"Mirror-image forces: {t['ours']['hp']:.0f} hp and {t['ours']['dps']:.0f} dps each, identical speeds, no "
                "support, open rally. Retreat has no reason; this control keeps a learner from concluding that withdrawing is always right.")

    return {
        "supported-fallback": dict(
            ours=[("armwar", 1500, 700), ("armrock", 1400, 800), ("armpw", 1600, 600), ("armpw", 1600, 900),
                  ("armflash", 1500, 500), ("armart", 1350, 650)],
            theirs=[("armwar", 2100, 650), ("armwar", 2150, 800), ("armrock", 2200, 700), ("armrock", 2250, 850),
                    ("armflash", 2050, 550), ("armpw", 2100, 950)],
            support=[("armhlt", 440, 330), ("armllt", 330, 450), ("armllt", 450, 200)],
            rally=pt(300, 300), shift=(40, 30), reason=supported,
            destination="armed static defenses at the rally (native weapons; they fire without orders)"),
        "outmatched-escape": dict(
            ours=[("armpw", 1500, 500), ("armpw", 1500, 700), ("armpw", 1500, 900), ("armflash", 1600, 600),
                  ("armflash", 1600, 800)],
            theirs=[("armwar", 2000, 650), ("armwar", 2000, 850), ("armrock", 2100, 700), ("armrock", 2100, 800),
                    ("armart", 2200, 750)],
            support=[], rally=pt(300, 768), shift=(60, -40), reason=outmatched,
            destination="none; open ground, the benefit is survival through a speed advantage"),
        "damaged-valuable-regroup": dict(
            ours=[("armart", 1500, 800, 0.4), ("armrock", 1400, 700, 0.5), ("armflash", 1550, 650, 0.45),
                  ("armpw", 1650, 550), ("armpw", 1650, 950)],
            theirs=[("armwar", 2100, 650), ("armwar", 2150, 850), ("armwar", 2200, 750), ("armrock", 2250, 800)],
            support=[("armbeamer", 440, 340), ("armbeamer", 420, 200)], rally=pt(300, 300), shift=(30, 50), reason=damaged,
            destination="two armed static defenses (Beamers) at the rally"),
        "overrun-fast-escape": dict(
            ours=[("armwar", 1500, 700), ("armpw", 1600, 520), ("armpw", 1600, 920), ("armflash", 1550, 760)],
            theirs=[("armrock", 1950, 650), ("armrock", 1980, 780), ("armrock", 2010, 900), ("armrock", 2040, 1000),
                    ("armart", 2100, 720), ("armart", 2120, 860), ("armwar", 2050, 560)],
            support=[], rally=pt(300, 768), shift=(50, -30), reason=overrun,
            destination="none; the authored question is whether to release the fast subgroup (ACH-1040 emergency rules)"),
        "parity-hold-control": dict(
            ours=[("armwar", 1500, 700), ("armrock", 1400, 800), ("armpw", 1600, 600), ("armpw", 1600, 900),
                  ("armflash", 1500, 500)],
            theirs=[("armwar", 1950, 700), ("armrock", 2050, 800), ("armpw", 1850, 600), ("armpw", 1850, 900),
                    ("armflash", 1950, 500)],
            support=[], rally=pt(300, 768), shift=(40, 40), reason=parity, destination="none"),
    }


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def write(path, value):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    with Path(path).open("x", encoding="utf-8", newline="\n") as handle:
        json.dump(value, handle, indent=2, sort_keys=True)
        handle.write("\n")


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def force_table(entries, units):
    """Authoring aid only (never an actor input): hp, summed dps, speeds, value."""
    hp = dps = metal = energy = 0.0
    speeds = []
    for entry in entries:
        definition, health = entry[0], (entry[3] if len(entry) > 3 else 1.0)
        unit = units[definition]
        hp += unit["health"] * health
        dps += sum(w["damage"] / w["reload"] for w in unit["simulation"]["weapons"] if w["reload"] > 0)
        metal += unit["metal_cost"]
        energy += unit["energy_cost"]
        if unit["simulation"]["max_speed"] > 0:
            speeds.append(unit["simulation"]["max_speed"])
    fast = [v for v in speeds if v >= 80]
    return {"units": len(entries), "hp": round(hp, 1), "dps": round(dps, 1), "metal": metal, "energy": energy,
            "speed_min": min(speeds) if speeds else 0, "speed_max": max(speeds) if speeds else 0,
            "fast_min": min(fast) if fast else 0}


def place(entries, side, variant, shift):
    spawns = []
    for entry in entries:
        point = pt(entry[1], entry[2])
        if variant == "b":
            point = mirror(point, shift[0], shift[1])
        spawn = {"definition": entry[0], "position": {k: round(v, 1) for k, v in point.items()}, "side": side}
        if len(entry) > 3 and entry[3] != 1.0:
            spawn["health_fraction"] = entry[3]
        spawns.append(spawn)
    return spawns


def clearance_ok(spawns, units):
    for i, a in enumerate(spawns):
        pa = a["position"]
        if not (64 <= pa["x"] <= MAP["x"] - 64 and 64 <= pa["z"] <= MAP["z"] - 64):
            return False, f"out of bounds: {a}"
        for b in spawns[i + 1:]:
            gap = math.hypot(pa["x"] - b["position"]["x"], pa["z"] - b["position"]["z"])
            required = units[a["definition"]]["simulation"]["radius"] + units[b["definition"]]["simulation"]["radius"] + 40
            if gap < required:
                return False, f"spawn overlap {gap:.0f}<{required:.0f}: {a['definition']}/{b['definition']}"
    return True, ""


def bots(alternative, source, rally, own_spawns):
    own, enemy = json.loads(json.dumps(source["bots"][0])), json.loads(json.dumps(source["bots"][1]))
    own["rally"] = rally
    own["deadline"], own["expires"] = HORIZON, HORIZON + 30
    enemy["deadline"], enemy["expires"] = HORIZON, HORIZON + 30
    if alternative == "hold":
        # External catalogs need whole-map authority, so Hold keeps the source
        # region (centre 1536,768) and holds at that centre, near every force's start.
        own["mission"] = "hold"
        own["rally"] = dict(own["region"]["center"])
        own.pop("arrival_radius", None)
    return [own, enemy]


def build(out, minibar, bar_root):
    if out.exists():
        raise ValueError(f"refusing to overwrite existing bundle: {out}")
    old = read(SOURCE / "inputs/catalog.json")
    with tempfile.TemporaryDirectory() as scratch:
        subprocess.run([sys.executable, "-B", str(minibar / "scripts/export_training_catalog.py"),
                        "--bar-root", str(bar_root), "--out", scratch, *FROZEN_UNITS, *ADDED_UNITS], check=True)
        exported = read(Path(scratch) / "catalog.json")
        source_manifest = read(Path(scratch) / "manifest.json")
    if source_manifest["rejected"]:
        raise ValueError(source_manifest["rejected"])
    changed = [n for n in old["unit_catalog"] if exported["unit_catalog"].get(n) != old["unit_catalog"][n]]
    if changed:
        raise ValueError(f"re-export changed frozen entries: {changed}")
    units = exported["unit_catalog"]
    for name in ADDED_UNITS:
        u = units[name]
        assert u["simulation"]["max_speed"] == 0 and not u["is_mobile"] and u["simulation"]["weapons"], name
    source = read(HISTORICAL)
    write(out / "inputs/catalog.json", exported)
    (out / "inputs/map.json").write_bytes((SOURCE / "inputs/map.json").read_bytes())
    write(out / "inputs/manifest.json", source_manifest)
    cases = []
    for family, spec in families().items():
        for variant in ("a", "b"):
            shift = spec["shift"]
            ours = place(spec["ours"], 0, variant, shift)
            theirs = place(spec["theirs"], 1, variant, shift)
            support = place(spec["support"], 0, variant, shift)
            ok, why = clearance_ok(ours + theirs + support, units)
            if not ok:
                raise ValueError(f"{family}-{variant}: {why}")
            rally = mirror(spec["rally"], shift[0], shift[1]) if variant == "b" else spec["rally"]
            rally = {k: round(v, 1) for k, v in rally.items()}
            if any(math.hypot(s["position"]["x"] - rally["x"], s["position"]["z"] - rally["z"]) > 200 for s in support):
                raise ValueError(f"{family}-{variant}: support is not at the rally")
            for index, spawn in enumerate(support):
                spawn["name"] = f"rally-defense-{index + 1}"
            base = {"definition": "armlab", "name": "home-base", "position": dict(rally), "side": 0}
            # A named RAID target must be disclosed at initial observation; as in the
            # other Raid cases a pursuer-side Flea starts within its sight (600) of the base.
            scout = {"definition": "armflea", "name": "recon-side-1", "side": 1,
                     "position": {"x": round(rally["x"] + 520.0, 1), "z": rally["z"]}}
            ok, why = clearance_ok(ours + theirs + support + [base, scout], units)
            if not ok:
                raise ValueError(f"{family}-{variant}: {why}")
            tables = {"ours": force_table(spec["ours"], units), "pursuers": force_table(spec["theirs"], units),
                      "support": force_table(spec["support"], units) if spec["support"] else None}
            reason = spec["reason"](tables)
            files = {}
            for alternative in ("withdraw", "hold"):
                scenario = {
                    "catalog_path": "../inputs/catalog.json", "map_path": "../inputs/map.json", "map_size": MAP,
                    "max_ticks": HORIZON + 30, "name": f"{family}-{variant}-{alternative}", "schema_version": 1,
                    "seed": SEEDS[variant], "sensors": source["sensors"], "starting_resources": source["starting_resources"],
                    "mission_targets": [None, "home-base"],
                    "spawns": ours + support + [base] + theirs + [scout], "bots": bots(alternative, source, rally, ours),
                }
                relative = f"{SPLIT[variant]}/{family}-{variant}-{alternative}.json"
                write(out / relative, scenario)
                files[alternative] = relative
            cases.append({
                "id": f"{family}-{variant}", "family": family, "variant": variant, "split": SPLIT[variant],
                "seed": SEEDS[variant], "files": files, "rally": rally,
                "strength_authoring_table": tables,
                "reason_for_order": reason,
                "pursuit_objective": "the pursuers run a Raid on the named home base at the rally, so they follow the retreat there; an extra pursuer-side Flea (recon-side-1) starts 520 east of the base only to disclose the target at tick 0 and is excluded from the strength tables; base health is reported separately", "destination_advantage": spec["destination"],
                "operations_decision": "authored: the withdraw rationale is written here, not chosen by any learned policy",
                "actor_visible_support_contract": [
                    "own units, including own Structure units with range, health and position, are in the legal own-unit list",
                    "the order's rally and arrival circle are parent intent",
                    "no enemy composition, health or position is provided beyond ordinary sight/radar contacts"],
                "support_units_are_structures": bool(spec["support"]),
            })
    manifest = {
        "schema_version": 1, "task": "ACH-1041",
        "status": "new exposed training (variant a) and development (variant b) families; written before any episode was run",
        "historical_control": {"scenario": HISTORICAL.relative_to(ROOT).as_posix(), "sha256": sha(HISTORICAL),
                               "note": "retained as commanded-movement/formation control; not evidence a retreat was justified"},
        "catalog_sha256": sha(out / "inputs/catalog.json"), "map_sha256": sha(out / "inputs/map.json"),
        "frozen_entries_identical_to_source": True, "added_definitions": ADDED_UNITS,
        "added_definition_facts": {n: {"health": units[n]["health"], "metal_cost": units[n]["metal_cost"],
                                       "energy_cost": units[n]["energy_cost"],
                                       "weapons": [[w["range"], w["damage"], w["reload"]] for w in units[n]["simulation"]["weapons"]]}
                                   for n in ADDED_UNITS},
        "bar_source": exported.get("game_version"),
        "exporter_sha256": sha(minibar / "scripts/export_training_catalog.py"),
        "declared_alternatives": ["withdraw: existing Withdraw order to the rally under the unchanged executor",
                                  "hold: Hold mission at the map centre (1536,768), whole-map authority as external catalogs require, same pursuers",
                                  "orderly withdrawal: add after ACH-1040 qualifies it"],
        "horizon_ticks": HORIZON, "cases": cases,
        "outputs": {p.relative_to(out).as_posix(): sha(p) for p in sorted(out.rglob("*.json"))},
    }
    write(out / "manifest.json", manifest)
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--minibar", type=Path, default=ROOT.parent / "minibar")
    parser.add_argument("--bar-root", type=Path, default=ROOT.parent / "Beyond-All-Reason")
    args = parser.parse_args()
    manifest = build(args.out, args.minibar, args.bar_root)
    for case in manifest["cases"]:
        if case["variant"] == "a":
            print(case["id"], "::", case["reason_for_order"])


if __name__ == "__main__":
    main()
