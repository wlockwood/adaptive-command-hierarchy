"""Freeze local PPO inputs with motion options changed only on the learner side."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BASE = ROOT / "examples/bar-formation-combat/ppo-headroom.json"
DEFAULT_POLICY = ROOT / "models/platoon/geometric-headroom-candidate-2026-10-20.json"
MODES = {
    "nominal": {},
    "turn-aware": {"travel_prediction": "turn_aware", "station_ordering": "stable"},
    "approach": {"travel_prediction": "nominal", "station_ordering": "approach"},
    "combined": {"travel_prediction": "turn_aware", "station_ordering": "approach"},
}


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return (json.dumps(value, indent=2, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")


def resolve(reference, parent):
    path = Path(reference)
    return (path if path.is_absolute() else parent / path).resolve(strict=True)


def prepare(base_path, policy_path, output, mode, travel_formation=None, raid_plan_mask=None,
            surround_transit=None):
    """Read and validate all inputs before creating the exclusive output directory."""
    if raid_plan_mask not in [None, "all", "no_screen"]:
        raise ValueError("raid_plan_mask must be all or no_screen")
    if surround_transit not in [None, "off", "separated"]:
        raise ValueError("surround_transit must be off or separated")
    if output.exists():
        raise ValueError(f"refusing to overwrite existing output: {output}")
    sources = {}

    def load(path, role):
        path = path.resolve(strict=True)
        data = path.read_bytes()
        record = sources.setdefault(str(path), {
            "path": str(path), "sha256": sha256(data), "roles": [],
        })
        if record["sha256"] != sha256(data):
            raise ValueError(f"source changed while preparing inputs: {path}")
        if role not in record["roles"]:
            record["roles"].append(role)
        return data

    def load_json(path, role):
        value = json.loads(load(path, role).decode("utf-8-sig"))
        if not isinstance(value, dict):
            raise ValueError(f"expected a JSON object: {path}")
        return value

    base_path = base_path.resolve(strict=True)
    policy_path = policy_path.resolve(strict=True)
    config = load_json(base_path, "base_config")
    side = config.get("side", 0)
    if type(side) is not int or side < 0:
        raise ValueError("base config side must be a nonnegative integer")
    policy = load(policy_path, "initial_policy")
    if not isinstance(json.loads(policy.decode("utf-8-sig")), dict):
        raise ValueError("initial policy must be a JSON object")
    files = {"initial-policy.json": policy}
    seen_scenarios = set()
    scenario_records = []
    for partition in ["train", "development"]:
        references = config.get(partition)
        if not isinstance(references, list) or not references:
            raise ValueError(f"base config {partition} must be a nonempty scenario list")
        local_paths = []
        for index, reference in enumerate(references):
            if not isinstance(reference, str):
                raise ValueError(f"{partition} scenario paths must be strings")
            source = resolve(reference, base_path.parent)
            if source in seen_scenarios:
                raise ValueError(f"duplicate or overlapping scenario: {source}")
            seen_scenarios.add(source)
            scenario = load_json(source, f"scenario/{partition}/{index}")
            bots = scenario.get("bots")
            if not isinstance(bots, list) or side >= len(bots) or not isinstance(bots[side], dict):
                raise ValueError(f"scenario has no learner bot at side {side}: {source}")
            learner = bots[side]
            for key in ["travel_prediction", "station_ordering"]:
                learner.pop(key, None)
            learner.update(MODES[mode])
            if travel_formation == "assigned":
                learner.pop("travel_formation", None)
            elif travel_formation == "line":
                learner["travel_formation"] = "line"
            if raid_plan_mask == "all":
                learner.pop("raid_plan_mask", None)
            elif raid_plan_mask == "no_screen":
                learner["raid_plan_mask"] = "no_screen"
            if surround_transit == "off":
                learner.pop("surround_transit", None)
            elif surround_transit == "separated":
                learner["surround_transit"] = "separated"
            if (learner.get("combat_execution", "coordinated") == "historical"
                    and (MODES[mode] or learner.get("travel_formation", "assigned") != "assigned"
                         or learner.get("surround_transit", "off") != "off")):
                raise ValueError(f"motion experiments require coordinated/synchronized execution: {source}")
            for key in ["catalog_path", "map_path"]:
                if scenario.get(key) is not None:
                    resource = resolve(scenario[key], source.parent)
                    data = load(resource, key)
                    relative = f"inputs/{key.removesuffix('_path')}-{sha256(data)}.json"
                    if relative in files and files[relative] != data:
                        raise ValueError(f"resource hash collision: {resource}")
                    files[relative] = data
                    scenario[key] = f"../{relative}"
            relative = f"{partition}/{index:02d}-{source.name}"
            files[relative] = encode(scenario)
            local_paths.append(relative)
            scenario_records.append({"source": str(source), "output": relative,
                                     "travel_formation": learner.get("travel_formation", "assigned"),
                                     "raid_plan_mask": learner.get("raid_plan_mask", "all"),
                                     "surround_transit": learner.get("surround_transit", "off")})
        config[partition] = local_paths
    config["initial_policy"] = "initial-policy.json"
    files["ppo.json"] = encode(config)
    head = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "HEAD"],
                          check=True, capture_output=True, text=True).stdout.strip()
    receipt = {
        "schema_version": 1,
        "mode": mode,
        "side": side,
        "travel_formation_override": travel_formation,
        "raid_plan_mask_override": raid_plan_mask,
        "surround_transit_override": surround_transit,
        "chosen_flags": MODES[mode],
        "effective_flags": {"travel_prediction": "nominal", "station_ordering": "stable", **MODES[mode]},
        "source_head": head,
        "tool_sha256": sha256(Path(__file__).read_bytes()),
        "sources": [sources[key] for key in sorted(sources)],
        "scenarios": scenario_records,
        "output_sha256": {key: sha256(files[key]) for key in sorted(files)},
        "hash_scope": "SHA-256 of all output files except this receipt; source HEAD may have working-tree edits",
    }
    # Exclusive mkdir also refuses a file/symlink or an output created after preflight.
    output.mkdir(parents=True, exist_ok=False)
    for relative, data in files.items():
        destination = output / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    (output / "receipt.json").write_bytes(encode(receipt))
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=MODES, required=True)
    parser.add_argument("--travel-formation", choices=["assigned", "line"],
                        help="override only the learner advance formation; omitted preserves each scenario")
    parser.add_argument("--raid-plan-mask", choices=["all", "no_screen"],
                        help="override only the learner Raid plan mask; omitted preserves each scenario")
    parser.add_argument("--surround-transit", choices=["off", "separated"],
                        help="override only learner surround transit; omitted preserves each scenario")
    parser.add_argument("--out", type=Path, required=True, help="new, nonexisting output directory")
    parser.add_argument("--base-config", type=Path, default=DEFAULT_BASE,
                        help="PPO config; default is repository ppo-headroom.json")
    parser.add_argument("--initial-policy", type=Path, default=DEFAULT_POLICY,
                        help="initial policy; default is the repository geometric-headroom candidate")
    args = parser.parse_args()
    try:
        receipt = prepare(args.base_config, args.initial_policy, args.out, args.mode,
                          args.travel_formation, args.raid_plan_mask, args.surround_transit)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"error: {error}\n")
    print(f"Prepared {len(receipt['scenarios'])} scenarios for learner side {receipt['side']} "
          f"in {args.out.resolve()} ({args.mode}); no training started.")


if __name__ == "__main__":
    main()
