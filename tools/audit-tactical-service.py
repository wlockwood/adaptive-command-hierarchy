#!/usr/bin/env python3
"""Offline ACH capture scorecard. Reads captures/catalog; writes analysis only.

Launches are positive per-weapon counter deltas, never hits. Shared contacts
are legal side observations; referee geometry is diagnostic only. Null means
unavailable, not zero. No simulation, training, reward or mission changes.
"""
import argparse
from collections import Counter, defaultdict
from itertools import combinations
import hashlib
import json
import math
from pathlib import Path


def cost_vector(definition, catalog):
    entry = catalog.get(definition, {})
    return {r: entry.get(r + "_cost") for r in ("metal", "energy")}


def sum_costs(vectors):
    vectors = list(vectors)
    return {r: None if any(v.get(r) is None for v in vectors)
            else sum(v[r] for v in vectors) for r in ("metal", "energy")}


def intervals(ticks):
    """Inclusive runs of observed consecutive ticks; never bridge sampling gaps."""
    result = []
    for tick in ticks:
        if result and tick == result[-1][1] + 1:
            result[-1][1] = tick
        else:
            result.append([tick, tick])
    return result


def actor(frame, side):
    return next((a for a in frame.get("actors", []) if a.get("side") == side), None)


def referee_units(frame):
    return frame.get("referee", {}).get("units")


def distance(a, b):
    if a.get("position") is None or b.get("position") is None:
        return None
    p, q = a["position"], b["position"]
    if any(c not in p or c not in q for c in ("x", "z")):
        return None
    return math.hypot(p["x"] - q["x"], p["z"] - q["z"])


def analyze(replay, catalog, side=0, window_ticks=30):
    frames = replay["frames"]
    if not frames or window_ticks < 1:
        raise ValueError("Nonempty frames and positive window_ticks required")
    ticks = [f["tick"] for f in frames]
    if any(b <= a for a, b in zip(ticks, ticks[1:])):
        raise ValueError("Frame ticks must strictly increase")
    rosters = [referee_units(f) for f in frames]
    complete_rosters = all(r is not None for r in rosters)
    first_roster, final_roster = rosters[0], rosters[-1]
    initial = {str(u["id"]): u for u in (first_roster or []) if u.get("side") == side}
    final_ids = {str(u["id"]) for u in (final_roster or [])}
    seen = {}
    for roster in rosters:
        for u in roster or []:
            if u.get("side") == side:
                seen.setdefault(str(u["id"]), u)
    units = []
    exact_launch_ticks = defaultdict(set)
    bracketed = False
    counters_complete = complete_rosters
    for uid, original in sorted(seen.items()):
        launches, present, exposure, exposure_unknown = [], [], [], []
        previous, previous_tick = None, None
        counter_missing, discontinuities = 0, 0
        first_absent, last_seen_tick = None, None
        health_samples = []
        for f, roster in zip(frames, rosters):
            tick = f["tick"]
            u = next((u for u in roster or [] if str(u["id"]) == uid), None)
            if u is None:
                if roster is not None and last_seen_tick is not None and first_absent is None:
                    first_absent = {"after_tick": last_seen_tick, "by_tick": tick}
                previous, previous_tick = None, None
                continue
            present.append(tick)
            last_seen_tick = tick
            health_samples.append([tick, u.get("health")])
            shots = u.get("shots_fired")
            if shots is None or any(s is None for s in shots):
                counter_missing += 1
                previous, previous_tick = None, None
            else:
                if previous is not None:
                    if len(shots) != len(previous) or any(b < a for a, b in zip(previous, shots)):
                        discontinuities += 1
                    else:
                        for weapon, (a, b) in enumerate(zip(previous, shots)):
                            if b > a:
                                exact = tick if tick == previous_tick + 1 else None
                                launches.append(dict(after_tick=previous_tick, by_tick=tick,
                                                     exact_tick=exact, weapon=weapon, count=b-a))
                                if exact is None:
                                    bracketed = True
                                else:
                                    exact_launch_ticks[tick].add(uid)
                previous, previous_tick = list(shots), tick
            enemies = [e for e in roster or [] if e.get("side") != side]
            ranges = [(distance(u, e), e.get("range")) for e in enemies]
            if any(d is not None and r is not None and r > 0 and d <= r for d, r in ranges):
                exposure.append(tick)
            elif any(d is None or r is None for d, r in ranges):
                exposure_unknown.append(tick)
        complete_counter = counter_missing == 0 and discontinuities == 0 and complete_rosters
        counters_complete &= complete_counter
        definition = original.get("definition")
        final_unit = next((u for u in final_roster or [] if str(u["id"]) == uid), None)
        final_health = final_unit.get("health") if final_unit is not None else None
        final_max_health = final_unit.get("max_health") if final_unit is not None else None
        units.append({"id": uid, "definition": definition,
                      "recorded_role": original.get("role"),
                      "catalog_cost": cost_vector(definition, catalog),
                      "catalog_sight_distance": catalog.get(definition, {}).get("sight_distance"),
                      "initial_health": original.get("health"), "initial_range": original.get("range"),
                      "initial_roster": uid in initial,
                      "present_samples": len(present), "present_intervals": intervals(present),
                      "first_absent": first_absent,
                      "removed_at_end": uid not in final_ids if final_roster is not None else None,
                      "last_recorded_health": health_samples[-1][1],
                      "final_health": final_health,
                      "final_max_health": final_max_health,
                      "final_health_fraction": final_health / final_max_health
                          if final_health is not None and final_max_health is not None and final_max_health > 0 else None,
                      "first_observed_health_decrease_tick": next((b[0] for a, b in zip(health_samples, health_samples[1:])
                          if a[1] is not None and b[1] is not None and b[1] < a[1]), None),
                      "launches": launches, "counter_missing_samples": counter_missing,
                      "counter_discontinuities": discontinuities,
                      "observed_launch_count": sum(e["count"] for e in launches) if complete_counter else None,
                      "known_launch_count_lower_bound": sum(e["count"] for e in launches),
                      "geometric_enemy_range_samples": len(exposure),
                      "geometric_enemy_range_intervals": intervals(exposure),
                      "geometric_unknown_samples": len(exposure_unknown)})
    contacts = defaultdict(lambda: defaultdict(list))
    contact_missing, no_los = [], []
    for f in frames:
        a = actor(f, side)
        if a is None or a.get("contacts") is None:
            contact_missing.append(f["tick"])
            continue
        cs = a["contacts"]
        if not any(c.get("visibility") == "line_of_sight" for c in cs):
            no_los.append(f["tick"])
        for c in cs:
            contacts[str(c["id"])][c.get("visibility", "unknown")].append(f["tick"])
    contact_rows = []
    for cid, states in sorted(contacts.items()):
        los = states.get("line_of_sight", [])
        contact_rows.append({"id": cid, "first_los_tick": los[0] if los else None,
                             "los_samples": len(los), "los_intervals": intervals(los),
                             "states": {s: intervals(ts) for s, ts in states.items()}})
    pairs = defaultdict(list)
    windows = defaultdict(set)
    singleton_ticks = defaultdict(list)
    for tick, ids in sorted(exact_launch_ticks.items()):
        windows[(tick-ticks[0]) // window_ticks].update(ids)
        for pair in combinations(sorted(ids), 2):
            pairs[pair].append(tick)
        if len(ids) == 1:
            singleton_ticks[next(iter(ids))].append(tick)
    exact_participation = not bracketed and counters_complete
    before_other = []
    if exact_participation:
        for u in units:
            for other in units:
                if u["id"] == other["id"] or not other["launches"]:
                    continue
                first_other = other["launches"][0]["exact_tick"]
                earlier = [e for e in u["launches"] if e["exact_tick"] < first_other]
                if earlier:
                    before_other.append({"unit": u["id"], "other_unit": other["id"],
                                         "other_first_launch_tick": first_other,
                                         "launch_count_before": sum(e["count"] for e in earlier),
                                         "first_launch_tick": earlier[0]["exact_tick"],
                                         "last_launch_tick_before": earlier[-1]["exact_tick"]})
    removed = [u for uid, u in initial.items() if uid not in final_ids]
    return {
        "schema_version": 1, "side": side,
        "sampling": {"first_tick": ticks[0], "last_tick": ticks[-1], "frames": len(frames),
                     "declared_stride": replay.get("sample_stride"),
                     "ticks_per_second": replay.get("ticks_per_second"),
                     "all_adjacent_ticks": all(b == a+1 for a,b in zip(ticks,ticks[1:])),
                     "missing_referee_frames": sum(r is None for r in rosters)},
        "historical_summary_unchanged": replay.get("summary"),
        "resource_roster": {"initial_cost": sum_costs(cost_vector(u.get("definition"), catalog) for u in initial.values()) if first_roster is not None else None,
                            "removed_initial_ids": [str(u["id"]) for u in removed] if first_roster is not None and final_roster is not None else None,
                            "removed_cost": sum_costs(cost_vector(u.get("definition"), catalog) for u in removed) if first_roster is not None and final_roster is not None else None,
                            "final_roster_cost": sum_costs(cost_vector(u.get("definition"), catalog) for u in (final_roster or []) if u.get("side") == side) if final_roster is not None else None},
        "units": units,
        "shared_contacts": {"missing_samples": len(contact_missing),
                            "frames_without_los": len(no_los) if not contact_missing else None,
                            "no_los_intervals": intervals(no_los), "contacts": contact_rows},
        "launch_participation": {"window_ticks": window_ticks,
            "exact_timing_complete": exact_participation,
            "launches_before_other_first_launch": before_other if exact_participation else None,
            "same_tick_pairs": [{"units": list(k), "ticks": v} for k,v in sorted(pairs.items())] if exact_participation else None,
            "windows": [{"from_tick": ticks[0]+k*window_ticks,
                         "through_tick": min(ticks[-1], ticks[0]+(k+1)*window_ticks-1),
                         "units": sorted(ids)} for k,ids in sorted(windows.items())],
            "singleton_launch_intervals": {uid: intervals(ts) for uid,ts in singleton_ticks.items()},
            "qualification": "Windows and singleton intervals use exact observed launch ticks only. A singleton means no other own launch that tick; reload or flight time is not tactical absence."},
        "unavailable": {"per_unit_inflicted_resource_damage": None,
                        "per_observer_marginal_information": None,
                        "future_information_service_value": None,
                        "actual_target_specific_fire_support": None,
                        "expected_resource_loss_risk": None},
        "definitions": {
            "resource_roster": "Initial IDs absent from final complete referee roster, counted once at frozen catalog build cost; removal is not attributed to a killer. Does not value partial damage, reclaim or reinforcements lost between samples. Check summary combat losses separately from factory loss.",
            "launch": "Positive adjacent recorded per-weapon cumulative shots_fired delta. (after_tick, by_tick] is exact only for consecutive ticks. Initial nonzero counters are not credited; missing/reset counters break the chain. A launch is not a hit, kill, target selection or useful damage.",
            "contacts": "Side actor shared visibility enum; line_of_sight only is current LOS. Remembered/ghost/radar are distinct. Inclusive consecutive observed tick runs; sampling gaps are not continuity. First LOS is one discovery per ID, not repeat credit or observer attribution.",
            "exposure": "Referee-only horizontal center distance <= any live enemy's positive recorded range. This is a geometric exposure diagnostic, not actual LOS, native firing eligibility, received fire or probability of loss; do not pass hidden enemy state to actors.",
            "roles": "No role inferred from unit ID, cost or catalog name. Recon, economic raid and screening require explicit parent-issued assignments; old captures' combat role is retained.",
            "missing": "Null/unavailable is distinct from measured zero; launch lower bounds and known intervals may be partial."}}


def read_json(path):
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", nargs="*", type=Path,
                        default=[Path("runs/ach-1030/baseline"), Path("runs/ach-1030/candidate")])
    parser.add_argument("--catalog", type=Path, default=Path("examples/bar-extended-platoons/inputs/catalog.json"))
    parser.add_argument("--side", type=int, choices=(0, 1), default=0)
    parser.add_argument("--window-ticks", type=int, default=30)
    parser.add_argument("--output", type=Path, help="Optional JSON output under runs/ach-1035; otherwise stdout")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    output = args.output.resolve() if args.output else None
    if output and not output.is_relative_to((root / "runs/ach-1035").resolve()):
        parser.error("Analysis output must stay under runs/ach-1035")
    catalog = read_json(args.catalog)["unit_catalog"]
    result = {"catalog": {"path": str(args.catalog), "sha256": sha256(args.catalog)}, "captures": []}
    for capture in args.captures:
        paths = {name: capture / name for name in ("replay.json", "manifest.json", "decisions.jsonl")}
        replay = read_json(paths["replay.json"])
        manifest = read_json(paths["manifest.json"])
        score = analyze(replay, catalog, args.side, args.window_ticks)
        score["source"] = {"capture": str(capture), "sha256": {k: sha256(p) for k,p in paths.items()},
                           "catalog_fingerprint_from_manifest": manifest.get("catalog_fingerprint"),
                           "configuration_catalog_path": manifest.get("configuration", {}).get("catalog_path"),
                           "seed": replay.get("seed"), "build": manifest.get("build"),
                           "scouting_configuration": manifest.get("configuration", {}).get("bots", [{}])[args.side].get("scouting"),
                           "scout_assignments": manifest.get("configuration", {}).get("scout_assignments"),
                           "decision_side_samples": dict(Counter(str(json.loads(line).get("side")) for line in paths["decisions.jsonl"].read_text(encoding="utf-8").splitlines() if line.strip()))}
        result["captures"].append(score)
    encoded = json.dumps(result, indent=2, allow_nan=False) + "\n"
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(encoded, encoding="utf-8")
        print(output)
    else:
        print(encoded, end="")


if __name__ == "__main__":
    main()
