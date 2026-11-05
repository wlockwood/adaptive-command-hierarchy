#!/usr/bin/env python
"""ACH-1168 pressure-v2 fixture generator, effective-plan invariants and pure checker.

Usage (stdlib only; run with `python -I`):
  pressure_v2.py build                    write map, case configs, acceptance criteria and the prospective manifest
  pressure_v2.py preview EXE              bounded PURE preflight: run the frozen `ach-opening --preview` on each case,
                                          store preview-<case>.json, check invariants, write preview-receipts.json
  pressure_v2.py check                    offline: files, hashes, case relations, stored previews vs invariants
                                          (--strict also fails receipts that do not bind the current case bytes)
  pressure_v2.py launch-check EXE CASE    pure pre-launch gate: fresh preview vs the registered receipt and invariants
  pressure_v2.py table                    analytic design estimates (estimates, never outcomes)

No Cargo, no World, no episode, no training. `preview` is the only subprocess and it neither simulates nor
registers a native call (ACH-1163 preview schema 1). Prior ACH-1133 cases are never read for writing.
"""
import copy
import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXAMPLES = HERE.parent
BASE = EXAMPLES / "expansion" / "open-protected.json"
BASE_MAP = EXAMPLES / "expansion" / "open-map.json"
CATALOG = EXAMPLES / "wind-inputs" / "catalog.json"
WIND = EXAMPLES / "wind-inputs" / "wind-contract.json"
PRIOR = EXAMPLES / "risk-pressure"
MAP = HERE / "pressure-v2-map.json"
CRITERIA = HERE / "acceptance-criteria.md"
MANIFEST = HERE / "qualification-proposal.json"
RECEIPTS = HERE / "preview-receipts.json"

SEED, SEED_REPEAT = 1168, 1169
HORIZON = 6000
HOME = ((640, 768), (3456, 3328))  # commander starts (unchanged from the base example)
FIRST_MEX = ((768, 768), (3328, 3328))  # public home nodes: the opening must start with a mex
FORWARD = (1920, 768)  # the only other node; reachable only by side 0's adaptive expansion
SIDE_NODES = [FIRST_MEX[0], FORWARD, FIRST_MEX[1]]
# Metal investment limit that makes the preparation's continued-production augmentation append nothing:
# `augment` appends armwar (270 metal) first, and stops when planned + 270 would not fit the limit.
INVESTMENT_METAL = 1250
AUGMENT_FIRST_METAL = 270
SAFETY = {"escort_radius": 320, "home_radius": 700, "lost_site_cooldown_ticks": 900, "min_escort_value": 70,
          "require_forward_escort": True}
LEGACY_PRIOR_FILES = ("risk-pressure/qualification-proposal.json", "risk-pressure/weak-raid-enabled.json",
                      "risk-pressure/weak-raid-control.json", "risk-pressure/acceptance-criteria.md")

# id, file, risk flag, harasser (None = no combat on side 1), seed, capture, stage
CASES = [
    ("fe-calibration-risk-on", "fe-calibration-risk-on.json", True, False, SEED, True, 1),
    ("fe-pressure-risk-off", "fe-pressure-risk-off.json", False, True, SEED, True, 1),
    ("fe-pressure-risk-on", "fe-pressure-risk-on.json", True, True, SEED, True, 1),
    ("fe-pressure-risk-off-repeat", "fe-pressure-risk-off-repeat.json", False, True, SEED_REPEAT, False, 2),
    ("fe-pressure-risk-on-repeat", "fe-pressure-risk-on-repeat.json", True, True, SEED_REPEAT, False, 2),
]
FIELDS = ("id", "file", "risk", "pressure", "seed", "capture", "stage")
CASE_ROWS = [dict(zip(FIELDS, c)) for c in CASES]


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def dump(obj):
    return json.dumps(obj, indent=2, sort_keys=True) + "\n"


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def sha_bytes(data):
    return hashlib.sha256(data).hexdigest()


def step(after, definition, kind, producer, x, z, facing, deadline=6000):
    return {"after": list(after), "deadline_ticks": deadline, "definition": definition, "facing": facing,
            "kind": kind, "position": {"x": x, "z": z}, "producer_definition": producer}


def builder_plan():
    """Side 0. Home mex first (the opening must start with one), the power the energy stage will rewrite, a lab, one
    armck constructor, two armpw as the minimum escort (2 x source value 69 >= min_escort_value 70). No LLT, no scripted
    forward mex: rolling_bootstrap would strip it. The forward extractor is the ONE adaptive expansion
    (max_expansions=1) and the map exposes exactly one candidate node for it."""
    s = [step([], "armmex", "build", "armcom", 768, 768, "east"),
         step([0], "armsolar", "build", "armcom", 584, 1032, "east"),
         step([1], "armsolar", "build", "armcom", 936, 1032, "east"),
         step([2], "armlab", "build", "armcom", 1120, 736, "east"),
         step([3], "armck", "produce", "armlab", 1120, 736, "east"),
         step([3], "armsolar", "build", "armcom", 584, 1320, "east"),
         step([5], "armsolar", "build", "armcom", 936, 1320, "east"),
         step([4], "armpw", "produce", "armlab", 1120, 736, "east"),
         step([7], "armpw", "produce", "armlab", 1120, 736, "east")]
    return s


def opponent_plan(pressure):
    s = [step([], "armmex", "build", "armcom", 3328, 3328, "west"),
         step([0], "armsolar", "build", "armcom", 3512, 3064, "west"),
         step([1], "armsolar", "build", "armcom", 3160, 3064, "west"),
         step([2], "armlab", "build", "armcom", 2976, 3360, "west")]
    if pressure:
        s += [step([3], "armflea", "produce", "armlab", 2968, 3352, "west"),
              step([3], "armsolar", "build", "armcom", 3512, 2776, "west"),
              step([5], "armsolar", "build", "armcom", 3160, 2776, "west"),
              step([4], "armpw", "produce", "armlab", 2976, 3360, "west"),
              step([7], "armpw", "produce", "armlab", 2976, 3360, "west")]
    else:  # calibration: the same economy, no Produce step at all, so nothing is appended either
        s += [step([3], "armsolar", "build", "armcom", 3512, 2776, "west"),
              step([4], "armsolar", "build", "armcom", 3160, 2776, "west")]
    return s


def build_map():
    m = load(BASE_MAP)
    keep = {tuple(map(int, n)) for n in SIDE_NODES}
    m["metal_nodes"] = [n for n in m["metal_nodes"] if (int(n["x"]), int(n["z"])) in keep]
    m["map_name"] = "ACH pressure-v2 single forward node"
    m["content_hash"] = "synthetic:ach-pressure-v2:"
    body = sha_bytes(json.dumps(m, sort_keys=True).encode())
    m["content_hash"] = "synthetic:ach-pressure-v2:" + body
    return m


def build_case(base, case):
    cfg = copy.deepcopy(base)
    cfg["name"] = f"ACH-1168 {case['id']}"
    cfg["seed"] = case["seed"]
    cfg["max_ticks"] = HORIZON
    cfg["catalog_path"] = "../wind-inputs/catalog.json"
    cfg["map_path"] = MAP.name
    cfg["adaptive_energy"] = {"wind_contract_path": "../wind-inputs/wind-contract.json"}
    cfg["capture_replay"] = case["capture"]
    cfg["investment_limit"] = {"energy": 100000, "metal": INVESTMENT_METAL}
    cfg["plans"] = [builder_plan(), opponent_plan(case["pressure"])]
    econ = cfg["adaptive_economy"]
    econ.update(max_expansions=1, max_defenses=0, max_power_topups=0, safety=dict(SAFETY))
    if case["risk"]:
        econ["risk_priced_continuation"] = True
    else:
        econ.pop("risk_priced_continuation", None)
    return cfg


# ------------------------------------------------------------------ pure effective-plan invariants
DEFENSES = {"armllt", "armhlt", "armrl", "armdl", "armguard"}
PRODUCE = "produce"


def census(jobs, kind=None):
    return [j["definition"] for j in jobs if kind is None or j["kind"] == kind]


def ancestry(jobs, index):
    seen, stack = set(), list(jobs[index]["after"])
    while stack:
        i = stack.pop()
        if i not in seen:
            seen.add(i)
            stack.extend(jobs[i]["after"])
    return seen


def metal_cost(catalog, jobs):
    return sum(catalog[j["definition"]]["metal_cost"] for j in jobs)


def expected_production(case, side):
    if side == 0:
        return ["armck", "armpw", "armpw"]
    return ["armflea", "armpw", "armpw"] if case["pressure"] else []


def check_preview(preview, case, files, catalog, registered=None):
    """Return failure strings; empty means the effective prepared jobs satisfy every pre-run invariant.

    `files` maps map/catalog/wind to the on-disk bytes' sha256. `registered` (optional) is the frozen receipt
    {plan_sha256, early_power, later_power} for this case. Everything is read from the PREVIEW, never from the
    declared plan."""
    fail = []

    def need(cond, text):
        if not cond:
            fail.append(text)
    need(preview.get("schema_version") == 1, "preview schema must be 1")
    inputs = preview.get("inputs", {})
    for key, name in (("map_sha256", "map"), ("catalog_sha256", "catalog"), ("wind_contract_sha256", "wind")):
        need(inputs.get(key) == files[name], f"I1 preview {key} differs from the case input file")
    if registered is not None:
        need(preview.get("plan_sha256") == registered["plan_sha256"], "I8 effective plan_sha256 differs from the registered receipt")
    wind = preview.get("wind", {})
    need(wind.get("contract_applied") is True and wind.get("host_build_allowed") is True, "I7 wind contract not applied/allowed")
    sides = preview.get("sides", [])
    need(len(sides) == 2 and [s.get("side") for s in sides] == [0, 1], "preview needs sides 0 and 1")
    if len(sides) != 2:
        return fail
    for side, record in enumerate(sides):
        boot, host = record["bootstrap_jobs"], record["host_jobs"]
        tag = f"side{side}"
        for i, job in enumerate(boot):
            need(all(0 <= a < i for a in job["after"]), f"I9 {tag} bootstrap job {i} dependency not backward/acyclic")
        # I2 exactly one scripted extractor: the home mex, first, at the public home node.
        mexes = [i for i, j in enumerate(boot) if j["definition"] == "armmex"]
        need(mexes == [0], f"I2 {tag} bootstrap must contain exactly one armmex, at index 0 (got {mexes})")
        if mexes:
            p = boot[0]["position"]
            need((p["x"], p["z"]) == tuple(map(float, FIRST_MEX[side])), f"I2 {tag} first mex is not the public home node")
        need(sum(j["definition"] == "armmex" for j in host) == 1, f"I2 {tag} host queue has another extractor")
        # I3 no LLT/defense job anywhere in the effective plan.
        need(not any(j["definition"] in DEFENSES for j in boot + host), f"I3 {tag} effective plan contains a defense structure")
        # I4 continued production appended nothing, and the limit makes that structural, not accidental.
        need(host == boot, f"I4 {tag} continued_production changed the queue ({len(boot)} -> {len(host)} jobs)")
        if census(boot, PRODUCE):
            slack = INVESTMENT_METAL - metal_cost(catalog, boot)
            need(0 <= slack < AUGMENT_FIRST_METAL, f"I4 {tag} metal slack {slack} does not block the first appended unit")
        # I5 production census.
        need(census(boot, PRODUCE) == expected_production(case, side), f"I5 {tag} production {census(boot, PRODUCE)} != {expected_production(case, side)}")
        # I6 constructor/escort ancestry on side 0; lab on both.
        labs = [i for i, j in enumerate(boot) if j["definition"] == "armlab"]
        need(len(labs) == 1, f"I6 {tag} needs exactly one lab")
        if side == 0 and labs:
            cks = [i for i, j in enumerate(boot) if j["definition"] == "armck"]
            need(len(cks) == 1 and boot[cks[0]]["producer_definition"] == "armlab" and labs[0] in ancestry(boot, cks[0]),
                 "I6 armck must be produced by the lab and depend on it")
            escorts = [i for i, j in enumerate(boot) if j["definition"] == "armpw"]
            need(len(escorts) == 2 and all(cks and cks[0] in ancestry(boot, e) for e in escorts), "I6 escorts must follow the constructor")
        # I7 energy decision recorded and (when registered) identical.
        energy = record.get("energy")
        need(isinstance(energy, dict) and energy.get("wind_build_allowed") is True, f"I7 {tag} energy decision missing/disallowed")
        if registered is not None and isinstance(energy, dict):
            need([energy.get("early_power"), energy.get("later_power")] == [registered["early_power"][side], registered["later_power"][side]],
                 f"I7 {tag} energy opening differs from the registered receipt")
    return fail


def map_checks(m, case_cfg):
    """Pure geometry facts for I10 (one candidate node, genuinely forward, reachable, enemy start outside it)."""
    fail = []
    nodes = sorted((int(n["x"]), int(n["z"])) for n in m["metal_nodes"])
    if nodes != sorted(map(tuple, SIDE_NODES)):
        fail.append(f"I10 map nodes {nodes} are not exactly home0, forward and home1")
    econ = case_cfg["adaptive_economy"]
    start = HOME[0]
    dist = math.hypot(FORWARD[0] - start[0], FORWARD[1] - start[1])
    if not dist > econ["safety"]["home_radius"]:
        fail.append("I10 forward node is inside the home radius, so no forward escort rule applies")
    if econ["max_expansions"] != 1 or econ["max_defenses"] != 0 or econ["max_power_topups"] != 0:
        fail.append("I10 discretionary additions must be max_expansions=1, max_defenses=0, max_power_topups=0")
    return fail


# ------------------------------------------------------------------ outputs
CRITERIA_TEXT = """# ACH-1168 pressure-v2 acceptance criteria (written before any native observation of these cases)

These criteria classify what each case produced. They never retune a case. A case that does not create its
conditions stays recorded as failed and **unsuitable teaching data**; it is not renamed, reseeded, re-planned or
re-run with different inputs. Static fixtures and the pure previews support no pressure, success or learning claim.

## Terms

- *Forward extractor*: the single adaptive expansion (`max_expansions = 1`). It is identified from native evidence only:
  the first side-0 `jobs` entry with `definition == "armmex"` whose `requested_position` is exactly (1920, 768), built by the
  side-0 `armck`. The scripted home mex (job 1, (768, 768)) is never the forward extractor.
- *Unfinished project*: that job's frame is owned by side 0 and its `progress` is strictly increasing across at least two
  consecutive `construction_risk` samples (or two replay samples) before the job reaches a terminal state.
- *Window*: from the first progress sample to the job's terminal tick (completed, canceled, frame destroyed) or the horizon.
- *Pressure*: a side-1 armed unit whose profile weapon envelope (range + position error + body + 32) covers the builder or
  site, observed by the actor with the visibility class recorded (Radar = anonymous, LineOfSight = identified).

## Stage 0: pure, before any native call (must hold for every case; stored preview receipts)

Evaluated on the ACH-1163 schema-1 `--preview` of the exact case file, never on the declared plan:
I1 input hashes equal the case map/catalog/wind files; I2 exactly one scripted extractor per side, at index 0 on the public
home node (so no scripted forward mex exists for rolling_bootstrap to strip); I3 no LLT or other defense job in
bootstrap or host jobs; I4 host jobs equal bootstrap jobs (continued production appended nothing) and the metal limit leaves
less than one `armwar` (270) of slack; I5 production census exactly side 0 = armck, armpw, armpw and side 1 = armflea, armpw,
armpw (pressure cases) or none (calibration); I6 armck is produced by the lab and the two escorts follow it; I7 wind contract
applied and the energy opening equals the registered receipt; I8 `plan_sha256` equals the registered receipt; I9 dependency
graph acyclic; I10 the map exposes exactly home0, the forward node and home1, the forward node is outside `home_radius` and the
only discretionary addition is one expansion. A violation means the case is **not launched**. Enforcement point: `pressure_v2.py launch-check EXE CASE_ID`, a pure preview of the case from
the frozen copy immediately before its native call; a nonzero exit means do not launch.

## Stage 1 gates (native, seed 1168; every field is already emitted by `result.json`/`replay.json`)

- **N1 identity.** Exactly one forward-extractor job exists (definition, position (1920,768), builder armck). None, a different
  node, or a different builder: `unsuitable:no_forward_job` / `forward_job_wrong_identity`.
- **N2 unfinished.** The project satisfies *Unfinished project*. Otherwise `unsuitable:never_progressed`.
- **N3 pressure on the actual project.** Pressure begins after the first progress sample and before the terminal tick, and at
  least one of: a side-1 shot/hit onto the builder or frame (`referee.damage_events` / replay), builder or frame health decreasing
  between consecutive risk rows while pressure is in envelope. Pressure before the first progress sample is `unsuitable:pressure_before_start`;
  none in the window is `unsuitable:pressure_never_arrived`; envelope without any shot is `unsuitable:exposure_without_fire`.
  *Data source.* Progress and health come from `construction_risk` rows when the case emits them (risk-on cases); otherwise from the
  result's `samples` and the forward job's `progress`/`state` at the 1800-tick checkpoints. If those cannot show two progress
  observations, N2 and N3 are reported as `unobserved:no_progress_data` (not `unsuitable`) and the case is excluded from any
  comparison; this is decided from the field presence, never from the outcome. Captured replays add the replay samples.
- **N4 builder/guard pre-attempt.** Recorded without grading: the Operations guard/escort objective for the site (issue tick,
  unit ids, source value), guard-to-site distance at every replay sample from objective start to the terminal tick, whether
  any guard fired and at what range, and builder travel/arrival ticks. A guard that leaves its occupation scope is reported as
  such (see ACH-1164); it is not hidden by a pass.
- **N5 terminal state.** `completed`, `canceled`, `lost` (frame destroyed) or `censored` (still progressing at the horizon),
  with builder alive/lost, abandoned metal and the cancellation reason text. Censored work-in-progress is counted separately
  and is neither success nor failure.
- **N6 zero defects.** `rejected_actions == 0`, `sides[*].rejected == 0`, `sides[*].unresolved == 0`; any defect is `unsuitable:defect`.
- **N7 reporting complete.** Per side: jobs by state, canceled abandoned metal/energy, generated metal/energy and temporal integrals,
  builder-utilization seconds, builder and combat losses from `referee.casualties`, and `economic_decisions` rows for the forward job.

Case-specific:
- **fe-calibration-risk-on** (no side-1 combat): N1, N2, N5, N6, N7 and *no pressure at all*. It shows the forward project can complete
  unmolested under the effective plan and reports its window (first progress tick, terminal tick). Any enemy fire is a defect of the
  calibration. It never supports a risk-policy claim. *Calibration gate:* if N1, N2 and N6 do not all hold with no enemy fire, the
  forward project cannot complete under this plan and both pressure cases are reported as `uninterpretable:calibration_failed` without
  re-planning; the later Stage 1 calls are then not launched.
- **fe-pressure-risk-off** and **fe-pressure-risk-on** (same seed, plans, map, catalog, limit; they differ ONLY in
  `adaptive_economy.risk_priced_continuation`): N1-N7. Each is `conditions_created` only if N1-N3 and N6 hold.

## Attribution rules

1. A risk-policy comparison exists only if BOTH pressure cases are `conditions_created`. Otherwise report each unsuitable reason and stop.
2. The two runs must have identical issued actions and events up to the tick of the first `construction_risk` row of the forward job
   in the risk-on run (compare `events`/`decisions` prefixes; report the first divergence tick). A difference before that tick
   invalidates attribution (hidden coupling).
3. The pressure onset tick (first in-envelope armed contact) may differ between the two runs only after the first divergence tick;
   otherwise they did not face matched pressure.
4. Any improvement is attributed to the risk flag only if it is a terminal-state or loss difference at the forward job after the first
   divergence tick; economy-wide differences are reported but not attributed.
5. One seed pair is a diagnostic, not evidence of benefit.

## Stage 2 (seed 1169, same files except `seed`; no capture) runs ONLY if both Stage 1 pressure cases are `conditions_created`

Compact results only; same gates N1-N3, N5, N6; no edits after Stage 1. If either repeat is unsuitable it is reported as unsuitable.
A call that ends without a `result.json` is reported as `infrastructure_failure`, consumes its call, and is never re-run (no spare call exists).

## What these cases cannot establish

No win-rate, champion or economic-benefit claim from five episodes. No claim that the controller is correct under pressure, no claim that a
guard policy is validated, and no promotion or training. Analytic timing in the report is a design estimate and gates nothing.
Failures remain on record as unsuitable teaching data and are never used to tune another case.
"""


def manifest_object(receipts=None):
    cases = []
    for c in CASE_ROWS:
        row = {"id": c["id"], "config": c["file"], "config_sha256": sha(HERE / c["file"]), "seed": c["seed"],
               "risk_priced_continuation": c["risk"], "side1_combat": c["pressure"], "capture_replay": c["capture"],
               "stage": c["stage"],
               "matched_to": {"fe-pressure-risk-on": "fe-pressure-risk-off",
                              "fe-pressure-risk-on-repeat": "fe-pressure-risk-off-repeat"}.get(c["id"])}
        if receipts and c["id"] in receipts["cases"]:
            row["preview_plan_sha256"] = receipts["cases"][c["id"]]["plan_sha256"]
        cases.append(row)
    return {
        "schema_version": 1,
        "status": "proposal; unregistered; root supplies executable/source hashes and the ledger at registration; no native call made",
        "max_calls": 5, "max_captures": 3, "seeds": [SEED, SEED_REPEAT], "horizon_ticks": HORIZON,
        "stages": {"1": ["fe-calibration-risk-on", "fe-pressure-risk-off", "fe-pressure-risk-on"],
                   "2": {"cases": ["fe-pressure-risk-off-repeat", "fe-pressure-risk-on-repeat"],
                         "runs_only_if": "both stage-1 pressure cases are conditions_created"}},
        "intended_intervention": "adaptive_economy.risk_priced_continuation (the only difference between each matched pair)",
        "acceptance_criteria": {"path": CRITERIA.name, "sha256": sha(CRITERIA)},
        "base_example": {"path": "../expansion/open-protected.json", "sha256": sha(BASE)},
        "map": {"path": MAP.name, "sha256": sha(MAP)},
        "derived_from_map": {"path": "../expansion/open-map.json", "sha256": sha(BASE_MAP)},
        "catalog_sha256": sha(CATALOG), "wind_contract_sha256": sha(WIND),
        "investment_limit": {"metal": INVESTMENT_METAL, "energy": 100000},
        "preview": {"capability": "ach-opening-preview-v1", "receipts": RECEIPTS.name if receipts else None,
                    "executable_sha256": receipts["executable_sha256"] if receipts else None},
        "preserved_prior_cases": {p: sha(EXAMPLES / p) for p in LEGACY_PRIOR_FILES if (EXAMPLES / p).exists()},
        "executable": None, "executable_sha256": None,
        "cases": cases,
        "expectations": [
            "Each matched pair differs only in name and adaptive_economy.risk_priced_continuation; seed, plans, map, catalog and limits are identical.",
            "Stage-0 invariants (acceptance-criteria.md) must hold on each case's effective preview before any native call; a violation means the case is not launched.",
            "Cases are classified only by the pre-written gates; a case that does not create its conditions stays failed and unsuitable teaching data.",
            "Prior ACH-1133/1136 cases and their not_created status are untouched; no outcome of these cases tunes another case.",
            "One native process at a time; no promotion, no training, no claim from static fixtures.",
        ],
    }


def cmd_build():
    base = load(BASE)
    MAP.write_text(dump(build_map()), encoding="utf-8", newline="\n")
    for c in CASE_ROWS:
        (HERE / c["file"]).write_text(dump(build_case(base, c)), encoding="utf-8", newline="\n")
    CRITERIA.write_text(CRITERIA_TEXT, encoding="utf-8", newline="\n")
    receipts = load(RECEIPTS) if RECEIPTS.exists() else None
    MANIFEST.write_text(dump(manifest_object(receipts)), encoding="utf-8", newline="\n")
    print("wrote map,", len(CASE_ROWS), "configs, criteria and manifest")


def catalog():
    return load(CATALOG)["unit_catalog"]


def input_hashes():
    return {"map": sha(MAP), "catalog": sha(CATALOG), "wind": sha(WIND)}


def registered_receipt(receipts, case_id):
    row = receipts["cases"][case_id]
    return {"plan_sha256": row["plan_sha256"], "early_power": row["early_power"], "later_power": row["later_power"]}


def cmd_preview(exe):
    exe = Path(exe).resolve()
    cat = catalog()
    cases, problems = {}, []
    for c in CASE_ROWS:
        out = subprocess.run([str(exe), "--preview", str(HERE / c["file"])], capture_output=True, text=True, timeout=120)
        if out.returncode:
            problems.append(f"{c['id']}: preview failed: {out.stderr.strip()[:200]}")
            continue
        preview = json.loads(out.stdout)
        (HERE / f"preview-{c['id']}.json").write_text(dump(preview), encoding="utf-8", newline="\n")
        found = check_preview(preview, c, input_hashes(), cat)
        problems += [f"{c['id']}: {f}" for f in found]
        cases[c["id"]] = {"plan_sha256": preview["plan_sha256"], "preview": f"preview-{c['id']}.json",
                          "case_sha256": sha(HERE / c["file"]),
                          "early_power": [s["energy"]["early_power"] for s in preview["sides"]],
                          "later_power": [s["energy"]["later_power"] for s in preview["sides"]],
                          "required_initial_jobs": [s["required_initial_jobs"] for s in preview["sides"]]}
    if problems:
        print("\n".join(problems))
        return 1
    RECEIPTS.write_text(dump({"schema_version": 1, "kind": "pure ach-opening --preview receipts; no native call, no World",
                              "executable": str(exe), "executable_sha256": sha(exe), "cases": cases}), encoding="utf-8", newline="\n")
    MANIFEST.write_text(dump(manifest_object(load(RECEIPTS))), encoding="utf-8", newline="\n")
    print("wrote", RECEIPTS.name, "and refreshed the manifest for", len(cases), "cases")
    return 0


def launch_check(exe, case_id, runner=None):
    """Pure pre-launch gate: preview the case from the frozen copy and compare it with the registered receipt.

    Location-independent fields (inputs, wind, sides) must equal the stored preview; plan_sha256 is path-specific
    and is reported as informational. The effective-plan invariants run on the fresh preview.
    """
    row = next((r for r in CASE_ROWS if r["id"] == case_id), None)
    if row is None:
        return 2, [f"unknown case {case_id}"]
    receipts = load(RECEIPTS)
    entry = receipts["cases"][case_id]
    run = runner or (lambda path: subprocess.run([str(Path(exe).resolve()), "--preview", str(path)], capture_output=True, text=True, timeout=120))
    out = run(HERE / row["file"])
    if out.returncode:
        return 1, [f"preview failed: {out.stderr.strip()[:200]}"]
    fresh, stored = json.loads(out.stdout), load(HERE / entry["preview"])
    problems = []
    if entry.get("case_sha256") != sha(HERE / row["file"]):
        problems.append("receipt does not bind the current case bytes (refresh receipts)")
    for key in ("inputs", "wind", "sides"):
        if fresh.get(key) != stored.get(key):
            problems.append(f"fresh preview differs from the registered preview in {key}")
    problems += check_preview(fresh, row, input_hashes(), catalog())
    note = "plan_sha256 equals the registered receipt" if fresh.get("plan_sha256") == entry["plan_sha256"] else "plan_sha256 differs (path-specific; informational)"
    return (1 if problems else 0), problems + [note]


def table():
    cat = catalog()
    d = math.hypot(HOME[1][0] - FORWARD[0], HOME[1][1] - FORWARD[1])
    fw = math.hypot(FORWARD[0] - HOME[0][0], FORWARD[1] - HOME[0][1])
    sp = {u: cat[u]["simulation"]["max_speed"] for u in ("armflea", "armpw", "armck", "armcom")}
    return {
        "forward_distance_from_commander_start": fw,
        "enemy_start_to_forward_distance": d,
        "armck_travel_seconds_to_forward": fw / sp["armck"],
        "armck_mex_build_seconds_at_full_rate": cat["armmex"]["build_time"] / cat["armck"]["build_speed"],
        "armpw_travel_seconds_enemy_start_to_forward": d / sp["armpw"],
        "armflea_travel_seconds_enemy_start_to_forward": d / sp["armflea"],
        "lab_build_seconds_commander_full_rate": cat["armlab"]["build_time"] / cat["armcom"]["build_speed"],
        "armck_production_seconds_at_lab": cat["armck"]["build_time"] / cat["armlab"]["build_speed"],
        "armpw_production_seconds_at_lab": cat["armpw"]["build_time"] / cat["armlab"]["build_speed"],
        "note": "design estimates only, ignore resource limits and routing; the calibration case measures the real window",
    }


def cmd_table():
    for k, v in table().items():
        print(k, "=", v)


# ------------------------------------------------------------------ offline check
class Checker:
    def __init__(self):
        self.failures, self.passed, self.unbound = [], 0, []

    def ok(self, cond, text):
        if cond:
            self.passed += 1
        else:
            self.failures.append(text)

    def eq(self, a, b, text):
        self.ok(a == b, f"{text}: {a!r} != {b!r}")


def strip(cfg, drop):
    x = copy.deepcopy(cfg)
    for path in drop:
        node = x
        for k in path[:-1]:
            node = node[k]
        node.pop(path[-1], None)
    return x


def cmd_check(strict=False):
    c = Checker()
    base, cat, m = load(BASE), catalog(), load(MAP)
    c.eq(m, build_map(), "map file equals its generator")
    c.ok(m["content_hash"].startswith("synthetic:ach-pressure-v2:"), "map content hash label")
    cfgs = {}
    for row in CASE_ROWS:
        path = HERE / row["file"]
        c.ok(path.exists(), f"missing {row['file']}")
        if not path.exists():
            continue
        cfg = load(path)
        cfgs[row["id"]] = cfg
        c.eq(cfg, build_case(base, row), f"{row['id']} equals its generator")
        c.eq(cfg["starts"], base["starts"], f"{row['id']} commander starts unchanged")
        for failure in map_checks(m, cfg):
            c.ok(False, f"{row['id']} {failure}")
        for key in ("catalog_path", "map_path"):
            c.ok((HERE / cfg[key]).resolve().exists(), f"{row['id']} {key} unresolved")
        c.eq((HERE / cfg["catalog_path"]).resolve(), CATALOG.resolve(), f"{row['id']} catalog is the real opening catalog")
        for side in (0, 1):
            plan = cfg["plans"][side]
            c.ok(plan[0]["definition"] == "armmex", f"{row['id']} side{side} must start with a mex")
            c.ok(all(all(0 <= a < i for a in s["after"]) for i, s in enumerate(plan)), f"{row['id']} side{side} dependency not backward")
            c.ok(all(s["producer_definition"] in cat and s["definition"] in cat[s["producer_definition"]]["build_options"] for s in plan),
                 f"{row['id']} side{side} producer cannot make a definition")
            c.ok(not any(s["definition"] in DEFENSES for s in plan), f"{row['id']} side{side} scripted defense")
            c.ok(sum(s["definition"] == "armmex" for s in plan) == 1, f"{row['id']} side{side} scripted extra mex")
    if len(cfgs) == len(CASE_ROWS):
        off, on = cfgs["fe-pressure-risk-off"], cfgs["fe-pressure-risk-on"]
        drop = [("name",), ("adaptive_economy", "risk_priced_continuation")]
        c.eq(strip(off, drop), strip(on, drop), "off/on pair differs only in name and risk flag")
        c.ok("risk_priced_continuation" not in off["adaptive_economy"], "risk-off omits the flag")
        c.ok(on["adaptive_economy"]["risk_priced_continuation"] is True, "risk-on sets the flag")
        roff, ron = cfgs["fe-pressure-risk-off-repeat"], cfgs["fe-pressure-risk-on-repeat"]
        c.eq(strip(roff, drop), strip(ron, drop), "repeat pair differs only in name and risk flag")
        c.eq(strip(off, drop + [("seed",), ("capture_replay",)]), strip(roff, drop + [("seed",), ("capture_replay",)]), "repeat differs only in seed/capture")
        cal = cfgs["fe-calibration-risk-on"]
        c.eq(cal["plans"][0], on["plans"][0], "calibration builder plan identical to the pressure cases")
        c.eq(strip(cal, [("name",), ("plans",)]), strip(on, [("name",), ("plans",)]), "calibration differs from risk-on only in side-1 plan")
        c.ok(not any(s["kind"] == PRODUCE for s in cal["plans"][1]), "calibration side 1 has no Produce step")
        c.eq([s["definition"] for s in on["plans"][1] if s["kind"] == PRODUCE], ["armflea", "armpw", "armpw"], "harasser production")
    # stored previews and receipts
    if RECEIPTS.exists():
        receipts = load(RECEIPTS)
        for row in CASE_ROWS:
            entry = receipts["cases"].get(row["id"])
            c.ok(entry is not None, f"no preview receipt for {row['id']}")
            if entry is None:
                continue
            preview = load(HERE / entry["preview"])
            c.eq(preview["plan_sha256"], entry["plan_sha256"], f"{row['id']} stored preview matches its receipt")
            if "case_sha256" in entry:
                c.eq(entry["case_sha256"], sha(HERE / row["file"]), f"{row['id']} receipt binds the current case bytes")
            else:
                c.unbound.append(f"{row['id']}: receipt has no case_sha256; refresh with `preview EXE` from the frozen executable")
            for failure in check_preview(preview, row, input_hashes(), cat, registered_receipt(receipts, row["id"])):
                c.ok(False, f"{row['id']} {failure}")
    else:
        c.failures.append("preview-receipts.json missing (run `preview EXE` with the frozen preview executable)")
    c.eq(CRITERIA.read_text(encoding="utf-8"), CRITERIA_TEXT, "acceptance criteria file equals its source")
    c.eq(load(MANIFEST), manifest_object(load(RECEIPTS) if RECEIPTS.exists() else None), "manifest matches current files and hashes")
    for rel, digest in load(MANIFEST).get("preserved_prior_cases", {}).items():
        c.eq(sha(EXAMPLES / rel), digest, f"prior case {rel} unchanged")
    if strict:
        c.failures += [f"UNBOUND {u}" for u in c.unbound]
    print(f"passed {c.passed} checks, {len(c.failures)} failures, {len(c.unbound)} unbound receipts")
    for f in c.failures:
        print("FAIL:", f)
    for u in c.unbound:
        print("UNBOUND:", u)
    return 1 if c.failures else 0


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "check"
    if cmd == "build":
        cmd_build()
    elif cmd == "preview" and len(sys.argv) == 3:
        sys.exit(cmd_preview(sys.argv[2]))
    elif cmd == "table":
        cmd_table()
    elif cmd == "check":
        sys.exit(cmd_check(strict="--strict" in sys.argv[2:]))
    elif cmd == "launch-check" and len(sys.argv) == 4:
        code, notes = launch_check(sys.argv[2], sys.argv[3])
        print(chr(10).join(notes))
        sys.exit(code)
    else:
        print(__doc__)
        sys.exit(2)
