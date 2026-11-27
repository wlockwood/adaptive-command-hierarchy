"""Project observed Opening engagements into bounded MiniBAR Platoon scenarios."""

import argparse
import gzip
import hashlib
import json
import math
import shutil
from pathlib import Path

if __package__:
    from .movement_terrain import passability_from_height
else:
    from movement_terrain import passability_from_height


def visible_enemy(contact):
    return (contact["visibility"] == "line_of_sight" and contact["age_seconds"] == 0
            and contact["position_error"] == 0 and bool(contact.get("identity"))
            and 0 < (contact.get("health_fraction") or 0) <= 1)


def within_sensor_reach(unit, target, catalog):
    definition = catalog[unit["definition"]]
    sight = definition.get("sight_distance")
    if sight is None:
        return True  # Leave catalogs with implicit sensor ranges to MiniBAR.
    air_sight = definition.get("air_sight_distance")
    reach = max(sight, 1.5 * sight if air_sight is None else air_sight,
                definition.get("radar_radius") or 0, definition.get("sonar_radius") or 0)
    return math.hypot(unit["position"]["x"] - target["position"]["x"],
                      unit["position"]["z"] - target["position"]["z"]) <= reach


def project_clip(actor, team, platoon, catalog, map_size, name, seed):
    """Read one side's observed units and contacts at an exact decision tick."""
    decision = platoon["decision"]
    order = decision["mission"]
    tick = team["tick"]
    side = actor["side"]
    if (side not in (0, 1) or team["side"] != side or decision["side"] != side or decision["tick"] != tick
            or not order or order["kind"] not in ("defend", "raid")
            or tick < order["issued"] or decision["closures"]):
        return None
    horizon = min(1800, order["deadline"] - tick, order["expires"] - tick)
    if horizon < 900:
        return None

    owned = {str(u["id"]): u for u in actor["units"]
             if u["side"] == side and u["active"] and 0 < u["health"] <= u["max_health"]}
    enemies = {str(c["id"]): c for c in actor["contacts"]
               if visible_enemy(c) and c["identity"] in catalog}
    assigned = {str(a["unit"]) for a in team["assignments"]
                if a["state"] == "assigned" and str(a["platoon"]) == str(platoon["platoon"])}
    members = [u for u in owned.values() if str(u["id"]) in assigned and u["role"] == "combat"]
    hostile_mobile = [c for c in enemies.values()
                      if (d := catalog[c["identity"]])["is_mobile"] and not d.get("is_builder")
                      and d["simulation"]["weapons"]]
    if not members or not hostile_mobile:
        return None

    defending = order["kind"] == "defend"
    target = str(order.get("target"))
    target_observation = (owned if defending else enemies).get(target)
    if not target_observation:
        return None
    target_definition = target_observation["definition" if defending else "identity"]
    facts = catalog[target_definition]
    mobile_target = facts["is_mobile"] or facts["simulation"]["max_speed"] > 0
    if defending and (mobile_target or target_observation["role"] == "combat"):
        return None
    # A source contact may have been seen by a unit outside the cropped
    # platoon. Check the retained roster before offering a named Raid target.
    if not defending and not any(within_sensor_reach(unit, target_observation, catalog) for unit in members):
        return None

    def spawn(source, side, definition, health):
        return {"name": f"source-{source['id']}", "side": side, "definition": definition,
                "position": source["position"], "health_fraction": health}

    def own_spawn(unit):
        return spawn(unit, 0, unit["definition"], unit["health"] / unit["max_health"])

    def enemy_spawn(contact):
        return spawn(contact, 1, contact["identity"], contact["health_fraction"])

    spawns = [own_spawn(unit) for unit in members]
    if defending:
        spawns.append(own_spawn(target_observation))
    spawns.extend(enemy_spawn(contact) for contact in hostile_mobile)
    if not defending and not any(str(contact["id"]) == target for contact in hostile_mobile):
        spawns.append(enemy_spawn(target_observation))

    center = {axis: extent / 2 for axis, extent in map_size.items()}
    region = {"center": center, "radius": math.hypot(map_size["x"], map_size["z"]) / 2 + 1}
    enemy_rally = {axis: sum(c["position"][axis] for c in hostile_mobile) / len(hostile_mobile)
                   for axis in ("x", "z")}
    bots = []
    opponent_mission = "raid" if defending else "hold" if mobile_target else "defend"
    for mission, rally in ((order["kind"], order["rally"]), (opponent_mission, enemy_rally)):
        bots.append({"mission": mission, "deadline": horizon, "expires": horizon + 1,
                     "region": region, "rally": rally, "cadences": {"execution": 15},
                     "initial_squad_size": 4, "platoon_policy": "coordinated",
                     "combat_execution": "coordinated", "terrain_navigation": "shortest",
                     "surround_transit": "separated", "station_recovery": "supported",
                     "destruction_evidence": "witnessed", "request_reinforcement": False})
        if mission == "raid":
            bots[-1]["raid_plan_mask"] = "assault_only"
    energy = actor.get("resources", {}).get("energy", 0)
    return {
        "schema_version": 1, "name": name, "seed": seed, "max_ticks": horizon,
        "map_size": map_size, "spawns": spawns, "bots": bots,
        # The learner's observation establishes its target. The opposing
        # attacker receives a search mission because its visibility is unknown.
        "mission_targets": [f"source-{target}", f"source-{target}" if opponent_mission == "defend" else None],
        "starting_resources": {"metal": 0, "energy": energy},
        "base_storage": {"metal": 1000, "energy": max(energy, 1000)},
        "sensors": [{"sight": 0, "radar": 0, "error": 0}] * 2,
    }


def open_input(path):
    return gzip.open(path, "rb") if path.suffix == ".gz" else path.open("rb")


def read(path):
    with open_input(path) as source:
        return json.load(source)


def digest(path):
    result = hashlib.sha256()
    with open_input(path) as source:
        for chunk in iter(lambda: source.read(1 << 20), b""):
            result.update(chunk)
    return result.hexdigest()


def write(path, value):
    with path.open("x", encoding="utf8") as output:
        json.dump(value, output, indent=2, allow_nan=False)
        output.write("\n")


def collect_clips(replay, catalog, match, seed, limit, source_sides=(0,)):
    frames = {f["tick"]: f for f in replay["frames"]}
    picks = {"defend": [], "raid": []}
    for record in replay["decisions"]:
        tick = record["tick"]
        side = record["side"]
        team = record.get("team")
        if side not in source_sides or not team or tick not in frames or team["tick"] != tick:
            continue
        actor = frames[tick]["actors"][side]
        for platoon in team["platoons"]:
            order = platoon["decision"]["mission"]
            if not order or order["kind"] not in picks:
                continue
            kind = order["kind"]
            name = match if side == 0 else f"{match}-side{side}"
            clip_name = f"{name}-{tick}-{platoon['platoon']}"
            scenario = project_clip(actor, team, platoon, catalog, replay["map_size"],
                                    clip_name, seed)
            if scenario:
                target_name = scenario["mission_targets"][0]
                target = next(unit["position"] for unit in scenario["spawns"] if unit["name"] == target_name)
                threats = [unit for unit in scenario["spawns"]
                           if unit["side"] == 1 and unit["name"] != target_name]
                if not threats:
                    threats = [unit for unit in scenario["spawns"] if unit["side"] == 0]
                separation = min(math.hypot(unit["position"]["x"] - target["x"],
                                            unit["position"]["z"] - target["z"]) for unit in threats)
                picks[kind].append((separation, tick, scenario, order, side))
    selected = {}
    for kind, options in picks.items():
        selected[kind] = []
        for _, tick, scenario, order, side in sorted(options, key=lambda row: (row[0], row[1], row[2]["name"])):
            mission = str(order["id"]), order["revision"]
            if any(chosen_side == side and (str(chosen["id"]), chosen["revision"]) == mission
                   and abs(tick - earlier) < 450 for _, earlier, chosen, chosen_side in selected[kind]):
                continue
            selected[kind].append((scenario, tick, order, side))
            if len(selected[kind]) == limit:
                break
    clips = []
    while len(clips) < limit and any(selected.values()):
        for options in selected.values():
            if options and len(clips) < limit:
                clips.append(options.pop(0))
    return clips


def harvest(captures, destination, limit, source_sides=(0,)):
    receipt_path = captures / "receipt.json"
    receipt = read(receipt_path)
    sources = []
    matches = set()
    for match, row in receipt["cases"].items():
        split = row["split"]
        if (split not in ("train", "development", "assessment") or not match
                or Path(match).name != match or match in (".", "..")):
            raise ValueError("invalid source match or split")
        native = captures / match / "native"
        replay_path = native / "replay.json"
        if not replay_path.is_file():
            replay_path = replay_path.with_suffix(".json.gz")
        pinned = ((replay_path.name, row["replay_sha256"]), ("scenario.json", row["sha256"]),
                  ("inputs/catalog.json", row["pins"]["catalog_path"]),
                  ("inputs/map.json", row["pins"]["map_path"]))
        if any(digest(native / name) != sha for name, sha in pinned):
            raise ValueError(f"frozen inputs changed for {match}")
        config = read(native / "scenario.json")
        group = (row["pins"]["map_path"], config["seed"])
        if group in matches:
            raise ValueError("a source map and seed appear more than once")
        matches.add(group)
        sources.append((match, split, native, replay_path, config, row))

    destination.mkdir()
    cases = []
    source_counts = {}
    for match, split, native, replay_path, config, source in sources:
        replay = read(replay_path)
        if (replay["capture_mode"] != "live_native_pass" or replay["ticks_per_second"] != 30
                or replay["map_size"] != config["map_size"]
                or (replay["name"], str(replay["seed"]), replay["final_tick"]) !=
                (config["name"], str(config["seed"]), config["max_ticks"])):
            raise ValueError(f"replay identity differs for {match}")
        catalog = read(native / "inputs/catalog.json")["unit_catalog"]
        clips = collect_clips(replay, catalog, match, config["seed"], limit, source_sides)
        source_counts[match] = {"split": split, "clips": len(clips)}
        if not clips:
            continue
        folder = destination / split / match
        folder.mkdir(parents=True)
        shutil.copyfile(native / "inputs/catalog.json", folder / "catalog.json")
        terrain = read(native / "inputs/map.json")
        if any(layer["movement_class"].upper() == "BOT" for layer in terrain["passability"]):
            shutil.copyfile(native / "inputs/map.json", folder / "map.json")
        else:
            # The tactical runner needs a startup class even though the
            # opening already carries real per-unit movement layers.
            terrain["passability"].extend(passability_from_height(terrain["heights"], ["BOT"]))
            terrain.pop("content_hash", None)
            terrain["content_hash"] = "synthetic:ach-openings-tactical:" + hashlib.sha256(
                json.dumps(terrain, sort_keys=True, separators=(",", ":")).encode()
            ).hexdigest()
            write(folder / "map.json", terrain)
        map_sha = digest(folder / "map.json")
        for scenario, tick, order, side in clips:
            scenario.update(map_path="map.json", catalog_path="catalog.json")
            path = folder / (scenario["name"] + ".json")
            write(path, scenario)
            cases.append({"path": path.relative_to(destination).as_posix(), "sha256": digest(path),
                          "source_match": match, "source_replay_sha256": source["replay_sha256"],
                          "source_map_sha256": source["pins"]["map_path"],
                          "tactical_map_sha256": map_sha,
                          "source_catalog_sha256": source["pins"]["catalog_path"],
                          "split": split, "source_tick": tick, "source_mission": order, "source_side": side,
                          "seed": scenario["seed"]})
    write(destination / "manifest.json", {
        "schema": "ach-openings-tactical-projection-v1", "source_receipt_sha256": digest(receipt_path),
        "exporter_sha256": digest(Path(__file__)),
        "cases": cases, "source_counts": source_counts, "source_sides": source_sides,
        "selection": "Nearest precise mobile enemy to the mission target, with a 450-tick spacing "
                     "within each mission revision. Alternate Defend and Raid when both are available.",
        "limits": "One actor per clip, remapped to tactical side 0. Reinitialized controllers, headings, commands, "
                  "cooldowns and income. Nearby contacts from current precise line of sight. "
                  "Named Raid targets must be within the retained platoon's potential sensor reach. "
                  "MiniBAR validates actual initial disclosure. These scenarios approximate local states and do not replay the source match.",
    })
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--captures", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--limit-per-match", type=int, choices=range(1, 13), default=6)
    parser.add_argument("--both-source-sides", action="store_true")
    args = parser.parse_args()
    cases = harvest(args.captures, args.out, args.limit_per_match, (0, 1) if args.both_source_sides else (0,))
    print(f"Projected {len(cases)} tactical scenarios into {args.out}")


if __name__ == "__main__":
    main()
