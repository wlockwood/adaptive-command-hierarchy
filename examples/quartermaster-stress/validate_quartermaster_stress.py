#!/usr/bin/env python3
"""Deterministic source-only validator and self-test suite for Quartermaster stress fixtures.

Checks manifest integrity, bounded sizes, source-backed catalog costs/build rates,
lawful-observation causality (no future-event leakage), resource/ledger conservation
(no impossible resource creation), unique unit/factory/builder assignment (no duplicate
assignments), and finite bounded priority escalation (no permanent high-priority lock).

Executes purely on JSON fixtures in memory and on disk; launches no World or trainer.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).absolute().parents[2]
DEFAULT_MANIFEST = Path(__file__).with_name("manifest.json")
ALLOWED_FACTIONS = {"armada", "cortex", "legion"}
ALLOWED_ROLES = {"factory", "builder", "combat", "structure"}
TOLERANCE = 1e-4
MAX_TICKS_BOUND = 9000
MAX_EVENTS_BOUND = 64


class ValidationError(ValueError):
    """Raised when a fixture or manifest violates any accounting or safety invariant."""

    def __init__(self, code: str, message: str) -> None:
        super().__init__(f"[{code}] {message}")
        self.code = code


def is_finite_nonneg(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value) and value >= 0.0


def is_finite_pos(value: Any) -> bool:
    return is_finite_nonneg(value) and float(value) > 0.0


def require_keys(obj: Any, keys: list[str], context: str) -> dict[str, Any]:
    if not isinstance(obj, dict):
        raise ValidationError("missing_metadata", f"{context}: expected object, got {type(obj).__name__}")
    for key in keys:
        if key not in obj or obj[key] is None:
            raise ValidationError("missing_metadata", f"{context}: missing required field '{key}'")
    return obj


def load_catalog_sources(paths: Any, context: str) -> dict[str, dict[str, Any]]:
    if not isinstance(paths, list) or not paths:
        raise ValidationError("missing_metadata", f"{context}: catalog_sources must be a non-empty list")
    sources = {}
    for name in paths:
        if not isinstance(name, str) or not name:
            raise ValidationError("invalid_catalog_source", f"{context}: invalid catalog path {name!r}")
        path = Path(name)
        if path.anchor or ".." in path.parts or name in sources:
            raise ValidationError("invalid_catalog_source", f"{context}: invalid or repeated catalog path {name!r}")
        try:
            source = load_json(ROOT / path)
        except (OSError, ValueError) as exc:
            raise ValidationError("invalid_catalog_source", f"{context}: cannot load catalog {name!r}") from exc
        units = source.get("unit_catalog") if isinstance(source, dict) else None
        if not isinstance(units, dict) or not units:
            raise ValidationError("invalid_catalog_source", f"{context}: {name!r} has no unit catalog")
        sources[name] = units
    return sources


def validate_unit_catalog(catalog: Any, sources: dict[str, dict[str, Any]], context: str) -> dict[str, dict[str, Any]]:
    if not isinstance(catalog, dict) or not catalog:
        raise ValidationError("missing_metadata", f"{context}: unit_catalog must be a non-empty object")
    for name, entry in catalog.items():
        ctx = f"{context}.unit_catalog[{name}]"
        require_keys(entry, ["role", "metal_cost", "energy_cost", "build_time", "build_power", "speed", "health", "build_options", "source_catalog"], ctx)
        if entry["role"] not in ALLOWED_ROLES:
            raise ValidationError("invalid_metadata", f"{ctx}: unknown role {entry['role']!r}")
        for num_field in ("metal_cost", "energy_cost", "build_power", "speed"):
            if not is_finite_nonneg(entry[num_field]):
                raise ValidationError("invalid_metadata", f"{ctx}: {num_field} must be finite >= 0")
        if not is_finite_pos(entry["build_time"]):
            raise ValidationError("invalid_metadata", f"{ctx}: build_time must be finite > 0")
        if not is_finite_pos(entry["health"]):
            raise ValidationError("invalid_metadata", f"{ctx}: health must be finite > 0")
        if entry["role"] in ("factory", "builder") and not is_finite_pos(entry["build_power"]):
            raise ValidationError("invalid_metadata", f"{ctx}: {entry['role']} requires build_power > 0")
        source_name = entry["source_catalog"]
        if not isinstance(source_name, str) or source_name not in sources:
            raise ValidationError("invalid_catalog_source", f"{ctx}: catalog must be listed by the fixture")
        source = sources[source_name].get(name)
        if not isinstance(source, dict):
            raise ValidationError("catalog_mismatch", f"{ctx}: no source entry in {source_name!r}")
        simulation = source.get("simulation")
        expected = {
            "metal_cost": source.get("metal_cost"), "energy_cost": source.get("energy_cost"),
            "build_time": source.get("build_time"), "build_power": source.get("build_speed"),
            "speed": simulation.get("max_speed") if isinstance(simulation, dict) else None,
        }
        for field, value in expected.items():
            if not is_finite_nonneg(value) or not math.isclose(entry[field], value, rel_tol=0.0, abs_tol=TOLERANCE):
                raise ValidationError("catalog_mismatch", f"{ctx}: {field} does not match source value {value!r}")
        opts = entry["build_options"]
        source_opts = source.get("build_options")
        if not isinstance(opts, list) or (entry["role"] == "factory" and not opts):
            raise ValidationError("invalid_metadata", f"{ctx}: invalid build_options")
        if not isinstance(source_opts, list) or any(not isinstance(opt, str) or opt not in source_opts for opt in opts):
            raise ValidationError("catalog_mismatch", f"{ctx}: build_options includes an unavailable product")
        source_role = "combat"
        for flag, role in (("is_factory", "factory"), ("is_builder", "builder"), ("is_building", "structure")):
            if source.get(flag) is True:
                source_role = role
                break
        if entry["role"] != source_role:
            raise ValidationError("catalog_mismatch", f"{ctx}: role does not match source role {source_role!r}")
    return catalog


def validate_fixture(data: dict[str, Any], name: str = "<memory>", *, sources: dict[str, dict[str, Any]] | None = None) -> None:
    require_keys(
        data,
        [
            "schema_version",
            "id",
            "seed",
            "faction",
            "stress_regime",
            "catalog_sources",
            "max_ticks",
            "max_events",
            "max_priority_ticks",
            "initial_resources",
            "authorization",
            "unit_catalog",
            "initial_units",
            "wind_schedule",
            "observation_events",
            "steps",
            "invariants",
            "expected",
        ],
        name,
    )
    if data["schema_version"] != 1:
        raise ValidationError("invalid_metadata", f"{name}: unsupported schema_version {data['schema_version']!r}")
    if not isinstance(data["seed"], int) or isinstance(data["seed"], bool) or data["seed"] < 0:
        raise ValidationError("invalid_metadata", f"{name}: seed must be a non-negative integer")
    if data["faction"] not in ALLOWED_FACTIONS:
        raise ValidationError("invalid_metadata", f"{name}: unsupported faction {data['faction']!r}")
    source_paths = data["catalog_sources"]
    if not isinstance(source_paths, list) or not source_paths:
        raise ValidationError("missing_metadata", f"{name}: catalog_sources must be a non-empty list")
    if sources is None:
        sources = load_catalog_sources(source_paths, name)
    elif any(not isinstance(path, str) or path not in sources for path in source_paths) or len(set(source_paths)) != len(source_paths):
        raise ValidationError("invalid_catalog_source", f"{name}: catalog_sources must be unique catalogs from the manifest")
    required_invariants = ["require_budget_conservation", "require_unique_unit_handoff", "require_priority_cleared_by_end"]
    invariants = require_keys(data["invariants"], required_invariants, f"{name}.invariants")
    if any(invariants[key] is not True for key in required_invariants):
        raise ValidationError("invalid_metadata", f"{name}: mandatory invariants must be true")

    max_ticks = data["max_ticks"]
    max_events = data["max_events"]
    max_priority_ticks = data["max_priority_ticks"]
    if not isinstance(max_ticks, int) or max_ticks <= 0 or max_ticks > MAX_TICKS_BOUND:
        raise ValidationError("unbounded_size", f"{name}: max_ticks={max_ticks} out of [1, {MAX_TICKS_BOUND}]")
    if not isinstance(max_events, int) or max_events <= 0 or max_events > MAX_EVENTS_BOUND:
        raise ValidationError("unbounded_size", f"{name}: max_events={max_events} out of [1, {MAX_EVENTS_BOUND}]")
    if not isinstance(max_priority_ticks, int) or max_priority_ticks <= 0 or max_priority_ticks > max_ticks:
        raise ValidationError("unbounded_priority", f"{name}: max_priority_ticks must be in [1, max_ticks]")

    catalog = validate_unit_catalog(data["unit_catalog"], {path: sources[path] for path in source_paths}, name)

    init_res = require_keys(data["initial_resources"], ["metal", "energy"], f"{name}.initial_resources")
    auth = require_keys(data["authorization"], ["id", "metal", "energy", "expires_tick"], f"{name}.authorization")
    if not (is_finite_nonneg(init_res["metal"]) and is_finite_nonneg(init_res["energy"])):
        raise ValidationError("invalid_metadata", f"{name}: initial_resources must be finite >= 0")
    if not (is_finite_nonneg(auth["metal"]) and is_finite_nonneg(auth["energy"])):
        raise ValidationError("invalid_metadata", f"{name}: authorization limit must be finite >= 0")
    if not isinstance(auth["expires_tick"], int) or auth["expires_tick"] <= 0:
        raise ValidationError("invalid_metadata", f"{name}: authorization.expires_tick must be > 0")

    wind = data["wind_schedule"]
    if not isinstance(wind, list) or not wind:
        raise ValidationError("missing_metadata", f"{name}: wind_schedule must be non-empty")
    prev_wind_tick = -1
    for idx, w in enumerate(wind):
        require_keys(w, ["tick", "wind_min", "wind_max", "wind_speed"], f"{name}.wind_schedule[{idx}]")
        if w["tick"] < prev_wind_tick or w["tick"] > max_ticks:
            raise ValidationError("invalid_timeline", f"{name}.wind_schedule[{idx}]: non-monotone or out-of-range tick")
        if not (is_finite_nonneg(w["wind_min"]) and is_finite_nonneg(w["wind_max"]) and is_finite_nonneg(w["wind_speed"])):
            raise ValidationError("invalid_metadata", f"{name}.wind_schedule[{idx}]: wind values must be finite >= 0")
        if w["wind_speed"] < w["wind_min"] - TOLERANCE or w["wind_speed"] > w["wind_max"] + TOLERANCE:
            raise ValidationError("invalid_metadata", f"{name}.wind_schedule[{idx}]: wind_speed outside [min, max]")
        prev_wind_tick = w["tick"]

    obs_events_by_id: dict[str, dict[str, Any]] = {}
    for idx, ev in enumerate(data["observation_events"]):
        require_keys(ev, ["event_id", "kind", "occurred_tick", "observed_tick"], f"{name}.observation_events[{idx}]")
        ev_id = str(ev["event_id"])
        if ev_id in obs_events_by_id:
            raise ValidationError("duplicate_id", f"{name}: duplicate observation_event '{ev_id}'")
        if ev["observed_tick"] < ev["occurred_tick"] or ev["observed_tick"] > max_ticks:
            raise ValidationError("invalid_timeline", f"{name}: invalid occurred/observed tick order in '{ev_id}'")
        obs_events_by_id[ev_id] = ev

    steps = data["steps"]
    if not isinstance(steps, list) or not steps or len(steps) > max_events:
        raise ValidationError("unbounded_size", f"{name}: steps count {len(steps) if isinstance(steps, list) else -1} out of bounds")

    metal_stock = float(init_res["metal"])
    energy_stock = float(init_res["energy"])
    auth_metal_cap = float(auth["metal"])
    auth_energy_cap = float(auth["energy"])

    active_reservations: dict[int, tuple[float, float]] = {}
    reserved_metal = 0.0
    reserved_energy = 0.0
    delivered_units: set[int] = set()
    orphan_units: set[int] = set()
    unit_owners: dict[int, str] = {}
    busy_factories: dict[int, int] = {}
    busy_builders: dict[int, int] = {}
    cancel_proposals: dict[int, int] = {}  # proposal_id -> factory_id
    high_priority_windows: dict[int, tuple[int, int]] = {}  # unit_id -> (start_tick, expires_tick)
    credited_reclaims: set[str] = set()
    prev_tick = -1

    for u in data["initial_units"]:
        require_keys(u, ["id", "definition", "role", "position", "health", "max_health", "active"], f"{name}.initial_units")
        if u["definition"] not in catalog:
            raise ValidationError("unknown_definition", f"{name}: initial unit definition '{u['definition']}' missing from catalog")

    for step_idx, step in enumerate(steps):
        ctx = f"{name}.steps[{step_idx}]"
        require_keys(step, ["tick", "snapshot_units", "resources", "income_delta", "feedback"], ctx)
        tick = step["tick"]
        if not isinstance(tick, int) or tick < prev_tick or tick > max_ticks:
            raise ValidationError("invalid_timeline", f"{ctx}: non-monotone or out-of-range tick {tick}")
        prev_tick = tick

        # Expire elapsed high-priority windows automatically when tick reaches expiry
        for uid in list(high_priority_windows):
            _start_t, exp_t = high_priority_windows[uid]
            if tick >= exp_t:
                del high_priority_windows[uid]

        # 1. Check lawful observation / future-event leakage
        observation_ids = step.get("triggered_by_observations", [])
        if not isinstance(observation_ids, list) or any(not isinstance(ref, str) for ref in observation_ids):
            raise ValidationError("invalid_metadata", f"{ctx}: observation references must be a list of strings")
        if len(observation_ids) != len(set(observation_ids)):
            raise ValidationError("duplicate_id", f"{ctx}: repeated observation reference")
        for ref_id in observation_ids:
            if ref_id not in obs_events_by_id:
                raise ValidationError("missing_metadata", f"{ctx}: unknown observation reference '{ref_id}'")
            ev = obs_events_by_id[ref_id]
            if tick < ev["observed_tick"]:
                raise ValidationError(
                    "future_event_leakage",
                    f"{ctx}: step at tick {tick} acts on observation '{ref_id}' not disclosed until tick {ev['observed_tick']}",
                )

        # 2. Check resource conservation (impossible resource creation)
        inc = require_keys(step["income_delta"], ["metal", "energy", "reclaim_metal", "reclaim_energy"], f"{ctx}.income_delta")
        for f in ("metal", "energy", "reclaim_metal", "reclaim_energy"):
            if not is_finite_nonneg(inc[f]):
                raise ValidationError("invalid_metadata", f"{ctx}.income_delta.{f}: must be finite >= 0")

        if inc["reclaim_metal"] > 0 or inc["reclaim_energy"] > 0:
            reclaim_ids = [r for r in observation_ids if obs_events_by_id[r]["kind"] == "reclaim_windfall"]
            if not reclaim_ids or credited_reclaims.intersection(reclaim_ids):
                raise ValidationError("impossible_resource_creation", f"{ctx}: reclaim requires a previously uncredited observation")
            reclaim_refs = [obs_events_by_id[r] for r in reclaim_ids]
            if any(not is_finite_nonneg(e.get(resource)) for e in reclaim_refs for resource in ("metal", "energy")):
                raise ValidationError("invalid_metadata", f"{ctx}: reclaim observation amounts must be finite and nonnegative")
            max_m = sum(e["metal"] for e in reclaim_refs)
            max_e = sum(e["energy"] for e in reclaim_refs)
            if inc["reclaim_metal"] > max_m + TOLERANCE or inc["reclaim_energy"] > max_e + TOLERANCE:
                raise ValidationError("impossible_resource_creation", f"{ctx}: reclaim delta exceeds observed reclaim event")
            credited_reclaims.update(reclaim_ids)

        step_spend_m = 0.0
        step_spend_e = 0.0
        fb = require_keys(step["feedback"], ["commands", "production"], f"{ctx}.feedback")
        for cmd_res in fb["commands"]:
            pid = int(cmd_res["proposal"])
            if cmd_res.get("accepted") and pid in cancel_proposals:
                fid_freed = cancel_proposals.pop(pid)
                busy_factories.pop(fid_freed, None)
        for prod in fb["production"]:
            pkind = prod.get("kind")
            if pkind == "progress":
                sp = prod.get("spent_delta", {"metal": 0.0, "energy": 0.0})
                if not (is_finite_nonneg(sp["metal"]) and is_finite_nonneg(sp["energy"])):
                    raise ValidationError("impossible_resource_creation", f"{ctx}: negative or invalid spend delta")
                step_spend_m += float(sp["metal"])
                step_spend_e += float(sp["energy"])
            elif pkind == "released":
                uid = int(prod["unit"])
                jid = int(prod["job"])
                if uid in orphan_units:
                    raise ValidationError("duplicate_assignment", f"{ctx}: orphan unit {uid} released twice")
                if prod.get("orphan", False):
                    orphan_units.add(uid)
                busy_factories = {f_id: job for f_id, job in busy_factories.items() if job != jid}
            elif pkind == "canceled":
                jid = int(prod["job"])
                busy_factories = {f_id: job for f_id, job in busy_factories.items() if job != jid}

        rep_res = require_keys(step["resources"], ["metal", "energy"], f"{ctx}.resources")
        if not (is_finite_nonneg(rep_res["metal"]) and is_finite_nonneg(rep_res["energy"])):
            raise ValidationError("impossible_resource_creation", f"{ctx}: non-finite or negative reported stock")

        max_lawful_metal = metal_stock + float(inc["metal"]) + float(inc["reclaim_metal"]) - step_spend_m
        max_lawful_energy = energy_stock + float(inc["energy"]) + float(inc["reclaim_energy"]) - step_spend_e
        if float(rep_res["metal"]) > max_lawful_metal + TOLERANCE:
            raise ValidationError(
                "impossible_resource_creation",
                f"{ctx}: reported metal {rep_res['metal']} exceeds lawful upper bound {max_lawful_metal:.3f}",
            )
        if float(rep_res["energy"]) > max_lawful_energy + TOLERANCE:
            raise ValidationError(
                "impossible_resource_creation",
                f"{ctx}: reported energy {rep_res['energy']} exceeds lawful upper bound {max_lawful_energy:.3f}",
            )
        metal_stock = float(rep_res["metal"])
        energy_stock = float(rep_res["energy"])

        # 3. Validate capability request against catalog (source-backed costs & producers)
        req = step.get("request")
        if req is not None:
            require_keys(req, ["id", "revision", "product", "deadline", "rally"], f"{ctx}.request")
            prod_name = req["product"]
            if prod_name in catalog:
                pass
            elif step.get("expect_unknown_or_insufficient_tech", False):
                pass
            else:
                raise ValidationError("unknown_definition", f"{ctx}: request product '{prod_name}' absent from catalog")

        # 4. Check expected ledger reservations & commands for duplicate assignments and priority bounds
        for res_ev in step.get("ledger_events", []):
            kind = res_ev.get("kind")
            rid = int(res_ev["reservation"])
            if kind == "reserve":
                m = float(res_ev["metal"])
                e = float(res_ev["energy"])
                if m < 0.0 or e < 0.0:
                    raise ValidationError("impossible_resource_creation", f"{ctx}: negative reservation amount")
                if rid in active_reservations:
                    raise ValidationError("duplicate_assignment", f"{ctx}: duplicate reservation id {rid}")
                if reserved_metal + m > auth_metal_cap + TOLERANCE or reserved_energy + e > auth_energy_cap + TOLERANCE:
                    raise ValidationError("impossible_resource_creation", f"{ctx}: reservation exceeds authorization limit")
                active_reservations[rid] = (m, e)
                reserved_metal += m
                reserved_energy += e
            elif kind == "release":
                if rid not in active_reservations:
                    raise ValidationError("invalid_accounting", f"{ctx}: release of unknown reservation {rid}")
                rel_m = float(res_ev["unspent_metal"])
                rel_e = float(res_ev["unspent_energy"])
                spent_m = float(res_ev["spent_metal"])
                spent_e = float(res_ev["spent_energy"])
                orig_m, orig_e = active_reservations.pop(rid)
                if abs((rel_m + spent_m) - orig_m) > TOLERANCE or abs((rel_e + spent_e) - orig_e) > TOLERANCE:
                    raise ValidationError(
                        "impossible_resource_creation",
                        f"{ctx}: reservation {rid} spent+released != reserved ({spent_m}+{rel_m} vs {orig_m})",
                    )
                reserved_metal -= rel_m
                reserved_energy -= rel_e

        for cmd in step.get("expected_commands", []):
            ckind = cmd.get("kind")
            if ckind == "queue_production":
                fid = int(cmd["factory"])
                jid = int(cmd["job"])
                retry = bool(cmd.get("retry", False))
                if fid in busy_factories and busy_factories[fid] != jid and not retry:
                    raise ValidationError("duplicate_assignment", f"{ctx}: factory {fid} assigned concurrent job {jid}")
                busy_factories[fid] = jid
            elif ckind == "cancel_production":
                if step.get("mark_proposal_id") is not None:
                    cancel_proposals[int(step["mark_proposal_id"])] = int(cmd["factory"])
            elif ckind == "build":
                bid = int(cmd["builder"])
                jid = int(cmd["job"])
                if bid in busy_builders and busy_builders[bid] != jid:
                    raise ValidationError("duplicate_assignment", f"{ctx}: builder {bid} assigned concurrent job {jid}")
                busy_builders[bid] = jid
            elif ckind == "set_build_priority":
                uid = int(cmd["builder"])
                high = bool(cmd["high"])
                exp = cmd.get("expires")
                if high:
                    if not isinstance(exp, int) or isinstance(exp, bool):
                        raise ValidationError("permanent_high_priority_escalation", f"{ctx}: missing finite expires on high=true")
                    if exp <= tick or (exp - tick) > max_priority_ticks or exp > max_ticks:
                        raise ValidationError(
                            "permanent_high_priority_escalation",
                            f"{ctx}: high priority expires={exp} exceeds bound {max_priority_ticks} from tick {tick}",
                        )
                    high_priority_windows[uid] = (tick, exp)
                else:
                    high_priority_windows.pop(uid, None)

        for d_ev in step.get("expected_deliveries", []):
            uid = int(d_ev["unit"])
            owner = str(d_ev["owner"])
            if uid in orphan_units:
                raise ValidationError("duplicate_assignment", f"{ctx}: orphan unit {uid} must never be handed off")
            if uid in delivered_units or uid in unit_owners:
                raise ValidationError("duplicate_assignment", f"{ctx}: unit {uid} delivered/assigned more than once")
            delivered_units.add(uid)
            unit_owners[uid] = owner

    if high_priority_windows:
        raise ValidationError(
            "permanent_high_priority_escalation",
            f"{name}: high-priority escalation left active at fixture end: {high_priority_windows}",
        )


def load_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8-sig"))


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_manifest(manifest_path: Path) -> list[dict[str, Any]]:
    manifest = load_json(manifest_path)
    require_keys(
        manifest,
        ["schema_version", "fixture_count", "catalog_sources", "fixtures", "later_evaluation_proposal"],
        "manifest.json",
    )
    if manifest["schema_version"] != 1:
        raise ValidationError("invalid_metadata", f"manifest schema_version {manifest['schema_version']!r}")
    sources = load_catalog_sources(manifest["catalog_sources"], "manifest.json")
    proposal = manifest["later_evaluation_proposal"]
    if not isinstance(proposal, dict) or proposal.get("executed") is not False:
        raise ValidationError("invalid_metadata", "later_evaluation_proposal.executed must be explicitly false")

    fixtures_meta = manifest["fixtures"]
    if not isinstance(fixtures_meta, list) or len(fixtures_meta) != manifest["fixture_count"]:
        raise ValidationError("invalid_metadata", "manifest fixture_count mismatch")

    seen_ids: set[str] = set()
    loaded: list[dict[str, Any]] = []
    base_dir = manifest_path.parent
    for entry in fixtures_meta:
        require_keys(entry, ["id", "path", "sha256", "faction", "stress_regime", "seed"], "manifest.fixtures")
        fid = entry["id"]
        if fid in seen_ids:
            raise ValidationError("duplicate_id", f"duplicate fixture id '{fid}' in manifest")
        seen_ids.add(fid)
        fpath = (base_dir / entry["path"]).resolve()
        if not fpath.is_file():
            raise ValidationError("missing_metadata", f"fixture file missing: {entry['path']}")
        actual_sha = sha256_file(fpath)
        if actual_sha != entry["sha256"]:
            raise ValidationError("hash_mismatch", f"{entry['path']}: sha256 {actual_sha} != {entry['sha256']}")
        data = load_json(fpath)
        if any(data.get(key) != entry[key] for key in ("id", "faction", "seed", "stress_regime")):
            raise ValidationError("invalid_metadata", f"{entry['path']}: fixture metadata disagrees with manifest")
        validate_fixture(data, entry["path"], sources=sources)
        loaded.append(data)
    return loaded


def expect_rejected(mutated: dict[str, Any], label: str, expected_code: str) -> None:
    try:
        validate_fixture(mutated, f"adversarial:{label}")
    except ValidationError as err:
        if err.code != expected_code:
            raise AssertionError(f"{label}: expected error code {expected_code}, got {err.code} ({err})")
        return
    raise AssertionError(f"{label}: adversarial fixture unexpectedly passed validation")


def run_self_tests(loaded: list[dict[str, Any]]) -> int:
    if not loaded:
        raise AssertionError("no loaded fixtures for self-test")
    base = copy.deepcopy(loaded[0])

    # 1. Fail-closed missing metadata
    m1 = copy.deepcopy(base)
    del m1["seed"]
    expect_rejected(m1, "missing_seed", "missing_metadata")

    # 2. Impossible resource creation
    m2 = copy.deepcopy(base)
    m2["steps"][0]["resources"]["metal"] = float(m2["initial_resources"]["metal"]) + 5000.0
    expect_rejected(m2, "invented_metal", "impossible_resource_creation")

    # 3. Future-event leakage
    m3 = copy.deepcopy(base)
    m3["observation_events"] = [
        {"event_id": "future_shock", "kind": "reclaim_windfall", "occurred_tick": 90, "observed_tick": 120, "metal": 100.0, "energy": 0.0}
    ]
    m3["steps"][0]["tick"] = 30
    m3["steps"][0]["triggered_by_observations"] = ["future_shock"]
    expect_rejected(m3, "future_event_leakage", "future_event_leakage")

    # 4. Duplicate assignment
    m4 = copy.deepcopy(base)
    if len(m4["steps"]) < 2:
        m4["steps"].append(copy.deepcopy(m4["steps"][0]))
        m4["steps"][-1]["tick"] = m4["steps"][0]["tick"] + 15
    m4["steps"][0]["expected_deliveries"] = [{"unit": 999, "owner": "platoon_1"}]
    m4["steps"][-1]["expected_deliveries"] = [{"unit": 999, "owner": "platoon_2"}]
    expect_rejected(m4, "duplicate_delivery", "duplicate_assignment")

    # 5. Permanent high-priority escalation
    m5 = copy.deepcopy(base)
    m5["steps"][0]["expected_commands"] = [{"kind": "set_build_priority", "builder": 10, "high": True, "expires": m5["max_ticks"] + 500}]
    expect_rejected(m5, "permanent_high_priority", "permanent_high_priority_escalation")

    # 6. Unknown definition fail-closed
    m6 = copy.deepcopy(base)
    m6["steps"][0]["request"] = {"id": 77, "revision": 1, "product": "nonexistent_unit", "deadline": 900, "rally": {"x": 500.0, "z": 500.0}}
    m6["steps"][0]["expect_unknown_or_insufficient_tech"] = False
    expect_rejected(m6, "unknown_definition", "unknown_definition")

    wrong_cost = copy.deepcopy(base)
    wrong_cost["unit_catalog"]["armpw"]["metal_cost"] = 1.0
    expect_rejected(wrong_cost, "fabricated_catalog_cost", "catalog_mismatch")

    missing_catalog = copy.deepcopy(base)
    missing_catalog["catalog_sources"].append("examples/missing/catalog.json")
    expect_rejected(missing_catalog, "missing_catalog", "invalid_catalog_source")

    malformed_invariants = copy.deepcopy(base)
    malformed_invariants["invariants"] = []
    expect_rejected(malformed_invariants, "malformed_invariants", "missing_metadata")

    disabled_invariant = copy.deepcopy(base)
    disabled_invariant["invariants"]["require_priority_cleared_by_end"] = False
    expect_rejected(disabled_invariant, "disabled_priority_invariant", "invalid_metadata")

    repeated_reclaim = copy.deepcopy(next(f for f in loaded if f["stress_regime"] == "reclaim_windfall"))
    reclaim_step = next(i for i, s in enumerate(repeated_reclaim["steps"]) if s["income_delta"]["reclaim_metal"] > 0)
    previous, later = repeated_reclaim["steps"][reclaim_step:reclaim_step + 2]
    later["triggered_by_observations"] = previous["triggered_by_observations"]
    later["income_delta"]["reclaim_metal"] = previous["income_delta"]["reclaim_metal"]
    expect_rejected(repeated_reclaim, "repeated_reclaim_credit", "impossible_resource_creation")

    return 11


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Validate Quartermaster stress fixtures.")
    parser.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST, help="Path to manifest.json")
    parser.add_argument("--self-test", action="store_true", help="Run adversarial negative detector tests in addition to manifest validation")
    args = parser.parse_args(argv)

    loaded = validate_manifest(args.manifest)
    if args.self_test:
        count = run_self_tests(loaded)
        print(f"OK: validated {len(loaded)} Quartermaster stress fixtures and {count} adversarial negative checks passed.")
    else:
        print(f"OK: validated {len(loaded)} Quartermaster stress fixtures from {args.manifest}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
