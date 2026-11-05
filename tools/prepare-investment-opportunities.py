"""Prepare four source-priced development openings without constructing a World.

No starting roster injection, policy-mask fabrication, training, or native calls.
The emitted fixed opponent identity is the consumed side-1 configuration, not a
promise that its reactive trajectory stays identical after candidate choices.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import random

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "runs/ach-cash-authority-20261103/qualification-v2/normal-funded/scenario.json"
OPPORTUNITY_FAMILIES = ("energy-deficit", "local-pressure", "builders-vacancy")
CONTRACT = dict(minimum_decisions=20, minimum_timing_opportunities=6,
                minimum_class_opportunities=3, minimum_distinct_class_pairs=2,
                maximum_forced_defer_fraction=0.85, rejected_actions=0,
                rejected_jobs=0, unresolved_jobs=0, removed_gates=0,
                missing_rows="fail", reference="normal-baseline",
                scope="candidate_side_fixed_opponent", optimizer_updates=0,
                max_census_calls=4, max_conversion_calls_after_separate_registration=2,
                max_ticks=9000, no_retry=True)


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":")).encode()


def digest(value):
    return hashlib.sha256(canonical(value)).hexdigest()


def source_inputs():
    config = json.loads(SOURCE.read_text())
    return dict(config=config, catalog=json.loads(Path(config["catalog_path"]).read_text()),
                map=json.loads(Path(config["map_path"]).read_text()),
                wind=json.loads(Path(config["adaptive_energy"]["wind_contract_path"]).read_text()))


def cost(steps, catalog):
    units = catalog["unit_catalog"]
    return {resource: sum(units[s["definition"]][resource + "_cost"] for s in steps)
            for resource in ("metal", "energy")}


def sequence(steps):
    """Authored serial prefix; all products remain priced and dependency bound."""
    result = copy.deepcopy(steps)
    for index, step in enumerate(result):
        step["after"] = [] if index == 0 else [index - 1]
    return result


def opponent_identity(config):
    return digest(dict(start=config["starts"][1], plan=config["plans"][1],
                       resources=config["starting_resources"], storage=config["total_starting_storage"],
                       adaptive_economy=config["adaptive_economy_per_side"][1],
                       investment_policy=config["investment_policy_per_side"][1],
                       macro_strategy=config["macro_strategy_per_side"][1]))


def build_matrix(seed, generation=1):
    if generation not in (1, 2): raise ValueError("unknown curriculum generation")
    source = source_inputs()
    result = {}
    rng = random.Random(seed)
    for index, name in enumerate(("energy-deficit", "local-pressure", "builders-vacancy", "normal-baseline")):
        cell = copy.deepcopy(source)
        cfg, terrain = cell["config"], cell["map"]
        cfg["name"] = f"investment-opportunities-v1-{name}-{seed}"
        cfg["seed"] = seed + index
        cfg["capture_investment_offer_census"] = True
        # Existing source rejects learned actor selection with refill wakes:
        # use the supported fixed decision cadence, preserving its refusal.
        cfg["builder_scheduling"]["event_driven_refill"] = False
        cfg["capture_replay"] = False
        cfg["capture_construction_trace"] = True
        cfg["capture_release_trace"] = True
        cfg["investment_policy_per_side"] = [dict(behavior="teacher", seed=seed), None]
        cfg["adaptive_economy_per_side"][0]["observed_expansion_sites"] = True
        cfg.pop("investment_policy", None)
        if name != "normal-baseline":
            # Qualified starts remain exactly1000/1000. Real later stock/flow
            # variation comes from source-priced capacity, not a gifted roster.
            terrain["wind_min"], terrain["wind_max"] = 5, 8
            original = cfg["plans"][0]
            second_factory = copy.deepcopy(original[3])
            second_factory["position"] = dict(x=1344, z=1216 + 32 * (seed % 3))
            first_product, second_product = copy.deepcopy(original[8]), copy.deepcopy(original[8])
            second_product["position"] = second_factory["position"].copy()
            # Preserve BOTH mandatory power groups and the source wind contract.
            # Two paid labs can create genuine overlapping factory demand.
            if name == "energy-deficit":
                cfg["plans"][0] = sequence(original[:7] + [second_factory, first_product, second_product])
            elif name == "local-pressure":
                cfg["plans"][0] = copy.deepcopy(original)
            else:
                cfg["plans"][0] = sequence(original[:7] + original[7:9])
                terrain["wind_min"], terrain["wind_max"] = 8, 12
        if name == "local-pressure":
            # Earlier source scout from the opponent's paid factory, followed by
            # its ordinary Pawns/Warrior. Shift its whole physical home together.
            enemy = cfg["plans"][1]
            scout = copy.deepcopy(enemy[6])
            scout["definition"] = "armflea"
            scout["not_before_tick"] = rng.choice((900, 1050, 1200))
            cfg["plans"][1] = sequence(enemy[:4] + [scout] + enemy[4:])
            shift = rng.choice((384, 448, 512))
            cfg["starts"][1]["position"]["x"] -= shift
            for step in cfg["plans"][1]:
                step["position"]["x"] -= shift
            # Preserve the opponent extractor's actual source-yield node.
            terrain["metal_nodes"][3]["x"] -= shift
        if name == "builders-vacancy":
            prefix = cfg["plans"][0]
            extra = copy.deepcopy(prefix[4])
            radar = copy.deepcopy(prefix[1])
            radar.update(definition="armrad", producer_definition="armcom",
                         position=dict(x=512, z=576))
            cfg["plans"][0] = sequence(prefix[:5] + [extra, radar] + prefix[5:])
        if name == "energy-deficit":
            # Distinct paid factories receive simultaneous authored production
            # requests. The real host still chooses available source producers.
            plan = cfg["plans"][0]
            factory_index = max(i for i, step in enumerate(plan) if step["definition"] == "armlab")
            plan[-2]["after"] = [factory_index]
            plan[-1]["after"] = [factory_index]
        if name in ("energy-deficit", "local-pressure", "builders-vacancy"):
            # Public geometry is not observed vacancy. All observation, claim,
            # contact, body, route and egress gates remain active at runtime.
            jitter = rng.choice((-32, 0, 32))
            for x, z in ((448, 1024), (448, 768), (768, 448)):
                terrain["metal_nodes"].append(dict(x=x + jitter, z=z, y=10, yield_value=2000))
            terrain["map_name"] = f"investment-opportunities-{name}-{seed}"
            terrain["content_hash"] = "synthetic:ach1240:" + digest({k: v for k, v in terrain.items() if k != "content_hash"})
        if generation == 2 and name in OPPORTUNITY_FAMILIES:
            plan = cfg["plans"][0]
            first_lab = next(step for step in plan if step["definition"] == "armlab")
            prior = first_lab["position"].copy()
            first_lab["position"] = dict(x=1152, z=576)
            for step in plan:
                if step["kind"] == "produce" and step["position"] == prior:
                    step["position"] = first_lab["position"].copy()
            if name == "energy-deficit":
                labs = [step for step in plan if step["definition"] == "armlab"]
                prior = labs[1]["position"].copy()
                labs[1]["position"] = dict(x=1120, z=1152 + 32 * (seed % 2))
                for step in plan:
                    if step["kind"] == "produce" and step["position"] == prior:
                        step["position"] = labs[1]["position"].copy()
                # Real existing40M wind quotes, not155M solar-only quotes, are
                # compatible with the unchanged parent category headroom.
                terrain["wind_min"], terrain["wind_max"] = 8, 12
            if name == "local-pressure":
                # Keep the known normal energy contract and a late paid radar;
                # all mandatory construction precedes the declared raid pulse.
                terrain["wind_min"], terrain["wind_max"] = 0, 20
                radar = copy.deepcopy(plan[1])
                radar.update(definition="armrad", position=dict(x=512, z=576),
                             producer_definition="armcom", after=[len(plan) - 1],
                             not_before_tick=3600)
                plan.append(radar)
            delay = 4200 if name == "local-pressure" else 4800
            enemy = cfg["plans"][1]
            for step in enemy:
                if step["kind"] == "produce": step["not_before_tick"] = delay
            # Delaying a paid scout must not also delay the opponent's mandatory
            # late power through a serial authoring dependency.
            for index, step in enumerate(enemy):
                if step["kind"] != "build": continue
                pending = list(step["after"])
                parents = []
                while pending:
                    parent = pending.pop()
                    if enemy[parent]["kind"] == "produce": pending.extend(enemy[parent]["after"])
                    else: parents.append(parent)
                step["after"] = sorted(set(parents))
            terrain["map_name"] = f"investment-opportunities-generation2-{name}-{seed}"
            terrain["content_hash"] = "synthetic:ach1240:g2:" + digest({k: v for k, v in terrain.items() if k != "content_hash"})
        cell["metadata"] = dict(generation=generation, family=name, role="reference" if name == "normal-baseline" else "opportunity",
                                split="development", seed=seed,
                                initial_support_units=[], initial_enemy_units=["armcom"],
                                decision_clock="existing fixed90tick; event-driven/learned combination remains refused",
                                candidate_starting_resources=cfg["starting_resources"].copy(),
                                enemy_starting_resources=cfg["starting_resources"].copy(),
                                authored_prefix_costs=[cost(p, cell["catalog"]) for p in cfg["plans"]],
                                fixed_opponent_sha256=opponent_identity(cfg),
                                expected_need="hypothesis: overlapping paid production/helpers; actual masks/census decide coverage",
                                stock_variation="initial1000/1000 fixed; later real states vary through paid prefixes/wind/order",
                                vacancy="unknown until actor observation; no injected knowledge")
        validate_cell(cell)
        result[name] = cell
    return result


def validate_cell(cell):
    cfg, terrain, catalog = cell["config"], cell["map"], cell["catalog"]["unit_catalog"]
    if cfg["starting_resources"] != dict(metal=1000, energy=1000):
        raise ValueError("qualified1000/1000 start must remain unchanged")
    if cfg["max_ticks"] != 9000 or cfg["investment_policy_per_side"][1] is not None:
        raise ValueError("horizon or candidate-side scope changed")
    if [s["definition"] for s in cfg["starts"]] != ["armcom", "armcom"]:
        raise ValueError("only commander starts are allowed")
    classes = {p["movement_class"] for p in terrain["passability"]}
    for side, plan in enumerate(cfg["plans"]):
        for index, step in enumerate(plan):
            definition = catalog.get(step["definition"])
            producer = catalog.get(step["producer_definition"])
            if definition is None or producer is None or step["definition"] not in producer["build_options"]:
                raise ValueError("product/producer not in real source build options")
            if definition.get("movement_class") and definition["movement_class"] not in classes:
                raise ValueError("missing source movement class")
            if any(parent >= index for parent in step["after"]):
                raise ValueError("noncausal prefix")
            point = step["position"]
            if not (0 < point["x"] < terrain["width"] and 0 < point["z"] < terrain["depth"]):
                raise ValueError("job outside map")
            if step["definition"] == "armmex" and not any(abs(n["x"] - point["x"]) < 1 and abs(n["z"] - point["z"]) < 1 for n in terrain["metal_nodes"]):
                raise ValueError("authored extractor lacks source node")
        if cell.get("metadata") and cost(plan, cell["catalog"]) != cell["metadata"]["authored_prefix_costs"][side]:
            raise ValueError("prefix source price mismatch")


def write_matrix(destination, seed, generation=1):
    destination = destination.resolve()
    destination.mkdir(parents=True, exist_ok=False)
    source = source_inputs()
    inputs = [SOURCE, Path(source["config"]["catalog_path"]), Path(source["config"]["map_path"]), Path(source["config"]["adaptive_energy"]["wind_contract_path"])]
    receipt = dict(schema_version=1, generation=generation, contract=CONTRACT, cases=[],
                   sources=[dict(path=str(p), sha256=hashlib.sha256(p.read_bytes()).hexdigest()) for p in inputs])
    for name, cell in build_matrix(seed, generation).items():
        directory = destination / name
        directory.mkdir()
        cfg = cell["config"]
        for key, filename in (("catalog", "catalog.json"), ("map", "map.json"), ("wind", "wind.json")):
            (directory / filename).write_text(json.dumps(cell[key], indent=2) + "\n")
        cfg["catalog_path"], cfg["map_path"] = str(directory / "catalog.json"), str(directory / "map.json")
        cfg["adaptive_energy"]["wind_contract_path"] = str(directory / "wind.json")
        (directory / "scenario.json").write_text(json.dumps(cfg, indent=2) + "\n")
        (directory / "metadata.json").write_text(json.dumps(cell["metadata"], indent=2) + "\n")
        receipt["cases"].append(dict(name=name, role=cell["metadata"]["role"],
            fixed_opponent_sha256=cell["metadata"]["fixed_opponent_sha256"],
            files=[dict(path=str(p), sha256=hashlib.sha256(p.read_bytes()).hexdigest()) for p in sorted(directory.iterdir())]))
    if generation == 2:
        ancestor = ROOT / "runs/ach-investment-opportunities-20261103"
        receipt["previous_closed_evidence"] = [dict(path=str(path.resolve()), sha256=hashlib.sha256(path.read_bytes()).hexdigest())
            for path in (ancestor / "REPORT-v5.md", ancestor / "proposal-v5/proposal.json", ancestor / "proposal-v5/native/closed.json")]
        receipt["change_scope"] = "new fixed inputs only; same thresholds, no Host behavior or old-budget reuse"
    (destination / "manifest.json").write_text(json.dumps(receipt, indent=2) + "\n")
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=1240)
    parser.add_argument("--generation", type=int, choices=(1, 2), default=1)
    args = parser.parse_args()
    receipt = write_matrix(args.out, args.seed, args.generation)
    print(json.dumps(dict(destination=str(args.out.resolve()), cases=len(receipt["cases"]), native_calls=0)))
