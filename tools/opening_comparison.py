#!/usr/bin/env python3
"""Paired opening comparison: per-layout, per-side vector deltas between two arms.

python tools/opening_comparison.py --pairs PAIRS.json --out NEW_DIR

Reads existing ach-opening run directories (result.json + manifest.json, and
optionally an archived opening_scorecard scorecard.json) named by a prospective
paired manifest. It never runs a simulator, never trains, never ranks and never
folds the vector into one scalar. Deltas are candidate minus baseline. A missing
or invalid measurement stays null with a reason; it is never zero or success.
Pairs whose arms differ in anything not declared as an intentional policy
difference (or in any protected identity) are invalid and carry no deltas.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import sys
from pathlib import Path

FORMAT = "opening-paired-manifest"
OUTPUT_FORMAT = "opening-paired-comparison"
SPLITS = ("training", "selection", "held_out")
RESOURCES = ("metal", "energy")
CLASSES = ("economy", "production", "defense", "mobile", "unknown")
LOSS_FIELDS = ("generated", "spent", "stored", "overflow")

# Differences in these classes can never be declared intentional.
PROTECTED = {
    "catalog": ("manifest.catalog_identity",),
    "map": ("manifest.map_identity", "manifest.native_map_identity", "manifest.native_world_identity",
            "resolved_config.map_size"),
    "seed": ("result.seed", "resolved_config.seed"),
    "layout": ("resolved_config.starts",),
    "horizon": ("result.ticks", "resolved_config.max_ticks", "manifest.checkpoint_interval_ticks"),
    "scoring": ("resolved_config.temporal_scoring",),
    "resource": ("resolved_config.starting_resources", "resolved_config.total_starting_storage",
                 "resolved_config.investment_limit"),
    "wind": ("manifest.wind_contract",),
}
# Source identities may differ only when the manifest declares them.
SOURCE_PREFIXES = ("manifest.executable_identity", "manifest.native_", "manifest.factory_egress_policy",
                   "manifest.implementation", "manifest.schema_version", "resolved_config.schema_version")
# Path-like or label-only fields: identity is carried by hashes instead.
IGNORED_PATHS = {"resolved_config.name", "manifest.executable", "manifest.scenario", "manifest.qualification",
                 "manifest.frozen_inputs", "manifest.expected", "manifest.trace_owner"}
IGNORED_KEYS = {"path", "source"}
HEADLINE = (
    "horizon.metal.generated", "horizon.metal.spent", "horizon.metal.stored", "horizon.metal.overflow",
    "horizon.energy.generated", "horizon.energy.spent", "horizon.energy.stored", "horizon.energy.overflow",
    "integral.metal.usable_seconds", "integral.energy.usable_seconds",
    "integral.metal.overflow_seconds", "integral.energy.overflow_seconds",
    "combat.dps_seconds", "combat.hp_seconds",
    "loss.count.total", "loss.source_cost.metal", "loss.source_cost.energy",
    "sunk.metal.total", "sunk.energy.total",
    "builder.productive_seconds", "builder.travel_seconds", "builder.unassigned_seconds",
    "jobs.rejected", "jobs.unresolved",
)

_ABSENT = "<absent>"
_scorecard_module = None


def _scorecard():
    """Load the existing scorecard tool read-only; it is never modified."""
    global _scorecard_module
    if _scorecard_module is None:
        path = Path(__file__).with_name("opening_scorecard.py")
        spec = importlib.util.spec_from_file_location("opening_scorecard", path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        _scorecard_module = module
    return _scorecard_module


def _canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def _digest(value):
    return hashlib.sha256(_canonical(value).encode("utf-8")).hexdigest()


def _is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def _nonneg(record, key, integer=False):
    value = record.get(key) if isinstance(record, dict) else None
    if value is None:
        return None
    if not _is_number(value) or value < 0 or (integer and type(value) is not int):
        raise ValueError(f"invalid nonnegative metric {key}: {value!r}")
    return value


# ---------------------------------------------------------------- identities

def _flatten(value, prefix, out):
    if isinstance(value, dict):
        if not value:
            out[prefix] = {}
        for key in sorted(value):
            path = f"{prefix}.{key}"
            if key in IGNORED_KEYS or key.endswith("_path") or path in IGNORED_PATHS:
                continue
            _flatten(value[key], path, out)
    elif isinstance(value, list):
        if not value:
            out[prefix] = []
        for index, child in enumerate(value):
            _flatten(child, f"{prefix}.{index}", out)
    else:
        out[prefix] = value


def _identity_leaves(manifest, result):
    leaves = {}
    config = manifest.get("resolved_config")
    if not isinstance(config, dict):
        raise ValueError("manifest has no resolved_config")
    _flatten({key: value for key, value in manifest.items() if key != "resolved_config"}, "manifest", leaves)
    _flatten(config, "resolved_config", leaves)
    leaves["result.seed"] = result.get("seed")
    leaves["result.ticks"] = result.get("ticks")
    return leaves


def _under(path, prefix):
    return path == prefix or path.startswith(prefix + ".")


def _classify(path):
    for name, prefixes in PROTECTED.items():
        if any(_under(path, prefix) for prefix in prefixes):
            return name
    if any(path.startswith(prefix) for prefix in SOURCE_PREFIXES):
        return "source"
    return "branch"


def _diff(base, cand, intentional):
    """Return (intentional differences, problems) between two flat identity maps."""
    declared, problems = [], []
    for path in sorted(set(base) | set(cand)):
        b, c = base.get(path, _ABSENT), cand.get(path, _ABSENT)
        if b == c and (type(b) is type(c) or (_is_number(b) and _is_number(c))):
            continue
        cls = _classify(path)
        allowed = cls in ("source", "branch") and any(_under(path, item) for item in intentional)
        record = {"path": path, "class": cls, "baseline": b, "candidate": c}
        if allowed:
            declared.append(record)
        elif cls in PROTECTED:
            problems.append({"code": f"identity_mismatch:{cls}",
                             "message": f"{path} differs between arms: {b!r} vs {c!r}"})
        elif cls == "source":
            problems.append({"code": "source_mismatch", "message": f"undeclared source difference at {path}: {b!r} vs {c!r}"})
        else:
            problems.append({"code": "config_drift", "message": f"undeclared branch-setting difference at {path}: {b!r} vs {c!r}"})
    return declared, problems


# ------------------------------------------------------------------ manifest

def _parse_pairs(raw, base):
    if not isinstance(raw, dict) or raw.get("format") != FORMAT or raw.get("schema_version") != 1 \
            or type(raw.get("schema_version")) is not int:
        raise ValueError(f"pair manifest must be format {FORMAT!r} schema_version 1")
    registered = raw.get("registered")
    if not isinstance(registered, dict):
        raise ValueError("registered contract is required")
    horizon = registered.get("horizon_tick")
    if type(horizon) is not int or not 1 <= horizon <= 9000:
        raise ValueError("registered.horizon_tick must be an integer within 1..9000")
    intentional = raw.get("intentional_differences", [])
    if not isinstance(intentional, list) or any(not isinstance(item, str) for item in intentional):
        raise ValueError("intentional_differences must be a list of dotted paths")
    for item in intentional:
        if not item.startswith(("manifest.", "resolved_config.")):
            raise ValueError(f"intentional difference must start with manifest. or resolved_config.: {item}")
        for prefixes in PROTECTED.values():
            if any(_under(item, p) or _under(p, item) for p in prefixes):
                raise ValueError(f"protected identity cannot be declared intentional: {item}")
    layouts = {}
    for layout in raw.get("layouts") or []:
        if not isinstance(layout, dict) or not isinstance(layout.get("id"), str) or layout["id"] in layouts:
            raise ValueError("layouts need unique string ids")
        if layout.get("split") not in SPLITS:
            raise ValueError(f"layout {layout['id']} needs split in {SPLITS}")
        layouts[layout["id"]] = layout
    for layout in layouts.values():
        other = layout.get("reversal_of")
        if other is not None and (other not in layouts or other == layout["id"]):
            raise ValueError(f"layout {layout['id']} reversal_of must name another declared layout")
    pairs, seen = [], set()
    for pair in raw.get("pairs") or []:
        if not isinstance(pair, dict) or not isinstance(pair.get("id"), str) or pair["id"] in seen:
            raise ValueError("pairs need unique string ids")
        seen.add(pair["id"])
        if pair.get("layout") not in layouts:
            raise ValueError(f"pair {pair['id']} names an undeclared layout")
        arms = {}
        for role in ("baseline", "candidate"):
            spec = pair.get(role)
            if not isinstance(spec, dict) or not isinstance(spec.get("run"), str):
                raise ValueError(f"pair {pair['id']} needs {role}.run")
            arms[role] = {"run": (base / spec["run"]).resolve(),
                          "scorecard": (base / spec["scorecard"]).resolve() if spec.get("scorecard") else None}
        if arms["baseline"]["run"] == arms["candidate"]["run"]:
            raise ValueError(f"pair {pair['id']} compares a run with itself")
        pairs.append({"id": pair["id"], "layout": pair["layout"], **arms})
    if not pairs:
        raise ValueError("provide at least one pair")
    return {"registered": registered, "intentional": intentional, "layouts": layouts, "pairs": pairs,
            "label": raw.get("id")}


# ---------------------------------------------------------------- arm loading

def _problem(code, message):
    return {"code": code, "message": message}


def _casualties(result, horizon):
    """Referee-only loss accounting per side, or (None, reason)."""
    referee = result.get("referee")
    if not isinstance(referee, dict) or "casualties" not in referee:
        return None, "casualty channel not recorded"
    if referee.get("native_combat_enabled") is False:
        return None, "native combat disabled; casualty channel is not informative"
    entries = referee["casualties"]
    if not isinstance(entries, list):
        raise ValueError("malformed casualties")
    if referee.get("unattributed_casualties"):
        return None, "unattributed casualties exist; per-side losses are only a lower bound"
    losses = {0: [], 1: []}
    for entry in entries:
        if not isinstance(entry, dict) or entry.get("side") not in (0, 1) or type(entry.get("side")) is not int:
            raise ValueError("malformed casualty side")
        tick = _nonneg(entry, "tick", integer=True)
        if tick is None or tick > horizon:
            raise ValueError("casualty tick missing or after horizon")
        if not isinstance(entry.get("role"), str):
            raise ValueError("malformed casualty role")
        losses[entry["side"]].append(entry)
    return losses, None


def _side_metrics(card_run, result, side, horizon, casualty_losses, casualty_reason):
    """Flat name -> value with reasons for unknowns. All inputs are recorded evidence."""
    values, why = {}, {}

    def put(name, value, reason="not recorded"):
        values[name] = value
        if value is None:
            why[name] = reason

    actor = next(s for s in card_run["actor_legal"]["sides"] if s["side"] == side)
    raw_side = next(s for s in result["sides"] if s["side"] == side)
    for point in actor["checkpoints"]:
        exact = point["sample_tick"] == point["tick"]
        for res in RESOURCES:
            for field in LOSS_FIELDS:
                value = point["economy"][res][field] if exact else None
                put(f"checkpoint.{point['tick']}.{res}.{field}", value, "no exact sample at this checkpoint")
            rate = point["recorded_income_rate"][res] if exact else None
            put(f"checkpoint.{point['tick']}.{res}.income_rate", rate, "no exact sample at this checkpoint")
    for res in RESOURCES:
        for field in LOSS_FIELDS:
            put(f"horizon.{res}.{field}", actor["horizon_economy"][res][field])
    temporal = actor["temporal"]
    reason = "temporal integrals not recorded"
    for res in RESOURCES:
        for label, key in (("generated_seconds", "generated_time"), ("usable_seconds", "usable_time"),
                           ("overflow_seconds", "overflow_time")):
            put(f"integral.{res}.{label}", temporal[f"{res}_{key}"] if temporal else None, reason)
        for label, key in (("generated", "cumulative_generated"), ("overflow", "cumulative_overflow"),
                           ("usable", "usable_generated")):
            put(f"cumulative.{res}.{label}", temporal[key][res] if temporal else None, reason)
    # Only a horizon integral is recorded; no at-time combat samples exist in the schema.
    put("combat.dps_seconds", temporal["combat_dps_seconds"] if temporal else None, reason)
    put("combat.hp_seconds", temporal["combat_hp_seconds"] if temporal else None, reason)
    score = actor["temporal_score"]
    put("recorded_score.total", score["total"] if score else None, "recorded temporal score absent")
    # Referee losses.
    entries = None if casualty_losses is None else casualty_losses[side]
    roles = sorted({e["role"] for e in entries}) if entries else []
    put("loss.count.total", None if entries is None else len(entries), casualty_reason)
    for res in RESOURCES:
        costs = None if entries is None else [(e.get("source_cost") or {}).get(res) for e in entries]
        if costs is not None and any(not _is_number(c) or c < 0 for c in costs):
            put(f"loss.source_cost.{res}", None, "a casualty lacks a recorded source cost")
        else:
            put(f"loss.source_cost.{res}", None if costs is None else math.fsum(costs), casualty_reason)
    values["_loss_roles"] = roles
    for role in roles:
        put(f"loss.count.{role}", len(entries) and sum(e["role"] == role for e in entries))
    # Sunk or abandoned construction (project spend of canceled/lost/unresolved jobs).
    sunk = actor["sunk_terminal_spend_by_class"]
    for res in RESOURCES:
        parts = [] if sunk is None else [(sunk.get(c) or {}).get(res) for c in CLASSES]
        total = None if sunk is None or any(p is None for p in parts) else math.fsum(parts)
        put(f"sunk.{res}.total", total, "sunk spend or source catalog not recorded")
        for cls in CLASSES:
            entry = None if sunk is None else sunk.get(cls)
            put(f"sunk.{cls}.{res}", None if entry is None else entry.get(res), "sunk spend or source catalog not recorded")
    # Builder time.
    util = actor["builder_utilization"]
    for label, key in (("productive_seconds", "productive_builder_seconds"), ("travel_seconds", "travel_builder_seconds"),
                       ("unassigned_seconds", "unassigned_builder_seconds"),
                       ("assigned_nonproductive_seconds", "assigned_nonproductive_builder_seconds"),
                       ("build_power_utilization", "build_power_utilization_fraction")):
        put(f"builder.{label}", util[key] if util else None, "builder utilization not recorded")
    put("builder.native_idle_seconds", actor["idle_builder_seconds"])
    # Jobs: native counters and job states must agree or both are unknown.
    counts = actor["job_counts"]
    native = {"rejected": _nonneg(raw_side, "rejected", integer=True), "unresolved": _nonneg(raw_side, "unresolved", integer=True)}
    for state in ("rejected", "unresolved"):
        state_count = None if counts is None else counts.get(state, 0)
        if native[state] is not None and state_count is not None and native[state] != state_count:
            put(f"jobs.{state}", None, f"native {state} counter ({native[state]}) disagrees with job states ({state_count})")
        else:
            put(f"jobs.{state}", native[state] if native[state] is not None else state_count)
    for state in ("completed", "canceled", "lost", "progressing"):
        put(f"jobs.{state}", None if counts is None else counts.get(state, 0), "job records not recorded")
    return values, why


def _defense_context(card_run, config, side):
    actor = next(s for s in card_run["actor_legal"]["sides"] if s["side"] == side)
    limit = ((config.get("adaptive_economy") or {}).get("max_defenses"))
    jobs = actor["jobs"]
    known = jobs is not None and card_run["inputs"]["catalog"] is not None
    built = sum(1 for j in jobs if j["cost_class"] == "defense" and j["state"] in ("completed", "progressing")) if known else None
    saturated = None if built is None or not _is_number(limit) else built >= limit
    return {"defense_jobs_started": built, "max_defenses": limit if _is_number(limit) else None, "budget_saturated": saturated}


def _load_arm(spec):
    """Load and validate one arm; never raises for bad evidence, records problems instead."""
    osc = _scorecard()
    run = spec["run"]
    arm = {"run": str(run), "problems": [], "ok": False}
    try:
        result, result_receipt, _ = osc._read(run / "result.json")
        manifest, manifest_receipt, _ = osc._read(run / "manifest.json")
    except (OSError, ValueError) as error:
        arm["problems"].append(_problem("unreadable_evidence", f"{run}: {error}"))
        return arm
    arm["inputs"] = {"result": result_receipt, "manifest": manifest_receipt}
    try:
        if spec["scorecard"] is not None:
            card, card_receipt, _ = osc._read(spec["scorecard"])
            arm["inputs"]["scorecard"] = card_receipt
            matches = [entry for entry in card.get("runs", [])
                       if isinstance(entry, dict) and (entry.get("inputs") or {}).get("result", {}).get("sha256") == result_receipt["sha256"]
                       and (entry.get("inputs") or {}).get("manifest", {}).get("sha256") == manifest_receipt["sha256"]]
            if len(matches) != 1:
                arm["problems"].append(_problem("stale_scorecard", "scorecard.json has no unique entry matching this run's result/manifest hashes"))
                return arm
            card_run = matches[0]
        else:
            card_run = osc.build_scorecard([run])["runs"][0]
        horizon = result["ticks"]
        config = manifest["resolved_config"]
        arm["horizon"] = horizon
        if config.get("max_ticks") != horizon:
            arm["problems"].append(_problem("partial_run", f"result ends at {horizon} ticks but the run registered {config.get('max_ticks')}"))
        sides = {s["side"] for s in result["sides"]}
        if sides != {0, 1}:
            arm["problems"].append(_problem("partial_run", f"expected sides 0 and 1, found {sorted(sides)}"))
        for side in result["sides"]:
            temporal = side.get("temporal")
            if isinstance(temporal, dict) and temporal.get("observed_through_tick") != horizon:
                arm["problems"].append(_problem("partial_run", f"side {side['side']} temporal evidence ends at {temporal.get('observed_through_tick')}, not {horizon}"))
        if result.get("seed") != config.get("seed"):
            arm["problems"].append(_problem("identity_mismatch:seed", "result seed differs from the manifest seed"))
        arm["leaves"] = _identity_leaves(manifest, result)
        arm["config"] = config
        starts = config.get("starts")
        if not isinstance(starts, list) or len(starts) != 2:
            raise ValueError("resolved_config.starts must list two starts")
        arm["starts"] = [_canonical(s) for s in starts]
        arm["layout"] = _digest({"map": manifest.get("map_identity"), "native_map": manifest.get("native_map_identity"),
                                 "map_size": config.get("map_size"), "starts": sorted(arm["starts"])})
        arm["seed"] = result.get("seed")
        referee = result.get("referee") if isinstance(result.get("referee"), dict) else {}
        arm["damage_events"] = _nonneg(referee, "damage_events", integer=True)
        losses, reason = _casualties(result, horizon)
        arm["metrics"], arm["why"], arm["defense"] = {}, {}, {}
        if not arm["problems"]:
            for side in (0, 1):
                arm["metrics"][side], arm["why"][side] = _side_metrics(card_run, result, side, horizon, losses, reason)
                arm["defense"][side] = _defense_context(card_run, config, side)
        for key in ("jobs.rejected", "jobs.unresolved"):
            for side, why in arm["why"].items():
                if "disagrees" in why.get(key, ""):
                    arm["problems"].append(_problem("job_counter_inconsistent", f"side {side} {why[key]}"))
    except (KeyError, TypeError, StopIteration, ValueError, AttributeError) as error:
        arm["problems"].append(_problem("malformed_evidence", f"{type(error).__name__}: {error}"))
        return arm
    arm["ok"] = True
    return arm


def _registered_problems(arm, registered):
    problems = []
    leaves = arm["leaves"]
    if arm["horizon"] != registered["horizon_tick"]:
        problems.append(_problem("horizon_mismatch", f"arm horizon {arm['horizon']} != registered {registered['horizon_tick']}"))
    checks = {"manifest.catalog_identity": registered.get("catalog_identity")}
    for key, path in (("temporal_scoring", "resolved_config.temporal_scoring"),
                      ("starting_resources", "resolved_config.starting_resources")):
        if key in registered:
            for sub, value in _flat_expected(registered[key], path):
                checks[sub] = value
    checks.update(registered.get("source_identities") or {})
    for path, expected in checks.items():
        if expected is not None and leaves.get(path, _ABSENT) != expected:
            problems.append(_problem("registered_mismatch", f"{path} is {leaves.get(path, _ABSENT)!r}, registered {expected!r}"))
    return problems


def _flat_expected(value, prefix):
    out = {}
    _flatten(value, prefix, out)
    return list(out.items())


# ------------------------------------------------------------------- pairing

def _delta_vector(base_arm, cand_arm):
    sides = {}
    for side in (0, 1):
        bm, cm = base_arm["metrics"][side], cand_arm["metrics"][side]
        roles = sorted(set(bm.get("_loss_roles", [])) | set(cm.get("_loss_roles", [])))
        names = sorted(n for n in set(bm) | set(cm) if not n.startswith("_"))
        for role in roles:  # absent role in a recorded channel is a true zero
            name = f"loss.count.{role}"
            for metrics in (bm, cm):
                if name not in metrics and metrics.get("loss.count.total") is not None:
                    metrics[name] = 0
            if name not in names:
                names.append(name)
        vector = {}
        for name in sorted(names):
            b, c = bm.get(name), cm.get(name)
            unknown = None
            if b is None:
                unknown = "baseline: " + base_arm["why"][side].get(name, "not recorded")
            elif c is None:
                unknown = "candidate: " + cand_arm["why"][side].get(name, "not recorded")
            delta = None if unknown else c - b
            if delta is not None and not math.isfinite(delta):
                delta, unknown = None, "nonfinite delta"
            vector[name] = {"baseline": b, "candidate": c, "delta": delta, "unknown": unknown}
        sides[str(side)] = vector
    return sides


def _evaluate_pair(pair, arms, parsed):
    base, cand = arms[pair["baseline"]["run"]], arms[pair["candidate"]["run"]]
    record = {"id": pair["id"], "layout": pair["layout"], "split": parsed["layouts"][pair["layout"]]["split"],
              "status": "invalid", "problems": [], "intentional_differences": [], "baseline": {"run": base["run"]},
              "candidate": {"run": cand["run"]}, "deltas": None, "context": None}
    for label, arm in (("baseline", base), ("candidate", cand)):
        record[label]["inputs"] = arm.get("inputs")
        record["problems"] += [{**p, "arm": label} for p in arm["problems"]]
    if base["ok"] and cand["ok"]:
        for label, arm in (("baseline", base), ("candidate", cand)):
            record["problems"] += [{**p, "arm": label} for p in _registered_problems(arm, parsed["registered"])]
        declared, problems = _diff(base["leaves"], cand["leaves"], parsed["intentional"])
        record["intentional_differences"], record["problems"] = declared, record["problems"] + problems
        if base["layout"] != cand["layout"]:
            record["problems"].append(_problem("layout_mismatch", "arms do not share one map/start layout"))
        if not declared:
            record["warnings"] = [_problem("no_intentional_difference", "arms differ in no declared policy setting; this is a replicate, not a policy comparison")]
        record["layout_fingerprint"] = base["layout"]
        record["seed"] = base["seed"]
        record["starts"] = base["starts"]
    if record["problems"]:
        return record
    record["status"] = "valid"
    record["deltas"] = _delta_vector(base, cand)
    record["context"] = {
        "damage_events": {"baseline": base["damage_events"], "candidate": cand["damage_events"]},
        "defense_budget": {"baseline": base["defense"], "candidate": cand["defense"]},
        "pressure_present": None if base["damage_events"] is None or cand["damage_events"] is None
        else bool(base["damage_events"] or cand["damage_events"]),
    }
    record["claims"] = _claims(record["context"])
    record["unknown_metrics"] = sum(1 for v in record["deltas"]["0"].values() if v["unknown"]) + \
        sum(1 for v in record["deltas"]["1"].values() if v["unknown"])
    return record


def _claims(context):
    reasons = ["Casualty, sunk-spend and builder deltas describe this paired run only; no attribution to a defense decision is recorded.",
               "A scripted opponent or one seed cannot establish defense value without a counterfactual and held-out layouts."]
    pressure = context["pressure_present"]
    if pressure is None:
        reasons.append("Combat pressure is unknown (no recorded damage events).")
    elif not pressure:
        reasons.append("No damage events in either arm: lower losses show no defense benefit because nothing tested it.")
    for label in ("baseline", "candidate"):
        for side, info in context["defense_budget"][label].items():
            if info["budget_saturated"]:
                reasons.append(f"{label} side {side} reached its defense budget; a saturated defense result is not proof of defense value.")
    return {"defense_value_proof": False, "reasons": reasons}


def _split_and_reversal_checks(parsed, results):
    manifest_problems = []
    by_layout = {}
    for rec in results:
        if rec["status"] == "valid" or "layout_fingerprint" in rec:
            by_layout.setdefault(rec["layout"], []).append(rec)
    # Layout identity (ignoring seed) must be consistent within a layout id and unique per split.
    fingerprints = {}
    for layout, recs in by_layout.items():
        found = {r["layout_fingerprint"] for r in recs if "layout_fingerprint" in r}
        if len(found) > 1:
            manifest_problems.append(_problem("layout_identity_conflict", f"layout {layout} resolves to several map/start identities"))
            for r in recs:
                r["problems"].append(_problem("layout_identity_conflict", f"layout {layout} resolves to several map/start identities"))
        for fp in found:
            fingerprints.setdefault(fp, set()).add(layout)
    for fp, layouts in fingerprints.items():
        splits = {parsed["layouts"][l]["split"] for l in layouts}
        if len(splits) > 1:
            message = (f"layouts {sorted(layouts)} share one map/start identity but sit in splits {sorted(splits)}; "
                       "held-out evaluation must separate whole layouts, not only seeds or side order")
            manifest_problems.append(_problem("split_leakage", message))
            for layout in layouts:
                for r in by_layout.get(layout, []):
                    r["problems"].append(_problem("split_leakage", message))
    checks = []
    for layout_id, layout in parsed["layouts"].items():
        original_id = layout.get("reversal_of")
        if original_id is None:
            continue
        if layout["split"] != parsed["layouts"][original_id]["split"]:
            message = f"reversal {layout_id} and original {original_id} are in different splits"
            manifest_problems.append(_problem("split_leakage", message))
            for r in by_layout.get(layout_id, []) + by_layout.get(original_id, []):
                r["problems"].append(_problem("split_leakage", message))
        for rev in by_layout.get(layout_id, []):
            matches = [o for o in by_layout.get(original_id, []) if o.get("seed") == rev.get("seed")]
            if len(matches) != 1 or "starts" not in rev or "starts" not in matches[0]:
                rev["problems"].append(_problem("reversal_unmatched", f"no unique {original_id} pair with seed {rev.get('seed')}"))
                continue
            orig = matches[0]
            if rev["starts"] != list(reversed(orig["starts"])):
                rev["problems"].append(_problem("reversal_mismatch", f"starts of {layout_id} are not the exact side swap of {original_id}"))
                continue
            checks.append((rev, orig))
    for rec in results:
        if rec["problems"] and rec["status"] == "valid":
            rec["status"], rec["deltas"], rec["claims"], rec["context"] = "invalid", None, None, None
            rec.pop("unknown_metrics", None)
    reversal = []
    for rev, orig in checks:
        if rev["status"] != "valid" or orig["status"] != "valid":
            continue
        metrics = {}
        for name in HEADLINE:
            slots = []
            for slot in (0, 1):  # start slot k is side k in the original and side 1-k in the reversal
                a, b = orig["deltas"][str(slot)].get(name), rev["deltas"][str(1 - slot)].get(name)
                slots.append([a and a["delta"], b and b["delta"]])
            known = all(v is not None for pair in slots for v in pair)
            sign = lambda x: (x > 0) - (x < 0)
            consistent = None if not known else all(sign(a) == sign(b) for a, b in slots)
            metrics[name] = {"start_slot_deltas": slots, "orientation_consistent": consistent}
        reversal.append({"pair": rev["id"], "against": orig["id"], "layout": rev["layout"], "metrics": metrics})
    return manifest_problems, reversal


def _panels(results):
    panels = {}
    for rec in results:
        if rec["status"] != "valid":
            continue
        base_leaves = rec["_leaves"]
        contract = {path: base_leaves.get(path) for prefixes in (PROTECTED["catalog"], PROTECTED["scoring"], PROTECTED["resource"], PROTECTED["horizon"])
                    for path in base_leaves if any(_under(path, p) for p in prefixes) and path != "result.ticks"}
        contract["source"] = {p: v for p, v in base_leaves.items() if _classify(p) == "source"}
        contract["policy_arm"] = {d["path"]: [d["baseline"], d["candidate"]] for d in rec["intentional_differences"]}
        signature = _digest(contract)[:12]
        entry = panels.setdefault(signature, {"panel": f"panel-{signature}", "contract": contract, "pairs": [], "splits": {}})
        entry["pairs"].append(rec["id"])
        entry["splits"].setdefault(rec["split"], []).append(rec)
    output = []
    for entry in sorted(panels.values(), key=lambda e: e["panel"]):
        tables = {}
        for split, recs in sorted(entry["splits"].items()):
            table = {}
            for name in HEADLINE:
                cell = {"positive": 0, "negative": 0, "zero": 0, "unknown": 0}
                for rec in recs:
                    for side in ("0", "1"):
                        item = rec["deltas"][side].get(name)
                        d = item["delta"] if item else None
                        cell["unknown" if d is None else "positive" if d > 0 else "negative" if d < 0 else "zero"] += 1
                table[name] = cell
            tables[split] = {"pairs": [r["id"] for r in recs], "evidence": "held_out" if split == "held_out" else "not_held_out",
                             "sign_counts_over_pair_sides": table}
        output.append({"panel": entry["panel"], "contract": entry["contract"], "pairs": sorted(entry["pairs"]), "splits": tables})
    return output


def build_comparison(pairs_path):
    pairs_path = Path(pairs_path).resolve()
    raw_bytes = pairs_path.read_bytes()
    raw = json.loads(raw_bytes.decode("utf-8-sig"), parse_constant=lambda v: (_ for _ in ()).throw(ValueError(f"nonfinite JSON value: {v}")))
    parsed = _parse_pairs(raw, pairs_path.parent)
    arms = {}
    for pair in parsed["pairs"]:
        for role in ("baseline", "candidate"):
            spec = pair[role]
            arms.setdefault(spec["run"], _load_arm(spec))
    results = [_evaluate_pair(pair, arms, parsed) for pair in parsed["pairs"]]
    for rec, pair in zip(results, parsed["pairs"]):
        rec["_leaves"] = arms[pair["baseline"]["run"]].get("leaves", {})
    manifest_problems, reversal = _split_and_reversal_checks(parsed, results)
    panels = _panels(results)
    for rec in results:
        rec.pop("starts", None)
    for rec in results:
        rec.pop("_leaves", None)
    held_out = [r["id"] for r in results if r["status"] == "valid" and r["split"] == "held_out"]
    return {
        "schema_version": 1, "format": OUTPUT_FORMAT, "manifest": {"path": str(pairs_path), "sha256": hashlib.sha256(raw_bytes).hexdigest(), "id": parsed["label"]},
        "registered": parsed["registered"], "intentional_differences": parsed["intentional"],
        "notes": ["Deltas are candidate minus baseline per side and per metric. This tool computes no scalar score and no ranking.",
                  "Pairs are comparable only within one panel (identical protected catalog, source, scoring, resource and horizon contract). Panels are never compared with each other.",
                  "Unknown means not recorded or invalid; it is never zero and never success. Pairs with undeclared input drift, partial runs or contract mismatch are invalid and carry no deltas.",
                  "Losses are referee-channel casualties (source cost as recorded); sunk spend is project spend of canceled, lost or unresolved jobs. Combat integrals exist only at the horizon.",
                  "Only held_out pairs are held-out evidence; training and selection pairs are never reported as such, and layouts are split whole (map and starts), not by seed.",
                  "No result establishes defense value: see each pair's claims.defense_value_proof (always false)."],
        "cross_panel_ranking": "refused",
        "all_pairs_valid": all(r["status"] == "valid" for r in results) and not manifest_problems,
        "manifest_problems": manifest_problems,
        "evaluation": {"held_out_pairs_valid": held_out, "held_out_evidence_present": bool(held_out),
                       "splits": {s: sorted(r["id"] for r in results if r["split"] == s) for s in SPLITS}},
        "panels": panels, "pairs": results, "reversal_checks": reversal,
    }


# --------------------------------------------------------------------- report

def _fmt(value):
    if value is None:
        return "unknown"
    return f"{value:,.2f}" if isinstance(value, float) else f"{value:,}"


def _markdown(card):
    lines = ["# Paired opening comparison", "", *["- " + n for n in card["notes"]], "",
             f"Pairs valid: {sum(r['status'] == 'valid' for r in card['pairs'])}/{len(card['pairs'])}. "
             f"Held-out evidence present: {'yes' if card['evaluation']['held_out_evidence_present'] else 'no'}. "
             f"Cross-panel ranking: {card['cross_panel_ranking']}."]
    for problem in card["manifest_problems"]:
        lines.append(f"\n**Manifest problem `{problem['code']}`:** {problem['message']}")
    for panel in card["panels"]:
        lines.append(f"\nPanel `{panel['panel']}`: " + ", ".join(f"{s}: {len(v['pairs'])} pair(s) ({v['evidence']})" for s, v in panel["splits"].items()))
    for rec in card["pairs"]:
        lines += ["", f"## {rec['id']} (layout {rec['layout']}, split {rec['split']}): {rec['status'].upper()}", ""]
        for p in rec["problems"]:
            lines.append(f"- Problem `{p['code']}`{' (' + p['arm'] + ')' if p.get('arm') else ''}: {p['message']}")
        for p in rec.get("warnings", []):
            lines.append(f"- Warning `{p['code']}`: {p['message']}")
        if rec["status"] != "valid":
            lines.append("- No deltas are reported for an invalid pair.")
            continue
        for d in rec["intentional_differences"]:
            lines.append(f"- Intentional difference `{d['path']}`: {d['baseline']!r} -> {d['candidate']!r}")
        for reason in rec["claims"]["reasons"]:
            lines.append(f"- {reason}")
        lines += ["", "| Metric | Side 0 baseline | Side 0 candidate | Side 0 delta | Side 1 baseline | Side 1 candidate | Side 1 delta |",
                  "| --- | --- | --- | --- | --- | --- | --- |"]
        for name in HEADLINE:
            cells = []
            for side in ("0", "1"):
                item = rec["deltas"][side].get(name) or {"baseline": None, "candidate": None, "delta": None}
                cells += [_fmt(item["baseline"]), _fmt(item["candidate"]), _fmt(item["delta"])]
            lines.append(f"| {name} | " + " | ".join(cells) + " |")
    for check in card["reversal_checks"]:
        flags = [v["orientation_consistent"] for v in check["metrics"].values()]
        lines.append(f"\nSide reversal `{check['pair']}` vs `{check['against']}`: orientation consistent on {flags.count(True)}, inconsistent on {flags.count(False)}, unknown on {flags.count(None)} headline metrics.")
    return "\n".join(lines) + "\n"


def write_comparison(pairs_path, out_dir):
    out = Path(out_dir)
    if out.exists():
        raise FileExistsError("comparison output must be a new directory")
    card = build_comparison(pairs_path)
    encoded = json.dumps(card, indent=2, sort_keys=True, allow_nan=False) + "\n"
    report = _markdown(card)
    out.mkdir(parents=True, exist_ok=False)
    for name, text in (("comparison.json", encoded), ("report.md", report)):
        with open(out / name, "x", encoding="utf-8") as handle:
            handle.write(text)
    return card


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pairs", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    try:
        card = write_comparison(args.pairs, args.out)
    except (OSError, ValueError) as error:
        print(f"opening comparison: {error}", file=sys.stderr)
        return 1
    invalid = [r["id"] for r in card["pairs"] if r["status"] != "valid"]
    print(f"Wrote paired comparison to {args.out}; no simulator or training invoked.")
    if invalid or card["manifest_problems"]:
        print(f"Invalid pairs or manifest problems: {invalid or 'manifest-level'}", file=sys.stderr)
        return 3
    return 0


if __name__ == "__main__":
    sys.exit(main())
