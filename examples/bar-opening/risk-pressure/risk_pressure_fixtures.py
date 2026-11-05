#!/usr/bin/env python
"""ACH-1133 fixture builder, pure checker and analytic estimate table.

Usage (stdlib only; run with `python -I`):
  risk_pressure_fixtures.py build   write the four case configs and the manifest proposal
  risk_pressure_fixtures.py check   verify configs, geometry, source assumptions and hashes
  risk_pressure_fixtures.py table   print the analytic estimates (estimates, never outcomes)

No Cargo, no native World, no episode. It reads the frozen expansion example, the closed
catalog and the open map only.
"""
import copy
import hashlib
import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXPANSION = HERE.parent / "expansion"
BASE = EXPANSION / "open-protected.json"
CATALOG = HERE.parent / "wind-inputs" / "catalog.json"
MAP = EXPANSION / "open-map.json"
CRITERIA = HERE / "acceptance-criteria.md"
MANIFEST = HERE / "qualification-proposal.json"
SEED = 1133
TPS = 30

# Controller constants quoted from the reviewed source (see report for file:line).
LETHAL_FRACTION = 0.6  # risk_runner.rs hard fence / RiskConfig::default
RESERVES = {"commander_default": 0.5, "commander_key_unit": 0.65, "other_builder": 0.5}
MARGIN = 32.0  # RiskConfig::reach_margin

CASES = [
    # id, file, arm, harasser, llt_producer, capture, delayed_llt
    ("weak-raid-control", "weak-raid-control.json", "risk_off", "armpw", "armcom", True, False),
    ("weak-raid-enabled", "weak-raid-enabled.json", "risk_on", "armpw", "armcom", True, False),
    # armrock walks 50.7 u/s against armpw 87 u/s (about 1.7x the travel time over the same
    # 3806-unit start distance), so its LLT waits for one more armck expansion. This is an
    # analytic travel-time offset, not a response to any simulated outcome.
    ("anonymous-outrange-enabled", "anonymous-outrange-enabled.json", "risk_on", "armrock", "armcom", False, True),
    ("fragile-builder-enabled", "fragile-builder-enabled.json", "risk_on", "armpw", "armck", False, False),
]


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def step(index_after, definition, kind, producer, x, z, facing, deadline=6000):
    return {
        "after": list(index_after),
        "deadline_ticks": deadline,
        "definition": definition,
        "facing": facing,
        "kind": kind,
        "position": {"x": x, "z": z},
        "producer_definition": producer,
    }


def pressured_plan(llt_producer, delayed=False):
    """Side 0. No radar tower: the long-range blip window would only add anonymity.
    The planned LLT waits for the first armck expansion so it starts well after the
    base is up; no combat unit is produced, so the commander (or armck) is unsupported."""
    s = []
    s.append(step([], "armmex", "build", "armcom", 768, 768, "east"))  # 0
    s.append(step([0], "armsolar", "build", "armcom", 584, 1032, "east"))  # 1
    s.append(step([1], "armsolar", "build", "armcom", 936, 1032, "east"))  # 2
    s.append(step([2], "armlab", "build", "armcom", 1120, 736, "east"))  # 3
    s.append(step([3], "armck", "produce", "armlab", 1120, 736, "east"))  # 4
    s.append(step([3], "armsolar", "build", "armcom", 584, 1320, "east"))  # 5
    s.append(step([5], "armsolar", "build", "armcom", 936, 1320, "east"))  # 6
    s.append(step([4], "armmex", "build", "armck", 768, 1920, "east"))  # 7
    if delayed:
        s.append(step([7], "armmex", "build", "armck", 1920, 768, "east"))  # 8
        s.append(step([6, 8], "armllt", "build", llt_producer, 1008, 960, "east", 8500))  # 9
    else:
        s.append(step([6, 7], "armllt", "build", llt_producer, 1008, 960, "east", 8500))  # 8
    return s


def harasser_plan(harasser):
    """Side 1. A scout so the Operations module has a legal current contact to raid,
    then two light harassers, then an economy builder. Economy mirrors the baseline."""
    s = []
    s.append(step([], "armmex", "build", "armcom", 3328, 3328, "west"))  # 0
    s.append(step([0], "armsolar", "build", "armcom", 3512, 3064, "west"))  # 1
    s.append(step([1], "armsolar", "build", "armcom", 3160, 3064, "west"))  # 2
    s.append(step([2], "armlab", "build", "armcom", 2976, 3360, "west"))  # 3
    s.append(step([3], "armflea", "produce", "armlab", 2968, 3352, "west"))  # 4
    s.append(step([4], harasser, "produce", "armlab", 2976, 3360, "west"))  # 5
    s.append(step([5], harasser, "produce", "armlab", 2976, 3360, "west"))  # 6
    s.append(step([6], "armck", "produce", "armlab", 2976, 3360, "west"))  # 7
    s.append(step([3], "armsolar", "build", "armcom", 3512, 2776, "west"))  # 8
    s.append(step([8], "armsolar", "build", "armcom", 3160, 2776, "west"))  # 9
    return s


def build_case(base, case):
    cid, _file, arm, harasser, llt_producer, capture, delayed = case
    cfg = copy.deepcopy(base)
    cfg["name"] = f"ACH-1133 {cid}"
    cfg["seed"] = SEED
    cfg["catalog_path"] = "../wind-inputs/catalog.json"
    cfg["map_path"] = "../expansion/open-map.json"
    cfg["adaptive_energy"] = {"wind_contract_path": "../wind-inputs/wind-contract.json"}
    cfg["capture_replay"] = capture
    cfg["plans"] = [pressured_plan(llt_producer, delayed), harasser_plan(harasser)]
    if arm == "risk_on":
        cfg["adaptive_economy"]["risk_priced_continuation"] = True
    else:
        cfg["adaptive_economy"].pop("risk_priced_continuation", None)
    return cfg


def dump(obj):
    return json.dumps(obj, indent=2, sort_keys=True) + "\n"


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def manifest_object():
    cases = []
    for cid, file, arm, harasser, llt_producer, capture, delayed in CASES:
        cases.append(
            {
                "id": cid,
                "config": file,
                "config_sha256": sha(HERE / file),
                "arm": arm,
                "harasser": harasser,
                "pressured_construction_builder": llt_producer,
                "capture_replay": capture,
                "llt_waits_for_second_expansion": delayed,
                "matched_to": "weak-raid-control" if cid == "weak-raid-enabled" else None,
            }
        )
    return {
        "schema_version": 1,
        "status": "proposal; unregistered; root supplies executable and source hashes and the ledger at registration",
        "max_calls": 4,
        "max_captures": 2,
        "seed": SEED,
        "acceptance_criteria": {"path": CRITERIA.name, "sha256": sha(CRITERIA)},
        "base_example": {"path": "../expansion/open-protected.json", "sha256": sha(BASE)},
        "catalog_sha256": sha(CATALOG),
        "map_sha256": sha(MAP),
        "executable": None,
        "executable_sha256": None,
        "cases": cases,
        "expectations": [
            "Cases 1 and 2 differ only in name and adaptive_economy.risk_priced_continuation; seed, plans, map and catalog are identical.",
            "Pressure must arrive after construction has started; new-build admission, source movement, factory-road and investment checks are unchanged and strict.",
            "Each case is classified only by acceptance-criteria.md gates G1-G6 and its case gates. A case that does not create its conditions stays failed and unsuitable for benefit evidence; it is not renamed, reseeded or re-planned.",
            "No outcome of these cases may be used to tune another case; analytic timing in the report is an estimate, not a result.",
            "No claim of cover credit for finite-slew guns, no promotion, no training; one native process at a time.",
        ],
    }


def cmd_build():
    base = load(BASE)
    for case in CASES:
        (HERE / case[1]).write_text(dump(build_case(base, case)), encoding="utf-8", newline="\n")
    MANIFEST.write_text(dump(manifest_object()), encoding="utf-8", newline="\n")
    print("wrote", len(CASES), "configs and", MANIFEST.name)


# ------------------------------------------------------------------ catalog helpers
def catalog():
    return load(CATALOG)["unit_catalog"]


def weapons(unit):
    return (unit.get("simulation", {}).get("weapons")) or []


def auto(w):
    return (
        w.get("range", 0) > 0
        and not w.get("manual_fire")
        and not w.get("is_shield")
        and w.get("interceptor", 0) == 0
        and (w.get("damage", 0) > 0 or any(v > 0 for v in (w.get("damage_by_armour") or {}).values()))
    )


def compatible(w, target):
    cats = w.get("only_target_categories") or []
    if not cats:
        return True
    have = {c.upper() for c in target.get("target_categories", [])}
    return any(c.upper() in have for c in cats)


def alpha(w, flank=1.0):
    dmg = max([w.get("damage", 0)] + list((w.get("damage_by_armour") or {}).values()))
    return dmg * w.get("burst", 1) * w.get("projectiles", 1) * flank


def known_bounds(cat, name):
    """(sustained dps, salvo, range) against ground targets, as the facts observer sums them."""
    dps = salvo = rng = 0.0
    for w in weapons(cat[name]):
        if not auto(w):
            continue
        a = alpha(w)
        salvo += a
        dps += a / w["reload"]
        rng = max(rng, w["range"])
    return dps, salvo, rng


def anonymous_bounds(cat):
    worst_dps = worst_salvo = rng = 0.0
    for name, unit in cat.items():
        d = s = 0.0
        for w in weapons(unit):
            if not auto(w) or not any(compatible(w, t) for t in cat.values()):
                continue
            a = alpha(w)
            s += a
            d += a / w["reload"]
            rng = max(rng, w["range"] + (w.get("area_of_effect") or 0))
        worst_dps = max(worst_dps, d)
        worst_salvo = max(worst_salvo, s)
    return worst_dps, worst_salvo, rng


def fence_max_seconds(health, max_health, reserve, dps_total, salvo_total):
    """Largest remaining finish time h with unsuppressed damage dps*h + salvo admitted by
    the host fence: damage < 0.6*health and health - damage >= reserve*max_health."""
    allowed = min(LETHAL_FRACTION * health, health - reserve * max_health)
    if dps_total <= 0:
        return math.inf if salvo_total < allowed else 0.0
    return max(0.0, (allowed - salvo_total) / dps_total)


def table():
    cat = catalog()
    rows = {}
    a_dps, a_salvo, a_range = anonymous_bounds(cat)
    rows["anonymous_worst_dps"] = a_dps
    rows["anonymous_worst_salvo"] = a_salvo
    rows["anonymous_range_bound_flat_map"] = a_range
    com, ck = cat["armcom"], cat["armck"]
    out = []
    for label, hp, mx, reserve in [
        ("armcom reserve 0.5", com["health"], com["health"], RESERVES["commander_default"]),
        ("armcom reserve 0.65 (key unit)", com["health"], com["health"], RESERVES["commander_key_unit"]),
        ("armck reserve 0.5", ck["health"], ck["health"], RESERVES["other_builder"]),
    ]:
        for threat, (d, s) in {
            "anonymous worst case": (a_dps, a_salvo),
            "1 x armpw known": tuple(known_bounds(cat, "armpw")[:2]),
            "2 x armpw known": tuple(2 * x for x in known_bounds(cat, "armpw")[:2]),
            "2 x armrock known": tuple(2 * x for x in known_bounds(cat, "armrock")[:2]),
        }.items():
            out.append((label, threat, fence_max_seconds(hp, mx, reserve, d, s)))
    rows["fence_max_remaining_seconds"] = out
    full = lambda unit: cat["armllt"]["build_time"] / cat[unit]["build_speed"]
    rows["llt_full_rate_build_seconds"] = {"armcom": full("armcom"), "armck": full("armck")}
    start0, start1 = (640, 768), (3456, 3328)
    dist = math.hypot(start1[0] - start0[0], start1[1] - start0[1])
    rows["start_distance"] = dist
    sp = {u: cat[u]["simulation"]["max_speed"] for u in ("armflea", "armpw", "armrock", "armcom", "armck")}
    rows["straight_travel_seconds"] = {u: dist / v for u, v in sp.items() if v}
    rows["commander_sight_radar"] = (com["sight_distance"], com["radar_radius"])
    rows["anonymous_prelude_seconds_commander_radar_to_sight"] = {
        u: (com["radar_radius"] - com["sight_distance"]) / sp[u] for u in ("armflea", "armpw", "armrock")
    }
    rows["lab_production_seconds_at_lab_build_speed"] = {
        u: cat[u]["build_time"] / cat["armlab"]["build_speed"] for u in ("armflea", "armpw", "armrock", "armck")
    }
    return rows


def cmd_table():
    t = table()
    print("ANALYTIC ESTIMATES (design inputs only, not outcomes)")
    for k, v in t.items():
        if k == "fence_max_remaining_seconds":
            print(k)
            for label, threat, secs in v:
                print(f"   {label:34s} vs {threat:22s} -> {secs:6.2f} s")
        else:
            print(k, "=", v)


# ------------------------------------------------------------------ checks
class Checker:
    def __init__(self):
        self.failures = []
        self.passed = 0

    def ok(self, cond, text):
        if cond:
            self.passed += 1
        else:
            self.failures.append(text)

    def eq(self, a, b, text):
        self.ok(a == b, f"{text}: {a!r} != {b!r}")


def footprint_box(cat, definition, pos):
    fx, fz = cat[definition]["footprint"]
    return (pos["x"] - fx * 8, pos["z"] - fz * 8, pos["x"] + fx * 8, pos["z"] + fz * 8)


def overlap(a, b):
    return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]


def check_plan(c, side, plan, cat, nodes, start, map_size, max_ticks, tag):
    n = len(plan)
    keys = {"after", "deadline_ticks", "definition", "facing", "kind", "position", "producer_definition"}
    boxes = []
    for i, st in enumerate(plan):
        c.eq(set(st), keys, f"{tag} side{side} step{i} keys")
        c.ok(all(0 <= a < i for a in st["after"]), f"{tag} side{side} step{i} dependency not acyclic/backward")
        c.ok(0 < st["deadline_ticks"] <= max_ticks, f"{tag} side{side} step{i} deadline out of horizon")
        producer, definition = cat.get(st["producer_definition"]), cat.get(st["definition"])
        c.ok(producer is not None and definition is not None, f"{tag} side{side} step{i} unknown definition")
        if not producer or not definition:
            continue
        c.ok(
            st["definition"] in producer.get("build_options", []),
            f"{tag} side{side} step{i} {st['producer_definition']} cannot make {st['definition']}",
        )
        p = st["position"]
        c.ok(0 < p["x"] < map_size["x"] and 0 < p["z"] < map_size["z"], f"{tag} side{side} step{i} off map")
        if st["kind"] == "build":
            box = footprint_box(cat, st["definition"], p)
            c.ok(0 <= box[0] and 0 <= box[1] and box[2] <= map_size["x"] and box[3] <= map_size["z"],
                 f"{tag} side{side} step{i} footprint off map")
            for j, other in boxes:
                c.ok(not overlap(box, other), f"{tag} side{side} step{i} overlaps step{j}")
            boxes.append((i, box))
            if st["definition"] == "armmex":
                c.ok(any(abs(nd["x"] - p["x"]) < 1 and abs(nd["z"] - p["z"]) < 1 for nd in nodes),
                     f"{tag} side{side} step{i} mex not on a public metal node")
            if st["definition"] == "armllt":
                c.ok(math.hypot(p["x"] - start["x"], p["z"] - start["z"]) <= 700.0,
                     f"{tag} side{side} step{i} LLT outside home_radius 700")
    # metal need of one side must fit the investment limit
    return boxes


def cmd_check():
    c = Checker()
    base = load(BASE)
    cat = catalog()
    m = load(MAP)
    nodes = m["metal_nodes"]
    heights = m["heights"]["values"]
    c.ok(min(heights) == max(heights) and not m["static_blockers"], "map is not flat/obstacle-free; sensor geometry assumptions void")
    cfgs = {}
    for case in CASES:
        cid, file = case[0], case[1]
        path = HERE / file
        c.ok(path.exists(), f"missing {file}")
        if not path.exists():
            continue
        cfg = load(path)
        cfgs[cid] = cfg
        c.eq(set(cfg), set(base), f"{cid} top-level keys")
        c.eq(cfg["starts"], base["starts"], f"{cid} commander starts unchanged")
        c.eq(cfg["seed"], SEED, f"{cid} seed")
        for key in ("map_size", "max_ticks", "starting_resources", "total_starting_storage", "investment_limit",
                    "decision_interval_ticks", "scout_definitions", "temporal_scoring", "builder_work",
                    "builder_scheduling", "combat_simulation", "operations", "qualification_stage", "schema_version"):
            c.eq(cfg[key], base[key], f"{cid} {key} identical to open-protected")
        for key in ("catalog_path", "map_path"):
            target = (HERE / cfg[key]).resolve()
            c.ok(target.exists(), f"{cid} {key} does not resolve: {target}")
        c.eq((HERE / cfg["catalog_path"]).resolve(), CATALOG.resolve(), f"{cid} catalog is the real closed opening catalog")
        c.eq((HERE / cfg["map_path"]).resolve(), MAP.resolve(), f"{cid} map")
        c.ok((HERE / cfg["adaptive_energy"]["wind_contract_path"]).resolve().exists(), f"{cid} wind contract path")
        econ, base_econ = dict(cfg["adaptive_economy"]), dict(base["adaptive_economy"])
        flag = econ.pop("risk_priced_continuation", False)
        base_econ.pop("risk_priced_continuation", None)
        c.eq(econ, base_econ, f"{cid} adaptive_economy otherwise identical")
        c.eq(flag, case[2] == "risk_on", f"{cid} risk flag matches arm")
        c.eq(cfg["capture_replay"], case[5], f"{cid} capture flag")
        starts = [s["position"] for s in cfg["starts"]]
        for side in (0, 1):
            check_plan(c, side, cfg["plans"][side], cat, nodes, starts[side], cfg["map_size"], cfg["max_ticks"], cid)
            metal = sum(cat[s["definition"]]["metal_cost"] for s in cfg["plans"][side])
            energy = sum(cat[s["definition"]]["energy_cost"] for s in cfg["plans"][side])
            c.ok(metal <= cfg["investment_limit"]["metal"] and energy <= cfg["investment_limit"]["energy"],
                 f"{cid} side{side} plan exceeds investment limit")
        # design properties
        c.ok(all(s["definition"] != "armrad" for s in cfg["plans"][0]),
             f"{cid} pressured side must not build a radar tower (adds long anonymous prelude)")
        c.ok(all(s["definition"] != "armllt" for s in cfg["plans"][1]), f"{cid} harasser side builds no LLT in plan")
        llts = [s for s in cfg["plans"][0] if s["definition"] == "armllt"]
        c.eq(len(llts), 1, f"{cid} exactly one planned LLT on the pressured side")
        c.eq(llts[0]["producer_definition"], case[4], f"{cid} LLT builder")
        harassers = [s["definition"] for s in cfg["plans"][1] if s["kind"] == "produce" and s["definition"] not in ("armflea", "armck")]
        c.eq(harassers, [case[3], case[3]], f"{cid} harassers")
        c.eq(sum(1 for s in cfg["plans"][1] if s["definition"] == "armflea"), 1, f"{cid} one scout on harasser side")
    # matched pairs differ only where declared
    def strip(cfg, drop):
        x = copy.deepcopy(cfg)
        for path in drop:
            node = x
            for k in path[:-1]:
                node = node[k]
            node.pop(path[-1], None)
        return x
    if len(cfgs) == 4:
        a, b = cfgs["weak-raid-control"], cfgs["weak-raid-enabled"]
        drop = [("name",), ("adaptive_economy", "risk_priced_continuation")]
        c.eq(strip(a, drop), strip(b, drop), "cases 1 and 2 differ only in name and risk flag")
        d = cfgs["anonymous-outrange-enabled"]
        drop2 = drop + [("plans",), ("capture_replay",)]
        c.eq(strip(b, drop2), strip(d, drop2), "case 3 differs from case 2 only in plans/name/capture")
        c.eq(b["plans"][0][:8], d["plans"][0][:8], "case 3 pressured plan shares case 2's first eight steps")
        c.eq(len(d["plans"][0]), len(b["plans"][0]) + 1, "case 3 adds exactly one expansion step before the LLT")
        c.eq(d["plans"][0][8]["definition"], "armmex", "case 3 extra step is a mex expansion")
        c.eq(d["plans"][0][9]["after"], [6, 8], "case 3 LLT waits for the extra expansion")
        e = cfgs["fragile-builder-enabled"]
        c.eq(b["plans"][1], e["plans"][1], "case 4 harasser plan identical to case 2")
        diff = [i for i, (x, y) in enumerate(zip(b["plans"][0], e["plans"][0])) if x != y]
        c.eq(diff, [8], "case 4 differs from case 2 only in the LLT builder step")
    # sensor and policy-geometry assumptions quoted in the report
    com = cat["armcom"]
    c.ok(com["radar_radius"] > com["sight_distance"], "commander radar must exceed sight (anonymous prelude premise)")
    c.ok(cat["armpw"]["weapons" if "weapons" in cat["armpw"] else "simulation"] is not None, "armpw weapon data")
    pw = max(w["range"] for w in weapons(cat["armpw"]))
    rock = max(w["range"] for w in weapons(cat["armrock"]))
    c.ok(pw < com["sight_distance"], "armpw must be identified (sight) before it can fire")
    c.ok(rock > com["sight_distance"], "armrock must outrange commander sight (anonymous firing premise)")
    c.ok(cat["armflea"]["radar_radius"] == 0 and cat["armflea"]["sight_distance"] == 600, "flea scout sensor premise")
    c.ok(com["radar_radius"] == 700 and com["sight_distance"] == 450, "commander sensor numbers")
    # manifest consistency
    if MANIFEST.exists():
        c.eq(load(MANIFEST), manifest_object(), "manifest proposal matches current files and hashes")
    else:
        c.failures.append("missing qualification-proposal.json")
    print(f"passed {c.passed} checks, {len(c.failures)} failures")
    for f in c.failures:
        print("FAIL:", f)
    return 1 if c.failures else 0


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "check"
    if cmd == "build":
        cmd_build()
    elif cmd == "table":
        cmd_table()
    elif cmd == "check":
        sys.exit(cmd_check())
    else:
        print(__doc__)
        sys.exit(2)
