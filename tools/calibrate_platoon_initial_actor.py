#!/usr/bin/env python3
"""Offline initial-actor logit and margin calibration for platoon policies (ACH-1307).

Reads one ``DensePolicy`` JSON (``ach-platoon-features-v1``/``v2``/``v3``), never
modifies it, and fits a *new candidate* initial actor whose canonical Raid and
Defend probe logits satisfy explicit initialization contracts:

* Raid, unmasked ``all`` action set: combined assault mass
  ``P(direct) + P(pincer) >= 0.85`` and top-1/top-2 logit margin ``>= 0.25``.
* Defend: greedy selects an intended defensive plan with top-1/top-2 logit
  margin ``>= 0.20``.

Only the output layer (bias and weights of the four action rows) changes. The
change is the ridge-regularized minimum-norm correction that moves the centered
logits of the canonical probes, plus deterministic jittered neighbors of them,
onto synthetic teacher targets. Hidden layers and input rows stay byte-identical
so the policy's feature processing is untouched. Nothing here runs the native
simulator, a trainer, an optimizer, or any campaign/held-out data. The teacher
labels are a source-controlled synthetic specification (``DEFAULT_TEACHER_SPEC``),
not traces of the Rust ``Coordinated`` planner.

The candidate is verified with the same helpers ``first_update_gate.py`` uses
(``forward_logits``, ``masked_probabilities``, ``logit_margin``,
``canonical_probes`` and ``evaluate_actor_probes``).
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
from pathlib import Path
import random
import struct
import sys
from typing import Any, Sequence

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

AUDIT_SCHEMA = "ach-platoon-initial-actor-calibration-v1"
EXPECTED_ACTIONS = ["direct", "screen", "pincer", "regroup"]
ASSAULT_ACTIONS = ("direct", "pincer")
ACTOR_KEYS = ("schema_version", "feature_schema", "input_names", "action_names", "hidden", "parameters")
KNOWN_SCHEMAS = ("ach-platoon-features-v1", "ach-platoon-features-v2", "ach-platoon-features-v3")
RIDGE_LADDER = (1e-1, 1e-2, 1e-3, 1e-4, 1e-6, 1e-8, 1e-10)
MAX_SOURCE_BYTES = 8 * 1024 * 1024

# Source-controlled synthetic Coordinated-style teacher labels for the canonical
# probes of ``first_update_gate.canonical_probes``. ``teacher`` is the preferred
# plan; ``intended`` lists every plan that satisfies the contract for the probe.
DEFAULT_TEACHER_SPEC: dict[str, dict[str, Any]] = {
    "raid_multi_squad": {"teacher": "direct", "intended": ["direct", "pincer"]},
    "raid_single_squad": {"teacher": "direct", "intended": ["direct", "pincer"]},
    "raid_weak_force": {"teacher": "direct", "intended": ["direct", "pincer"]},
    "defend_multi_squad": {"teacher": "screen", "intended": ["direct", "screen"]},
    "defend_single_squad": {"teacher": "screen", "intended": ["direct", "screen"]},
}

# Informational collateral controls: the same single-squad state under other missions.
CONTROL_MISSIONS = ("hold", "withdraw", "delay")

_DISCRETE_PREFIXES = ("mission_", "intent_", "stage_", "current_")
_DISCRETE_NAMES = frozenset(
    {
        "protected_asset_present",
        "target_position_known",
        "target_current_los",
        "target_health_known",
        "combat_value_share_known",
        "own_combat_cost_known_fraction",
        "current_enemy_cost_known_fraction",
    }
)


class CalibrationError(ValueError):
    """Raised for invalid input actors, specs or options."""


# ---------------------------------------------------------------------------
# Small numeric helpers
# ---------------------------------------------------------------------------

def _gate():
    import first_update_gate as fug  # imported lazily: it pulls in shared training tooling

    return fug


def to_f32(value: float) -> float:
    """Round to the nearest IEEE-754 binary32 value (the Rust parameter type)."""
    return struct.unpack("<f", struct.pack("<f", float(value)))[0]


def _short_f32(value: float) -> float:
    """Shortest decimal that parses back to the same binary32 value, as a double."""
    target = to_f32(value)
    for digits in range(1, 10):
        candidate = float(f"{target:.{digits}g}")
        if to_f32(candidate) == target:
            return candidate
    return target


def _centered(values: Sequence[float]) -> list[float]:
    mean = sum(values) / len(values)
    return [float(v) - mean for v in values]


def _cholesky_solve(matrix: list[list[float]], rhs_columns: list[list[float]]) -> list[list[float]]:
    """Solve ``matrix @ X = B`` for symmetric positive definite ``matrix`` (columns of B)."""
    n = len(matrix)
    lower = [[0.0] * n for _ in range(n)]
    for i in range(n):
        for j in range(i + 1):
            acc = matrix[i][j] - sum(lower[i][k] * lower[j][k] for k in range(j))
            if i == j:
                if acc <= 0.0 or not math.isfinite(acc):
                    raise CalibrationError("normal equations are not positive definite")
                lower[i][i] = math.sqrt(acc)
            else:
                lower[i][j] = acc / lower[j][j]
    solutions = []
    for column in rhs_columns:
        y = [0.0] * n
        for i in range(n):
            y[i] = (column[i] - sum(lower[i][k] * y[k] for k in range(i))) / lower[i][i]
        x = [0.0] * n
        for i in reversed(range(n)):
            x[i] = (y[i] - sum(lower[k][i] * x[k] for k in range(i + 1, n))) / lower[i][i]
        solutions.append(x)
    return solutions


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


# ---------------------------------------------------------------------------
# Actor loading and layout
# ---------------------------------------------------------------------------

def validate_actor(actor: Any) -> dict[str, Any]:
    """Validate a DensePolicy dict the way the Rust loader and the platoon schema do."""
    if not isinstance(actor, dict):
        raise CalibrationError("actor JSON must be an object")
    keys = set(actor)
    if keys != set(ACTOR_KEYS):
        raise CalibrationError(
            f"actor keys must be exactly {sorted(ACTOR_KEYS)}; missing {sorted(set(ACTOR_KEYS) - keys)}, "
            f"unknown {sorted(keys - set(ACTOR_KEYS))}"
        )
    if actor["schema_version"] != 1 or isinstance(actor["schema_version"], bool):
        raise CalibrationError("unsupported DensePolicy schema_version (expected 1)")
    if actor["feature_schema"] not in KNOWN_SCHEMAS:
        raise CalibrationError(f"unsupported feature_schema {actor['feature_schema']!r}")
    names, actions = actor["input_names"], actor["action_names"]
    if not isinstance(names, list) or not names or not all(isinstance(n, str) and n.strip() for n in names):
        raise CalibrationError("input_names must be a non-empty list of non-empty strings")
    if len(set(names)) != len(names):
        raise CalibrationError("input_names must be unique")
    if actions != EXPECTED_ACTIONS:
        raise CalibrationError(f"action_names must be {EXPECTED_ACTIONS}")
    hidden = actor["hidden"]
    if not isinstance(hidden, int) or isinstance(hidden, bool) or hidden < 0:
        raise CalibrationError("hidden must be a non-negative integer")
    n_in, n_act = len(names), len(actions)
    expected = hidden * (n_in + 1) + n_act * (hidden + 1) if hidden > 0 else n_act * (n_in + 1)
    params = actor["parameters"]
    if not isinstance(params, list) or len(params) != expected:
        raise CalibrationError(f"parameter count mismatch: expected {expected}")
    for p in params:
        if isinstance(p, bool) or not isinstance(p, (int, float)) or not math.isfinite(float(p)):
            raise CalibrationError("parameters must be finite numbers")
    for required in ("mission_raid", "mission_defend"):
        if required not in names:
            raise CalibrationError(f"input_names lacks {required!r}; cannot build canonical probes")
    return actor


def load_actor(path: Path) -> tuple[dict[str, Any], bytes]:
    """Read and validate an actor file; returns ``(actor, raw_bytes)``."""
    path = Path(path)
    if path.stat().st_size > MAX_SOURCE_BYTES:
        raise CalibrationError(f"actor file is larger than {MAX_SOURCE_BYTES} bytes: {path}")
    raw = path.read_bytes()
    try:
        actor = json.loads(raw.decode("utf-8-sig"))
    except (UnicodeDecodeError, ValueError) as exc:
        raise CalibrationError(f"actor file is not valid JSON: {exc}") from exc
    return validate_actor(actor), raw


def output_row_layout(actor: dict[str, Any]) -> tuple[int, int]:
    """Return ``(output_base_offset, source_width)`` of the action rows."""
    hidden = int(actor["hidden"])
    n_in = len(actor["input_names"])
    if hidden > 0:
        return hidden * (n_in + 1), hidden
    return 0, n_in


def source_vector(actor: dict[str, Any], features: Sequence[float]) -> list[float]:
    """Values feeding the output rows: hidden tanh activations, or the raw inputs."""
    hidden = int(actor["hidden"])
    if hidden == 0:
        return [float(x) for x in features]
    n_in = len(actor["input_names"])
    params = actor["parameters"]
    out = []
    for h in range(hidden):
        base = h * (n_in + 1)
        acc = float(params[base])
        for i, x in enumerate(features):
            acc += float(params[base + 1 + i]) * float(x)
        out.append(math.tanh(acc))
    return out


# ---------------------------------------------------------------------------
# Probes, teacher spec and targets
# ---------------------------------------------------------------------------

def normalize_teacher_spec(spec: dict[str, Any] | None) -> dict[str, dict[str, Any]]:
    """Merge an optional override onto the defaults and validate every entry."""
    merged = copy.deepcopy(DEFAULT_TEACHER_SPEC)
    if spec is not None:
        if not isinstance(spec, dict):
            raise CalibrationError("teacher spec must be an object")
        for name, entry in spec.items():
            if name not in merged:
                raise CalibrationError(f"teacher spec names unknown probe {name!r}")
            if not isinstance(entry, dict) or set(entry) - {"teacher", "intended"}:
                raise CalibrationError(f"teacher spec for {name!r} must hold only teacher/intended")
            merged[name].update(entry)
    for name, entry in merged.items():
        teacher, intended = entry.get("teacher"), entry.get("intended")
        if teacher not in EXPECTED_ACTIONS:
            raise CalibrationError(f"{name}: teacher must be one of {EXPECTED_ACTIONS}")
        if (
            not isinstance(intended, list)
            or not intended
            or any(a not in EXPECTED_ACTIONS for a in intended)
            or len(set(intended)) != len(intended)
        ):
            raise CalibrationError(f"{name}: intended must be a unique non-empty list of actions")
        if teacher not in intended:
            raise CalibrationError(f"{name}: teacher must be one of its intended plans")
        if name.startswith("raid_") and any(a not in ASSAULT_ACTIONS for a in intended):
            raise CalibrationError(f"{name}: Raid intended plans must be assault plans {list(ASSAULT_ACTIONS)}")
    return merged


def canonical_probe_states(input_names: Sequence[str]) -> dict[str, dict[str, Any]]:
    states = _gate().canonical_probes(list(input_names))
    missing = sorted(set(DEFAULT_TEACHER_SPEC) - set(states))
    if missing:
        raise CalibrationError(f"first_update_gate lost canonical probes: {missing}")
    return states


def _jitterable(name: str) -> bool:
    return not name.startswith(_DISCRETE_PREFIXES) and name not in _DISCRETE_NAMES


def jittered_neighbors(
    input_names: Sequence[str],
    features: Sequence[float],
    *,
    count: int,
    amplitude: float,
    seed_text: str,
) -> list[list[float]]:
    """Deterministic neighbors: continuous nonzero features move by <= amplitude, clamped to [0, 1]."""
    rng = random.Random(seed_text)
    out = []
    for _ in range(count):
        vec = []
        for name, value in zip(input_names, features):
            value = float(value)
            if value != 0.0 and _jitterable(name):
                value = min(1.0, max(0.0, value + rng.uniform(-amplitude, amplitude)))
            vec.append(value)
        out.append(vec)
    return out


def control_states(input_names: Sequence[str]) -> dict[str, list[float]]:
    """Single-squad Defend probe re-labelled as Hold/Withdraw/Delay (collateral check only)."""
    base = canonical_probe_states(input_names)["defend_single_squad"]["features"]
    names = list(input_names)
    out = {}
    for mission in CONTROL_MISSIONS:
        key = f"mission_{mission}"
        if key not in names:
            continue
        vec = list(base)
        vec[names.index("mission_defend")] = 0.0
        vec[names.index(key)] = 1.0
        out[f"control_{mission}"] = vec
    return out


def target_logits(
    kind: str,
    entry: dict[str, Any],
    *,
    raid_margin: float,
    raid_mass: float,
    defend_margin: float,
) -> list[float]:
    """Centered teacher target logits in ``EXPECTED_ACTIONS`` order."""
    teacher, intended = entry["teacher"], entry["intended"]
    levels: dict[str, float] = {}
    if kind == "raid":
        others = [a for a in ASSAULT_ACTIONS if a != teacher]
        for a in others:
            levels[a] = -raid_margin
        alt_weight = sum(math.exp(levels[a]) for a in others)
        assault_weight = 1.0 + alt_weight
        non_assault = [a for a in EXPECTED_ACTIONS if a not in ASSAULT_ACTIONS]
        # Solve assault_weight / (assault_weight + n*exp(-d)) == raid_mass for the shared depth d.
        exp_neg_d = assault_weight * (1.0 / raid_mass - 1.0) / len(non_assault)
        depth = max(-math.log(exp_neg_d), raid_margin + 0.25)
        for a in non_assault:
            levels[a] = -depth
    elif kind == "defend":
        for a in EXPECTED_ACTIONS:
            levels[a] = -defend_margin if a in intended else -(defend_margin + 0.5)
    else:  # pragma: no cover - guarded by callers
        raise CalibrationError(f"unknown probe kind {kind!r}")
    levels[teacher] = 0.0
    return _centered([levels[a] for a in EXPECTED_ACTIONS])


# ---------------------------------------------------------------------------
# Evaluation
# ---------------------------------------------------------------------------

def probe_kind(name: str) -> str:
    return "raid" if name.startswith("raid_") else "defend"


def evaluate_state(
    actor: dict[str, Any],
    features: Sequence[float],
    kind: str,
    entry: dict[str, Any],
    thresholds: dict[str, float],
    *,
    include_masks: bool = False,
    multi_squad: bool = False,
) -> dict[str, Any]:
    fug = _gate()
    actions = list(actor["action_names"])
    logits = fug.forward_logits(actor, list(features))
    all_mask = [True] * len(actions)
    probs = fug.masked_probabilities(logits, all_mask)
    margin = fug.logit_margin(logits, all_mask)
    order = sorted(range(len(actions)), key=lambda i: (-logits[i], i))
    greedy = actions[fug.greedy_action_index(logits, all_mask)]
    top1_p, top2_p = probs[order[0]], probs[order[1]]
    record: dict[str, Any] = {
        "logits": dict(zip(actions, logits)),
        "probabilities": dict(zip(actions, probs)),
        "logit_margin": margin,
        "probability_margin": top1_p - top2_p,
        "runner_up": actions[order[1]],
        "greedy": greedy,
        "teacher_probability": probs[actions.index(entry["teacher"])],
        "greedy_matches_teacher": greedy == entry["teacher"],
        "greedy_is_intended": greedy in entry["intended"],
    }
    if kind == "raid":
        mass = sum(p for p, a in zip(probs, actions) if a in ASSAULT_ACTIONS)
        record["assault_mass"] = mass
        record["non_assault_mass"] = 1.0 - mass
        failures = []
        if mass < thresholds["raid_assault_mass"]:
            failures.append("assault_mass")
        if margin < thresholds["raid_margin"]:
            failures.append("margin")
        if greedy not in ASSAULT_ACTIONS:
            failures.append("greedy_not_assault")
        if include_masks:
            record["masks"] = {}
            for mask_name, mask in fug._raid_masks(actions, multi_squad).items():  # noqa: SLF001 - shared mask definitions
                mp = fug.masked_probabilities(logits, mask)
                record["masks"][mask_name] = {
                    "probabilities": dict(zip(actions, mp)),
                    "non_assault_mass": fug._non_assault_mass(mp, actions),  # noqa: SLF001
                    "greedy": actions[fug.greedy_action_index(logits, mask)],
                    "logit_margin": fug.logit_margin(logits, mask),
                }
    else:
        failures = []
        if greedy not in entry["intended"]:
            failures.append("greedy_not_intended")
        if margin < thresholds["defend_margin"]:
            failures.append("margin")
    record["contract_failures"] = failures
    record["contract_passed"] = not failures
    return record


def _neighbor_summary(records: list[dict[str, Any]], kind: str) -> dict[str, Any]:
    summary: dict[str, Any] = {
        "count": len(records),
        "failures": sum(1 for r in records if not r["contract_passed"]),
        "min_logit_margin": min((r["logit_margin"] for r in records), default=None),
        "greedy_matches_teacher": sum(1 for r in records if r["greedy_matches_teacher"]),
    }
    if kind == "raid":
        summary["min_assault_mass"] = min((r["assault_mass"] for r in records), default=None)
    return summary


# ---------------------------------------------------------------------------
# Fitting
# ---------------------------------------------------------------------------

def fit_output_layer(
    actor: dict[str, Any],
    rows: Sequence[tuple[Sequence[float], Sequence[float]]],
    ridge: float,
) -> list[float]:
    """Return a new flat parameter list with the output rows corrected.

    ``rows`` holds ``(features, centered_target_logits)``. Hidden/input rows are
    copied unchanged. For each action the correction is the minimum-norm
    ``delta`` of ``[bias, weights...]`` solving ``H @ delta ~= target - centered
    current logits`` with ridge ``ridge * mean(diag(H H^T))`` (dual form).
    """
    base, width = output_row_layout(actor)
    stride = width + 1
    n_actions = len(actor["action_names"])
    h_rows = [[1.0, *source_vector(actor, feats)] for feats, _ in rows]
    fug = _gate()
    residuals = []
    for (feats, target), _h in zip(rows, h_rows):
        current = _centered(fug.forward_logits(actor, list(feats)))
        residuals.append([t - c for t, c in zip(target, current)])
    n = len(h_rows)
    gram = [[sum(a * b for a, b in zip(h_rows[i], h_rows[j])) for j in range(n)] for i in range(n)]
    lam = ridge * (sum(gram[i][i] for i in range(n)) / n)
    for i in range(n):
        gram[i][i] += lam
    rhs = [[residuals[i][a] for i in range(n)] for a in range(n_actions)]
    alphas = _cholesky_solve(gram, rhs)
    new_params = [float(p) for p in actor["parameters"]]
    for a in range(n_actions):
        for k in range(stride):
            delta = sum(alphas[a][i] * h_rows[i][k] for i in range(n))
            new_params[base + a * stride + k] += delta
    # Only the corrected output rows are re-rounded; earlier rows keep their exact source values.
    return new_params[:base] + [to_f32(p) for p in new_params[base:]]


def _with_parameters(actor: dict[str, Any], params: list[float]) -> dict[str, Any]:
    out = copy.deepcopy(actor)
    out["parameters"] = list(params)
    return out


def _parameter_delta(old: Sequence[float], new: Sequence[float]) -> dict[str, Any]:
    diffs = [float(b) - float(a) for a, b in zip(old, new)]
    return {
        "l2": math.sqrt(sum(d * d for d in diffs)),
        "max_abs": max((abs(d) for d in diffs), default=0.0),
        "changed_parameters": sum(1 for d in diffs if d != 0.0),
        "parameter_count": len(diffs),
    }


def default_options() -> dict[str, Any]:
    return {
        "raid_assault_mass_floor": 0.85,
        "raid_margin_floor": 0.25,
        "defend_margin_floor": 0.20,
        "raid_assault_mass_target": 0.92,
        "raid_margin_target": 0.60,
        "defend_margin_target": 0.50,
        "fit_neighbors_per_probe": 8,
        "validation_neighbors_per_probe": 16,
        "jitter_amplitude": 0.10,
        "seed": 1307,
        "max_parameter_delta": 10.0,
        "anchor_controls": True,
        "max_control_logit_drift": None,
    }


def _check_options(options: dict[str, Any]) -> None:
    control_cap = options["max_control_logit_drift"]
    if control_cap is not None and (type(control_cap) not in (int, float)
                                    or not math.isfinite(control_cap) or control_cap < 0):
        raise CalibrationError("max_control_logit_drift must be finite and non-negative")
    for key in (
        "raid_assault_mass_floor",
        "raid_assault_mass_target",
    ):
        if not 0.0 < options[key] < 1.0:
            raise CalibrationError(f"{key} must be in (0, 1)")
    if options["raid_assault_mass_target"] < options["raid_assault_mass_floor"]:
        raise CalibrationError("raid_assault_mass_target must not be below the floor")
    if options["raid_margin_target"] < options["raid_margin_floor"]:
        raise CalibrationError("raid_margin_target must not be below the floor")
    if options["defend_margin_target"] < options["defend_margin_floor"]:
        raise CalibrationError("defend_margin_target must not be below the floor")
    for key in ("raid_margin_floor", "defend_margin_floor", "jitter_amplitude", "max_parameter_delta"):
        if not (options[key] >= 0.0 and math.isfinite(options[key])):
            raise CalibrationError(f"{key} must be finite and non-negative")
    for key in ("fit_neighbors_per_probe", "validation_neighbors_per_probe"):
        if not isinstance(options[key], int) or options[key] < 0:
            raise CalibrationError(f"{key} must be a non-negative integer")


def _evaluate_all(
    actor: dict[str, Any],
    probes: dict[str, dict[str, Any]],
    spec: dict[str, dict[str, Any]],
    thresholds: dict[str, float],
    neighbor_sets: dict[str, dict[str, list[list[float]]]],
) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for name, probe in probes.items():
        kind = probe_kind(name)
        entry = spec[name]
        canonical = evaluate_state(
            actor, probe["features"], kind, entry, thresholds,
            include_masks=(kind == "raid"), multi_squad=bool(probe["multi_squad"]),
        )
        neighbors = {}
        for role, vectors in neighbor_sets[name].items():
            records = [evaluate_state(actor, v, kind, entry, thresholds) for v in vectors]
            neighbors[role] = _neighbor_summary(records, kind)
        out[name] = {"canonical": canonical, "neighbors": neighbors}
    return out


def _all_pass(evaluation: dict[str, Any]) -> bool:
    return all(
        item["canonical"]["contract_passed"] and all(n["failures"] == 0 for n in item["neighbors"].values())
        for item in evaluation.values()
    )


def calibrate(
    actor: dict[str, Any],
    *,
    teacher_spec: dict[str, Any] | None = None,
    options: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Compute the candidate actor and the structured audit. ``actor`` is not modified."""
    validate_actor(actor)
    source = copy.deepcopy(actor)  # inputs are never mutated; work on a private copy
    opts = default_options()
    if options:
        unknown = set(options) - set(opts)
        if unknown:
            raise CalibrationError(f"unknown options {sorted(unknown)}")
        opts.update(options)
    _check_options(opts)
    spec = normalize_teacher_spec(teacher_spec)
    names = list(source["input_names"])
    probes = canonical_probe_states(names)
    thresholds = {
        "raid_assault_mass": opts["raid_assault_mass_floor"],
        "raid_margin": opts["raid_margin_floor"],
        "defend_margin": opts["defend_margin_floor"],
    }

    neighbor_sets: dict[str, dict[str, list[list[float]]]] = {}
    fit_rows: list[tuple[list[float], list[float]]] = []
    for name, probe in probes.items():
        tgt = target_logits(
            probe_kind(name), spec[name],
            raid_margin=opts["raid_margin_target"],
            raid_mass=opts["raid_assault_mass_target"],
            defend_margin=opts["defend_margin_target"],
        )
        fit_vecs = jittered_neighbors(
            names, probe["features"], count=opts["fit_neighbors_per_probe"],
            amplitude=opts["jitter_amplitude"], seed_text=f"{opts['seed']}:{name}:fit",
        )
        val_vecs = jittered_neighbors(
            names, probe["features"], count=opts["validation_neighbors_per_probe"],
            amplitude=opts["jitter_amplitude"], seed_text=f"{opts['seed']}:{name}:validation",
        )
        neighbor_sets[name] = {"fit": fit_vecs, "validation": val_vecs}
        fit_rows.append((list(probe["features"]), tgt))
        fit_rows.extend((vec, tgt) for vec in fit_vecs)

    anchors = 0
    if opts["anchor_controls"]:
        # Hold/Withdraw/Delay controls keep their current centered logits (zero residual),
        # so the correction is steered away from non-Raid/Defend behavior.
        fug = _gate()
        for vec in control_states(names).values():
            fit_rows.append((vec, _centered(fug.forward_logits(source, vec))))
            anchors += 1

    initial_eval = _evaluate_all(source, probes, spec, thresholds, neighbor_sets)

    attempts = []
    chosen: tuple[float, list[float], dict[str, Any]] | None = None
    for ridge in RIDGE_LADDER:
        try:
            params = fit_output_layer(source, fit_rows, ridge)
        except CalibrationError as exc:
            attempts.append({"ridge": ridge, "passed": False, "error": str(exc)})
            continue
        candidate = _with_parameters(source, params)
        evaluation = _evaluate_all(candidate, probes, spec, thresholds, neighbor_sets)
        delta = _parameter_delta(source["parameters"], params)
        bounded = delta["max_abs"] <= opts["max_parameter_delta"]
        controls_preserved = _controls_preserved(source, candidate, opts["max_control_logit_drift"])
        passed = _all_pass(evaluation) and bounded and controls_preserved
        attempts.append(
            {
                "ridge": ridge,
                "passed": passed,
                "contracts_passed": _all_pass(evaluation),
                "delta_bounded": bounded,
                "control_missions_preserved": controls_preserved,
                "max_abs_delta": delta["max_abs"],
            }
        )
        if passed:
            chosen = (ridge, params, evaluation)
            break

    candidate_actor: dict[str, Any] | None = None
    if chosen is not None:
        ridge, params, cal_eval = chosen
        candidate_actor = _with_parameters(source, params)
    else:  # report the least-regularized attempt's evaluation for diagnosis
        ridge = None
        try:
            params = fit_output_layer(source, fit_rows, RIDGE_LADDER[-1])
            cal_eval = _evaluate_all(_with_parameters(source, params), probes, spec, thresholds, neighbor_sets)
        except CalibrationError:
            params, cal_eval = list(source["parameters"]), initial_eval

    shown = candidate_actor if candidate_actor is not None else _with_parameters(source, params)
    delta = _parameter_delta(source["parameters"], shown["parameters"])

    # Hidden layer and input rows must stay identical.
    base, _width = output_row_layout(source)
    frozen_prefix_identical = list(source["parameters"][:base]) == list(shown["parameters"][:base])

    # Independent verification through the shared first-update-gate probe evaluation.
    fug = _gate()
    gate_view = fug.evaluate_actor_probes(source, shown)
    controls = _control_audit(source, shown)

    probe_rows: dict[str, Any] = {}
    for name, probe in probes.items():
        entry = spec[name]
        probe_rows[name] = {
            "mission": probe["mission"],
            "multi_squad": bool(probe["multi_squad"]),
            "teacher": entry["teacher"],
            "intended": list(entry["intended"]),
            "target_logits": dict(zip(EXPECTED_ACTIONS, target_logits(
                probe_kind(name), entry,
                raid_margin=opts["raid_margin_target"],
                raid_mass=opts["raid_assault_mass_target"],
                defend_margin=opts["defend_margin_target"],
            ))),
            "initial": initial_eval[name]["canonical"],
            "calibrated": cal_eval[name]["canonical"],
            "logit_change": {
                a: cal_eval[name]["canonical"]["logits"][a] - initial_eval[name]["canonical"]["logits"][a]
                for a in EXPECTED_ACTIONS
            },
            "neighbors": {
                "initial": initial_eval[name]["neighbors"],
                "calibrated": cal_eval[name]["neighbors"],
            },
        }

    checks = {
        "control_missions_preserved": _controls_preserved(source, shown, opts["max_control_logit_drift"]),
        "contracts_met_on_canonical_probes": all(r["calibrated"]["contract_passed"] for r in probe_rows.values()),
        "contracts_met_on_neighbors": all(
            n["failures"] == 0 for r in probe_rows.values() for n in r["neighbors"]["calibrated"].values()
        ),
        "raid_assault_mass_floor_met": all(
            r["calibrated"]["assault_mass"] >= thresholds["raid_assault_mass"]
            for r in probe_rows.values() if r["mission"] == "raid"
        ),
        "raid_margin_floor_met": all(
            r["calibrated"]["logit_margin"] >= thresholds["raid_margin"]
            for r in probe_rows.values() if r["mission"] == "raid"
        ),
        "defend_greedy_intended_with_margin_floor": all(
            r["calibrated"]["greedy_is_intended"] and r["calibrated"]["logit_margin"] >= thresholds["defend_margin"]
            for r in probe_rows.values() if r["mission"] == "defend"
        ),
        "parameter_delta_bounded": delta["max_abs"] <= opts["max_parameter_delta"],
        "hidden_and_input_rows_unchanged": frozen_prefix_identical,
        "parameters_finite": all(math.isfinite(float(p)) for p in shown["parameters"]),
        "schema_fields_preserved": all(shown[k] == source[k] for k in ACTOR_KEYS if k != "parameters"),
    }
    passed = candidate_actor is not None and all(checks.values())

    audit = {
        "schema": AUDIT_SCHEMA,
        "task": "ACH-1307",
        "actor": {
            "feature_schema": source["feature_schema"],
            "hidden": source["hidden"],
            "input_count": len(names),
            "action_names": list(source["action_names"]),
            "parameter_count": len(source["parameters"]),
        },
        "contracts": {
            "raid_assault_mass_floor": thresholds["raid_assault_mass"],
            "raid_margin_floor": thresholds["raid_margin"],
            "defend_margin_floor": thresholds["defend_margin"],
            "raid_action_set": "all (unmasked)",
            "margin_definition": "top-1 minus top-2 logit among enabled actions, as first_update_gate.logit_margin",
        },
        "options": opts,
        "teacher_spec": spec,
        "fit": {
            "method": "ridge minimum-norm correction of output rows on canonical probes plus jittered neighbors",
            "fit_state_count": len(fit_rows),
            "anchored_control_states": anchors,
            "ridge_attempts": attempts,
            "chosen_ridge": ridge,
        },
        "parameter_delta": delta,
        "probes": probe_rows,
        "controls": controls,
        "first_update_gate_probe_view": {
            "note": "evaluate_actor_probes(initial, calibrated); 'updated' is the calibrated candidate",
            "summary": gate_view["summary"],
            "probes": {
                n: {
                    k: v
                    for k, v in p.items()
                    if k in (
                        "initial_margin", "updated_margin", "near_tied_initial", "initial_greedy_action",
                        "updated_greedy_action", "greedy_choice_flipped", "raid_non_assault_prob_by_mask",
                    )
                }
                for n, p in gate_view["probes"].items()
            },
        },
        "checks": checks,
        "passed": passed,
        "limits": [
            "Offline synthetic probes only; no native, World, trainer or optimizer run and no held-out data.",
            "Teacher labels are the source-controlled DEFAULT_TEACHER_SPEC, not traces of the Rust Coordinated planner.",
            "Python float64 evaluation on binary32-rounded parameters; the Rust runtime computes in f32.",
            "Passing is an initialization contract on canonical probes, not tactical qualification or a model improvement.",
        ],
    }
    return {"audit": audit, "candidate": candidate_actor}


def _control_audit(source: dict[str, Any], shown: dict[str, Any]) -> dict[str, Any]:
    """Collateral drift on non-Raid/Defend missions."""
    fug = _gate()
    actions = list(source["action_names"])
    rows = {}
    for name, features in control_states(source["input_names"]).items():
        before = fug.forward_logits(source, features)
        after = fug.forward_logits(shown, features)
        b_c, a_c = _centered(before), _centered(after)
        mask = [True] * len(actions)
        rows[name] = {
            "initial_logits": dict(zip(actions, before)),
            "calibrated_logits": dict(zip(actions, after)),
            "max_abs_centered_logit_change": max(abs(x - y) for x, y in zip(a_c, b_c)),
            "initial_greedy": actions[fug.greedy_action_index(before, mask)],
            "calibrated_greedy": actions[fug.greedy_action_index(after, mask)],
        }
        rows[name]["greedy_changed"] = rows[name]["initial_greedy"] != rows[name]["calibrated_greedy"]
    return rows


def _controls_preserved(source: dict[str, Any], candidate: dict[str, Any], cap: float | None) -> bool:
    return cap is None or all(
        not row["greedy_changed"] and row["max_abs_centered_logit_change"] <= cap
        for row in _control_audit(source, candidate).values()
    )


# ---------------------------------------------------------------------------
# Serialization and rendering
# ---------------------------------------------------------------------------

def dump_actor(actor: dict[str, Any]) -> str:
    """Compact deterministic DensePolicy JSON with shortest binary32 round-trip numbers."""
    out = {k: actor[k] for k in ACTOR_KEYS}
    out["parameters"] = [_short_f32(p) for p in actor["parameters"]]
    return json.dumps(out, separators=(",", ":"), allow_nan=False) + "\n"


def dump_audit(audit: dict[str, Any]) -> str:
    return json.dumps(audit, indent=2, sort_keys=False, allow_nan=False) + "\n"


def _fmt(value: float | None, digits: int = 3) -> str:
    return "n/a" if value is None else f"{value:+.{digits}f}"


def render_markdown(audit: dict[str, Any]) -> str:
    lines = [
        f"# Platoon initial-actor calibration audit ({audit['task']})",
        "",
        f"Result: **{'PASS' if audit['passed'] else 'FAIL'}**. Schema `{audit['schema']}`.",
    ]
    inp = audit.get("input")
    if inp:
        lines += [
            "",
            f"Source actor `{inp.get('path')}` sha256 `{inp.get('sha256')}` "
            f"(unchanged after run: {inp.get('unchanged_after_run')}).",
        ]
    actor = audit["actor"]
    c = audit["contracts"]
    lines += [
        "",
        f"Actor: `{actor['feature_schema']}`, {actor['input_count']} inputs, hidden {actor['hidden']}, "
        f"{actor['parameter_count']} parameters, actions {actor['action_names']}.",
        "",
        "## Contracts",
        "",
        f"- Raid (unmasked `all`): assault mass `P(direct)+P(pincer)` >= {c['raid_assault_mass_floor']}, "
        f"top-1/top-2 logit margin >= {c['raid_margin_floor']}.",
        f"- Defend: greedy is an intended defensive plan, margin >= {c['defend_margin_floor']}.",
        "",
        "## Checks",
        "",
    ]
    lines += [f"- `{k}`: {'pass' if v else 'FAIL'}" for k, v in audit["checks"].items()]
    fit = audit["fit"]
    delta = audit["parameter_delta"]
    lines += [
        "",
        "## Fit",
        "",
        f"- Method: {fit['method']}; {fit['fit_state_count']} fit states ({fit['anchored_control_states']} control anchors); chosen ridge `{fit['chosen_ridge']}`.",
        f"- Parameter change: L2 {delta['l2']:.4f}, max abs {delta['max_abs']:.4f}, "
        f"{delta['changed_parameters']}/{delta['parameter_count']} parameters changed.",
        "",
        "| ridge | passed | max abs delta |",
        "| --- | --- | --- |",
    ]
    for a in fit["ridge_attempts"]:
        lines.append(f"| {a['ridge']:g} | {a['passed']} | {a.get('max_abs_delta', 'n/a')} |")
    acts = audit["actor"]["action_names"]
    lines += [
        "",
        "## Probes (initial -> calibrated)",
        "",
        "| probe | teacher | state | " + " | ".join(f"logit {a}" for a in acts)
        + " | margin | greedy | assault mass | teacher prob | contract |",
        "| --- | --- | --- | " + " | ".join("---" for _ in acts) + " | --- | --- | --- | --- | --- |",
    ]
    for name, row in audit["probes"].items():
        for state in ("initial", "calibrated"):
            r = row[state]
            mass = f"{r['assault_mass']:.3f}" if "assault_mass" in r else "n/a"
            lines.append(
                f"| {name} | {row['teacher']} | {state} | "
                + " | ".join(_fmt(r["logits"][a]) for a in acts)
                + f" | {r['logit_margin']:.3f} | {r['greedy']} | {mass} | {r['teacher_probability']:.3f} | "
                + f"{'pass' if r['contract_passed'] else 'FAIL'} |"
            )
    lines += [
        "",
        "## Probabilities (unmasked `all`)",
        "",
        "| probe | state | " + " | ".join(f"P({a})" for a in acts) + " |",
        "| --- | --- | " + " | ".join("---" for _ in acts) + " |",
    ]
    for name, row in audit["probes"].items():
        for state in ("initial", "calibrated"):
            lines.append(
                f"| {name} | {state} | " + " | ".join(f"{row[state]['probabilities'][a]:.4f}" for a in acts) + " |"
            )
    lines += [
        "",
        "## Jittered neighbors (deterministic, synthetic)",
        "",
        "| probe | role | state | count | contract failures | min margin | min assault mass |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for name, row in audit["probes"].items():
        for state in ("initial", "calibrated"):
            for role, n in row["neighbors"][state].items():
                mass = n.get("min_assault_mass")
                lines.append(
                    f"| {name} | {role} | {state} | {n['count']} | {n['failures']} | "
                    f"{n['min_logit_margin']:.3f} | {'n/a' if mass is None else f'{mass:.3f}'} |"
                )
    lines += [
        "",
        "## Raid mask views (logit margin / non-assault mass)",
        "",
        "| probe | state | mask | greedy | margin | non-assault mass |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for name, row in audit["probes"].items():
        for state in ("initial", "calibrated"):
            for mask_name, m in (row[state].get("masks") or {}).items():
                lines.append(
                    f"| {name} | {state} | {mask_name} | {m['greedy']} | {m['logit_margin']:.3f} | "
                    f"{m['non_assault_mass']:.3f} |"
                )
    lines += [
        "",
        "## Collateral controls (informational)",
        "",
        "| control | max centered logit change | initial greedy | calibrated greedy |",
        "| --- | --- | --- | --- |",
    ]
    for name, row in audit["controls"].items():
        lines.append(
            f"| {name} | {row['max_abs_centered_logit_change']:.3f} | {row['initial_greedy']} | "
            f"{row['calibrated_greedy']} |"
        )
    lines += ["", "## Limits", ""] + [f"- {text}" for text in audit["limits"]] + [""]
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def run(
    actor_path: Path,
    *,
    out_actor: Path | None = None,
    json_out: Path | None = None,
    markdown_out: Path | None = None,
    teacher_spec: dict[str, Any] | None = None,
    options: dict[str, Any] | None = None,
    replace_existing: bool = False,
    protected_roots: Sequence[Path] = (),
) -> dict[str, Any]:
    """Calibrate ``actor_path`` and publish outputs through ``report_output`` (never over inputs)."""
    import report_output

    actor_path = Path(actor_path)
    repo_runs = TOOLS_DIR.parent / "runs"
    roots = [repo_runs, *map(Path, protected_roots)]
    outputs_probe = [
        ("candidate-actor", out_actor, None),
        ("audit-json", json_out, None),
        ("audit-markdown", markdown_out, None),
    ]
    report_output.check_destinations(
        outputs_probe, protected_roots=roots, protected_files=[actor_path], replace_existing=replace_existing
    )
    actor, raw = load_actor(actor_path)
    digest = sha256_bytes(raw)
    result = calibrate(actor, teacher_spec=teacher_spec, options=options)
    audit, candidate = result["audit"], result["candidate"]
    # Prove the input bytes were not touched while the tool ran.
    audit["input"] = {
        "path": str(actor_path),
        "sha256": digest,
        "unchanged_after_run": sha256_bytes(actor_path.read_bytes()) == digest,
    }
    candidate_text = dump_actor(candidate) if candidate is not None else None
    audit["candidate"] = (
        {
            "path": str(out_actor) if out_actor is not None else None,
            "sha256": sha256_bytes(candidate_text.encode("utf-8")),
            "bytes": len(candidate_text.encode("utf-8")),
        }
        if candidate_text is not None
        else None
    )
    if candidate_text is not None:
        # Re-load the serialized text exactly as the Rust loader would and re-verify it.
        reloaded = validate_actor(json.loads(candidate_text))
        rerun = _gate().evaluate_actor_probes(actor, reloaded)
        audit["candidate"]["serialized_reload_probe_summary"] = rerun["summary"]
    json_text = dump_audit(audit)
    md_text = render_markdown(audit)
    outputs = []
    if out_actor is not None and candidate_text is not None:
        outputs.append(("candidate-actor", out_actor, candidate_text))
    if json_out is not None:
        outputs.append(("audit-json", json_out, json_text))
    if markdown_out is not None:
        outputs.append(("audit-markdown", markdown_out, md_text))
    published = report_output.publish_reports(
        outputs, protected_roots=roots, protected_files=[actor_path], replace_existing=replace_existing
    )
    audit["input"]["unchanged_after_run"] = sha256_bytes(actor_path.read_bytes()) == digest
    return {"audit": audit, "candidate": candidate, "published": [str(p) for p in published]}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("actor", type=Path, help="Source DensePolicy JSON (read only).")
    parser.add_argument("--out-actor", type=Path, help="New candidate actor JSON (only written when contracts pass).")
    parser.add_argument("--json-out", type=Path, help="Structured JSON audit path.")
    parser.add_argument("--markdown-out", type=Path, help="Markdown audit path.")
    parser.add_argument("--teacher-spec", type=Path, help="Optional JSON overriding DEFAULT_TEACHER_SPEC entries.")
    parser.add_argument("--replace-existing", action="store_true", help="Allow replacing existing report/candidate files.")
    parser.add_argument("--seed", type=int, default=None, help="Jitter seed (default 1307).")
    parser.add_argument("--raid-margin-target", type=float, default=None)
    parser.add_argument("--raid-assault-mass-target", type=float, default=None)
    parser.add_argument("--defend-margin-target", type=float, default=None)
    parser.add_argument("--max-control-logit-drift", type=float, default=None,
                        help="Refuse candidates that change Hold/Withdraw/Delay greedy action or exceed this centered-logit drift.")
    args = parser.parse_args(argv)

    options: dict[str, Any] = {}
    if args.seed is not None:
        options["seed"] = args.seed
    if args.raid_margin_target is not None:
        options["raid_margin_target"] = args.raid_margin_target
    if args.raid_assault_mass_target is not None:
        options["raid_assault_mass_target"] = args.raid_assault_mass_target
    if args.defend_margin_target is not None:
        options["defend_margin_target"] = args.defend_margin_target
    if args.max_control_logit_drift is not None:
        options["max_control_logit_drift"] = args.max_control_logit_drift
    try:
        spec = json.loads(args.teacher_spec.read_text(encoding="utf-8-sig")) if args.teacher_spec else None
        result = run(
            args.actor,
            out_actor=args.out_actor,
            json_out=args.json_out,
            markdown_out=args.markdown_out,
            teacher_spec=spec,
            options=options or None,
            replace_existing=args.replace_existing,
        )
    except (CalibrationError, OSError, ValueError) as exc:  # ReportOutputError is a ValueError
        print(f"error: {exc}", file=sys.stderr)
        return 2
    audit = result["audit"]
    print(f"Initial-actor calibration: {'PASS' if audit['passed'] else 'FAIL'} (ridge={audit['fit']['chosen_ridge']})")
    for name, row in audit["probes"].items():
        i, c = row["initial"], row["calibrated"]
        mass = f" mass {i['assault_mass']:.3f}->{c['assault_mass']:.3f}" if "assault_mass" in c else ""
        print(
            f"  {name}: margin {i['logit_margin']:.3f}->{c['logit_margin']:.3f} "
            f"greedy {i['greedy']}->{c['greedy']}{mass}"
        )
    for path in result["published"]:
        print(f"  wrote {path}")
    if not audit["passed"]:
        failed = [k for k, v in audit["checks"].items() if not v]
        print(f"  failed checks: {failed}; no candidate actor was written", file=sys.stderr)
    return 0 if audit["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
