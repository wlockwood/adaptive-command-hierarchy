#!/usr/bin/env python3
"""Public construction-pressure analysis entry point (ACH-1224).

Schema v2 is the recommended prospective protocol: exact current fire and
conditional closing-threat classes, pinned source facts and native receipts.
Schema v1 is historical nominal geometry ONLY, always nonqualifying; old
diagnostic verdict names are prefixed historical_nominal.

The strict family in construction_pressure_evidence.py asks one question: was the unfinished project hit
before its own terminal event?  A correct early cancellation ends that window before the first shot, so the
strict gate can erase the very pressure that caused the response.  This module is a NEW, separate contract
that never replaces or relabels it.  It reads a normalized "episode" (built offline from an immutable run, or
synthetically in tests) and reports FIVE separate axes:

  availability  - was an armed threat credibly and/or physically able to reach the unfinished frame or builder?
  fire          - did a threat's weapon fire (shots_fired increments), and was its target known?
  harm          - attributed hit / unattributed HP loss on the exact frame and builder, ordered against the response
  response      - what the policy actually did, with the recorded reason and whether native application is confirmed
  outcomes      - builder safety, target completion, cancellation cost, time value (never merged)

Rules the code enforces (each has a test):
  * predicted reach (an actor-legal envelope) is not fire; fire is not a hit; a launch is never a hit;
  * an HP-loss row with no attacker is `unattributed`; it is never credited to a shooter;
  * damage to a frame after its terminal tick is an invalid record, never a hit;
  * a selected waypoint or issued command is not a native application; only a native event or an accepted
    command with an ack tick confirms one;
  * referee-channel facts (true enemy positions) can establish PHYSICAL reach but can never make a threat
    actor-legal or credible, and are never an input a policy may read;
  * stale, radar-only, anonymous or large-error contacts make pressure `uncertain`, not credible;
  * unknown stays None / `unobservable`, never "none";
  * every threshold lives in a registered contract, which must declare registered_before_observation=true.

Verdicts (availability and ordering, never a policy score): pressure_available_harm_before_response,
pressure_available_unanswered, pressure_available_response_before_harm,
pressure_available_response_preceded_legal_envelope, pressure_available_response_not_threat_related,
pressure_uncertain, pressure_unobservable, no_credible_pressure, no_credible_pressure_response_unsupported,
no_credible_pressure_response_unrelated, invalid_record.

Never runs a simulator, never edits a run, never trains.  No verdict here is a benefit or counterfactual claim.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import sys
from pathlib import Path

SCHEMA_VERSION = 1
KIND = "construction-pressure-availability"
CONTRACT_KEYS = frozenset((
    "schema_version", "id", "registered_before_observation", "envelope_margin", "max_contact_age_ticks",
    "max_position_error", "accepted_visibility", "require_identity", "threat_reason_codes", "horizon_ticks"))
CHANNELS = ("actor_visible", "referee")
BASES = ("native_event", "accepted_command", "selected_waypoint", "issued_only")
CONFIRMING_BASES = ("native_event", "accepted_command")
TERMINALS = ("completed", "canceled", "lost", "censored")
RESPONSE_KINDS = ("cancel_construction", "withdraw", "other")
BINDING_KEYS = {"side", "job", "project", "frame", "builder", "builder_owner", "builder_epoch"}
V2_KEYS = {"schema_version", "id", "registered_before_observation", "catalog_sha256",
           "reach_model_sha256", "reaction_horizon_ticks", "max_frame_gap_ticks",
           "ticks_per_second", "evaluation_horizon_ticks"}


def _binding_valid(episode):
    binding = episode.get("binding", {})
    return (isinstance(binding, dict) and set(binding) == BINDING_KEYS
            and type(binding["side"]) is int and binding["side"] in (0, 1)
            and binding["frame"] == episode["frame"]["id"]
            and binding["builder"] == episode["builder"]["id"]
            and all(str(binding[k]) and not isinstance(binding[k], bool)
                    for k in ("job", "project", "frame", "builder", "builder_owner"))
            and _is_int(binding["builder_epoch"], 1))


def _application(command, episode, horizon):
    """Exact normalized passive receipt; a label/accepted Boolean is insufficient."""
    if not _binding_valid(episode) or command.get("binding") != episode["binding"]:
        return None
    binding = episode["binding"]
    if command["basis"] == "accepted_command":
        ack = command.get("ack", {})
        proposal = command.get("proposal")
        if (proposal is not None and not isinstance(proposal, bool)
                and ack.get("proposal") == proposal and ack.get("accepted") is True
                and ack.get("binding") == binding and _is_int(ack.get("tick"))
                and command["tick"] <= ack["tick"] <= horizon
                and (command["kind"] != "cancel_construction" or
                     (episode["frame"]["terminal"]["kind"] == "canceled"
                      and episode["frame"]["terminal"]["tick"] == ack["tick"]))):
            return ack["tick"]
    if command["basis"] == "native_event" and command["kind"] == "cancel_construction":
        event = command.get("native_event", {})
        terminal = episode["frame"]["terminal"]
        if (event.get("kind") == "project_canceled" and event.get("binding") == binding
                and terminal["kind"] == "canceled" and event.get("tick") == terminal["tick"]
                and command["tick"] <= event["tick"] <= horizon):
            return event["tick"]
    return None


# --------------------------------------------------------------------------- helpers

def _is_int(value, low=0):
    return type(value) is int and value >= low


def _is_num(value):
    return type(value) in (int, float) and math.isfinite(value)


def _point(value, name):
    if not isinstance(value, dict) or not _is_num(value.get("x")) or not _is_num(value.get("z")):
        raise ValueError(name + " must be {x, z} with finite numbers")
    return (float(value["x"]), float(value["z"]))


def _dist(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def contract_sha256(contract):
    encoded = json.dumps(contract, sort_keys=True, separators=(",", ":"), allow_nan=False)
    return hashlib.sha256(encoded.encode("utf-8")).hexdigest()


# --------------------------------------------------------------------------- contract

def validate_contract(contract):
    """Return a normalized copy; raise ValueError for malformed or post-hoc-looking contracts."""
    if not isinstance(contract, dict):
        raise ValueError("contract must be an object")
    if contract.get("schema_version") == 2:
        return _validate_contract_v2(contract)
    unknown = sorted(set(contract) - CONTRACT_KEYS)
    if unknown:
        raise ValueError("unknown contract keys: " + ", ".join(unknown))
    missing = sorted(CONTRACT_KEYS - set(contract))
    if missing:
        raise ValueError("contract must declare every key; missing: " + ", ".join(missing))
    if contract["schema_version"] != SCHEMA_VERSION or type(contract["schema_version"]) is not int:
        raise ValueError("unsupported contract schema_version")
    if not isinstance(contract["id"], str) or not contract["id"]:
        raise ValueError("contract id must be a nonempty string")
    if contract["registered_before_observation"] is not True:
        raise ValueError("a contract must be registered before any observation (registered_before_observation=true)")
    if not _is_num(contract["envelope_margin"]) or contract["envelope_margin"] < 0:
        raise ValueError("envelope_margin must be a declared nonnegative number")
    if not _is_int(contract["max_contact_age_ticks"]):
        raise ValueError("max_contact_age_ticks must be a nonnegative integer")
    if not _is_num(contract["max_position_error"]) or contract["max_position_error"] < 0:
        raise ValueError("max_position_error must be a declared nonnegative number")
    visibility = contract["accepted_visibility"]
    if (not isinstance(visibility, list) or not visibility or len(set(visibility)) != len(visibility)
            or not all(isinstance(v, str) and v for v in visibility)):
        raise ValueError("accepted_visibility must be a nonempty list of distinct strings")
    if type(contract["require_identity"]) is not bool:
        raise ValueError("require_identity must be a boolean")
    codes = contract["threat_reason_codes"]
    if not isinstance(codes, list) or len(set(codes)) != len(codes) or not all(isinstance(c, str) and c for c in codes):
        raise ValueError("threat_reason_codes must be a list of distinct exact reason strings")
    if not _is_int(contract["horizon_ticks"], 1):
        raise ValueError("horizon_ticks must be a positive integer")
    return json.loads(json.dumps(contract))


# --------------------------------------------------------------------------- episode

def validate_episode(episode):
    """Structural validation. Contradictory records raise ValueError; unknown values stay None."""
    if not isinstance(episode, dict):
        raise ValueError("episode must be an object")
    frame = episode.get("frame")
    if not isinstance(frame, dict) or not frame.get("id") or not _is_int(frame.get("placed_tick")):
        raise ValueError("episode.frame needs id and placed_tick")
    _point(frame.get("site"), "frame.site")
    terminal = frame.get("terminal")
    if not isinstance(terminal, dict) or terminal.get("kind") not in TERMINALS or not _is_int(terminal.get("tick")):
        raise ValueError("frame.terminal needs kind in " + "/".join(TERMINALS) + " and an integer tick")
    if terminal["tick"] < frame["placed_tick"]:
        raise ValueError("frame terminal precedes placement")
    builder = episode.get("builder")
    if not isinstance(builder, dict) or not builder.get("id"):
        raise ValueError("episode.builder needs an id")
    for row in builder.get("track", []):
        if not _is_int(row.get("tick")):
            raise ValueError("builder track rows need integer ticks")
        _point(row.get("position"), "builder.track.position")
    threats = episode.get("threats", {})
    if not isinstance(threats, dict):
        raise ValueError("threats must be an object keyed by id")
    for tid, info in threats.items():
        rng = info.get("range")
        if rng is not None and (not _is_num(rng) or rng < 0):
            raise ValueError("threat range must be a nonnegative number or None (unknown)")
    for contact in episode.get("contacts", []):
        if contact.get("channel") not in CHANNELS:
            raise ValueError("contact channel must be one of " + "/".join(CHANNELS))
        if not _is_int(contact.get("tick")) or contact.get("threat") not in threats:
            raise ValueError("contact needs an integer tick and a declared threat")
        _point(contact.get("position"), "contact.position")
    for row in episode.get("referee_track", []):
        if not _is_int(row.get("tick")) or row.get("threat") not in threats:
            raise ValueError("referee_track rows need an integer tick and a declared threat")
        _point(row.get("position"), "referee_track.position")
    for shot in episode.get("fire", []):
        if not _is_int(shot.get("tick")) or shot.get("shooter") not in threats:
            raise ValueError("fire rows need an integer tick and a declared shooter")
    for cmd in episode.get("commands", []):
        if not _is_int(cmd.get("tick")) or cmd.get("kind") not in RESPONSE_KINDS or cmd.get("basis") not in BASES:
            raise ValueError("command rows need tick, kind in " + "/".join(RESPONSE_KINDS) + " and basis in " + "/".join(BASES))
        if cmd["basis"] in CONFIRMING_BASES and cmd.get("accepted") is not True:
            raise ValueError("a confirming basis requires accepted=true")
    for hit in episode.get("damage", []):
        if not _is_int(hit.get("tick")) or not hit.get("target"):
            raise ValueError("damage rows need an integer tick and a target")
        if (hit["target"] == frame["id"] and hit["tick"] > terminal["tick"]
                and terminal["kind"] in ("canceled", "lost")):
            raise ValueError("damage to the frame after its terminal tick is an invalid record, not a hit")
    return episode


# --------------------------------------------------------------------------- analysis

def _builder_position_at(builder, tick, max_age):
    destroyed = builder.get("destroyed_tick")
    if destroyed is not None and tick >= destroyed:
        return None  # a destroyed builder has no position to cover
    track = [r for r in builder.get("track", []) if r["tick"] <= tick]
    row = max(track, key=lambda r: r["tick"]) if track else None
    return _point(row["position"], "builder") if row and tick - row["tick"] <= max_age else None


def _legal_reasons(contact, threat, contract):
    """Reasons a contact is NOT actor-legal evidence of an armed threat (empty list = credible)."""
    reasons = []
    if contact["channel"] != "actor_visible":
        reasons.append("referee_channel")
    if contact.get("visibility") not in contract["accepted_visibility"]:
        reasons.append("visibility_not_accepted")
    age = contact.get("age_ticks")
    if age is None:
        reasons.append("age_unknown")
    elif age > contract["max_contact_age_ticks"]:
        reasons.append("stale")
    error = contact.get("position_error")
    if error is None:
        reasons.append("position_error_unknown")
    elif error > contract["max_position_error"]:
        reasons.append("position_error_too_large")
    if contract["require_identity"] and not contact.get("identity"):
        reasons.append("anonymous")
    elif contact.get("identity") != threat.get("definition"):
        reasons.append("identity_profile_mismatch")
    if threat.get("range") is None or threat.get("armed") is None:
        reasons.append("armament_unknown")
    elif not threat["armed"] or threat["range"] <= 0:
        reasons.append("unarmed")
    return reasons


def _covers(contact, threat, contract, targets):
    reach = threat["range"] + contract["envelope_margin"] + (contact.get("position_error") or 0.0)
    pos = _point(contact["position"], "contact.position")
    return [name for name, point in targets if point is not None and _dist(pos, point) <= reach]


def _validate_contract_v2(contract):
    if set(contract) != V2_KEYS or not isinstance(contract.get("id"), str) or not contract["id"]:
        raise ValueError("v2 requires its complete exact contract")
    if type(contract["registered_before_observation"]) is not bool:
        raise ValueError("v2 registration status must be explicit")
    if (not _is_int(contract["evaluation_horizon_ticks"], 1)
            or not _is_int(contract["reaction_horizon_ticks"], 1)
            or contract["reaction_horizon_ticks"] > min(9000, contract["evaluation_horizon_ticks"])
            or not _is_int(contract["max_frame_gap_ticks"], 1)
            or contract["max_frame_gap_ticks"] > contract["reaction_horizon_ticks"]
            or not _is_num(contract["ticks_per_second"]) or contract["ticks_per_second"] <= 0
            or any(not isinstance(contract[k], str) or len(contract[k]) != 64
                   or any(c not in "0123456789abcdef" for c in contract[k])
                   for k in ("catalog_sha256", "reach_model_sha256"))):
        raise ValueError("v2 requires bound source/model hashes and explicit finite reaction/evaluation clocks")
    return json.loads(json.dumps(contract, allow_nan=False))


def _analyze_v2(episode, contract, catalog_bytes):
    contract = _validate_contract_v2(contract)
    if catalog_bytes is None:
        raise ValueError("v2 requires exact catalog bytes")
    if episode.get("schema_version") != 2 or "criteria" in episode:
        raise ValueError("v2 evidence cannot supply competing criteria")
    project, response = episode.get("project", {}), episode.get("response", {}) or {}
    ticks = [project.get("tick")]
    ticks += [value for value in (project.get("terminal_tick"), response.get("decision_tick"),
                                  response.get("applied_tick")) if value is not None]
    ticks += [row.get("tick") for row in episode.get("events", [])]
    if any(not _is_int(tick) or tick > contract["evaluation_horizon_ticks"] for tick in ticks):
        raise ValueError("v2 evidence exceeds the declared evaluation horizon")
    tools_dir = str(Path(__file__).resolve().parent)
    if tools_dir not in sys.path:
        sys.path.insert(0, tools_dir)
    from construction_pressure_availability import analyze as analyze_engine
    doc = json.loads(json.dumps(episode, allow_nan=False))
    doc["schema_version"] = 1
    doc["criteria"] = dict(contract_id=contract["id"], catalog_sha256=contract["catalog_sha256"],
                           reach_model_sha256=contract["reach_model_sha256"],
                           horizon_ticks=contract["reaction_horizon_ticks"],
                           max_frame_gap_ticks=contract["max_frame_gap_ticks"],
                           ticks_per_second=contract["ticks_per_second"])
    report = analyze_engine(doc, catalog_bytes)
    report.update(schema_version=2, analysis_mode="prospective_v2", contract_sha256=contract_sha256(contract),
                  availability_candidate=any(report[k]["status"] == "available" for k in
                                             ("instantaneous_fire_opportunity", "credible_closing_threat")),
                  registered_before_observation=contract["registered_before_observation"],
                  qualification_eligible=False,
                  qualification_scope="root fixture/identity/registration gates remain external")
    return report


def analyze(episode, contract, *, catalog_bytes=None):
    """Public entry: v2 is prospective; v1 is nonqualifying nominal diagnostics."""
    if contract.get("schema_version") == 2:
        return _analyze_v2(episode, contract, catalog_bytes)
    contract = validate_contract(contract)
    episode = validate_episode(episode)
    frame, builder, threats = episode["frame"], episode["builder"], episode.get("threats", {})
    horizon = contract["horizon_ticks"]
    rows = [frame["terminal"]] + builder.get("track", [])
    rows += sum((episode.get(k, []) for k in ("contacts", "referee_track", "fire", "damage", "commands")), [])
    if any(row["tick"] > horizon for row in rows):
        raise ValueError("episode evidence exceeds declared horizon")
    site = _point(frame["site"], "frame.site")
    terminal = frame["terminal"]
    invalid = []

    # ---- response (ordered facts first, so every other axis can be placed against it)
    commands = sorted(episode.get("commands", []), key=lambda c: c["tick"])
    codes = set(contract["threat_reason_codes"])
    responses = []
    for c in commands:
        application_tick = _application(c, episode, horizon)
        confirmed = application_tick is not None
        responses.append({
            "tick": c["tick"], "kind": c["kind"], "basis": c["basis"], "reason": c.get("reason"),
            "application_tick": application_tick,
            "threat_related": (c.get("reason") in codes) if c.get("reason") is not None else None,
            "application": "confirmed" if confirmed else "unconfirmed"})
    first_confirmed = next((r for r in responses if r["application"] == "confirmed"), None)
    first_any = responses[0] if responses else None
    # The frame's own native terminal event confirms a cancellation even with no matching command row.
    if first_confirmed is not None:
        response_tick = first_confirmed["application_tick"]
        ordering = "native_terminal" if first_confirmed["basis"] == "native_event" else "matched_native_command_ack"
    elif first_any is not None:
        response_tick, ordering = first_any["tick"], "issued_only"
    else:
        response_tick, ordering = None, "none"

    # ---- availability
    legal_ticks, uncertain, covered_by = [], [], {}
    for contact in sorted(episode.get("contacts", []), key=lambda c: c["tick"]):
        threat = threats[contact["threat"]]
        if threat.get("range") is None:
            if contact["channel"] == "actor_visible":
                uncertain.append({"tick": contact["tick"], "threat": contact["threat"], "reasons": ["armament_unknown"]})
            continue
        builder_here = _builder_position_at(builder, contact["tick"], contract["max_contact_age_ticks"])
        tick = contact["tick"]
        frame_exists = tick >= frame["placed_tick"] and (tick < terminal["tick"] or terminal["kind"] == "censored")
        covers = _covers(contact, threat, contract, [("frame", site if frame_exists else None), ("builder", builder_here)])
        reasons = _legal_reasons(contact, threat, contract)
        if contact["channel"] != "actor_visible":
            continue  # referee contacts never become actor-legal or uncertain-actor evidence
        if not covers:
            continue
        if reasons:
            uncertain.append({"tick": contact["tick"], "threat": contact["threat"], "reasons": reasons})
        else:
            legal_ticks.append(contact["tick"])
            covered_by.setdefault(contact["tick"], covers)
    first_legal = min(legal_ticks) if legal_ticks else None

    # Physical reach uses referee positions (offline truth). The frame is "unfinished" from placement until its
    # terminal tick; after a cancellation or loss only the retained site geometry remains.
    reach = {"frame_while_unfinished": None, "site_after_removal": None, "builder": None}
    referee = episode.get("referee_track", [])
    for row in sorted(referee, key=lambda r: r["tick"]):
        rng = threats[row["threat"]].get("range")
        if rng is None:
            continue
        pos = _point(row["position"], "referee_track.position")
        tick = row["tick"]
        if _dist(pos, site) <= rng:
            unfinished = tick >= frame["placed_tick"] and (tick < terminal["tick"] or terminal["kind"] == "censored")
            if unfinished and reach["frame_while_unfinished"] is None:
                reach["frame_while_unfinished"] = tick
            if terminal["kind"] in ("canceled", "lost") and tick >= terminal["tick"] and reach["site_after_removal"] is None:
                reach["site_after_removal"] = tick
        here = _builder_position_at(builder, tick, contract["max_contact_age_ticks"])
        if here is not None and _dist(pos, here) <= rng and reach["builder"] is None:
            reach["builder"] = tick
    physical_observable = bool(referee)
    reached = any(v is not None for v in reach.values())
    if reach["frame_while_unfinished"] is not None:
        reach_kind = "frame_reached_while_unfinished"
    elif reach["site_after_removal"] is not None:
        reach_kind = "site_reached_after_removal_only"
    elif reach["builder"] is not None:
        reach_kind = "builder_only"
    else:
        reach_kind = None
    observed_anything = "contacts" in episode or "referee_track" in episode
    if first_legal is not None:
        status = "credible_and_reached" if reached else ("credible_not_reached" if physical_observable else "credible_reach_unobservable")
    elif uncertain:
        status = "uncertain"
    elif not observed_anything:
        status = "unobservable"
    elif reached:
        status = "uncertain"  # physical reach with no actor-legal basis stays uncertain; referee never makes it credible
    else:
        status = "none"
    availability = {
        "status": status,
        "first_legal_envelope_tick": first_legal,
        "legal_envelope_covers": covered_by.get(first_legal, []) if first_legal is not None else [],
        "uncertain_envelopes": uncertain[:16],
        "physical_reach_tick": reach,
        "physical_reach_kind": reach_kind,
        "physical_track_available": physical_observable,
        "response_independence": "unknown",
    }

    # ---- fire (recorded shots; target almost always unknown natively)
    shots = sorted(episode.get("fire", []), key=lambda s: s["tick"])
    first_shot = shots[0] if shots else None
    if first_shot is None:
        fire_status = "none" if "fire" in episode else "unobservable"
    elif first_shot.get("target") in (frame["id"], builder["id"]):
        fire_status = "recorded_fire_at_target"
    elif first_shot.get("target"):
        fire_status = "recorded_fire_at_other_target"
    else:
        fire_status = "recorded_fire_target_unknown"
    fire = {"status": fire_status, "first_tick": first_shot["tick"] if first_shot else None,
            "first_shooter": first_shot["shooter"] if first_shot else None,
            "relative_to_response": _relative(first_shot["tick"], response_tick) if first_shot else None,
            "ordering_basis": ordering}

    # ---- harm
    threat_ids = set(threats)
    harm = {"frame": {"status": "none"}, "builder": {"status": "none"}}
    for row in sorted(episode.get("damage", []), key=lambda r: r["tick"]):
        for who, ident in (("frame", frame["id"]), ("builder", builder["id"])):
            if row["target"] != ident:
                continue
            attributed = row.get("attacker") in threat_ids
            harm_status = "attributed_hit" if attributed else "hp_loss_unattributed"
            if harm[who]["status"] == "none":
                harm[who] = {"status": harm_status, "first_tick": row["tick"], "attacker": row.get("attacker"),
                             "relative_to_response": _relative(row["tick"], response_tick), "ordering_basis": ordering}
    if "damage" not in episode:
        harm = {"frame": {"status": "unobservable"}, "builder": {"status": "unobservable"}}

    # ---- response summary
    if first_any is None and terminal["kind"] != "canceled":
        response = {"status": "none", "ordering_basis": ordering}
    else:
        lead = (response_tick - first_legal) if (response_tick is not None and first_legal is not None) else None
        main = first_confirmed or first_any
        # a native cancellation without a command row is confirmed by its terminal event but has no recorded reason
        response = {
            "status": "confirmed" if first_confirmed is not None else "unconfirmed",
            "first_tick": response_tick, "ordering_basis": ordering,
            "kind": main["kind"] if main else "cancel_construction",
            "reason": main["reason"] if main else None,
            "threat_related": main["threat_related"] if main else None,
            "lead_after_first_legal_envelope_ticks": lead,
            "all": responses[:16]}

    # ---- outcomes (never merged)
    hp = [r for r in builder.get("track", []) if r.get("hp") is not None and r.get("max_hp")]
    outcomes = {
        "safe_builder": {
            "alive_at_end": builder.get("alive_at_end"),
            "min_health_fraction": min((r["hp"] / r["max_hp"] for r in hp), default=None)},
        "target_completion": terminal["kind"],
        "cancellation_cost": episode.get("cost") if terminal["kind"] == "canceled" else None,
        "time_value": {"placed_tick": frame["placed_tick"], "terminal_tick": terminal["tick"],
                       "ticks": terminal["tick"] - frame["placed_tick"]},
    }

    # ---- verdict
    credible = status in ("credible_and_reached", "credible_not_reached", "credible_reach_unobservable")
    answered = response.get("status") in ("confirmed", "unconfirmed")
    before = lambda part: part.get("relative_to_response") in ("before", "no_response")  # noqa: E731
    if invalid:
        verdict = "invalid_record"
    elif harm["frame"]["status"] == "attributed_hit" and before(harm["frame"]):
        verdict = "pressure_available_harm_before_response"
    elif harm["builder"]["status"] == "attributed_hit" and before(harm["builder"]):
        verdict = "pressure_available_harm_before_response"
    elif credible and not answered:
        verdict = "pressure_available_unanswered"
    elif credible and response.get("threat_related") is True:
        lead = response.get("lead_after_first_legal_envelope_ticks")
        # A response that precedes every actor-legal envelope was not supported by legal evidence at decision time.
        verdict = ("pressure_available_response_preceded_legal_envelope" if lead is not None and lead < 0
                   else "pressure_available_response_before_harm")
    elif credible:
        verdict = "pressure_available_response_not_threat_related"
    elif status == "uncertain":
        verdict = "pressure_uncertain"
    elif status == "unobservable":
        verdict = "pressure_unobservable"
    elif answered and response.get("threat_related") is True:
        verdict = "no_credible_pressure_response_unsupported"
    elif answered:
        verdict = "no_credible_pressure_response_unrelated"
    else:
        verdict = "no_credible_pressure"

    not_claimed = [
        "the outcome of an uncanceled project (cancellation is not a counterfactual)",
        "causal attribution of any damage after the response",
        "any benefit of the policy; availability is not a policy comparison",
    ]
    if fire_status == "recorded_fire_target_unknown":
        not_claimed.append("the target of recorded fire; a launch is not a hit")
    if harm["builder"]["status"] == "hp_loss_unattributed" or harm["frame"]["status"] == "hp_loss_unattributed":
        not_claimed.append("a shooter for unattributed HP loss")
    if response.get("status") == "unconfirmed":
        not_claimed.append("native application of the response; a selected waypoint is not an acknowledgement")
    if reach_kind == "site_reached_after_removal_only":
        not_claimed.append("that the removed frame would have been hit; reach after removal is site geometry only")
    return {
        "kind": KIND, "schema_version": SCHEMA_VERSION, "contract_id": contract["id"],
        "contract_sha256": contract_sha256(contract), "verdict": "historical_nominal:" + verdict,
        "analysis_mode": "historical_nominal_nonqualifying", "qualification_eligible": False,
        "historical_registration_not_revalidated": True,
        "qualification_scope": "v1 lacks source weapon/movement/path/fire-gate contract; use v2 prospectively",
        "availability": availability, "fire": fire, "harm": harm, "response": response,
        "outcomes": outcomes, "not_claimed": not_claimed, "invalid": invalid}


def _relative(tick, response_tick):
    if response_tick is None:
        return "no_response"
    if tick < response_tick:
        return "before"
    if tick > response_tick:
        return "after"
    return "same_tick_unordered"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--episode", required=True)
    parser.add_argument("--contract", required=True)
    parser.add_argument("--out")
    parser.add_argument("--catalog", help="Exact pinned catalog bytes; required for prospective schema v2")
    args = parser.parse_args(argv)
    with open(args.episode, encoding="utf-8") as handle:
        episode = json.load(handle)
    with open(args.contract, encoding="utf-8") as handle:
        contract = json.load(handle)
    catalog_bytes = Path(args.catalog).read_bytes() if args.catalog else None
    report = analyze(episode, contract, catalog_bytes=catalog_bytes)
    text = json.dumps(report, indent=2, sort_keys=True)
    if args.out:
        with open(args.out, "x", encoding="utf-8") as handle:
            handle.write(text + "\n")
    else:
        print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
