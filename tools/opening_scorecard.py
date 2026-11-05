#!/usr/bin/env python3
"""Read compact opening evidence into a vector scorecard; never run a simulator.

python tools/opening_scorecard.py --run DIR [--run DIR...] --out NEW_DIR
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path

TICKS_PER_SECOND = 30
STATES = ("proposed", "dispatched", "accepted", "ordered", "placed", "progressing",
          "completed", "canceled", "lost", "rejected", "unresolved")
CLASSES = ("economy", "production", "defense", "mobile", "unknown")
RESOURCES = ("metal", "energy")


def _reject_constant(value):
    raise ValueError(f"nonfinite JSON value: {value}")


def _finite_tree(value):
    if isinstance(value, float) and not math.isfinite(value):
        raise ValueError("nonfinite numeric evidence")
    if isinstance(value, dict):
        for child in value.values():
            _finite_tree(child)
    elif isinstance(value, list):
        for child in value:
            _finite_tree(child)


def _read(path):
    raw = Path(path).read_bytes()
    value = json.loads(raw.decode("utf-8-sig"), parse_constant=_reject_constant)
    _finite_tree(value)
    if not isinstance(value, dict):
        raise ValueError(f"expected JSON object: {path}")
    return value, {"path": str(Path(path).resolve()), "sha256": hashlib.sha256(raw).hexdigest()}, raw


def _number(record, key, integer=False):
    value = record.get(key) if isinstance(record, dict) else None
    if value is None:
        return None
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or value < 0:
        raise ValueError(f"invalid nonnegative metric {key}: {value!r}")
    if integer and (not isinstance(value, int)):
        raise ValueError(f"expected integer {key}")
    return value


def _pair(value):
    if value is not None and not isinstance(value, dict):
        raise ValueError("resource evidence must be an object or null")
    return {resource: _number(value, resource) for resource in RESOURCES}


def _boolean(record, key):
    value = record.get(key)
    if value is not None and type(value) is not bool:
        raise ValueError(f"expected boolean or null: {key}")
    return value


def _sum_pairs(values):
    pairs = [_pair(value) for value in values]
    result = {}
    for resource in RESOURCES:
        if any(pair[resource] is None for pair in pairs):
            result[resource] = None
        else:
            try:
                result[resource] = math.fsum(pair[resource] for pair in pairs)
            except OverflowError as error:
                raise ValueError("nonfinite resource aggregate") from error
    return result


def _economy(value):
    return {resource: {key: _number(value, f"{resource}_{key}")
                       for key in ("generated", "spent", "stored", "overflow")}
            for resource in RESOURCES}


def _optional_object(record, key):
    value = record.get(key)
    if value is not None and not isinstance(value, dict):
        raise ValueError(f"expected object or null: {key}")
    return value


def _temporal(side, horizon):
    value = _optional_object(side, 'temporal')
    if value is None:
        return None
    if type(value.get('schema_version')) is not int or value['schema_version'] != 1 or value.get('ticks_per_second') != TICKS_PER_SECOND:
        raise ValueError('unsupported temporal evidence schema or clock')
    tick = _number(value, 'observed_through_tick', integer=True)
    if tick is not None and tick > horizon:
        raise ValueError('temporal observation after horizon')
    output = {'schema_version':1, 'ticks_per_second':TICKS_PER_SECOND, 'observed_through_tick':tick}
    for field in ('elapsed_seconds', 'metal_generated_time', 'energy_generated_time',
                  'metal_usable_time', 'energy_usable_time', 'metal_overflow_time',
                  'energy_overflow_time', 'combat_dps_seconds', 'combat_hp_seconds'):
        output[field] = _number(value, field)
    if output['elapsed_seconds'] is not None and output['elapsed_seconds'] > horizon / TICKS_PER_SECOND + 1e-8:
        raise ValueError('temporal elapsed time exceeds horizon')
    for field in ('cumulative_generated', 'cumulative_overflow', 'usable_generated'):
        output[field] = _pair(value.get(field))
    return output


def _builder_utilization(side):
    value = _optional_object(side, 'builder_utilization')
    if value is None:
        return None
    output = {key:_number(value, key) for key in (
        'productive_builder_seconds','travel_builder_seconds','unassigned_builder_seconds',
        'assigned_nonproductive_builder_seconds',
        'productive_build_power_seconds','available_build_power_seconds',
        'health_repaired','metal_reclaimed','energy_reclaimed')}
    used, available = output['productive_build_power_seconds'], output['available_build_power_seconds']
    output['build_power_utilization_fraction'] = used / available if used is not None and available is not None and available > 0 else None
    return output


def _temporal_score(side):
    value = _optional_object(side, 'temporal_score')
    if value is None:
        return None
    if type(value.get('schema_version')) is not int or value['schema_version'] != 1:
        raise ValueError('unsupported recorded temporal score schema')
    output = {'schema_version':1}
    for group in ('normalized','weighted'):
        record = _optional_object(value,group)
        output[group] = {key:_number(record,key) for key in ('usable_metal','usable_energy','combat_dps','combat_hp')}
        if any(number is None for number in output[group].values()):
            raise ValueError('incomplete recorded temporal score')
    output['total'] = _number(value,'total')
    if output['total'] is None:
        raise ValueError('missing recorded temporal score total')
    return output


def _builder_assignments(side, horizon):
    values = _array(side, 'builder_assignments', optional=True)
    if values is None:
        return None
    for value in values:
        tick = _number(value, 'tick', integer=True)
        if tick is None or tick > horizon:
            raise ValueError('invalid builder assignment tick')
        destination = _optional_object(value, 'destination')
        if destination is not None:
            for axis in ('x','z'):
                _number(destination,axis)
    return values


def _energy_opening(side):
    value = _optional_object(side, 'energy_opening')
    if value is None:
        return None
    for field in ('wind_min','wind_max','expected_wind_output','estimated_builder_travel','cluster_radius'):
        _number(value,field)
    _boolean(value,'wind_build_allowed')
    for field in ('early_power','later_power'):
        if field in value and (not isinstance(value[field], list) or any(not isinstance(name,str) for name in value[field])):
            raise ValueError('malformed declared energy mix')
    return value


def _array(record, key, optional=False):
    value = record.get(key)
    if value is None and optional:
        return None
    if not isinstance(value, list) or any(not isinstance(item, dict) for item in value):
        raise ValueError(f"expected object array: {key}")
    return value


def _sides(values):
    found = set()
    for side in values:
        number = side.get("side")
        if type(number) is not int or number not in (0, 1) or number in found:
            raise ValueError("invalid or duplicate side evidence")
        found.add(number)
    return values


def _fnv(raw):
    value = 0xcbf29ce484222325
    for byte in raw:
        value = ((value ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
    return f"fnv1a64:{value:016x}"


def _catalog(run, manifest):
    config = manifest.get("resolved_config") or {}
    raw_path = config.get("catalog_path")
    if not isinstance(raw_path, str) or not raw_path:
        return None, None, "Catalog path is not recorded; source grouping is unknown."
    path = Path(raw_path)
    candidates = [path] if path.is_absolute() else [run / path, Path.cwd() / path]
    path = next((candidate for candidate in candidates if candidate.is_file()), None)
    if path is None:
        return None, None, "Catalog is inaccessible; source grouping is unknown."
    catalog, receipt, raw = _read(path)
    expected = manifest.get("catalog_identity")
    if expected is not None:
        if not isinstance(expected, str):
            raise ValueError("malformed catalog identity")
        if expected.startswith("fnv1a64:"):
            actual = _fnv(raw)
        elif expected.startswith("sha256:"):
            actual = "sha256:" + receipt["sha256"]
        else:
            raise ValueError("unsupported catalog identity format")
        if actual != expected:
            raise ValueError("catalog identity mismatch; refusing source classification")
    units = catalog.get("unit_catalog")
    if not isinstance(units, dict) or any(not isinstance(entry, dict) for entry in units.values()):
        raise ValueError("malformed native unit_catalog")
    return units, receipt, None if expected else "Catalog has no recorded run identity; actual source file hash is included."


def _positive(entry, field):
    value = entry.get(field, 0)
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
        raise ValueError(f"malformed catalog fact {field}")
    return value > 0


def _class(entry):
    if entry is None:
        return "unknown"
    if entry.get("is_factory") is True or entry.get("is_builder") is True:
        return "production"
    if any(_positive(entry, field) for field in ("extracts_metal", "metal_make", "energy_make", "wind_generator", "tidal_generator", "metal_storage", "energy_storage")) or any(
            isinstance(entry.get(field), (int, float)) and entry[field] < 0 for field in ("metal_upkeep", "energy_upkeep")):
        return "economy"
    if entry.get("is_mobile") is True:
        return "mobile"
    if entry.get("is_building") is True:
        simulation = entry.get("simulation") or {}
        if simulation.get("weapons") or any(_positive(entry, field) for field in ("radar_radius", "sonar_radius")):
            return "defense"
    return "unknown"


def _generation(records, catalog, commander):
    if records is None:
        return {key: None for key in ("commander", "extractors", "other", "unknown")}
    buckets = {key: [] for key in ("commander", "extractors", "other", "unknown")}
    for record in records:
        name = record.get("definition")
        entry = catalog.get(name) if catalog is not None else None
        if entry is None:
            group = "unknown"
        elif name == commander:
            group = "commander"
        elif _positive(entry, "extracts_metal"):
            group = "extractors"
        elif commander is None and entry.get("is_builder") is True:
            group = "unknown"
        else:
            group = "other"
        buckets[group].append(record.get("generated"))
    groups = {key: _sum_pairs(values) for key, values in buckets.items()}
    if catalog is None:
        for key in ("commander", "extractors", "other"):
            groups[key] = None
    elif commander is None:
        groups["commander"] = None
    return groups


def _job_metrics(side, events, catalog, horizon):
    jobs = _array(side, "jobs", optional=True)
    if jobs is None:
        return {"jobs": None, "job_counts": None, "completed_history_count": None,
                "first_mex_income_tick": None, "spend_by_class": None, "sunk_terminal_spend_by_class": None}
    definitions = {}
    for unit in (_array(side, "units", optional=True) or []) + (_array(side, "generation", optional=True) or []):
        if unit.get("unit") is not None:
            definitions[str(unit["unit"])] = unit.get("definition")
    for job in jobs:
        if job.get("frame") is not None:
            definitions[str(job["frame"])] = job.get("definition")
    counts = {state: 0 for state in STATES}
    spend, sunk = ({name: [] for name in CLASSES} for _ in range(2))
    output, first_mex, completed = [], [], 0
    identities = set()
    for job in jobs:
        identity = job.get("job")
        if identity is None or str(identity) in identities:
            raise ValueError("missing or duplicate job identity")
        identities.add(str(identity))
        state = job.get("state")
        if state is not None and not isinstance(state, str):
            raise ValueError("malformed job state")
        counts[state or "not_recorded"] = counts.get(state or "not_recorded", 0) + 1
        entry = catalog.get(job.get("definition")) if catalog is not None else None
        classification = _class(entry)
        amount = job.get("spent")
        _pair(amount)
        spend[classification].append(amount)
        if state in ("canceled", "lost", "unresolved"):
            sunk[classification].append(amount)
        timing = {key + "_tick": None for key in ("dispatched", "accepted", "ordered", "placed", "completed")}
        for wrapper in events:
            event = wrapper.get("event") or {}
            if wrapper.get("side") != side["side"] or str(event.get("job")) != str(identity):
                continue
            kind = event.get("kind")
            name = kind if isinstance(kind, str) else next(iter(kind), None) if isinstance(kind, dict) else None
            key = str(name) + "_tick"
            if key in timing:
                tick = _number(event, "tick", integer=True)
                if tick is not None and tick > horizon:
                    raise ValueError("job event after horizon")
                if tick is not None and (timing[key] is None or tick < timing[key]):
                    timing[key] = tick
        for key in ("completed_tick", "first_income_tick"):
            tick = _number(job, key, integer=True)
            if tick is not None and tick > horizon:
                raise ValueError("job milestone after horizon")
            if key == "first_income_tick" or tick is not None:
                timing[key] = tick
        completed += timing["completed_tick"] is not None
        if entry is not None and _positive(entry, "extracts_metal") and timing["first_income_tick"] is not None:
            first_mex.append(timing["first_income_tick"])
        producer = catalog.get(definitions.get(str(job.get("builder")))) if catalog is not None else None
        kind = "production" if producer and producer.get("is_factory") is True else "construction" if producer and producer.get("is_builder") is True else None
        productive_ticks = _number(job, "productive_ticks", integer=True)
        if productive_ticks is not None and productive_ticks > horizon:
            raise ValueError("productive ticks exceed the opening horizon")
        output.append({"job": identity, "builder_or_producer": job.get("builder"), "definition": job.get("definition"),
                       "project": job.get("project"), "frame": job.get("frame"), "state": state, "kind": kind,
                       "cost_class": classification, "cumulative_project_spend": _pair(amount), "timing": timing,
                       "productive_ticks": productive_ticks,
                       "productive_seconds": productive_ticks / TICKS_PER_SECOND if productive_ticks is not None else None})
    totals, terminal = ({key: _sum_pairs(values) for key, values in groups.items()} for groups in (spend, sunk))
    if catalog is None:
        for key in CLASSES[:-1]:
            totals[key] = terminal[key] = None
    return {"jobs": output, "job_counts": counts, "completed_history_count": completed,
            "first_mex_income_tick": min(first_mex) if first_mex else None,
            "spend_by_class": totals, "sunk_terminal_spend_by_class": terminal}


def _checkpoints(result, side, catalog, commander):
    horizon = result["ticks"]
    samples = _array(result, "samples", optional=True) or []
    candidates = []
    for sample in samples:
        tick = _number(sample, "tick", integer=True)
        if tick is None or tick > horizon:
            raise ValueError("invalid sample tick")
        for record in _sides(_array(sample, "sides")):
            _economy(record.get("economy"))
            _pair(record.get("income"))
            if record["side"] == side["side"]:
                candidates.append((tick, record))
    # A final native side result is evidence only at its own horizon, never an
    # interpolation of earlier state. An exact sample adds its recorded rate.
    exact = [record for tick, record in candidates if tick == horizon]
    if not exact:
        candidates.append((horizon, side))
    ticks = sorted(set(range(1800, horizon + 1, 1800)) | {horizon})
    output = []
    for target in ticks:
        available = [(tick, record) for tick, record in candidates if tick <= target]
        chosen = max(available, key=lambda item: item[0]) if available else (None, {})
        tick, record = chosen
        output.append({"tick": target, "seconds": target / TICKS_PER_SECOND, "sample_tick": tick,
                       "economy": _economy(record.get("economy")), "recorded_income_rate": _pair(record.get("income")),
                       "generation_by_source": _generation(_array(side, "generation", optional=True), catalog, commander) if target == horizon else None,
                       "missing_evidence": ([] if tick == target else ["No exact checkpoint sample; only earlier evidence is shown."])
                           + ([] if record.get("income") is not None else ["Income rate is not recorded at the selected sample."])
                           + ([] if target == horizon else ["Per-asset generation attribution is not recorded at this checkpoint."])})
    return output


def _run(run):
    run = Path(run).resolve()
    result, result_receipt, _ = _read(run / "result.json")
    manifest, manifest_receipt, _ = _read(run / "manifest.json")
    if type(result.get("schema_version")) is not int or type(manifest.get("schema_version")) is not int or result.get("schema_version") != 1 or manifest.get("schema_version") != 1:
        raise ValueError("unsupported opening result/manifest schema")
    horizon = _number(result, "ticks", integer=True)
    if horizon is None or not 1 <= horizon <= 9000:
        raise ValueError("opening horizon must be within the registered 1..9000 tick contract")
    catalog, catalog_receipt, catalog_note = _catalog(run, manifest)
    sides = _sides(_array(result, "sides"))
    events = _array(result, "events", optional=True) or []
    for wrapper in events:
        event = wrapper.get("event")
        if not isinstance(event, dict) or type(wrapper.get("side")) is not int or wrapper["side"] not in (0, 1):
            raise ValueError("malformed owned lifecycle evidence")
        event_tick = _number(event, "tick", integer=True)
        if event_tick is None or event_tick > horizon:
            raise ValueError("invalid lifecycle event tick")
    output = []
    starts = (manifest.get("resolved_config") or {}).get("starts") or []
    for side in sorted(sides, key=lambda record: record["side"]):
        index = side["side"]
        commander = starts[index].get("definition") if len(starts) > index and isinstance(starts[index], dict) else None
        native = _economy(side.get("economy"))
        missing = [catalog_note] if catalog_note else []
        if any(value is None for resource in native.values() for value in resource.values()):
            missing.append("Some native economy metrics are not recorded; missing fields remain null.")
        if _array(side, "generation", optional=True) is None:
            missing.append("Per-asset generated resources are not recorded.")
        if _array(side, "jobs", optional=True) is None:
            missing.append("Construction/production job records are not recorded.")
        output.append({"side": index, "initial_resources": _pair(side.get("initial_resources")),
                       "horizon_economy": native, "plan_completed_protocol_only": _boolean(side, "plan_completed"),
                       "generation_by_source": _generation(_array(side, "generation", optional=True), catalog, commander),
                       **_job_metrics(side, events, catalog, horizon),
                       "idle_builder_seconds": _number(side.get("economy"), "idle_builder_seconds"),
                       "stalled_build_power_seconds": _number(side.get("economy"), "stalled_build_power_seconds"),
                       "temporal": _temporal(side, horizon),
                       "temporal_score": _temporal_score(side),
                       "acquisition_accounting": {
                           "native_generated_counter":"Native acquisitions including reclaim; excludes starting bank.",
                           "per_asset_generation":"Actual per-asset production; excludes reclaim.",
                           "temporal_integrals":"Actual acquisitions including reclaim, excluding starting bank; usable subtracts overflow.",
                           "reclaimed":{"metal":_number(side.get('builder_utilization'),'metal_reclaimed'),
                                        "energy":_number(side.get('builder_utilization'),'energy_reclaimed')}},
                       "builder_utilization": _builder_utilization(side),
                       "builder_assignments": _builder_assignments(side, horizon),
                       "commander_travel": _number(side, "commander_travel"),
                       "energy_opening": _energy_opening(side),
                       "upkeep_spend": None, "unmet_demand": None,
                       "checkpoints": _checkpoints(result, side, catalog, commander), "missing_evidence": missing})
    recorded_referee = result.get("referee") or {}
    referee = {"channel": "referee_only", "native_combat_enabled": _boolean(recorded_referee, "native_combat_enabled"),
               "damage_events": _number(recorded_referee, "damage_events", integer=True),
               "damage_received": recorded_referee.get("damage_received"),
               "destroyed_units": recorded_referee.get("destroyed_units"),
               "objectives": [{"side": side["side"], "platoon": objective.get("platoon"),
                               "physical_success": _boolean(objective, "physical_success")}
                              for side in sides for objective in (_array(side, "objectives", optional=True) or [])],
               "enemy_trade": None, "asset_retention_under_attack": None, "defense_utility": None,
               "missing_evidence": ["No explicit per-asset attack exposure, attribution or counterfactual defense comparison is recorded by this schema."]}
    return {"path": str(run), "name": result.get("name"), "seed": result.get("seed"), "horizon_tick": horizon,
            "inputs": {"result": result_receipt, "manifest": manifest_receipt, "catalog": catalog_receipt},
            "actor_legal": {"sides": output}, "referee": referee,
            "integrity": {"issued_actions": _number(result, "issued_actions", integer=True),
                          "rejected_actions": _number(result, "rejected_actions", integer=True)}}


def build_scorecard(run_dirs):
    paths = [Path(path).resolve() for path in run_dirs]
    if not paths or len(set(paths)) != len(paths):
        raise ValueError("provide one or more distinct run directories")
    return {"schema_version": 1, "format": "opening-evidence-vector", "ticks_per_second": TICKS_PER_SECOND,
            "notes": ["Native generated counters record acquisitions including reclaim and exclude the initial bank. Per-asset production and reclaim are separate evidence; rates are diagnostics, not added rewards.",
                      "Project cumulative spend excludes upkeep, weapon use and other team spending; these totals are not interchangeable.",
                      "Source costs and protocol completion do not establish army strength, defense utility or competitive victory.",
                      "Commander identity comes from the declared CommanderStart and native catalog, never from unit-name prefixes.",
                      "Temporal values are recorded physical-tick integrals, never reconstructed from sparse checkpoints. Resource-seconds and active-mobile combat proxies remain separate channels.",
                      "Builder productive work, travel and unassigned time are recorded separately; native idle-map membership does not prove useful work. Energy mix/travel estimates describe the declared policy, not measured wind fluctuations.",
                      "Metal and energy stay separate. An optional recorded temporal score reports only its preregistered four weighted components and total; this tool chooses no weights, normalizers, exchange rate or ranking."],
            "runs": [_run(path) for path in paths]}


def _display(value):
    return "Not recorded" if value is None else f"{value:,.2f}"


def _markdown(card):
    lines = ["# Opening evidence scorecard", "", *["- " + note for note in card["notes"]]]
    for run in card["runs"]:
        name = str(run["name"]).replace("\n", " ").replace("|", "\\|")
        lines += ["", f"## {name}", "", f"Horizon: {run['horizon_tick']} ticks. Channels: own actor evidence and separate referee outcomes.", "",
                  "| Side | Checkpoint tick | Evidence tick | Metal generated | Energy generated | Metal spent | Energy spent | Metal stored | Energy stored | Metal overflow | Energy overflow | Metal rate | Energy rate |",
                  "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
        for side in run["actor_legal"]["sides"]:
            for point in side["checkpoints"]:
                economy = point["economy"]
                values = [side["side"], point["tick"], point["sample_tick"]]
                for field in ("generated", "spent", "stored", "overflow"):
                    values.extend(economy[resource][field] for resource in RESOURCES)
                values.extend(point["recorded_income_rate"][resource] for resource in RESOURCES)
                lines.append("| " + " | ".join(_display(value) for value in values) + " |")
            lines += ["", f"Side {side['side']}: first attributable extractor income tick {_display(side['first_mex_income_tick'])}; states `{json.dumps(side['job_counts'], sort_keys=True)}`.",
                      "", "| Source/class | Generated metal | Generated energy | Project metal spend | Project energy spend | Terminal/unresolved sunk metal | Terminal/unresolved sunk energy |",
                      "| --- | --- | --- | --- | --- | --- | --- |"]
            for group, amount in side["generation_by_source"].items():
                lines.append(f"| Generation: {group} | {_display(amount['metal'] if amount else None)} | {_display(amount['energy'] if amount else None)} | — | — | — | — |")
            for group in CLASSES:
                spend = (side["spend_by_class"] or {}).get(group)
                sunk = (side["sunk_terminal_spend_by_class"] or {}).get(group)
                values = [spend.get(resource) if spend else None for resource in RESOURCES] + [sunk.get(resource) if sunk else None for resource in RESOURCES]
                lines.append(f"| Spend: {group} | — | — | " + " | ".join(_display(value) for value in values) + " |")
            temporal = side['temporal']
            if temporal is None:
                lines += ['', 'Temporal integrals: Not recorded; sparse samples are not integrated.']
            else:
                lines += ['', '| Recorded integral | Metal resource-seconds | Energy resource-seconds |',
                          '| --- | --- | --- |']
                for label, suffix in [('Gross acquisitions including reclaim','generated_time'),('Usable acquisitions including reclaim','usable_time'),('Overflow','overflow_time')]:
                    lines.append(f"| {label} | {_display(temporal['metal_'+suffix])} | {_display(temporal['energy_'+suffix])} |")
                lines += ['', f"Active mobile combat availability proxies: {_display(temporal['combat_dps_seconds'])} DPS-seconds; {_display(temporal['combat_hp_seconds'])} HP-seconds. These are recorded availability, not observed damage or victory."]
            recorded_score = side['temporal_score']
            if recorded_score is None:
                lines += ['', 'Recorded weighted temporal score: Not recorded.']
            else:
                lines += ['', '| Recorded weighted temporal score | Component |', '| --- | --- |']
                for field in ('usable_metal','usable_energy','combat_dps','combat_hp'):
                    lines.append(f"| {field} | {_display(recorded_score['weighted'][field])} |")
                lines.append(f"| Recorded total | {_display(recorded_score['total'])} |")
            utility = side['builder_utilization']
            lines += ['', f"Commander travel: {_display(side['commander_travel'])} map units."]
            if utility is None:
                lines.append('Builder utilization: Not recorded.')
            else:
                lines += ['', '| Recorded builder metric | Value |', '| --- | --- |']
                for label, field in [('Productive builder-seconds','productive_builder_seconds'),
                                     ('Travel builder-seconds','travel_builder_seconds'),
                                     ('Unassigned builder-seconds','unassigned_builder_seconds'),
                                     ('Assigned nonproductive builder-seconds','assigned_nonproductive_builder_seconds'),
                                     ('Productive build-power-seconds','productive_build_power_seconds'),
                                     ('Available build-power-seconds','available_build_power_seconds'),
                                     ('Build-power utilization fraction','build_power_utilization_fraction'),
                                     ('Health repaired','health_repaired'),('Metal reclaimed','metal_reclaimed'),('Energy reclaimed','energy_reclaimed')]:
                    lines.append(f"| {label} | {_display(utility[field])} |")
            energy = side['energy_opening']
            if energy is not None:
                lines += ['', f"Declared energy policy: expected wind {_display(energy.get('expected_wind_output'))} E/s per turbine; early mix `{json.dumps(energy.get('early_power'))}`; later mix `{json.dumps(energy.get('later_power'))}`. Estimated builder travel {_display(energy.get('estimated_builder_travel'))}; actual commander travel is reported separately."]
            for reason in side["missing_evidence"]:
                lines.append("\nMissing evidence: " + reason)
        lines += ["", "Referee: enemy trades, asset retention under attack and measured defense utility remain not recorded; objective physical outcomes are retained separately in scorecard.json.",
                  "", "Input SHA-256 receipts:"]
        for label, receipt in run["inputs"].items():
            lines.append(f"- {label}: `{receipt['sha256']}`" if receipt else f"- {label}: Not recorded")
    return "\n".join(lines) + "\n"


def write_scorecard(run_dirs, out_dir):
    out = Path(out_dir)
    if out.exists():
        raise FileExistsError("scorecard output must be a new directory")
    card = build_scorecard(run_dirs)
    encoded = json.dumps(card, indent=2, sort_keys=True, allow_nan=False) + "\n"
    report = _markdown(card)
    out.mkdir(parents=True, exist_ok=False)
    (out / "scorecard.json").write_text(encoded, encoding="utf-8")
    (out / "report.md").write_text(report, encoding="utf-8")
    return card


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run", action="append", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    try:
        write_scorecard(args.run, args.out)
    except (OSError, ValueError) as error:
        parser.exit(1, f"opening scorecard: {error}\n")
    print(f"Wrote evidence vector to {args.out}; no simulator or training invoked.")


if __name__ == "__main__":
    main()
