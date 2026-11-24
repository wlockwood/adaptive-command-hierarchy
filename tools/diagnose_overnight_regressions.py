#!/usr/bin/env python3
"""Read-only diagnosis of paired initial/selected final evaluations (ACH-1303).

Joins each lane's raw final results into initial-versus-selected pairs, lists
success-to-failure transitions, and derives only facts that the recorded files
support: scenario composition, mission success criteria, resource-value score
reconstruction, selected-policy parameter differences and the development
selection curve.  It never launches a native evaluation, writes beside the
campaign, repairs anything, or turns an exposed final case into a label.

Campaign locations follow ``tools/ach_data_paths.py``: a bare name is resolved
under ``runs_root()``; an absolute path is used as given.  Recorded absolute
paths inside requests are rebased onto the campaign so a moved data root still
reads.  Output goes to stdout only.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import ach_data_paths

SCHEMA = "ach-overnight-regression-diagnosis-v1"
TICKS_PER_SECOND = 30.0
# Mirrors VALUE_ENERGY_PER_METAL and the resource_value_v1 constants in the
# frozen training source (platoon_policy.rs, reward.rs). Used only to
# reconstruct recorded scores; a mismatch is reported, never "fixed".
ENERGY_PER_METAL = 60.0
ACTION_PENALTY_DIVISOR = 12.0
ACTION_PENALTY_SCALE = 250.0
ACTION_PENALTY_CAP = 3.0
KIND_BY_POLICY_NAME = {"initial-actor.json": "initial", "winner.json": "selected"}


class DiagnosisError(ValueError):
    """The recorded evidence cannot be joined; no partial diagnosis is made."""


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def read_json(path: Path) -> Any:
    try:
        with path.open("r", encoding="utf-8-sig") as stream:
            return json.load(stream)
    except (OSError, ValueError) as error:
        raise DiagnosisError("cannot read JSON " + str(path) + ": " + str(error)) from error


def campaign_path(argument: str, repo: Path | None = None) -> Path:
    candidate = Path(argument)
    if candidate.is_absolute():
        return candidate
    return ach_data_paths.runs_root(repo) / argument


def rebase(campaign: Path, recorded: str) -> Path:
    """Map a recorded absolute path onto this campaign, else use it as written."""
    text = recorded[4:] if recorded.startswith("\\\\?\\") else recorded
    direct = Path(text)
    if direct.exists():
        return direct
    parts = [part for part in text.replace("\\", "/").split("/") if part]
    if "lanes" in parts:
        index = len(parts) - 1 - parts[::-1].index("lanes")
        return campaign.joinpath(*parts[index:])
    return direct


def mission_value(resources: dict) -> float:
    return float(resources["metal"]) + float(resources["energy"]) / ENERGY_PER_METAL


def reconstruct_score(result: dict, bot: dict) -> dict:
    """Rebuild resource_value_v1 from the recorded outcome and bound the rest.

    The action penalty is not recorded, so it is the non-negative residual;
    ``implied_actions`` is only meaningful when the penalty is resolvable and the
    cap was not reached.
    For a qualified Raid the success tick is approximated by ``native_ticks``.
    """
    outcome = result["outcome"]
    value = outcome["combat_value"]
    initial = mission_value(value["initial"])
    lost = mission_value(value["lost"])
    surviving = mission_value(value["surviving"])
    qualified = bool(
        outcome["success"]
        and outcome["actor_completed"]
        and outcome["actor_status"] == "completed"
        and outcome["mission"] == bot["mission"]
    )
    primary = 1000.0 if qualified else 0.0
    credit = min(surviving, max(initial - lost, 0.0))
    debt = 12.0 * max(lost - initial, 0.0) / initial
    survival = 12.0 * min(max(credit / initial, 0.0), 1.0) - debt
    asset = 8.0 * float(outcome.get("protected_target_health_fraction") or 0.0)
    raid_progress = 0.0
    if bot["mission"] == "raid":
        raid_progress = 20.0 * float(outcome.get("raid_target_damage_fraction") or 0.0)
    budget = 3.0 * float(value["minimum_initial_unit_value"]) / initial
    time_bonus = 0.0
    if qualified and bot["mission"] == "raid":
        window = min(bot["deadline"], bot["expires"])
        time_bonus = budget * (1.0 - min(result["native_ticks"] / window, 1.0))
    total = primary + survival + asset + raid_progress + time_bonus
    residual = total - float(result["score"])
    cap = ACTION_PENALTY_CAP / ACTION_PENALTY_DIVISOR * budget
    # A tiny budget (small cheapest unit in a huge force) makes the penalty
    # unresolvable against float noise and the success-tick approximation.
    resolvable = cap >= 0.05
    tolerance = max(1e-4, 0.01 * budget)
    implied = residual / budget * ACTION_PENALTY_DIVISOR * ACTION_PENALTY_SCALE if resolvable else None
    return {
        "primary": primary,
        "survival": survival,
        "protected_asset": asset,
        "raid_progress": raid_progress,
        "time_bonus_estimate": time_bonus,
        "action_penalty_residual": residual,
        "action_penalty_cap": cap,
        "action_penalty_resolvable": resolvable,
        "implied_actions": implied,
        "action_cap_reached": bool(resolvable and residual >= cap - tolerance),
        "residual_in_bounds": bool(-tolerance <= residual <= cap + tolerance),
        "initial_value": initial,
        "lost_value": lost,
        "lost_value_fraction": lost / initial,
        "qualified": qualified,
    }


def load_pairs(campaign: Path, lane: int) -> tuple[list[dict], list[str]]:
    """Join raw final requests/results by scenario; report identity problems."""
    final = campaign / "lanes" / ("lane-%02d" % lane) / "final"
    problems: list[str] = []
    grouped: dict[str, dict[str, dict]] = {}
    for request_path in sorted(final.glob("a*-request.json")):
        attempt = request_path.name.split("-")[0]
        result_path = final / (attempt + "-result") / "result.json"
        if not result_path.is_file():
            problems.append(attempt + ": result missing")
            continue
        request = read_json(request_path)
        result = read_json(result_path)
        policy_path = rebase(campaign, request["policy"])
        kind = KIND_BY_POLICY_NAME.get(policy_path.name)
        if kind is None:
            problems.append(attempt + ": unrecognized policy file " + policy_path.name)
            continue
        scenario_path = rebase(campaign, request["scenario"])
        scenario_sha256 = sha256_file(scenario_path)
        if result.get("policy_sha256") != sha256_file(policy_path):
            problems.append(attempt + ": result policy hash differs from the policy file")
        if result.get("seed") != request["seed"] or result.get("side") != request["side"]:
            problems.append(attempt + ": result seed or side differs from the request")
        recorded = [
            item["sha256"]
            for item in result.get("bundle_inputs", [])
            if item.get("role") == "pipeline_scenario"
        ]
        if recorded != [scenario_sha256]:
            problems.append(attempt + ": scenario hash differs from the recorded bundle input")
        key = scenario_path.name
        slot = grouped.setdefault(key, {})
        if kind in slot:
            problems.append(attempt + ": duplicate " + kind + " result for " + key)
            continue
        slot[kind] = {
            "attempt": attempt,
            "result": result,
            "scenario_path": scenario_path,
            "scenario_sha256": scenario_sha256,
            "seed": request["seed"],
            "side": request["side"],
            "policy_path": policy_path,
        }
    pairs = []
    for key in sorted(grouped):
        slot = grouped[key]
        if set(slot) != {"initial", "selected"}:
            problems.append(key + ": incomplete pair " + ",".join(sorted(slot)))
            continue
        if slot["initial"]["seed"] != slot["selected"]["seed"] or slot["initial"]["side"] != slot["selected"]["side"]:
            problems.append(key + ": pair does not share seed and side")
            continue
        if slot['initial']['scenario_sha256'] != slot['selected']['scenario_sha256']:
            problems.append(key + ': pair does not share scenario content')
            continue
        pairs.append({"scenario": key, "index": int(key.split(".")[0]), **slot})
    return pairs, problems


def unit_facts(catalog: dict, definition: str) -> dict:
    unit = catalog[definition]
    simulation = unit.get("simulation", {})
    weapons = []
    for weapon in simulation.get("weapons", []):
        shot = float(weapon["damage"]) * float(weapon["burst"]) * float(weapon["projectiles"])
        weapons.append(
            {
                "range": weapon["range"],
                "damage_per_volley": shot,
                "reload_seconds": weapon["reload"],
                "nominal_dps": shot / max(float(weapon["reload"]), 0.01),
            }
        )
    return {
        "name": unit.get("human_name"),
        "health": unit["health"],
        "max_speed": simulation.get("max_speed"),
        "is_builder": bool(unit.get("is_builder")),
        "metal_cost": unit.get("metal_cost"),
        "energy_cost": unit.get("energy_cost"),
        "weapons": weapons,
    }


def case_facts(scenario_path: Path, controlled_side: int = 0) -> dict:
    scenario = read_json(scenario_path)
    catalog_file = (scenario_path.parent / scenario["catalog_path"]).resolve()
    catalog = read_json(catalog_file)["unit_catalog"]
    sides: dict[int, dict] = {0: {}, 1: {}}
    mobile = {0: 0, 1: 0}
    asset = None
    for spawn in scenario["spawns"]:
        side = spawn["side"]
        sides[side][spawn["definition"]] = sides[side].get(spawn["definition"], 0) + 1
        if spawn["name"].startswith("mobile"):
            mobile[side] += 1
        if spawn["name"] == "protected-asset":
            asset = spawn
    bot = scenario["bots"][controlled_side]
    enemy = scenario["bots"][1 - controlled_side]
    detail_limit = 12
    return {
        "scenario": scenario_path.name,
        "total_spawns": len(scenario["spawns"]),
        "mobile_units": {str(side): count for side, count in mobile.items()},
        "composition": {
            str(side): dict(sorted(counts.items(), key=lambda item: -item[1])[:detail_limit])
            for side, counts in sides.items()
        },
        # Per-definition detail only for compact rosters; large forces keep counts.
        "definitions": {
            name: unit_facts(catalog, name)
            for side_counts in sides.values()
            for name in side_counts
            if name in catalog and len(sides[0]) + len(sides[1]) <= 24
        },
        "controlled_bot": {
            key: bot.get(key)
            for key in ("mission", "deadline", "expires", "initial_squad_size", "platoon_policy", "product", "rally")
        },
        "opponent_bot": {
            key: enemy.get(key)
            for key in ("mission", "deadline", "initial_squad_size", "platoon_policy", "product")
        },
        "protected_asset": asset,
        "rally_equals_asset_position": bool(asset and bot.get("rally") == asset["position"]),
        "asset_owner_is_controlled_side": bool(asset and asset["side"] == controlled_side),
        "max_ticks": scenario["max_ticks"],
        "map_size": scenario["map_size"],
        "scout_assignments": [len(items) for items in scenario.get("scout_assignments", [])],
        "sensors": scenario.get("sensors"),
        "_bot": bot,
        "_side": controlled_side,
        "_catalog": catalog,
        "_asset_def": asset["definition"] if asset else None,
        "_scenario": scenario,
    }


def asset_alive_ticks(result: dict, facts: dict) -> dict | None:
    """Ticks a lone builder asset stood, from idle-builder seconds (inference).

    Valid only for a Defend whose protected asset is the controlled side's sole
    builder; the world accrues 1/30 s per tick for every active builder with no
    task.  Returns the value with its assumptions, or None.
    """
    outcome = result["outcome"]
    asset_def = facts.get("_asset_def")
    scenario = facts["_scenario"]
    catalog = facts["_catalog"]
    if outcome["mission"] != "defend" or not asset_def or not catalog.get(asset_def, {}).get("is_builder"):
        return None
    builders = [
        spawn
        for spawn in scenario["spawns"]
        if spawn["side"] == facts["_side"]
        and catalog.get(spawn["definition"], {}).get("is_builder")
    ]
    if len(builders) != 1:
        return None
    seconds = float(outcome["economy"]["idle_builder_seconds"])
    return {
        "ticks": seconds * TICKS_PER_SECOND,
        "episode_ticks": result["native_ticks"],
        "assumptions": "protected asset is the only controlled builder, idle all its life, 1/30 s accrued per tick",
    }


def single_unit_shots(result: dict, facts: dict) -> dict | None:
    """Volleys implied by raid damage for a lone one-weapon attacker (nominal)."""
    outcome = result["outcome"]
    scenario = facts["_scenario"]
    catalog = facts["_catalog"]
    own = [s for s in scenario["spawns"] if s["side"] == facts["_side"] and s["name"].startswith("mobile")]
    asset_def = facts.get("_asset_def")
    if outcome["mission"] != "raid" or len(own) != 1 or not asset_def:
        return None
    weapons = unit_facts(catalog, own[0]["definition"])["weapons"]
    if len(weapons) != 1:
        return None
    volley = weapons[0]["damage_per_volley"]
    target_health = float(catalog[asset_def]["health"])
    damage = float(outcome.get("raid_target_damage_fraction") or 0.0)
    return {
        "attacker": own[0]["definition"],
        "target": asset_def,
        "target_health": target_health,
        "volley_damage": volley,
        "volleys_needed_nominal": math.ceil(target_health / volley),
        "volleys_implied_by_damage": damage * target_health / volley,
        "seconds_between_volleys": weapons[0]["reload_seconds"],
        "range": weapons[0]["range"],
    }


def policy_layout(policy: dict) -> tuple[int, int, int]:
    hidden = int(policy["hidden"])
    inputs = len(policy["input_names"])
    actions = len(policy["action_names"])
    if len(policy["parameters"]) != hidden * (inputs + 1) + actions * (hidden + 1):
        raise DiagnosisError("policy parameter length does not match its declared layout")
    return hidden, inputs, actions


def logits(policy: dict, features: dict[str, float]) -> list[float]:
    hidden, inputs, actions = policy_layout(policy)
    unknown = sorted(set(features) - set(policy["input_names"]))
    if unknown:
        raise DiagnosisError("unknown input names: " + ", ".join(unknown))
    x = [float(features.get(name, 0.0)) for name in policy["input_names"]]
    parameters = policy["parameters"]
    offset = 0
    activations = []
    for _ in range(hidden):
        value = parameters[offset]
        offset += 1
        for item in x:
            value += parameters[offset] * item
            offset += 1
        activations.append(math.tanh(value))
    out = []
    for _ in range(actions):
        value = parameters[offset]
        offset += 1
        for item in activations:
            value += parameters[offset] * item
            offset += 1
        out.append(value)
    return out


def probe(initial: dict, selected: dict, name: str, features: dict[str, float]) -> dict:
    """Authored one-state probe. It is NOT a recorded input or a replay."""
    actions = initial["action_names"]
    a = logits(initial, features)
    b = logits(selected, features)

    def margin(values: list[float]) -> float:
        ordered = sorted(values, reverse=True)
        return ordered[0] - ordered[1]

    return {
        "name": name,
        "evidence_class": "synthetic_probe_not_recorded_input",
        "initial_logits": a,
        "selected_logits": b,
        "initial_choice": actions[a.index(max(a))],
        "selected_choice": actions[b.index(max(b))],
        "initial_margin": margin(a),
        "selected_margin": margin(b),
    }


def policy_delta(initial: dict, selected: dict, top: int = 10) -> dict:
    if initial["input_names"] != selected["input_names"] or initial["action_names"] != selected["action_names"]:
        raise DiagnosisError("initial and selected policies use different layouts")
    hidden, inputs, actions = policy_layout(initial)
    a, b = initial["parameters"], selected["parameters"]
    if len(a) != len(b):
        raise DiagnosisError("policy parameter counts differ")
    delta = [y - x for x, y in zip(a, b)]
    stride = inputs + 1
    per_input = []
    for index, name in enumerate(initial["input_names"]):
        moved = math.sqrt(sum((delta[h * stride + 1 + index]) ** 2 for h in range(hidden)))
        base = math.sqrt(sum((a[h * stride + 1 + index]) ** 2 for h in range(hidden)))
        per_input.append({"input": name, "delta_l2": moved, "initial_l2": base})
    per_input.sort(key=lambda item: -item["delta_l2"])
    base_offset = hidden * stride
    out_stride = hidden + 1
    outputs = []
    for index, action in enumerate(initial["action_names"]):
        at = base_offset + index * out_stride
        outputs.append(
            {
                "action": action,
                "bias_initial": a[at],
                "bias_selected": b[at],
                "weights_initial": a[at + 1 : at + out_stride],
                "weights_selected": b[at + 1 : at + out_stride],
            }
        )
    return {
        "parameters": len(a),
        "delta_l2": math.sqrt(sum(item * item for item in delta)),
        "initial_l2": math.sqrt(sum(item * item for item in a)),
        "max_abs_delta": max(abs(item) for item in delta),
        "largest_input_shifts": per_input[:top],
        "outputs": outputs,
    }


def selection_curve(lane_dir: Path) -> dict | None:
    """Development-selection context from the recorded training log only."""
    log = lane_dir / "learning-000" / "training.jsonl"
    if not log.is_file():
        return None
    rows = []
    with log.open("r", encoding="utf-8") as stream:
        for line in stream:
            if line.strip():
                rows.append(json.loads(line))
    if not rows:
        return None
    scores = [float(row["development_score"]) for row in rows]
    episodes = int(rows[0]["development_episodes"])
    successes = [round(float(row["development_success_rate"]) * episodes) for row in rows]
    selected = int(rows[-1]["best_iteration"])
    histogram: dict[int, int] = {}
    for count in successes:
        histogram[count] = histogram.get(count, 0) + 1
    mean = sum(scores) / len(scores)
    return {
        "iterations": len(rows),
        "selected_iteration": selected,
        "development_episodes": episodes,
        "selected_score": scores[selected - 1] if 1 <= selected <= len(scores) else None,
        "selected_successes": successes[selected - 1] if 1 <= selected <= len(scores) else None,
        "max_score": max(scores),
        "mean_score": mean,
        "scores_above_selected": sum(1 for score in scores if scores[selected - 1] < score) if 1 <= selected <= len(scores) else None,
        "success_count_histogram": dict(sorted(histogram.items())),
    }


def archive_check(lane_dir: Path, selected: dict, iteration: int | None) -> dict:
    if iteration is None:
        return {"checked": False}
    path = lane_dir / "learning-000" / "actor-archive" / ("iteration-%06d.json" % iteration)
    if not path.is_file():
        return {"checked": False, "reason": "archive entry missing"}
    archived = read_json(path)
    return {
        "checked": True,
        "iteration": iteration,
        "parameters_equal": archived["parameters"] == selected["parameters"],
        "file_bytes_equal": sha256_file(path) == sha256_file(lane_dir / "final" / "winner.json"),
    }


def diagnose_lane(campaign: Path, lane: int) -> dict:
    lane_dir = campaign / "lanes" / ("lane-%02d" % lane)
    pairs, problems = load_pairs(campaign, lane)
    initial_policy = read_json(lane_dir / "frozen" / "initial-actor.json")
    selected_policy = read_json(lane_dir / "final" / "winner.json")
    curve = selection_curve(lane_dir)
    regressions = []
    gains = 0
    for pair in pairs:
        before, after = pair["initial"]["result"], pair["selected"]["result"]
        if before["success"] and not after["success"]:
            facts = case_facts(pair["initial"]["scenario_path"])
            bot = facts["_bot"]
            case = {
                "index": pair["index"],
                "seed": pair["initial"]["seed"],
                "mission": bot["mission"],
                "facts": {k: v for k, v in facts.items() if not k.startswith("_")},
                "initial": {
                    "attempt": pair["initial"]["attempt"],
                    "score": before["score"],
                    "native_ticks": before["native_ticks"],
                    "outcome": before["outcome"],
                    "reconstruction": reconstruct_score(before, bot),
                },
                "selected": {
                    "attempt": pair["selected"]["attempt"],
                    "score": after["score"],
                    "native_ticks": after["native_ticks"],
                    "outcome": after["outcome"],
                    "reconstruction": reconstruct_score(after, bot),
                },
                "derived": {
                    "initial_asset_alive_ticks": asset_alive_ticks(before, facts),
                    "selected_asset_alive_ticks": asset_alive_ticks(after, facts),
                    "initial_single_unit_volleys": single_unit_shots(before, facts),
                    "selected_single_unit_volleys": single_unit_shots(after, facts),
                },
            }
            regressions.append(case)
        elif after["success"] and not before["success"]:
            gains += 1
    shared_wins = []
    for pair in pairs:
        before, after = pair["initial"]["result"], pair["selected"]["result"]
        if before["success"] and after["success"] and before["outcome"]["mission"] == "raid":
            shared_wins.append(
                {
                    "index": pair["index"],
                    "initial_ticks": before["native_ticks"],
                    "selected_ticks": after["native_ticks"],
                    "tick_delta": after["native_ticks"] - before["native_ticks"],
                }
            )
    return {
        "lane": lane,
        "pairs": len(pairs),
        "integrity_problems": problems,
        "failure_to_success": gains,
        "regressions": regressions,
        "raid_wins_kept": shared_wins,
        "policy_delta": policy_delta(initial_policy, selected_policy),
        "archive": archive_check(lane_dir, selected_policy, curve["selected_iteration"] if curve else None),
        "selection_curve": curve,
    }


def discover_lanes(campaign: Path) -> list[int]:
    lanes = []
    root = campaign / "lanes"
    if root.is_dir():
        for path in sorted(root.glob("lane-*")):
            if (path / "final" / "winner.json").is_file():
                lanes.append(int(path.name.split("-")[1]))
    return lanes


def render(report: dict) -> str:
    lines = ["# Regression diagnosis (" + SCHEMA + ")", "", "Campaign: " + report["campaign"]]
    for lane in report["lanes"]:
        lines.append("")
        lines.append(
            "Lane %d: %d pairs, %d regressions, %d gains, integrity problems %d"
            % (lane["lane"], lane["pairs"], len(lane["regressions"]), lane["failure_to_success"], len(lane["integrity_problems"]))
        )
        for case in lane["regressions"]:
            after = case["selected"]["outcome"]
            lines.append(
                "- index %d %s: initial success (%d ticks) -> selected failure (%d ticks, reason %s, raid damage %s)"
                % (
                    case["index"],
                    case["mission"],
                    case["initial"]["native_ticks"],
                    case["selected"]["native_ticks"],
                    after["actor_reason"],
                    after.get("raid_target_damage_fraction"),
                )
            )
    return "\n".join(lines) + "\n"


def diagnose(campaign: Path, lanes: list[int] | None = None) -> dict:
    chosen = lanes if lanes is not None else discover_lanes(campaign)
    if not chosen:
        raise DiagnosisError("no lane with final results found in " + str(campaign))
    return {
        "schema": SCHEMA,
        "campaign": str(campaign),
        "read_only": True,
        "native_calls_launched": 0,
        "lanes": [diagnose_lane(campaign, lane) for lane in chosen],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("campaign", help="absolute campaign path, or a name under the configured runs root")
    parser.add_argument("--lane", type=int, action="append", help="lane number (repeatable); default every lane with final results")
    parser.add_argument("--json", action="store_true", help="print the full JSON report instead of the short summary")
    arguments = parser.parse_args(argv)
    try:
        report = diagnose(campaign_path(arguments.campaign), arguments.lane)
    except (DiagnosisError, OSError, KeyError) as error:
        print("diagnose_overnight_regressions: " + str(error), file=sys.stderr)
        return 2
    if arguments.json:
        print(json.dumps(report, indent=1, sort_keys=True))
    else:
        print(render(report), end="")
    return 1 if any(lane["integrity_problems"] for lane in report["lanes"]) else 0


if __name__ == "__main__":
    raise SystemExit(main())
