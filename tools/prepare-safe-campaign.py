"""Prepare frozen bounded v2 training inputs; never launch training or read E3.

--out is a new preparation directory. Run its plan.json with run-safe-campaign.py
and a separate, new campaign output root. Source archives remain unchanged.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
ACTION_NAMES = ["direct", "screen", "pincer", "regroup"]
INPUT_NAMES = """mission_hold mission_withdraw mission_delay mission_defend mission_raid
intent_preserve intent_raid intent_sacrifice own_combat_count_16 current_contacts_16
unknown_contact_fraction own_health_fraction own_min_range_512 own_max_range_512
known_enemy_max_range_512 known_contact_fraction own_mean_speed_100 known_enemy_mean_speed_100
squads_8 centroid_to_objective_map_fraction centroid_to_rally_map_fraction protected_asset_present
protected_asset_health_fraction nearest_contact_to_asset_map_fraction remaining_deadline_fraction
current_direct current_screen current_pincer current_regroup plan_age_300_ticks mean_squad_quality
support_cohesion_fraction stage_approach stage_staging stage_commit stage_screen stage_engaged
stage_assemble stage_assembled stage_withdraw stage_expired stage_age_300_ticks plan_dwell_remaining_60_ticks
target_position_known target_current_los target_dx_map_fraction target_dz_map_fraction
target_distance_map_fraction target_health_known target_health_fraction own_sight_known_fraction
best_geometric_witness_slack_512 own_geometric_witness_fraction own_in_contact_weapon_range_fraction
arrival_eta_spread_60_seconds arrival_lag_fraction min_pair_surface_clearance_256 close_pair_surface_fraction
local_known_enemy_health_share local_known_enemy_dps_share own_short_range_fraction own_long_range_fraction
remembered_contact_fraction nearest_current_contact_map_fraction""".split()
GUARD_HASHES = {
    "train/00-raid-open-road-favorable-two-defenders.json": "1d7077e6896371b32b4de8241fc998ec7b344f51a13f1f7c1d25bc096a42e93a",
    "train/01-raid-crossfire-moderate-three-defenders.json": "8b505c90be2b8901e8f5b2b323e1b5a85a15b1d8a84a00a6a68426e2d75d6443",
    "train/02-raid-ringed-nest-zplus128.json": "98b976eeb64ca7424fcb1a9ee04f76d92f57e20e6ddfc07b9066a208f4830ad9",
    "development/00-defend-eastern-factory.json": "be358f2a5b5436e703b6ac923831f491d847aa7fd95dc4e0d64bb6ca3192ded5",
    "development/01-raid-ringed-nest.json": "2f9afea9447205ebd72370fb0d8a311790ee22c2f83cb127c5fd9dda912067a2",
    "development/02-withdraw-southwest-column.json": "380e9b155d7a2c38614d79c5546e9ec4186d08813d9c6ed4f93c5300c7816c6d",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def json_bytes(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode("utf-8")


def absolute_file(value):
    path = Path(value)
    if not path.is_absolute() or not path.is_file():
        raise ValueError(f"expected an absolute existing file: {value}")
    return path.resolve(strict=True)


def member(base, relative, partition):
    parts = PurePosixPath(relative)
    if parts.is_absolute() or ".." in parts.parts or len(parts.parts) < 2 or parts.parts[0] != partition:
        raise ValueError("source path is outside its declared exposed partition")
    path = (base / relative).resolve(strict=True)
    if not path.is_relative_to(base.resolve()) or path.relative_to(base.resolve()).parts[0] != partition:
        raise ValueError("source archive path escapes its directory")
    return path


def validate_model(data):
    model = json.loads(data)
    if not isinstance(model, dict) or set(model) != {"schema_version", "feature_schema", "input_names", "action_names", "hidden", "parameters"}:
        raise ValueError("invalid dense policy fields")
    hidden = model["hidden"]
    if type(model["schema_version"]) is not int or model["schema_version"] != 1 or model["feature_schema"] != "ach-platoon-features-v2" or model["input_names"] != INPUT_NAMES or model["action_names"] != ACTION_NAMES or type(hidden) is not int or not 0 <= hidden <= 32:
        raise ValueError("initial policy must match the frozen 64-input v2 contract")
    count = 4 * 65 if hidden == 0 else hidden * 65 + 4 * (hidden + 1)
    parameters = model["parameters"]
    if not isinstance(parameters, list) or len(parameters) != count or any(type(p) not in (int, float) or abs(p) > 3.4028234663852886e38 or not math.isfinite(p) for p in parameters):
        raise ValueError("invalid v2 parameter count or nonfinite/out-of-f32 parameter")
    return model


def prepare(trainer, initial_policy, out, *, repo_root=ROOT, hours=24,
            workers=None, population=16, max_generations=10000, chunk_generations=16,
            patience_generations=128, minimum_free_gib=10, target_sight=False,
            allow_infeasible_reference=False):
    out = Path(out).resolve()
    if out.exists():
        raise FileExistsError(out)
    workers = min(os.cpu_count() or 1, 16) if workers is None else workers
    for name, value, low, high in [("workers", workers, 1, 64), ("population", population, 2, 512), ("max_generations", max_generations, 1, 100000), ("chunk_generations", chunk_generations, 1, 100000), ("patience_generations", patience_generations, 1, 100000)]:
        if type(value) is not int or not low <= value <= high:
            raise ValueError(f"{name} outside {low}..{high}")
    if population % 2 or type(target_sight) is not bool or type(allow_infeasible_reference) is not bool:
        raise ValueError("population must be even and opt-in controls boolean")
    for name, value, minimum in [("hours", hours, 0), ("minimum_free_gib", minimum_free_gib, 0)]:
        if type(value) not in (int, float) or not math.isfinite(value) or value < minimum or (name == "hours" and value == 0):
            raise ValueError(f"invalid {name}")
    if not math.isfinite(hours * 3600) or not math.isfinite(minimum_free_gib * 2**30) or minimum_free_gib * 2**30 > 2**64-1:
        raise ValueError("campaign limits overflow")
    trainer, initial_policy = absolute_file(trainer), absolute_file(initial_policy)
    trainer_bytes, model_bytes = trainer.read_bytes(), initial_policy.read_bytes()
    model = validate_model(model_bytes)
    extended = Path(repo_root) / "examples/bar-extended-platoons"
    archive = Path(repo_root) / "examples/bar-diverse-platoon-sources"
    manifest_bytes = (extended / "split-manifest.json").read_bytes()
    index_bytes = (archive / "source-index.json").read_bytes()
    manifest, index = json.loads(manifest_bytes), json.loads(index_bytes)
    selected = []
    for partition, count, seeds in [("train", 8, [307,311]), ("development", 6, [313,317])]:
        rows = [row for row in manifest["scenarios"] if row["partition"] == partition]
        if len(rows) != count or len({row["path"] for row in rows}) != count:
            raise ValueError("extended exposed scenario counts differ from frozen contract")
        for row in rows:
            if row["seeds"] != seeds:
                raise ValueError("extended seed pair changed")
            selected.append((extended, "extended", partition, row["path"], seeds, manifest["output_sha256"][row["path"]]))
        expected_guards = [path for path in GUARD_HASHES if path.startswith(partition + "/")]
        if index[partition] != expected_guards or index["seeds" if partition == "train" else "development_seeds"] != ([7,19] if partition == "train" else [31,43]):
            raise ValueError("original guard index or exact seeds changed")
        for path in index[partition]:
            selected.append((archive, "guards", partition, path, [7,19] if partition == "train" else [31,43], GUARD_HASHES[path]))
    files = {"trainer/ach-train.exe": trainer_bytes, "models/initial-policy.json": model_bytes}
    resources, records, partitions, overrides = {}, [], {"train": [], "development": []}, {}
    for base, group, partition, relative, seeds, expected_sha in selected:
        source = member(base, relative, partition)
        original_bytes = source.read_bytes()
        if digest(original_bytes) != expected_sha:
            raise ValueError(f"frozen scenario hash mismatch: {source}")
        scenario = json.loads(original_bytes)
        changes = []
        for field in ("map_path", "catalog_path"):
            resource = Path(scenario[field])
            resource = (resource if resource.is_absolute() else source.parent / resource).resolve(strict=True)
            if not resource.is_relative_to(base.resolve()):
                raise ValueError("resource escapes source archive")
            data = resource.read_bytes(); sha = digest(data)
            if sha != manifest[field.removesuffix("_path") + "_sha256"]:
                raise ValueError(f"frozen resource hash mismatch: {resource}")
            destination = f"resources/{sha}.json"
            files[destination] = data
            resources.setdefault(sha, {"sha256":sha, "source_sha256":sha, "copy_sha256":sha, "copy":str(out / destination), "sources":[]})["sources"].append(str(resource))
            scenario[field] = str(out / destination); changes.append(field)
        if target_sight:
            scenario["bots"][0]["maintain_target_sight"] = True
            changes.append("bots[0].maintain_target_sight")
        destination = f"scenarios/{group}/{relative}"
        files[destination] = json_bytes(scenario)
        copied = str(out / destination)
        partitions[partition].append(copied)
        if group == "guards":
            overrides[copied] = seeds
        records.append({"source":str(source), "source_sha256":expected_sha, "copy":copied, "copy_sha256":digest(files[destination]), "partition":partition, "seeds":seeds, "declared_changes":changes})
    configs = []
    for seed in (127, 131):
        config = {"schema_version":1, **partitions, "seeds":[307,311], "development_seeds":[313,317], "scenario_seed_overrides":overrides, "side":0, "generations":chunk_generations, "workers":workers, "population":population, "seed":seed, "sigma":0.01, "learning_rate":0.003, "hidden":model["hidden"], "initial_policy":str(out / "models/initial-policy.json"), "reward_profile":"success_time_v1", "safe_search":{"mode":"adaptive", "bootstrap_reward_tiebreak":True, "output_bias_sigma":{"pincer":1.5}, "input_weight_sigma":{name:0.1 for name in INPUT_NAMES[43:]}}}
        if allow_infeasible_reference:
            config["allow_infeasible_reference"] = True
        destination = f"configs/seed{seed}.json"
        files[destination] = json_bytes(config)
        configs.append({"id":f"seed{seed}", "config":str(out / destination)})
    files["plan.json"] = json_bytes({"schema_version":1, "trainer":str(out / "trainer/ach-train.exe"), "trainer_sha256":digest(trainer_bytes), "configs":configs, "chunk_generations":chunk_generations, "max_generations":max_generations, "max_hours":hours, "patience_generations":patience_generations, "minimum_free_bytes":int(minimum_free_gib * 2**30)})
    files["preparation.json"] = json_bytes({"schema_version":1, "optimization_cells":40, "trainer":{"source":str(trainer), "copy":str(out / "trainer/ach-train.exe"), "source_sha256":digest(trainer_bytes), "copy_sha256":digest(trainer_bytes)}, "initial_policy":{"source":str(initial_policy), "copy":str(out / "models/initial-policy.json"), "source_sha256":digest(model_bytes), "copy_sha256":digest(model_bytes)}, "metadata_inputs":[{"source":str(extended / "split-manifest.json"), "sha256":digest(manifest_bytes)}, {"source":str(archive / "source-index.json"), "sha256":digest(index_bytes)}], "scenarios":records, "resources":[{**row, "sources":sorted(set(row["sources"]))} for row in resources.values()], "generated_sha256":{name:digest(data) for name,data in files.items()}, "scope":"Only exposed train/development and exact original guards; E3 scenario files and outcomes were not read.", "target_sight":target_sight, "allow_infeasible_reference":allow_infeasible_reference})
    out.mkdir()
    for relative, data in files.items():
        target = out / relative
        target.parent.mkdir(parents=True, exist_ok=True); target.write_bytes(data)
    return out / "plan.json"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--trainer", type=Path, required=True)
    parser.add_argument("--initial-policy", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    for name, default, kind in [("hours",24,float),("workers",None,int),("population",16,int),("max-generations",10000,int),("chunk-generations",16,int),("patience-generations",128,int),("minimum-free-gib",10,float)]:
        parser.add_argument("--" + name, default=default, type=kind)
    parser.add_argument("--target-sight", action="store_true")
    parser.add_argument("--allow-infeasible-reference", action="store_true")
    args = vars(parser.parse_args())
    try:
        print(prepare(**args))
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"prepare-safe-campaign: {error}\n")


if __name__ == "__main__": main()
