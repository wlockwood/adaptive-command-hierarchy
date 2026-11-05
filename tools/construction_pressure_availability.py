"""Internal evidence engine for pressure_availability.py schema v2.

Consumes NEW normalized evidence plus exact pinned catalog bytes. No simulator,
actor control, legacy verdict import, inferred hit or counterfactual outcome.
Closing-threat availability is explicitly conditional on continued observed
approach under a prospectively pinned public-route/reach model.
"""
from __future__ import annotations

import copy
import hashlib
import json
import math
import struct

from armed_support import _weapon_fact


def _number(v):
    return type(v) in (int, float) and math.isfinite(v) and v >= 0


def _positive_id(v):
    return type(v) is int and v > 0


def _point(p):
    return isinstance(p, list) and len(p) == 2 and all(
        type(x) in (int, float) and math.isfinite(x) for x in p)


def _sha(value):
    return isinstance(value, str) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def _f32_radius(point):
    """Half-ULP capture quantization disk; no outcome-fitted speed tolerance."""
    errors = []
    for value in point:
        try:
            bits = struct.unpack('>I', struct.pack('>f', abs(value)))[0]
            decoded = struct.unpack('>f', struct.pack('>I', bits))[0]
            adjacent = struct.unpack('>f', struct.pack('>I', bits + 1))[0]
        except (OverflowError, struct.error):
            return None
        if decoded != abs(value) or not math.isfinite(adjacent):
            return None
        errors.append((adjacent - decoded) / 2)
    return math.hypot(*errors)


def _key(key):
    fields = {"side", "job", "project", "frame", "builder", "builder_owner", "builder_epoch"}
    return (isinstance(key, dict) and set(key) == fields and type(key["side"]) is int
            and key["side"] in (0, 1) and key["frame"] != key["builder"]
            and all(_positive_id(key[f]) for f in fields - {"side"}))


def _project_current(p):
    tick, terminal = p.get("tick"), p.get("terminal_tick")
    return (_key(p.get("key")) and p.get("observed_key") == p["key"]
            and type(tick) is int and type(p.get("first_progress_tick")) is int
            and 0 <= p["first_progress_tick"] < tick
            and _number(p.get("progress")) and 0 < p["progress"] < 1
            and p.get("frame_live") is True and p.get("builder_live") is True
            and _point(p.get("frame_position")) and _point(p.get("builder_position"))
            and (terminal is None or (type(terminal) is int and tick < terminal)))


def _source(t, p, catalog):
    if (not _positive_id(t.get("unit")) or type(t.get("side")) is not int or t.get("side") not in (0, 1)
            or t.get("side") == p["key"]["side"] or t.get("alive") is not True
            or t.get("visibility") != "line_of_sight" or t.get("observed_at") != p["tick"]
            or t.get("position_error") != 0 or not _point(t.get("position"))
            or t.get("target") not in (p["key"]["frame"], p["key"]["builder"])):
        return "unknown", "legal_contact_or_exact_target_unknown", None
    profile = catalog.get("unit_catalog", {}).get(t.get("identity"))
    sim = profile.get("simulation") if isinstance(profile, dict) else None
    if not isinstance(sim, dict) or not isinstance(sim.get("weapons"), list):
        return "unknown", "source_weapon_or_movement_missing", None
    if not _number(sim.get("max_speed")) or (sim["max_speed"] > 0 and not profile.get("movement_class")):
        return "unknown", "source_movement_missing", None
    if not sim["weapons"]:
        return "not_available_currently", "source_explicitly_unarmed", None
    index = t.get("weapon")
    if type(index) is not int or not 0 <= index < len(sim["weapons"]):
        return "unknown", "source_weapon_missing", None
    status, reach, reason = _weapon_fact(sim["weapons"][index])
    if status != "eligible":
        return ("not_available_currently" if status == "rejected" else "unknown"), reason, None
    return "eligible", reason, (profile, sim, reach)


def _instant(t, p, source):
    gate = t.get("fire_gate", {})
    required = ("supported_range_model", "ready", "target_compatible", "bearing", "fire_path")
    if (gate.get("observed_at") != p["tick"] or any(gate.get(k) is None for k in required)
            or not _number(gate.get("effective_range"))):
        return "unknown", "current_native_fire_gates_unknown"
    if any(gate.get(k) is not True for k in required):
        return "not_available_currently", "current_native_fire_gate_closed"
    at = p["frame_position"] if t["target"] == p["key"]["frame"] else p["builder_position"]
    if math.dist(t["position"], at) > gate["effective_range"]:
        return "not_available_currently", "outside_current_effective_reach"
    return "available", "current_legal_supported_fire_opportunity; no_shot_or_hit_implied"


def _closing(t, p, source, criteria):
    proof = t.get("closing")
    if not isinstance(proof, dict):
        return "unknown", "predicted_only_or_missing_complete_route"
    if criteria.get("required_closing_witness") and proof.get("witness") != criteria["required_closing_witness"]:
        return "unknown", "declared_episode_closing_witness_missing"
    profile, sim, reach = source
    tick = p["tick"]
    interval, path = proof.get("reach_interval_ticks"), proof.get("path")
    previous_tick, previous = proof.get("previous_tick"), proof.get("previous_position")
    at = p["frame_position"] if t["target"] == p["key"]["frame"] else p["builder_position"]
    endpoint = at
    station = proof.get("witness") == "approach_station_v1"
    if "witness" in proof:
        endpoint = proof.get("attack_station")
        if (not station or not _point(endpoint) or endpoint == at
                or proof.get("target_position") != at
                or proof.get("target_body_included") is not True
                or proof.get("known_body_inventory_complete") is not True
                or proof.get("unknown_heading_method") != "worst_turn_stop_disk_v1"
                or proof.get("position_encoding") != "native_f32"
                or not _sha(proof.get("map_sha256"))
                or proof.get("catalog_sha256") != criteria["catalog_sha256"]
                or proof.get("source_unit") != t["unit"] or proof.get("target_unit") != t["target"]
                or proof.get("fire_opportunity") != "unknown"
                or proof.get("future_public_fire_path_compatible") is not True
                or proof.get("fire_path_model") != "positive_gravity_arc_above_clear_chord_v1"
                or not _number(proof.get("native_effective_range"))
                or math.dist(endpoint, at) > proof["native_effective_range"]):
            return "unknown", "approach_station_witness_binding_or_range_missing"
    if (proof.get("observed_at") != tick or proof.get("model_sha256") != criteria["reach_model_sha256"]
            or proof.get("source") != "actor_public_route" or proof.get("complete_path") is not True
            or proof.get("path_clear") is not True or proof.get("target_compatible") is not True
            or proof.get("movement_class") != profile.get("movement_class")
            or proof.get("target_key") != p["key"]
            or proof.get("bound_basis") != "conditional_observed_approach"
            or not isinstance(path, list) or not 2 <= len(path) <= 256
            or not all(_point(x) for x in path) or path[0] != t["position"] or path[-1] != endpoint
            or type(previous_tick) is not int or not 0 < tick - previous_tick <= criteria["max_frame_gap_ticks"]
            or not _point(previous) or sim["max_speed"] <= 0
            or proof.get("previous_unit") != t["unit"] or proof.get("previous_identity") != t["identity"]
            or proof.get("previous_visibility") != "line_of_sight" or proof.get("previous_position_error") != 0
            or not isinstance(interval, list) or len(interval) != 2
            or not all(_number(x) for x in interval) or not 0 <= interval[0] <= interval[1] <= criteria["horizon_ticks"]
            or not _number(proof.get("valid_until")) or proof["valid_until"] < tick + interval[1]):
        return "unknown", "complete_current_route_motion_or_reach_contract_missing"
    observed_speed = math.dist(previous, t["position"]) * criteria["ticks_per_second"] / (tick - previous_tick)
    previous_distance, current_distance = math.dist(previous, at), math.dist(t["position"], at)
    if station:
        radii = [_f32_radius(x) for x in (previous, t["position"])]
        if any(r is None for r in radii):
            return "unknown", "declared_native_f32_position_encoding_invalid"
        uncertainty = sum(radii)
        observed_speed = max(0, math.dist(previous, t["position"]) - uncertainty) * criteria["ticks_per_second"] / (tick - previous_tick)
        previous_distance -= uncertainty
    if not (0 < observed_speed <= sim["max_speed"] and previous_distance > current_distance):
        return "unknown", "actual_closing_motion_not_established"
    path_length = sum(math.dist(a, b) for a, b in zip(path, path[1:]))
    optimistic_lower = (path_length if station else max(0, path_length - reach)) / sim["max_speed"] * criteria["ticks_per_second"]
    if interval[1] < optimistic_lower:
        return "unknown", "reach_interval_contradicts_source_speed_and_route"
    return "available", "credible_closing_threat_conditional_on_continued_observed_approach"


def _aggregate(rows, scope):
    statuses = [r["status"] for r in rows]
    status = ("available" if "available" in statuses else
              "not_available_currently" if statuses and all(s == "not_available_currently" for s in statuses)
              else "unknown")
    return {"status": status, "scope": scope, "threats": rows}


def _native_application_status(doc, response):
    """One receipt/lifecycle check shared by correlated and unattributed responses."""
    p = doc["project"]
    applied, proposal = response.get("applied_tick"), response.get("proposal")
    acknowledged = response.get("acknowledged_proposal")
    if (response.get("accepted") is not True or not _positive_id(proposal)
            or not _positive_id(acknowledged) or acknowledged != proposal
            or type(applied) is not int or type(p.get("tick")) is not int
            or not p["tick"] <= applied <= p["tick"] + doc["criteria"]["horizon_ticks"]):
        return "unknown_native_application"
    if response.get("kind") == "cancel":
        if (p.get("terminal_state") != "canceled" or type(p.get("terminal_tick")) is not int
                or p["terminal_tick"] != applied):
            return "unknown_cancellation_lifecycle"
    elif response.get("kind") != "retreat":
        return "unknown_other_response"
    return "accepted"


def _response(doc, available):
    p, response = doc["project"], doc.get("response")
    if not isinstance(response, dict):
        return {"status": "unknown_response_not_recorded"}
    if response.get("key") != p.get("key") or response.get("decision_tick") != p.get("tick"):
        return {"status": "unknown_response_identity"}
    if response.get("reason") == "unknown_exact_threat_attribution":
        application = _native_application_status(doc, response)
        return {"status": "unknown_threat_correlation",
                "native_acceptance_recorded_separately": application == "accepted",
                "native_application_status": application}
    if response.get("reason") != "observed_armed_pressure":
        return {"status": "unknown_unrelated_reason"}
    if not available.intersection(response.get("threat_ids", [])):
        return {"status": "unknown_threat_correlation"}
    application = _native_application_status(doc, response)
    if application != "accepted":
        return {"status": application}
    applied, proposal = response["applied_tick"], response["proposal"]
    if response.get("kind") == "cancel":
        return {"status": "confirmed_pressure_cancel", "applied_tick": applied, "proposal": proposal}
    return {"status": "confirmed_pressure_retreat", "applied_tick": applied, "proposal": proposal}


def _channels(doc):
    p = doc["project"]
    key, terminal = p["key"], p.get("terminal_tick")
    channels = {name: dict(before_terminal=0, after_terminal=0, unknown_shooter=0,
                           unknown_target=0, complete=doc.get("events_complete") is True)
                for name in ("launches", "attributed_hits", "hp_loss")}
    uncertain = set()
    enemy_ids = {t.get("unit") for t in doc.get("threats", [])
                 if t.get("side") == 1 - key["side"] and _positive_id(t.get("unit"))}
    for e in doc.get("events", []):
        kind, tick = e.get("kind"), e.get("tick")
        if type(tick) is not int or tick < p["first_progress_tick"]:
            continue
        if (e.get("target") == key["frame"] and terminal is not None and tick > terminal
                and p.get("terminal_state") in ("canceled", "lost")):
            uncertain.add("removed_frame_event")
            continue
        if terminal is not None and tick == terminal:
            uncertain.add("terminal_tick_order_unknown")
            continue
        channel = None
        if kind == "launch" and e.get("source") == "native_launch":
            channel = "launches"
        elif (kind == "hit" and e.get("source") == "native_attributed_hit"
              and _positive_id(e.get("shooter")) and e.get("shooter") in enemy_ids
              and e.get("target") in (key["builder"], key["frame"])):
            channel = "attributed_hits"
        elif (kind == "hp_loss" and e.get("source") == "native_target_hp"
              and _number(e.get("amount")) and e["amount"] > 0
              and e.get("target") in (key["builder"], key["frame"])):
            channel = "hp_loss"
        else:
            uncertain.add("missing_event_attribution_or_source")
        if channel is not None:
            row = channels[channel]
            row["after_terminal" if terminal is not None and tick > terminal else "before_terminal"] += 1
            row["unknown_shooter"] += not _positive_id(e.get("shooter"))
            row["unknown_target"] += e.get("target") not in (key["builder"], key["frame"])
    return channels, sorted(uncertain)


def analyze(doc, catalog_bytes):
    """Evaluate prospective normalized evidence without modifying it or old rules.

    Route/fire witnesses must come from pinned passive legal adapters. This
    consumer validates consistency; hashes do not prove those assertions true.
    No default distance margin, reaction horizon or outcome-fitted threshold.
    """
    c, p = doc.get("criteria", {}), doc.get("project", {})
    if (doc.get("schema_version") != 1 or not isinstance(c.get("contract_id"), str)
            or not c["contract_id"] or type(c.get("horizon_ticks")) is not int
            or not 1 <= c["horizon_ticks"] <= 9000 or type(c.get("max_frame_gap_ticks")) is not int
            or not 1 <= c["max_frame_gap_ticks"] <= c["horizon_ticks"]
            or not _number(c.get("ticks_per_second")) or c["ticks_per_second"] <= 0
            or not _sha(c.get("reach_model_sha256")) or not _sha(c.get("catalog_sha256"))
            or hashlib.sha256(catalog_bytes).hexdigest() != c["catalog_sha256"]
            or not _key(p.get("key")) or len(doc.get("threats", [])) > 128
            or len(doc.get("events", [])) > 4096):
        raise ValueError("invalid prospective contract, identity, bounds or catalog pin")
    catalog = json.loads(catalog_bytes)
    if "closing_witness_contract" in doc:
        if doc["closing_witness_contract"] != "approach_station_v1":
            raise ValueError("unsupported declared closing witness contract")
        c = dict(c, required_closing_witness=doc["closing_witness_contract"])
    instant, closing = [], []
    valid = _project_current(p)
    threat_ids = [t.get("unit") for t in doc.get("threats", [])]
    if len(set(threat_ids)) != len(threat_ids):
        raise ValueError("conflicting duplicate threat evidence")
    for t in doc.get("threats", []):
        status, reason, source = (_source(t, p, catalog) if valid else
                                  ("unknown", "exact_current_owned_unfinished_project_unknown", None))
        i, r = (_instant(t, p, source) if source else (status, reason))
        instant.append(dict(unit=t.get("unit"), target=t.get("target"), status=i, reason=r))
        i, r = (_closing(t, p, source, c) if source else (status, reason))
        closing.append(dict(unit=t.get("unit"), target=t.get("target"), status=i, reason=r,
                            current_readiness=t.get("fire_gate", {}).get("ready")))
    channels, uncertainties = _channels(doc)
    available = {r["unit"] for r in instant + closing if r["status"] == "available"}
    return dict(schema_version=1, kind="construction-pressure-availability", contract_id=c["contract_id"],
                instantaneous_fire_opportunity=_aggregate(instant, "current physical fire gates; no launch/hit implied"),
                credible_closing_threat=_aggregate(closing, "conditional approach under pinned public-route/reach model"),
                response=_response(doc, available), channels=channels, uncertainties=uncertainties,
                predicted_reach=[dict(unit=t.get("unit"), tick=t["predicted_reach_tick"], status="prediction_only")
                                 for t in doc.get("threats", []) if "predicted_reach_tick" in t],
                outcomes=copy.deepcopy(doc.get("outcomes", {})),
                legacy_verdict="not_read_or_modified", native_calls=0)


if __name__ == "__main__":
    raise SystemExit("Internal engine. Use tools/pressure_availability.py with a schema v2 contract.")
