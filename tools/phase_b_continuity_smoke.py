"""Preregister paired exposed schema 3 continuity checks from pinned layouts."""
from copy import deepcopy
import json
from pathlib import Path
import sys

from tools import ach_hierarchical_grounding as grounding
from tools import phase_b_reactive_smoke as reactive
from tools import strategy_v3_fit_primitives as v3


SOURCES = {
    "eco_greed": "reactive-smoke-v6",
    "early_raider": "reactive-smoke-v6",
    "turret_turtle": "reactive-smoke-v6",
    "siege_counter": "reactive-smoke-v7",
}


def fresh_scenario(source, style, seed):
    if (source.get("schema_version") != 3
            or source.get("multiwave", {}).get("reactive_opponent") != style
            or style not in SOURCES or not isinstance(seed, int) or seed < 0):
        raise ValueError("expected the matching schema 3 style and a nonnegative seed")
    result = deepcopy(source)
    result["name"] = f"schema3-continuity-{style}"
    result["seed"] = seed
    return result


def prepare(root, binary):
    root, binary = Path(root), Path(binary)
    output = root / "reactive-smoke-continuity-v1"
    output.mkdir(exist_ok=False)
    identity = v3.export(v3.initialize(0, 0))
    cases = []
    for index, (style, source_batch) in enumerate(SOURCES.items(), 1):
        source_root = root / source_batch
        prior = json.loads((source_root / "preregistration.json").read_text())
        case = next(item for item in prior["cases"] if item["style"] == style)
        prior_cell = case["arms"]["baseline"]
        prior_path = Path(prior_cell["path"])
        if grounding.sha256(prior_path) != prior_cell["sha256"]:
            raise ValueError("previously pinned diagnostic scenario changed")
        source = json.loads(prior_path.read_text())
        for key, expected in (("map_path", case["map_sha256"]), ("catalog_path", case["catalog_sha256"])):
            if grounding.sha256(Path(source[key])) != expected:
                raise ValueError("previously pinned diagnostic asset changed")
        # Paired replay of the exposed diagnostic seed isolates this code fix;
        # it is not a fresh qualification panel or a retry of the old ledger.
        seed = case["seed"]
        scenario = fresh_scenario(source, style, seed)
        arms = {}
        for arm in ("baseline", "identity", "replay"):
            effective = "baseline" if arm == "replay" else arm
            configured = grounding.strategy_arm(scenario, effective, (identity if arm == "identity" else None, None))
            folder = output / style / arm
            folder.mkdir(parents=True)
            path = folder / "scenario.json"
            reactive.write(path, configured)
            arms[arm] = dict(path=str(path.resolve()), sha256=grounding.sha256(path))
        cases.append(dict(style=style, seed=seed, arms=arms, map_sha256=case["map_sha256"],
                          catalog_sha256=case["catalog_sha256"], source_batch=source_batch,
                          source_scenario_sha256=prior_cell["sha256"]))
    registration = dict(schema_version=1, max_calls=12, cases=cases, sealed_calls=0,
                        repeat_policy="one baseline, one identity and one exact baseline replay per style; no retries",
                        layout_description="Paired exposed diagnostic layouts and seeds chosen after prior smoke outcomes; not held-out evidence",
                        binary=str(binary.resolve()), binary_sha256=grounding.sha256(binary))
    reactive.write(output / "preregistration.json", registration)
    print("Preregistered four paired continuity cases and 12 new calls; no games spent.")


if __name__ == "__main__":
    prepare(sys.argv[1], sys.argv[2])
