#!/usr/bin/env python3
"""Prepare/check six prospective strategic openings, without launching any executable.

Stdlib only. The initial seed operation copies exact pinned source bytes; checks
and subsequent preparation consume those copies and never import older helpers.
This is an input manifest, not registration or permission to run an episode.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import shutil
import tempfile

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OUT = ROOT / "examples/bar-opening/strategic-v1"
SOURCE_PINS = {
    "base-open-rolling.json": ("examples/bar-opening/expansion/open-rolling.json", "f48d7c7e84b51ed347107aac4d2378987ed96aa682d968ff3167dc1096b7fd00"),
    "base-map.json": ("examples/bar-opening/expansion/open-map.json", "ad7fbfeeae32c6e57f8b1ccc7cc9dde4f4e26b9cba5650f1169c55be293b9cf6"),
    "catalog.json": ("examples/bar-opening/wind-inputs/catalog.json", "e92377097eff2e496a5e3f9e556b232c4e5fa3be482ecb1fae24c4e3eb17c096"),
    "wind-contract.json": ("examples/bar-opening/wind-inputs/wind-contract.json", "fa6f7fee8b67f41f59726996e71199b88df85055c16c1b15478ba5620313d63b"),
}
CASES = [
    ("normal-economy", "normal", "economy_first", True),
    ("normal-military", "normal", "military_first", True),
    ("resource-stress-economy", "resource-stress", "economy_first", True),
    ("resource-stress-military", "resource-stress", "military_first", True),
    ("normal-disabled", "normal", None, False),
    ("recovery-military", "recovery", "military_first", False),
]
INVESTMENT_METAL = 2200
HORIZON = 9000


def need(value, message):
    if not value:
        raise ValueError(message)


def canonical(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode()


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def point(x, z):
    return {"x": x, "z": z}


def step(after, definition, kind, producer, x, z, facing="east"):
    return dict(after=after, definition=definition, kind=kind,
                producer_definition=producer, position=point(x, z),
                facing=facing, deadline_ticks=HORIZON)


def builder_plan(recovery=False):
    # Power placeholders are deliberately ordinary stock solars. In the four
    # comparison cases, native pure preparation replaces them with its real mix.
    p = [step([], "armmex", "build", "armcom", 768, 768),
         step([0], "armsolar", "build", "armcom", 584, 1032)]
    if not recovery:
        p.append(step([1], "armsolar", "build", "armcom", 936, 1032))
    factory = len(p)
    p.append(step([factory - 1], "armlab", "build", "armcom", 1120, 736))
    constructor = len(p)
    p.append(step([factory], "armck", "produce", "armlab", 1120, 736))
    if not recovery:
        p.append(step([factory], "armsolar", "build", "armcom", 584, 1320))
        p.append(step([len(p) - 1], "armsolar", "build", "armcom", 936, 1320))
    previous = constructor
    for definition in ("armwar", "armpw", "armpw", "armflea"):
        p.append(step([previous], definition, "produce", "armlab", 1120, 736))
        previous = len(p) - 1
    return p


def opponent_plan(recovery=False):
    # Nearby real economy and stock combat products, with no outcome-derived
    # release gate. The scout role remains unchanged. This side has no macro or
    # adaptive economy; the shared existing continuation recipe remains enabled.
    p = [step([], "armmex", "build", "armcom", 1984, 1088, "west"),
         step([0], "armsolar", "build", "armcom", 2464, 1376, "west")]
    if not recovery:
        p.append(step([1], "armsolar", "build", "armcom", 2768, 1376, "west"))
    factory = len(p)
    p.append(step([factory - 1], "armlab", "build", "armcom", 2432, 1120, "west"))
    if not recovery:
        p.append(step([factory], "armsolar", "build", "armcom", 2464, 1664, "west"))
        p.append(step([len(p) - 1], "armsolar", "build", "armcom", 2768, 1664, "west"))
    previous = len(p) - 1
    for definition in ("armpw", "armpw", "armwar"):
        p.append(step([previous], definition, "produce", "armlab", 2432, 1120, "west"))
        previous = len(p) - 1
    return p


def map_config(base, stress=False):
    m = copy.deepcopy(base)
    node = next(n for n in m["metal_nodes"] if (n["x"], n["z"]) == (3328, 3328))
    node.update(point(1984, 1088))
    if stress:
        m["wind_max"] = 4
    m["map_name"] = "ACH strategic-v1 " + ("low-wind resource stress" if stress else "normal opportunity")
    m["content_hash"] = "synthetic:ach-strategic-v1:"
    m["content_hash"] += hashlib.sha256(canonical(m)).hexdigest()
    return m


def case_config(base, row):
    case_id, situation, assignment, capture = row
    c = copy.deepcopy(base)
    c.update(name="ACH-1226 strategic-v1 " + case_id, seed=1226,
             max_ticks=HORIZON, catalog_path="inputs/catalog.json",
             map_path="inputs/map-resource-stress.json" if situation == "resource-stress" else "inputs/map-normal.json",
             capture_replay=capture, full_rate_replay=capture,
             capture_construction_trace=True, capture_release_trace=True,
             continued_production=True, investment_limit=dict(metal=INVESTMENT_METAL, energy=100000))
    c["starts"][1]["position"] = point(2560, 1280)
    policy = c.pop("adaptive_economy")
    c["adaptive_economy_per_side"] = [policy, None]
    c.pop("investment_policy", None)
    c.pop("macro_strategy_per_side", None)
    c["plans"] = [builder_plan(situation == "recovery"), opponent_plan(situation == "recovery")]
    if situation == "recovery":
        # One-solar cash stress is explicit authored input, not changed unit
        # upkeep or stock. The recovery policy may top up before an emergency.
        c.pop("adaptive_energy")
    else:
        c["adaptive_energy"]["wind_contract_path"] = "inputs/wind-contract.json"
    if assignment:
        c["macro_strategy_per_side"] = [dict(assignment=assignment,
            decision_interval_ticks=150, minimum_posture_hold_ticks=300, max_records=256), None]
    return c


def validate_case(c, catalog):
    need(c["starting_resources"] == c["total_starting_storage"] == dict(metal=1000, energy=1000), "qualified stock/storage changed")
    need(c["starts"][0]["definition"] == c["starts"][1]["definition"] == "armcom", "nonstandard commander")
    need(c["investment_limit"] == dict(metal=INVESTMENT_METAL, energy=100000), "authorization changed")
    need("adaptive_economy" not in c and c["adaptive_economy_per_side"][1] is None, "opponent economy scope changed")
    need("investment_policy" not in c and c["scout_definitions"] == ["armflea"], "unsupported policy or changed scout role")
    need(c["builder_scheduling"].get("incremental_extractors") is None, "unsupported incremental economy")
    if "macro_strategy_per_side" in c:
        need(c["macro_strategy_per_side"][1] is None and c["operations"] and c["builder_work"], "macro scope invalid")
    for plan in c["plans"]:
        available = {"armcom"}
        for i, job in enumerate(plan):
            need(job["producer_definition"] in available, "producer not yet reachable")
            need(job["definition"] in catalog[job["producer_definition"]]["build_options"], "producer cannot make product")
            need(all(type(n) is int and 0 <= n < i for n in job["after"]), "invalid dependency")
            available.add(job["definition"])
        cost = sum(catalog[j["definition"]]["metal_cost"] for j in plan)
        need(cost <= INVESTMENT_METAL, "declared jobs exceed source authorization")


def criteria():
    return {
        "schema_version": 1, "status": "PROSPECTIVE_SOURCE_ONLY_NOT_REGISTERED",
        "case_order": [r[0] for r in CASES], "repeat_or_outcome_filter": False,
        "bootstrap": "Root must preview exact prepared.required_initial_jobs; native success requires all prefix Build completions+activation and Produce factory releases. Preserve failures and block status.",
        "assignment_effect": "Within each strict pair compare actual Operations allocation priority/demand and actual discretionary Build/QueueProduction admissions. Labels, intents, eligible checks or empty contexts alone do not qualify.",
        "conserved_spend": "Report original lifetime limit, baseline held/spent, category held/spent, round caps, releases and physical cash spend separately. No fresh budget, double charge or full-cost-reservation-as-cash claim.",
        "lifecycle": "Join dispatched commands to actual accepted jobs, native progress/completion/activation/release and final completed/canceled/lost/rejected/censored status; dispatch is not acceptance.",
        "concurrency": "Show overlapping live Defend and legally observed Raid with actual assigned living damaging members. Record mission keys/revisions, member IDs and ownership epochs across metadata changes; metadata alone must preserve them. Scout-only or empty Raid does not qualify.",
        "feedback": "Identify measured legal energy flow/stock, actual defense/raid shortfall or QM admission/accounting feedback at tick t and changed or explicitly maintained/deferred next intent at t2, with reason. Report causal limits; prediction is not completion.",
        "stress": "Low wind changes source-prepared power cost and free lifetime authority. Recovery probe authors one solar without energy rewriting; true RecoverEnergy requires negative flow and 8-second forecast exceeding current energy stock. Record unsuitable if not physically reached.",
        "guard": "Existing active-construction guard restriction on creating a new Raid remains enforced; do not tune around failed concurrency.",
        "disabled": "Control omits macro field and must emit no macro report. Compact capture differs intentionally from its normal matched assignment comparator.",
        "censoring": "Count every declared attempted case, failures, unmet opportunities, truncation and unavailable measurements. No retuning/retry/result-based release timing; no strict unfinished-frame hit condition from ACH-1168.",
        "claim_limit": "Source preparation proves input identities and declared comparison, not native readiness, strategic benefit, victory or learned policy quality.",
    }


def expected_files(inputs):
    base = read(inputs / "base-open-rolling.json")
    base_map = read(inputs / "base-map.json")
    catalog = read(inputs / "catalog.json")["unit_catalog"]
    files = {"inputs/map-normal.json": map_config(base_map),
             "inputs/map-resource-stress.json": map_config(base_map, True),
             "criteria.json": criteria()}
    configs = []
    for row in CASES:
        config = case_config(base, row)
        validate_case(config, catalog)
        files[row[0] + ".json"] = config
        configs.append(config)
    for a, b in ((0, 1), (2, 3)):
        pair = copy.deepcopy([configs[a], configs[b]])
        for c in pair:
            c.pop("name")
            c["macro_strategy_per_side"][0].pop("assignment")
        need(pair[0] == pair[1], "matched pair changes more than identity/assignment")
    return files


def check(out):
    try:
        out = Path(out).resolve()
        manifest = read(out / "preparation.json")
        need(manifest["format"] == "ach-strategic-v1-preparation", "unexpected manifest format")
        need(manifest["status"] == "PROSPECTIVE_SOURCE_ONLY_NOT_REGISTERED", "unexpected preparation status")
        need(manifest["generator_sha256"] == sha(__file__), "preparation helper changed")
        need(canonical(manifest["source_pins"]) == canonical(SOURCE_PINS), "source pins changed")
        need(manifest["cases"] == [dict(id=r[0], situation=r[1], assignment=r[2], capture_replay=r[3]) for r in CASES], "case declaration changed")
        for name, (_, digest) in SOURCE_PINS.items():
            need(sha(out / "inputs" / name) == digest, "copied source differs: " + name)
        for relative, digest in manifest["files"].items():
            path = (out / relative).resolve()
            need(path.is_relative_to(out) and sha(path) == digest, "frozen file differs: " + relative)
        for relative, value in expected_files(out / "inputs").items():
            need((out / relative).read_bytes() == canonical(value), "generated input differs: " + relative)
        need(sum(read(out / (r[0] + ".json"))["capture_replay"] for r in CASES) == 4, "capture count changed")
        return []
    except (OSError, ValueError, KeyError, TypeError, StopIteration) as error:
        return [str(error)]


def prepare(out):
    out = Path(out).resolve()
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=out.name + ".partial-") as tmp:
        stage = Path(tmp)
        (stage / "inputs").mkdir()
        for name, (source, digest) in SOURCE_PINS.items():
            need(sha(ROOT / source) == digest, "seed input changed before copy: " + source)
            shutil.copyfile(ROOT / source, stage / "inputs" / name)
            need(sha(stage / "inputs" / name) == digest, "seed copy changed: " + name)
        for relative, value in expected_files(stage / "inputs").items():
            (stage / relative).write_bytes(canonical(value))
        manifest = dict(schema_version=1, format="ach-strategic-v1-preparation",
            status="PROSPECTIVE_SOURCE_ONLY_NOT_REGISTERED", source_pins=SOURCE_PINS,
            generator_sha256=sha(__file__), cases=[dict(id=r[0], situation=r[1], assignment=r[2], capture_replay=r[3]) for r in CASES],
            files={p.relative_to(stage).as_posix(): sha(p) for p in sorted(stage.rglob("*")) if p.is_file()},
            execution="No executable, World, Cargo, native preview, simulation or training was invoked. Root owns later finite contract and execution.")
        (stage / "preparation.json").write_bytes(canonical(manifest))
        need(check(stage) == [], "prepared input check failed")
        stage.rename(out)
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=["prepare", "check"])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()
    result = prepare(args.out) if args.operation == "prepare" else check(args.out)
    print(json.dumps(result, indent=2))
    raise SystemExit(1 if args.operation == "check" and result else 0)
