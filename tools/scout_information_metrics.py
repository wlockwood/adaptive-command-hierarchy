"""Passive offline scout/sensor information diagnostics (ACH-1298).

Diagnostics only: nothing here feeds a policy, reward weight or training recipe.

Inputs are an authored actor-view contact history (the `ReplayCapture` JSON shape
of crates/ach-minibar/src/replay.rs, read only through `frames[*].actors[side]`),
an authored unit catalog whose every entry cites a source, and optional authored
assignments, engagement windows and damage events. The `referee` block of a frame
is never read, so referee positions cannot leak into any metric.

Honesty rules
* A contact is "fresh" only when it is currently sensed (line_of_sight, radar,
  sonar) and its age is within `fresh_age_s`. Ghost/remembered contacts are stale.
* Radar/sonar awareness (a blob) is reported apart from line-of-sight
  identification; the two are never summed.
* The captured actor view is team-wide and records no per-contact observer. Which
  unit produced a contact is therefore inferred from catalog sensor ranges
  (geometry only: terrain occlusion is not modelled). Inference that cannot be
  made yields a lower/upper bound, never a guess. Marginal contribution of the
  scouts is the credit for contacts only scouts can have produced; team-wide
  availability is reported next to it, not instead of it.
* Co-occurrence is not causation. A scout is credited with an ally's damage only
  when the damage event carries explicit attribution evidence and the named scout
  was alive in the actor view at that tick.
* Re-acquiring a track is worth a geometrically decaying amount, so repeatedly
  re-finding one harmless unit is bounded by `harmless_weight * (1 + r/(1-r))`.

Python standard library only. See agent-board/ACH-1298-report.md.
"""
import argparse
import bisect
import json
import math
import sys
from dataclasses import asdict, dataclass
from pathlib import Path

SCHEMA = "scout-information-metrics-v1"
TICKS_PER_SECOND = 30.0
SENSOR_FIELD = {"line_of_sight": "sight_range", "radar": "radar_range", "sonar": "sonar_range"}
STALE_VISIBILITY = frozenset({"ghost", "remembered"})
ROLES = frozenset({"scout", "chaff", "other"})
CATEGORIES = ("scout_sole", "scout_shared", "chaff_only", "other_only", "unattributed")
FAMILIES = ("awareness", "identification")
CATALOG_FIELDS = ("metal", "energy", "health", "nominal_dps", "weapon_range",
                  "sight_range", "radar_range", "sonar_range")

PROPOSED_SCHEMA_EXTENSION = {
    "purpose": "Optional passive additions. Absence keeps every metric computable with bounded unknowns; "
               "no recapture of existing material is required. All fields are actor-legal or authored-combat-log, "
               "never referee geometry.",
    "ReplayContact": {
        "observers": "Option<Vec<{unit_id, sensor: line_of_sight|radar|sonar}>>: own units whose sensor currently "
                     "produces the contact. Replaces range-geometry inference with exact attribution.",
        "first_current_tick": "Option<u64>: first tick the track was ever current; separates new from re-found tracks.",
        "occluded_by_terrain": "Option<bool>: own unit within nominal sight range but without native line of sight.",
    },
    "ReplayUnit": {
        "sight_range": "Option<f32>: effective own sight radius (already disclosed to the actor as own_sight_ranges).",
        "radar_range": "Option<f32>: own radar radius, 0 when none.",
        "sonar_range": "Option<f32>: own sonar radius, 0 when none.",
        "radar_active": "Option<bool>: powered/active state of a radar emitter.",
    },
    "ReplayFrame (sibling log, not inside actor views)": {
        "damage_events": "Vec<{tick, attacker_id, target_id, damage, kill, target_health_before}> from the native "
                         "combat log, authored offline.",
        "sensor_assist": "Option<{scout_id, evidence}> on a damage event only when the engine or scenario "
                         "records that the scout's sensing enabled that shot (for example target acquired from "
                         "that unit's line of sight).",
        "threat_targeting": "Vec<{enemy_id, target_id}>: which own unit an enemy is currently engaging; needed to "
                            "measure chaff diversion.",
        "assignments": "Vec<{unit_id, role: scout|chaff|other, start_tick, end_tick}> authored scenario roles.",
    },
}


def proposed_schema_extension():
    return json.loads(json.dumps(PROPOSED_SCHEMA_EXTENSION))


# ----------------------------------------------------------------------------
# validation helpers
# ----------------------------------------------------------------------------
def _fin(value, name, lo=None):
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
        raise ValueError(f"{name} must be a finite number")
    if lo is not None and value < lo:
        raise ValueError(f"{name} must be >= {lo}")
    return float(value)


def _opt(value, name):
    return None if value is None else _fin(value, name, 0.0)


def _pt(point, name):
    if not isinstance(point, dict):
        raise ValueError(f"{name} must be an object with x and z")
    return (_fin(point.get("x"), name + ".x"), _fin(point.get("z"), name + ".z"))


def _dist(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def _tick(value, name):
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise ValueError(f"{name} must be a non-negative integer tick")
    return value


@dataclass(frozen=True)
class Params:
    """Diagnostic constants. They are not reward weights and are not tuned to outcomes."""
    fresh_age_s: float = 1.0
    reacquire_min_gap_s: float = 1.0
    reacquire_discount: float = 0.5
    harmless_weight: float = 0.25
    identify_weight: float = 0.5
    max_hold_s: float = 5.0
    attribution_lookback_s: float = 2.0
    defense_radius: float = 600.0
    unknown_threat_radius: float = 800.0
    energy_per_metal: object = None  # positive float, or None to leave energy out of the scalar value

    def __post_init__(self):
        for name in ("fresh_age_s", "reacquire_min_gap_s", "harmless_weight", "identify_weight",
                     "max_hold_s", "attribution_lookback_s", "defense_radius", "unknown_threat_radius"):
            _fin(getattr(self, name), name, 0.0)
        if not 0.0 <= _fin(self.reacquire_discount, "reacquire_discount") < 1.0:
            raise ValueError("reacquire_discount must be in [0, 1)")
        if self.max_hold_s <= 0:
            raise ValueError("max_hold_s must be positive")
        if self.energy_per_metal is not None and _fin(self.energy_per_metal, "energy_per_metal") <= 0:
            raise ValueError("energy_per_metal must be positive when given")

    def reacquisition_cap_factor(self):
        """Bound on total weight of one track as a multiple of its detection weight."""
        return 1.0 + self.reacquire_discount / (1.0 - self.reacquire_discount)


# ----------------------------------------------------------------------------
# catalog
# ----------------------------------------------------------------------------
def normalize_catalog(raw):
    """Map definition -> entry. An entry without a non-empty `source` is wholly unknown."""
    if isinstance(raw, dict) and isinstance(raw.get("unit_catalog"), dict):
        raw = raw["unit_catalog"]
    if not isinstance(raw, dict):
        raise ValueError("catalog must be a mapping of definition name to entry")
    result = {}
    for name, entry in raw.items():
        if not isinstance(name, str) or not name or not isinstance(entry, dict):
            raise ValueError("catalog entries must be objects keyed by non-empty names")
        source = entry.get("source")
        sourced = isinstance(source, str) and bool(source.strip())
        normal = {field: (_opt(entry.get(field), f"{name}.{field}") if sourced else None)
                  for field in CATALOG_FIELDS}
        if not sourced:  # still validate so malformed unsourced data is not silently accepted
            for field in CATALOG_FIELDS:
                _opt(entry.get(field), f"{name}.{field}")
        normal["sourced"] = sourced
        normal["source"] = source.strip() if sourced else None
        result[name] = normal
    return result


def _scalar_value(entry, params):
    if entry is None or entry["metal"] is None:
        return None
    value = entry["metal"]
    if params.energy_per_metal and entry["energy"] is not None:
        value += entry["energy"] / params.energy_per_metal
    return value


def _ceiling(catalog, params):
    values = [v for v in (_scalar_value(e, params) for e in catalog.values()) if v is not None]
    return max(values) if values else None


def _bounded(known, unknown_count, ceiling):
    # The largest sourced catalog value is not a proven upper bound for an
    # unknown/unsourced definition. Only fully known sums have a finite upper.
    upper = known if unknown_count == 0 else None
    return {"known": known, "unknown_count": unknown_count, "lower": known, "upper": upper}


def _target_weight(entry, params):
    if entry is not None and entry["nominal_dps"] is not None and entry["nominal_dps"] == 0:
        return params.harmless_weight
    return 1.0


# ----------------------------------------------------------------------------
# input preparation
# ----------------------------------------------------------------------------
def _prepare_frames(capture, side):
    frames = capture.get("frames") if isinstance(capture, dict) else None
    if not isinstance(frames, list) or not frames:
        raise ValueError("capture needs a non-empty frames list")
    if side not in (0, 1):
        raise ValueError("side must be 0 or 1")
    prepared, last = [], -1
    for index, frame in enumerate(frames):
        tick = _tick(frame.get("tick"), f"frames[{index}].tick")
        if tick <= last:
            raise ValueError("frame ticks must be strictly increasing")
        last = tick
        actors = frame.get("actors")  # `referee` is deliberately never touched
        if not isinstance(actors, list) or len(actors) != 2:
            raise ValueError(f"frames[{index}].actors must hold two actor views")
        view = actors[side]
        units, seen = {}, set()
        for unit in view.get("units", []):
            uid = str(unit["id"])
            if uid in seen:
                raise ValueError(f"duplicate unit id {uid} at tick {tick}")
            seen.add(uid)
            units[uid] = {
                "id": uid, "definition": unit.get("definition"), "pos": _pt(unit["position"], "unit.position"),
                "health": _fin(unit["health"], "unit.health", 0.0),
                "max_health": _fin(unit.get("max_health", unit["health"]), "unit.max_health", 0.0),
                "active": bool(unit.get("active", True)),
                "ranges": {kind: _opt(unit.get(field), f"unit.{field}") for kind, field in SENSOR_FIELD.items()},
            }
        contacts = {}
        for contact in view.get("contacts", []):
            cid = str(contact["id"])
            if cid in contacts or cid in seen:
                raise ValueError(f"duplicate contact id {cid} at tick {tick}")
            visibility = contact.get("visibility")
            if visibility not in SENSOR_FIELD and visibility not in STALE_VISIBILITY:
                raise ValueError(f"unknown visibility {visibility!r}")
            observers = contact.get("observers")
            if observers is not None:
                observers = [str(o["unit_id"] if isinstance(o, dict) else o) for o in observers]
            contacts[cid] = {
                "id": cid, "pos": _pt(contact["position"], "contact.position"), "visibility": visibility,
                "identity": contact.get("identity"), "age": _fin(contact.get("age_seconds", 0.0), "age_seconds", 0.0),
                "error": _fin(contact.get("position_error", 0.0), "position_error", 0.0), "observers": observers,
            }
        prepared.append({"tick": tick, "units": units, "contacts": contacts})
    for i, frame in enumerate(prepared):
        nxt = prepared[i + 1]["tick"] if i + 1 < len(prepared) else None
        frame["gap_s"] = 0.0 if nxt is None else (nxt - frame["tick"]) / TICKS_PER_SECOND
    return prepared


def _prepare_assignments(assignments, scouts):
    rows = [(str(u), "scout", None, None) for u in scouts]
    for item in assignments:
        role = item.get("role")
        if role not in ROLES:
            raise ValueError(f"assignment role must be one of {sorted(ROLES)}")
        start = None if item.get("start_tick") is None else _tick(item["start_tick"], "start_tick")
        end = None if item.get("end_tick") is None else _tick(item["end_tick"], "end_tick")
        rows.append((str(item["unit_id"]), role, start, end))
    return rows


def _prepare_events(events):
    result = []
    for i, event in enumerate(events):
        attribution = event.get("attribution")
        if attribution is not None and not isinstance(attribution, dict):
            raise ValueError("attribution must be an object")
        result.append({
            "index": i, "tick": _tick(event.get("tick"), "damage tick"),
            "attacker": str(event["attacker_id"]), "target": str(event["target_id"]),
            "damage": _fin(event.get("damage", 0.0), "damage", 0.0), "kill": bool(event.get("kill", False)),
            "harassment": bool(event.get("harassment", False)), "attribution": attribution,
        })
    return result


def _prepare_engagements(engagements):
    result = []
    for item in engagements:
        start, end = _tick(item["start_tick"], "start_tick"), _tick(item["end_tick"], "end_tick")
        if end <= start:
            raise ValueError("engagement end_tick must exceed start_tick")
        result.append({"id": str(item.get("id", len(result))), "start": start, "end": end,
                       "allies": [str(a) for a in item.get("ally_ids", [])],
                       "targets": [str(t) for t in item["target_ids"]]})
    return result


# ----------------------------------------------------------------------------
# analysis
# ----------------------------------------------------------------------------
class _Analysis:
    def __init__(self, capture, side, catalog, assignments, scouts, engagements, damage_events,
                 expected_targets, params):
        self.params = params or Params()
        self.catalog = normalize_catalog(catalog)
        self.ceiling = _ceiling(self.catalog, self.params)
        self.side = side
        self.frames = _prepare_frames(capture, side)
        self.ticks = [f["tick"] for f in self.frames]
        self.rows = _prepare_assignments(assignments, scouts)
        self.events = _prepare_events(damage_events)
        self.engagements = _prepare_engagements(engagements)
        self.expected = self._expected(expected_targets)
        self.retire = {}
        for e in self.events:
            if e["kill"]:
                self.retire[e["target"]] = min(self.retire.get(e["target"], e["tick"]), e["tick"])
        self.own_ids = {uid for f in self.frames for uid in f["units"]}
        self.unobserved_gap_s = sum(max(0.0, f["gap_s"] - self.params.max_hold_s) for f in self.frames)
        self.sample_gaps = [f["gap_s"] for f in self.frames[:-1]]

    # --- small helpers -----------------------------------------------------
    @staticmethod
    def _expected(raw):
        if raw is None:
            return None
        out = []
        for item in raw:
            if isinstance(item, dict):
                out.append((str(item["id"]), item.get("from_tick"), item.get("to_tick")))
            else:
                out.append((str(item), None, None))
        return out

    def entry(self, definition):
        return self.catalog.get(definition) if isinstance(definition, str) else None

    def role(self, uid, tick):
        role = "other"
        for unit_id, r, start, end in self.rows:
            if unit_id == uid and (start is None or tick >= start) and (end is None or tick <= end):
                role = r
        return role

    def ever_role(self, uid, wanted):
        return any(u == uid and r == wanted for u, r, _s, _e in self.rows)

    def sensor_range(self, unit, kind):
        own = unit["ranges"][kind]
        if own is not None:
            return own
        entry = self.entry(unit["definition"])
        return None if entry is None else entry[SENSOR_FIELD[kind]]

    def senses(self, unit):
        return unit["health"] > 0 and unit["active"]

    # --- attribution -------------------------------------------------------
    def attribute(self, contact, units, tick):
        kind = contact["visibility"]
        info = {"kind": kind, "basis": "none", "candidates": [], "scout_ids": [], "scout_possible": False,
                "category": "unattributed", "radar_inside_scout_los": False}
        sensing = [u for u in units.values() if self.senses(u)]
        if contact["observers"] is not None:
            info["basis"] = "explicit"
            info["candidates"] = [o for o in contact["observers"] if o in units and self.senses(units[o])]
            unknown_other = False
            info["scout_possible"] = any(self.role(o, tick) == "scout" for o in info["candidates"])
        else:
            cands, unknown = [], []
            slack = contact["error"] if kind != "line_of_sight" else 0.0
            for unit in sensing:
                rng = self.sensor_range(unit, kind)
                if rng is None:
                    unknown.append(unit["id"])
                elif rng > 0 and _dist(unit["pos"], contact["pos"]) <= rng + slack:
                    cands.append(unit["id"])
            info["candidates"] = cands
            info["basis"] = "geometry" if cands else "none"
            unknown_other = any(self.role(u, tick) != "scout" for u in unknown)
            info["scout_possible"] = (any(self.role(c, tick) == "scout" for c in cands)
                                      or any(self.role(u, tick) == "scout" for u in unknown))
            if kind != "line_of_sight":
                for unit in sensing:
                    if self.role(unit["id"], tick) != "scout":
                        continue
                    sight = self.sensor_range(unit, "line_of_sight")
                    if sight and _dist(unit["pos"], contact["pos"]) <= sight:
                        info["radar_inside_scout_los"] = True
        groups = {self.role(c, tick) for c in info["candidates"]}
        info["scout_ids"] = [c for c in info["candidates"] if self.role(c, tick) == "scout"]
        if not info["candidates"]:
            info["category"] = "unattributed"
        elif groups == {"scout"} and not unknown_other:
            info["category"] = "scout_sole"
        elif "scout" in groups:
            info["category"] = "scout_shared"
        elif groups == {"chaff"} and not unknown_other:
            info["category"] = "chaff_only"
        else:
            info["category"] = "other_only"
        return info

    # --- main pass ----------------------------------------------------------
    def run(self):
        p = self.params
        zero = lambda: {c: 0.0 for c in CATEGORIES}  # noqa: E731
        cov = {f: zero() for f in FAMILIES}
        cov_possible = {f: 0.0 for f in FAMILIES}
        stale_seconds = fresh_any_seconds = total_seconds = 0.0
        tracks, credit_events, losses = {}, [], []
        self.loss_ticks = self._scout_loss_ticks()
        radar_inside = 0
        records = []
        eng = {e["id"]: {"total": 0.0, "fresh": 0.0, "identified": 0.0, "awareness_only": 0.0, "stale": 0.0,
                         "cat": zero(), "ally_alive": 0.0, "ally_total": 0.0} for e in self.engagements}
        exp_tot = {"expected": 0.0, "fresh": 0.0, "identified": 0.0}
        survival = {}
        prev_tick = None
        for frame in self.frames:
            tick, dt = frame["tick"], min(frame["gap_s"], p.max_hold_s)
            by_id = {}
            for cid, c in frame["contacts"].items():
                retired = cid in self.retire and tick >= self.retire[cid]
                fresh = (not retired and c["visibility"] in SENSOR_FIELD and c["age"] <= p.fresh_age_s)
                rec = {"id": cid, "pos": c["pos"], "identity": c["identity"], "kind": c["visibility"],
                       "fresh": fresh, "retired": retired, "age": c["age"]}
                if fresh:
                    rec.update(self.attribute(c, frame["units"], tick))
                    rec["family"] = "identification" if c["visibility"] == "line_of_sight" else "awareness"
                    radar_inside += 1 if rec["radar_inside_scout_los"] else 0
                by_id[cid] = rec
            records.append({"tick": tick, "by_id": by_id, "units": frame["units"]})
            # tracks
            for cid in list(tracks) + [c for c in by_id if c not in tracks]:
                tr = tracks.setdefault(cid, {"fresh": False, "ever": False, "identity": None, "last_tick": None,
                                             "reacq": 0, "fresh_s": 0.0, "tracked_s": 0.0, "stale_s": 0.0,
                                             "max_gap_s": 0.0, "last": None, "retired": False, "losses": 0})
                rec = by_id.get(cid)
                if tr["retired"] or (rec is not None and rec["retired"]) or (
                        cid in self.retire and tick >= self.retire[cid]):
                    tr["retired"], tr["fresh"] = True, False
                    continue
                now = rec is not None and rec["fresh"]
                if now:
                    self._track_gain(tr, rec, tick, credit_events)
                elif tr["fresh"]:
                    reason = "absent" if rec is None else (rec["kind"] if rec["kind"] in STALE_VISIBILITY
                                                           else "aged_out")
                    last = tr["last"] or {}
                    coincident = any(prev_tick is not None and prev_tick < self.loss_ticks.get(s, -1) <= tick
                                     for s in last.get("scout_ids", []))
                    tr["losses"] += 1
                    losses.append({"track": cid, "tick": tick, "reason": reason,
                                   "last_category": last.get("category"), "last_family": last.get("family"),
                                   "coincident_with_scout_loss": coincident,
                                   "causal_claim": False})
                tr["fresh"] = now
                if tr["ever"]:
                    tr["tracked_s"] += dt
                    if now:
                        tr["fresh_s"] += dt
                    else:
                        tr["stale_s"] += dt
                        tr["max_gap_s"] = max(tr["max_gap_s"], (tick - tr["last_tick"]) / TICKS_PER_SECOND + dt)
                if now:
                    tr["last_tick"], tr["last"] = tick, rec
            # coverage seconds
            for rec in by_id.values():
                if rec["retired"]:
                    continue
                if rec["fresh"]:
                    cov[rec["family"]][rec["category"]] += dt
                    if rec["category"] == "unattributed" and rec["scout_possible"]:
                        cov_possible[rec["family"]] += dt
                elif tracks.get(rec["id"], {}).get("ever"):
                    stale_seconds += dt
            fresh_n = sum(1 for r in by_id.values() if r["fresh"])
            fresh_any_seconds += dt if fresh_n else 0.0
            total_seconds += dt
            self._engagement_step(eng, by_id, frame, tick, dt)
            self._expected_step(exp_tot, by_id, tick, dt)
            self._survival_step(survival, frame, by_id, tick, dt)
            prev_tick = tick
        self.records = records
        return self._assemble(cov, cov_possible, stale_seconds, fresh_any_seconds, total_seconds, tracks,
                              credit_events, losses, eng, exp_tot, survival, radar_inside)

    def _scout_loss_ticks(self):
        losses, seen = {}, set()
        for frame in self.frames:
            alive = {uid for uid, u in frame["units"].items() if u["health"] > 0}
            for uid in list(seen):
                if uid not in alive and uid not in losses:
                    losses[uid] = frame["tick"]
            seen |= alive
        return losses

    def _track_gain(self, tr, rec, tick, events):
        p = self.params
        entry = self.entry(rec["identity"]) if rec["identity"] is not None else self.entry(tr["identity"])
        weight = _target_weight(entry, p)
        new_identity = rec["identity"] is not None and tr["identity"] is None
        kind = None
        if not tr["ever"]:
            kind, amount = "detect", weight
        elif not tr["fresh"] and (tick - tr["last_tick"]) / TICKS_PER_SECOND >= p.reacquire_min_gap_s:
            tr["reacq"] += 1
            kind, amount = "reacquire", weight * p.reacquire_discount ** tr["reacq"]
        elif new_identity and rec["family"] == "identification":
            kind, amount = "identify", weight * p.identify_weight
        if kind is not None:
            events.append({"tick": tick, "track": rec["id"], "type": kind, "family": rec["family"],
                           "amount": amount, "category": rec["category"], "scout_possible": rec["scout_possible"],
                           "scout_ids": list(rec["scout_ids"]), "chaff": rec["category"] == "chaff_only"})
        tr["ever"] = True
        if rec["identity"] is not None:
            tr["identity"] = rec["identity"]

    def _engagement_step(self, eng, by_id, frame, tick, dt):
        for e in self.engagements:
            if not e["start"] <= tick < e["end"]:
                continue
            eff = min(dt, (e["end"] - tick) / TICKS_PER_SECOND)
            acc = eng[e["id"]]
            for tid in e["targets"]:
                rec = by_id.get(tid)
                acc["total"] += eff
                if rec is not None and rec["fresh"]:
                    acc["fresh"] += eff
                    acc["cat"][rec["category"]] += eff
                    if rec["kind"] == "line_of_sight" and rec["identity"] is not None:
                        acc["identified"] += eff
                    else:
                        acc["awareness_only"] += eff
                else:
                    acc["stale"] += eff
            for aid in e["allies"]:
                acc["ally_total"] += eff
                unit = frame["units"].get(aid)
                acc["ally_alive"] += eff if unit is not None and unit["health"] > 0 else 0.0

    def _expected_step(self, acc, by_id, tick, dt):
        for tid, start, end in self.expected or []:
            if (start is not None and tick < start) or (end is not None and tick > end):
                continue
            acc["expected"] += dt
            rec = by_id.get(tid)
            if rec is not None and rec["fresh"]:
                acc["fresh"] += dt
                if rec["kind"] == "line_of_sight" and rec["identity"] is not None:
                    acc["identified"] += dt

    def _threat(self, unit, by_id):
        """Return 'known', 'possible' or None for a unit given fresh enemy contacts."""
        status = None
        for rec in by_id.values():
            if not rec["fresh"]:
                continue
            entry = self.entry(rec["identity"]) if rec["identity"] is not None else None
            d = _dist(unit["pos"], rec["pos"])
            if entry is not None and entry["nominal_dps"] == 0:
                continue
            if entry is not None and entry["nominal_dps"] and entry["weapon_range"] is not None:
                if d <= entry["weapon_range"]:
                    return "known"
            elif d <= self.params.unknown_threat_radius:
                status = "possible"
        return status

    def _survival_step(self, surv, frame, by_id, tick, dt):
        for uid, unit in frame["units"].items():
            if not (self.ever_role(uid, "scout") or self.ever_role(uid, "chaff")):
                continue
            s = surv.setdefault(uid, {"first": tick, "last": tick, "health_min": 1.0, "known_s": 0.0,
                                      "possible_s": 0.0, "definition": unit["definition"]})
            if unit["health"] <= 0:
                continue
            s["last"] = tick
            if unit["max_health"] > 0:
                s["health_min"] = min(s["health_min"], unit["health"] / unit["max_health"])
            threat = self._threat(unit, by_id)
            if threat == "known":
                s["known_s"] += dt
            elif threat == "possible":
                s["possible_s"] += dt

    # --- damage events -------------------------------------------------------
    def _record_for(self, tick):
        i = bisect.bisect_right(self.ticks, tick) - 1
        if i < 0 or (tick - self.ticks[i]) / TICKS_PER_SECOND > self.params.attribution_lookback_s:
            return None
        return self.records[i]

    def _defense_status(self, rec, target):
        p = self.params
        if target is None or not target["fresh"]:
            return "unknown"
        possible = False
        for other in rec["by_id"].values():
            if other["id"] == target["id"] or not other["fresh"] or _dist(other["pos"], target["pos"]) > p.defense_radius:
                continue
            entry = self.entry(other["identity"]) if other["identity"] is not None else None
            if entry is not None and entry["nominal_dps"] == 0:
                continue
            if entry is not None and entry["nominal_dps"]:
                return "defended"
            possible = True
        if possible:
            return "possibly_defended"
        for unit in rec["units"].values():
            sight = self.sensor_range(unit, "line_of_sight") if self.senses(unit) else None
            if sight is not None and _dist(unit["pos"], target["pos"]) + p.defense_radius <= sight:
                return "undefended"
        return "unknown"

    def _damage(self):
        p = self.params
        out = {"events": [], "skipped": {"attacker_not_in_own_view": 0, "target_is_own_unit": 0}}
        agg = {"allied_events": 0, "supported_events": 0, "unsupported_events": 0, "no_frame_events": 0,
               "value_known": 0.0, "value_unknown": 0,
               "explicit_scout_value_known": 0.0, "explicit_scout_value_unknown": 0,
               "explicit_events": 0, "explicit_invalid": 0,
               "scout_sole_cooccurring_value_known": 0.0, "scout_sole_cooccurring_value_unknown": 0,
               "scout_sole_cooccurring_events": 0}
        harass = {"events": 0, "value_known": 0.0, "value_unknown": 0, "by_defense": {},
                  "unflagged_scout_damage": 0.0, "unflagged_scout_events": 0}
        chaff = {"flagged_harassment_events": 0, "flagged_value_known": 0.0, "flagged_value_unknown": 0}
        for ev in self.events:
            if ev["attacker"] not in self.own_ids:
                out["skipped"]["attacker_not_in_own_view"] += 1
                continue
            if ev["target"] in self.own_ids:
                out["skipped"]["target_is_own_unit"] += 1
                continue
            rec = self._record_for(ev["tick"])
            target = None if rec is None else rec["by_id"].get(ev["target"])
            identity = None if target is None else target["identity"]
            if identity is None:  # remembered identity from any earlier frame of this track
                for r in reversed(self.records):
                    if r["tick"] <= ev["tick"] and ev["target"] in r["by_id"] and r["by_id"][ev["target"]]["identity"]:
                        identity = r["by_id"][ev["target"]]["identity"]
                        break
            value = self._event_value(ev, identity)
            item = {"tick": ev["tick"], "attacker": ev["attacker"], "target": ev["target"], "damage": ev["damage"],
                    "target_identity": identity, "value": value, "supported": False, "category": None,
                    "attribution": "none", "causal_claim": False}
            agg["allied_events"] += 1
            self._add(agg, "value", value)
            if rec is None:
                agg["no_frame_events"] += 1
            elif target is not None and target["fresh"]:
                agg["supported_events"] += 1
                item["supported"], item["category"] = True, target["category"]
                item["support_family"] = target["family"]
                if target["category"] == "scout_sole":
                    agg["scout_sole_cooccurring_events"] += 1
                    self._add(agg, "scout_sole_cooccurring_value", value)
            else:
                agg["unsupported_events"] += 1
            att = ev["attribution"]
            if att is not None:
                agg["explicit_events"] += 1
                scout, evidence = att.get("scout_id"), att.get("evidence")
                alive = (rec is not None and scout is not None and str(scout) in rec["units"]
                         and rec["units"][str(scout)]["health"] > 0)
                if scout is None or not isinstance(evidence, str) or not evidence.strip():
                    item["attribution"] = "invalid:missing_scout_or_evidence"
                elif not self.ever_role(str(scout), "scout"):
                    item["attribution"] = "invalid:not_a_scout"
                elif not alive:
                    item["attribution"] = "invalid:scout_not_alive_in_view"
                else:
                    item["attribution"], item["causal_claim"] = "explicit_valid", True
                    self._add(agg, "explicit_scout_value", value)
                if not item["causal_claim"]:
                    agg["explicit_invalid"] += 1
            attacker_role = self.role(ev["attacker"], ev["tick"])
            if attacker_role == "scout":
                if ev["harassment"]:
                    status = self._defense_status(rec, target) if rec is not None else "unknown"
                    item["defense_status"] = status
                    harass["events"] += 1
                    self._add(harass, "value", value)
                    bucket = harass["by_defense"].setdefault(status, {"events": 0, "value_known": 0.0,
                                                                      "value_unknown": 0})
                    bucket["events"] += 1
                    self._add(bucket, "value", value)
                else:
                    harass["unflagged_scout_damage"] += ev["damage"]
                    harass["unflagged_scout_events"] += 1
            elif attacker_role == "chaff" and ev["harassment"]:
                chaff["flagged_harassment_events"] += 1
                self._add(chaff, "flagged_value", value)
            out["events"].append(item)
        c = self.ceiling
        out["allied_damage_value"] = _bounded(agg["value_known"], agg["value_unknown"], c)
        out["scout_sole_cooccurring"] = {
            "events": agg["scout_sole_cooccurring_events"], "causal_claim": False,
            "value": _bounded(agg["scout_sole_cooccurring_value_known"],
                              agg["scout_sole_cooccurring_value_unknown"], c)}
        out["explicit_scout_attributed"] = {
            "events": agg["explicit_events"] - agg["explicit_invalid"], "invalid_attributions": agg["explicit_invalid"],
            "causal_claim": True,
            "value": _bounded(agg["explicit_scout_value_known"], agg["explicit_scout_value_unknown"], c)}
        out["counts"] = {k: agg[k] for k in ("allied_events", "supported_events", "unsupported_events",
                                              "no_frame_events")}
        for bucket in harass["by_defense"].values():
            bucket["value"] = _bounded(bucket.pop("value_known"), bucket.pop("value_unknown"), c)
        out["harassment"] = {"events": harass["events"], "value": _bounded(harass["value_known"],
                                                                           harass["value_unknown"], c),
                             "by_defense_status": harass["by_defense"],
                             "unflagged_scout_damage": harass["unflagged_scout_damage"],
                             "unflagged_scout_events": harass["unflagged_scout_events"],
                             "note": "only events explicitly flagged harassment by an authored scout count"}
        out["chaff_harassment"] = {"events": chaff["flagged_harassment_events"],
                                   "value": _bounded(chaff["flagged_value_known"], chaff["flagged_value_unknown"], c)}
        return out

    @staticmethod
    def _add(bucket, name, value):
        if value is None:
            bucket[name + "_unknown"] += 1
        else:
            bucket[name + "_known"] += value

    def _event_value(self, ev, identity):
        entry = self.entry(identity)
        scalar = _scalar_value(entry, self.params)
        if scalar is None:
            return None
        if ev["kill"]:
            return scalar
        health = entry["health"]
        if not health:
            return None
        return min(1.0, ev["damage"] / health) * scalar

    # --- assembly --------------------------------------------------------------
    def _credit_summary(self, events):
        summary = {}
        for family in FAMILIES:
            cats = {c: 0.0 for c in CATEGORIES}
            possible = reacq = 0.0
            per_scout = {}
            for e in events:
                if e["family"] != family:
                    continue
                cats[e["category"]] += e["amount"]
                if e["category"] == "unattributed" and e["scout_possible"]:
                    possible += e["amount"]
                if e["type"] == "reacquire":
                    reacq += e["amount"]
                for sid in e["scout_ids"]:
                    row = per_scout.setdefault(sid, {"sole": 0.0, "shared": 0.0})
                    only_me = e["category"] == "scout_sole" and e["scout_ids"] == [sid]
                    row["sole" if only_me else "shared"] += e["amount"]
            summary[family] = {
                "by_category": cats, "reacquisition_credit": reacq,
                "scout_lower": cats["scout_sole"], "scout_upper": cats["scout_sole"] + cats["scout_shared"] + possible,
                "team_total": sum(cats.values()), "per_scout": per_scout}
        return summary

    def _assemble(self, cov, cov_possible, stale_s, fresh_any_s, total_s, tracks, events, losses, eng,
                  exp_tot, survival, radar_inside):
        p, c = self.params, self.ceiling
        non_chaff = [e for e in events if not e["chaff"]]
        coverage = {}
        for family in FAMILIES:
            total = sum(cov[family].values())
            lower = cov[family]["scout_sole"]
            upper = lower + cov[family]["scout_shared"] + cov_possible[family]
            coverage[family] = {
                "fresh_seconds_by_category": cov[family], "team_available_fresh_seconds": total,
                "scout_marginal_seconds": {"lower": lower, "upper": upper},
                "scout_marginal_fraction": {"lower": lower / total if total else None,
                                            "upper": upper / total if total else None}}
        tracked = sum(t["tracked_s"] for t in tracks.values())
        fresh = sum(t["fresh_s"] for t in tracks.values())
        track_block = {
            "tracks_ever_fresh": sum(1 for t in tracks.values() if t["ever"]),
            "fresh_seconds": fresh, "tracked_seconds": tracked, "stale_seconds": stale_s,
            "fresh_track_fraction": fresh / tracked if tracked else None,
            "any_fresh_contact_fraction": fresh_any_s / total_s if total_s else None,
            "losses": len(losses), "reacquisitions": sum(t["reacq"] for t in tracks.values()),
            "longest_gap_seconds": max([t["max_gap_s"] for t in tracks.values()] or [0.0]),
            "loss_events": losses,
            "note": "losses coinciding with a scout loss are correlation only (causal_claim=false)"}
        expected = None
        if self.expected is not None:
            e = exp_tot["expected"]
            expected = {"expected_seconds": e, "fresh_seconds": exp_tot["fresh"],
                        "los_identified_seconds": exp_tot["identified"],
                        "fresh_fraction": exp_tot["fresh"] / e if e else None,
                        "identified_fraction": exp_tot["identified"] / e if e else None}
        engagements = []
        for e in self.engagements:
            a = eng[e["id"]]
            window = [x for x in events if e["start"] <= x["tick"] < e["end"] and not x["chaff"]]
            t = a["total"]
            engagements.append({
                "id": e["id"], "target_seconds": t,
                "team_available_fresh_fraction": a["fresh"] / t if t else None,
                "los_identified_fraction": a["identified"] / t if t else None,
                "radar_awareness_only_fraction": a["awareness_only"] / t if t else None,
                "stale_or_absent_fraction": a["stale"] / t if t else None,
                "fresh_seconds_by_category": a["cat"],
                "scout_sole_fraction": a["cat"]["scout_sole"] / t if t else None,
                "allies_alive_fraction": a["ally_alive"] / a["ally_total"] if a["ally_total"] else None,
                "novel_credit_in_window": self._credit_summary(window)})
        damage = self._damage()
        credit = self._credit_summary(non_chaff)
        scouts = {}
        capture_s = (self.ticks[-1] - self.ticks[0]) / TICKS_PER_SECOND
        for uid, s in sorted(survival.items()):
            definition = s["definition"]
            scalar = _scalar_value(self.entry(definition), p)
            lost = uid in self.loss_ticks
            role = "scout" if self.ever_role(uid, "scout") else "chaff"
            lifetime = ((self.loss_ticks[uid] if lost else s["last"]) - s["first"]) / TICKS_PER_SECOND
            scouts[uid] = {
                "role": role, "definition": definition, "value": scalar, "value_known": scalar is not None,
                "lost": lost, "loss_tick": self.loss_ticks.get(uid), "loss_cause": "unknown" if lost else None,
                "lifetime_seconds": lifetime, "capture_seconds": capture_s,
                "min_health_fraction": s["health_min"], "known_threat_seconds": s["known_s"],
                "possible_threat_seconds": s["possible_s"],
                "value_lost": (scalar if lost else 0.0) if scalar is not None else None,
                "value_at_risk_seconds": {
                    "known": None if scalar is None else scalar * s["known_s"],
                    "known_plus_possible": None if scalar is None else scalar * (s["known_s"] + s["possible_s"])},
                "information_credit": ({f: credit[f]["per_scout"].get(uid) for f in FAMILIES}
                                       if role == "scout" else "excluded_chaff")}
        scout_rows = [v for v in scouts.values() if v["role"] == "scout"]
        chaff_rows = [v for v in scouts.values() if v["role"] == "chaff"]
        unknown_values = sum(1 for v in scout_rows if not v["value_known"])
        return {
            "schema": SCHEMA, "diagnostics_only": True,
            "inputs": {"side": self.side, "frames": len(self.frames), "referee_read": False,
                       "params": asdict(p), "sample_gap_seconds_max": max(self.sample_gaps or [0.0]),
                       "unobserved_gap_seconds": self.unobserved_gap_s,
                       "catalog_definitions": len(self.catalog),
                       "unsourced_definitions": sorted(n for n, e in self.catalog.items() if not e["sourced"])},
            "fresh_contact_coverage": coverage,
            "radar_inside_scout_los_range_contacts": radar_inside,
            "tracks": track_block, "expected_target_coverage": expected,
            "information_credit": credit,
            "engagements": engagements,
            "damage": damage,
            "scouts": scouts,
            "scout_summary": {
                "count": len(scout_rows), "lost": sum(1 for v in scout_rows if v["lost"]),
                "value_lost": _bounded(sum(v["value_lost"] or 0.0 for v in scout_rows), unknown_values, c),
                "known_threat_seconds": sum(v["known_threat_seconds"] for v in scout_rows)},
            "chaff": {
                "units": {k: v for k, v in scouts.items() if v["role"] == "chaff"},
                "lost": sum(1 for v in chaff_rows if v["lost"]),
                "value_lost": _bounded(sum(v["value_lost"] or 0.0 for v in chaff_rows),
                                       sum(1 for v in chaff_rows if not v["value_known"]), c),
                "incidental_credit_excluded_from_scout_totals": {
                    f: sum(e["amount"] for e in events if e["chaff"] and e["family"] == f) for f in FAMILIES},
                "diversion": "unknown: capture has no enemy target assignments (see threat_targeting)"},
            "unknowns": self._unknowns(),
            "proposed_schema_extension": proposed_schema_extension(),
            "limitations": [
                "Sensor attribution is range geometry; terrain occlusion is not modelled, so line-of-sight "
                "candidates are an upper set and sole-scout credit is a lower bound.",
                "Co-occurrence of fresh scout coverage with allied damage is never reported as causation.",
                "Frames are held for at most max_hold_s; longer sample gaps are reported as unobserved.",
                "Threat exposure counts only currently fresh enemy contacts.",
            ],
        }

    def _unknowns(self):
        unknowns = []
        contacts = [c for f in self.frames for c in f["contacts"].values()]
        if contacts and not any(c["observers"] is not None for c in contacts):
            unknowns.append({"field": "ReplayContact.observers", "status": "absent", "count": len(contacts),
                             "effect": "attribution inferred from catalog ranges; scout credit reported as "
                                       "[scout_lower, scout_upper] bounds"})
        no_range = {}
        for f in self.frames:
            for u in f["units"].values():
                for kind, field in SENSOR_FIELD.items():
                    if self.sensor_range(u, kind) is None:
                        no_range[(u["definition"], field)] = no_range.get((u["definition"], field), 0) + 1
        if no_range:
            unknowns.append({"field": "ReplayUnit.sight_range/radar_range/sonar_range or catalog range",
                             "status": "partial", "count": sum(no_range.values()),
                             "definitions": sorted({f"{d}:{fld}" for d, fld in no_range}),
                             "effect": "units with unknown range cannot be excluded as sources; widens upper bound"})
        if not self.events:
            unknowns.append({"field": "damage_events", "status": "absent", "count": 0,
                             "effect": "no damage, harassment or attribution metrics"})
        if not self.engagements:
            unknowns.append({"field": "engagements", "status": "absent", "count": 0,
                             "effect": "no information-during-allied-engagement windows"})
        if not self.rows:
            unknowns.append({"field": "assignments", "status": "absent", "count": 0,
                             "effect": "no unit is treated as a scout or chaff"})
        if self.expected is None:
            unknowns.append({"field": "expected_targets", "status": "absent", "count": 0,
                             "effect": "coverage denominator is the set of tracks ever fresh, not all enemies"})
        unsourced = sorted(n for n, e in self.catalog.items() if not e["sourced"])
        if unsourced:
            unknowns.append({"field": "catalog.source", "status": "partial", "count": len(unsourced),
                             "definitions": unsourced, "effect": "unsourced entries are treated as unknown values"})
        unknowns.append({"field": "ReplayContact.occluded_by_terrain", "status": "absent", "count": len(contacts),
                         "effect": "occlusion is not modelled"})
        return unknowns


def analyze(capture, *, side, catalog, assignments=(), scouts=(), engagements=(), damage_events=(),
            expected_targets=None, params=None):
    """Return the diagnostics dictionary (JSON serializable). Never reads `referee`."""
    return _Analysis(capture, side, catalog, assignments, scouts, engagements, damage_events,
                     expected_targets, params).run()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--input", required=True, type=Path,
                        help="JSON with capture, side, catalog and optional assignments/scouts/engagements/"
                             "damage_events/expected_targets/params")
    parser.add_argument("--out", type=Path, help="write JSON here instead of stdout")
    parser.add_argument("--replace-existing", action="store_true",
                        help="explicitly allow replacing an existing report at --out (never the input or a link to it)")
    args = parser.parse_args(argv)
    # ACH-1305: the report destination may never be, alias or replace the input capture.
    tools_dir = str(Path(__file__).resolve().parent)
    if tools_dir not in sys.path:
        sys.path.insert(0, tools_dir)
    import report_output
    guard = dict(protected_files=[args.input], replace_existing=args.replace_existing)
    try:
        report_output.check_destinations([("--out", args.out, None)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused (nothing written): {exc}", file=sys.stderr)
        return 2
    spec = json.loads(args.input.read_text(encoding="utf-8"))
    params = Params(**spec["params"]) if spec.get("params") else None
    result = analyze(spec["capture"], side=spec["side"], catalog=spec["catalog"],
                     assignments=spec.get("assignments", ()), scouts=spec.get("scouts", ()),
                     engagements=spec.get("engagements", ()), damage_events=spec.get("damage_events", ()),
                     expected_targets=spec.get("expected_targets"), params=params)
    text = json.dumps(result, indent=2, sort_keys=True, allow_nan=False) + "\n"
    if args.out:
        try:
            report_output.publish_reports([("--out", args.out, text)], **guard)
        except report_output.ReportOutputError as exc:
            print(f"report output refused (nothing written): {exc}", file=sys.stderr)
            return 2
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
