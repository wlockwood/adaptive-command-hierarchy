#!/usr/bin/env python3
"""Pure unlaunched planner for versioned whole-system and isolated-tier matchups.

Builds deterministic, side-balanced, seed-paired evaluation manifests across
frozen hierarchy bundles without launching native binaries, performing self-play
training, substituting unsupported baselines, or leaking held-out outcomes into
matchmaking or opponent selection.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import sys
from typing import Any

SCHEMA = "ach-versioned-evaluation-plan-v1"
CONTRACT_SCHEMA = "ach-versioned-evaluation-contract-v1"
HIERARCHY_COMPONENTS = (
    "strategy",
    "operations",
    "team",
    "platoon",
    "executor",
    "adapter",
)
VALID_MODES = ("full_system", "isolated_tier")
VALID_SPLITS = ("train", "development", "final")


def _canonical_json_bytes(obj: Any) -> bytes:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode("utf-8")


def _sha256_obj(obj: Any) -> str:
    return hashlib.sha256(_canonical_json_bytes(obj)).hexdigest()


def _sha256_file(path: Path) -> str | None:
    if not path.is_file():
        return None
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _read_json(path: Path) -> Any:
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def _freeze_component(raw: Any, role: str) -> dict[str, Any]:
    if not isinstance(raw, dict):
        raise ValueError(f"component '{role}' must be an object")
    comp_id = raw.get("id")
    version = raw.get("version")
    kind = raw.get("kind", "scripted")
    if not isinstance(comp_id, str) or not comp_id:
        raise ValueError(f"component '{role}' requires non-empty 'id'")
    if not isinstance(version, str) or not version:
        raise ValueError(f"component '{role}' requires non-empty 'version'")
    if kind not in ("scripted", "learned", "hybrid"):
        raise ValueError(f"component '{role}' has invalid kind {kind!r}")

    artifact_sha = raw.get("artifact_sha256")
    if raw.get("artifact_path"):
        p = Path(str(raw["artifact_path"]))
        if not p.is_file():
            raise ValueError(f"component '{role}' artifact missing: {p}")
        actual_sha = _sha256_file(p)
        if artifact_sha and actual_sha != artifact_sha:
            raise ValueError(f"component '{role}' artifact sha256 mismatch")
        artifact_sha = actual_sha
    elif not isinstance(artifact_sha, str) or not artifact_sha:
        # Compute deterministic hash of component declaration when inline/synthetic.
        artifact_sha = _sha256_obj({k: v for k, v in raw.items() if k != "bundle_sha256"})

    frozen = {
        "role": role,
        "id": comp_id,
        "version": version,
        "kind": kind,
        "artifact_sha256": artifact_sha,
        "observation_schema": raw.get("observation_schema"),
        "action_schema": raw.get("action_schema"),
        "construction_contract": raw.get("construction_contract"),
        "required_capabilities": sorted(set(raw.get("required_capabilities") or [])),
    }
    return frozen


def freeze_bundle(raw_bundle: dict[str, Any]) -> dict[str, Any]:
    """Validate and compute immutable content identity for a full hierarchy bundle."""
    if not isinstance(raw_bundle, dict):
        raise ValueError("bundle must be a JSON object")
    bundle_id = raw_bundle.get("id")
    version = raw_bundle.get("version")
    if not isinstance(bundle_id, str) or not bundle_id:
        raise ValueError("bundle requires non-empty 'id'")
    if not isinstance(version, str) or not version:
        raise ValueError("bundle requires non-empty 'version'")

    raw_comps = raw_bundle.get("components")
    if not isinstance(raw_comps, dict):
        raise ValueError(f"bundle '{bundle_id}' missing 'components' map")

    components: dict[str, Any] = {}
    for role in HIERARCHY_COMPONENTS:
        if role not in raw_comps:
            raise ValueError(f"bundle '{bundle_id}' missing required component '{role}'")
        components[role] = _freeze_component(raw_comps[role], role)

    world_compat = raw_bundle.get("world_compatibility") or {}
    if not isinstance(world_compat, dict):
        raise ValueError(f"bundle '{bundle_id}' world_compatibility must be an object")

    identity_payload = {
        "id": bundle_id,
        "version": version,
        "components": components,
        "world_compatibility": world_compat,
    }
    return {
        "id": bundle_id,
        "version": version,
        "components": components,
        "world_compatibility": dict(world_compat),
        "bundle_sha256": _sha256_obj(identity_payload),
    }


def _validate_world(raw_world: dict[str, Any]) -> dict[str, Any]:
    if not isinstance(raw_world, dict):
        raise ValueError("world contract must be a JSON object")
    required_str = ("scenario_version", "map_version", "catalog_version", "reward_version")
    for field in required_str:
        val = raw_world.get(field)
        if not isinstance(val, str) or not val:
            raise ValueError(f"world contract missing non-empty '{field}'")

    supported_obs = set(raw_world.get("supported_observation_schemas") or [])
    supported_act = set(raw_world.get("supported_action_schemas") or [])
    supported_con = set(raw_world.get("supported_construction_contracts") or [])
    supported_caps = set(raw_world.get("supported_capabilities") or [])
    if not supported_obs or not supported_con:
        raise ValueError("world contract must declare supported_observation_schemas and supported_construction_contracts")

    world = {
        "scenario_version": raw_world["scenario_version"],
        "map_version": raw_world["map_version"],
        "catalog_version": raw_world["catalog_version"],
        "reward_version": raw_world["reward_version"],
        "supported_observation_schemas": sorted(supported_obs),
        "supported_action_schemas": sorted(supported_act),
        "supported_construction_contracts": sorted(supported_con),
        "supported_capabilities": sorted(supported_caps),
    }
    world["world_sha256"] = _sha256_obj(world)
    return world


def _check_bundle_world_compatibility(bundle: dict[str, Any], world: dict[str, Any]) -> None:
    """Refuse unsupported construction, observation, action, or capability contracts."""
    compat = bundle["world_compatibility"]
    for key in ("scenario_version", "map_version", "catalog_version", "reward_version"):
        if key in compat and compat[key] != world[key]:
            raise ValueError(
                f"bundle '{bundle['id']}' incompatible {key}: expected {compat[key]!r}, world has {world[key]!r}"
            )

    sup_obs = set(world["supported_observation_schemas"])
    sup_act = set(world["supported_action_schemas"])
    sup_con = set(world["supported_construction_contracts"])
    sup_caps = set(world["supported_capabilities"])

    for role, comp in bundle["components"].items():
        obs = comp.get("observation_schema")
        if obs is not None and obs not in sup_obs:
            raise ValueError(
                f"bundle '{bundle['id']}' component '{role}' requires unsupported observation_schema {obs!r}"
            )
        con = comp.get("construction_contract")
        if con is not None and con not in sup_con:
            raise ValueError(
                f"bundle '{bundle['id']}' component '{role}' requires unsupported construction_contract {con!r}"
            )
        act = comp.get("action_schema")
        if act is not None and act not in sup_act:
            raise ValueError(
                f"bundle '{bundle['id']}' component '{role}' requires unsupported action_schema {act!r}"
            )
        missing_caps = sorted(set(comp.get("required_capabilities") or []) - sup_caps)
        if missing_caps:
            raise ValueError(
                f"bundle '{bundle['id']}' component '{role}' requires unsupported capabilities {missing_caps}"
            )


def _check_anti_leakage(spec: dict[str, Any], splits: dict[str, list[dict[str, Any]]]) -> None:
    """Reject held-out leakage across splits or active campaign matchmaking contamination."""
    # Guard against active campaign held-out outcomes influencing matchmaking or opponent selection.
    mm = spec.get("matchmaking") or {}
    if isinstance(mm, dict):
        if mm.get("uses_heldout_outcomes") is True or mm.get("source_split") == "final":
            raise ValueError("held-out outcomes cannot enter matchmaking or opponent selection")
        for camp in mm.get("active_campaigns") or []:
            if isinstance(camp, dict):
                if not camp.get("terminal", False) and (
                    camp.get("heldout_exposed") or camp.get("used_for_opponent_selection")
                ):
                    raise ValueError(
                        f"active campaign {camp.get('id', '<unknown>')!r} cannot expose held-out outcomes for matchmaking"
                    )

    # Guard against train/dev/final split overlap by scenario id or content hash.
    seen_ids: dict[str, str] = {}
    seen_hashes: dict[str, str] = {}
    for split_name, cases in splits.items():
        if split_name not in VALID_SPLITS:
            raise ValueError(f"unsupported split {split_name!r}; expected one of {VALID_SPLITS}")
        if not isinstance(cases, list):
            raise ValueError(f"split '{split_name}' cases must be a list")
        local_ids: set[str] = set()
        for case in cases:
            if not isinstance(case, dict):
                raise ValueError(f"split '{split_name}' contains non-object case")
            cid = case.get("id")
            if not isinstance(cid, str) or not cid:
                raise ValueError(f"split '{split_name}' case missing non-empty 'id'")
            if cid in local_ids:
                raise ValueError(f"duplicate scenario id {cid!r} inside split '{split_name}'")
            local_ids.add(cid)
            if cid in seen_ids:
                raise ValueError(f"split leakage: scenario id {cid!r} appears in both '{seen_ids[cid]}' and '{split_name}'")
            seen_ids[cid] = split_name

            csha = case.get("sha256")
            if isinstance(csha, str) and csha:
                if csha in seen_hashes and seen_hashes[csha] != split_name:
                    raise ValueError(
                        f"split leakage: scenario hash {csha} appears in both '{seen_hashes[csha]}' and '{split_name}'"
                    )
                seen_hashes[csha] = split_name


def plan_matchups(spec: dict[str, Any]) -> dict[str, Any]:
    """Validate spec and return an unlaunched, deterministic evaluation manifest."""
    if not isinstance(spec, dict):
        raise ValueError("spec must be a JSON object")

    mode = spec.get("mode")
    if mode not in VALID_MODES:
        raise ValueError(f"mode must be one of {VALID_MODES}, got {mode!r}")

    candidate_tier = spec.get("candidate_tier")
    if mode == "isolated_tier":
        if candidate_tier not in HIERARCHY_COMPONENTS:
            raise ValueError(
                f"isolated_tier mode requires candidate_tier in {HIERARCHY_COMPONENTS}, got {candidate_tier!r}"
            )
    elif candidate_tier is not None and candidate_tier != "full_system":
        raise ValueError("full_system mode must use candidate_tier='full_system' or omit it")
    else:
        candidate_tier = "full_system"

    world = _validate_world(spec.get("world") or {})

    raw_bundles = spec.get("bundles")
    if not isinstance(raw_bundles, list) or not raw_bundles:
        raise ValueError("spec requires non-empty 'bundles' list")
    bundles: dict[str, dict[str, Any]] = {}
    for rb in raw_bundles:
        fb = freeze_bundle(rb)
        key = f"{fb['id']}@{fb['version']}"
        if key in bundles:
            raise ValueError(f"duplicate bundle version identity: {key}")
        _check_bundle_world_compatibility(fb, world)
        bundles[key] = fb

    # Validate explicit frozen surroundings in isolated_tier mode.
    frozen_surroundings = spec.get("frozen_surroundings")
    if mode == "isolated_tier":
        if not isinstance(frozen_surroundings, dict):
            raise ValueError("isolated_tier mode requires explicit 'frozen_surroundings' mapping")
        expected_surrounding_roles = [r for r in HIERARCHY_COMPONENTS if r != candidate_tier]
        for role in expected_surrounding_roles:
            if role not in frozen_surroundings:
                raise ValueError(f"isolated_tier missing frozen surrounding specification for '{role}'")
        frozen_surr_hashes = {
            role: _freeze_component(frozen_surroundings[role], role)
            for role in expected_surrounding_roles
        }
        for key, fb in bundles.items():
            for role, exp_comp in frozen_surr_hashes.items():
                if fb["components"][role] != exp_comp:
                    raise ValueError(
                        f"isolated_tier mismatch: bundle '{key}' component '{role}' differs from frozen surroundings"
                    )
    else:
        frozen_surr_hashes = {}

    # Validate splits and anti-leakage rules.
    raw_splits = spec.get("splits")
    if not isinstance(raw_splits, dict) or not raw_splits:
        raise ValueError("spec requires non-empty 'splits' mapping")
    _check_anti_leakage(spec, raw_splits)

    # Validate seeds and budgets.
    seeds = spec.get("seeds")
    if not isinstance(seeds, list) or not seeds or any(type(s) is not int or s < 0 for s in seeds):
        raise ValueError("spec requires non-empty integer list 'seeds'")
    if len(set(seeds)) != len(seeds):
        raise ValueError("spec contains duplicate seeds")

    budget = spec.get("budget") or {}
    if not isinstance(budget, dict):
        raise ValueError("budget must be a JSON object")
    max_jobs = budget.get("max_jobs")
    max_episodes = budget.get("max_episodes")
    if type(max_jobs) is not int or max_jobs <= 0:
        raise ValueError("budget requires positive integer 'max_jobs'")
    if type(max_episodes) is not int or max_episodes <= 0:
        raise ValueError("budget requires positive integer 'max_episodes'")

    raw_matchups = spec.get("matchups")
    if not isinstance(raw_matchups, list) or not raw_matchups:
        raise ValueError("spec requires non-empty 'matchups' list")

    jobs: list[dict[str, Any]] = []
    seen_job_keys: set[tuple[str, str, str, int, str, str]] = set()
    pair_records: list[dict[str, Any]] = []

    for m_idx, m in enumerate(raw_matchups):
        if not isinstance(m, dict):
            raise ValueError("matchup entry must be an object")
        a_ref = m.get("arm_a")
        b_ref = m.get("arm_b")
        if a_ref not in bundles:
            raise ValueError(f"matchup {m_idx}: unknown arm_a bundle {a_ref!r}")
        if b_ref not in bundles:
            raise ValueError(f"matchup {m_idx}: unknown arm_b bundle {b_ref!r}")
        if a_ref == b_ref and not m.get("allow_mirror_self", False):
            raise ValueError(f"matchup {m_idx}: arm_a and arm_b cannot be identical ({a_ref!r})")
        matchup_id = m.get("id") or f"{a_ref}__vs__{b_ref}"

        target_splits = m.get("splits") or sorted(raw_splits.keys())
        for sp in target_splits:
            if sp not in raw_splits:
                raise ValueError(f"matchup {matchup_id!r} references missing split {sp!r}")

        for sp in sorted(target_splits):
            cases = sorted(raw_splits[sp], key=lambda c: str(c["id"]))
            for case in cases:
                cid = str(case["id"])
                case_sha = case.get("sha256") or _sha256_obj(case)
                for seed in sorted(seeds):
                    pair_key = _sha256_obj(
                        {
                            "matchup": matchup_id,
                            "arm_a": bundles[a_ref]["bundle_sha256"],
                            "arm_b": bundles[b_ref]["bundle_sha256"],
                            "split": sp,
                            "scenario": cid,
                            "seed": seed,
                        }
                    )[:16]
                    pair_records.append(
                        {
                            "pair_id": f"pair-{pair_key}",
                            "matchup_id": matchup_id,
                            "split": sp,
                            "scenario_id": cid,
                            "seed": seed,
                            "arm_a": a_ref,
                            "arm_b": b_ref,
                        }
                    )
                    # Deterministic mirrored sides: AB then BA on identical scenario + seed.
                    for polarity, side0, side1 in (("ab", a_ref, b_ref), ("ba", b_ref, a_ref)):
                        dedup_key = (matchup_id, sp, cid, seed, side0, side1)
                        if dedup_key in seen_job_keys:
                            raise ValueError(f"duplicate job detected: {dedup_key}")
                        seen_job_keys.add(dedup_key)
                        job_digest = _sha256_obj(list(dedup_key))[:16]
                        jobs.append(
                            {
                                "job_id": f"job-{job_digest}",
                                "pair_id": f"pair-{pair_key}",
                                "matchup_id": matchup_id,
                                "polarity": polarity,
                                "split": sp,
                                "scenario_id": cid,
                                "scenario_sha256": case_sha,
                                "seed": seed,
                                "side_0_bundle": side0,
                                "side_0_sha256": bundles[side0]["bundle_sha256"],
                                "side_1_bundle": side1,
                                "side_1_sha256": bundles[side1]["bundle_sha256"],
                                "world_sha256": world["world_sha256"],
                                "episodes": 1,
                            }
                        )

    total_jobs = len(jobs)
    total_episodes = sum(j["episodes"] for j in jobs)
    if total_jobs > max_jobs:
        raise ValueError(f"planned jobs ({total_jobs}) exceed max_jobs budget ({max_jobs})")
    if total_episodes > max_episodes:
        raise ValueError(f"planned episodes ({total_episodes}) exceed max_episodes budget ({max_episodes})")

    return {
        "schema": SCHEMA,
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "launched": False,
        "promotion": False,
        "mode": mode,
        "candidate_tier": candidate_tier,
        "world": world,
        "frozen_surroundings": frozen_surr_hashes,
        "bundles": bundles,
        "anti_leakage": {
            "split_isolation_verified": True,
            "heldout_matchmaking_forbidden": True,
            "side_balanced": True,
            "seed_paired": True,
        },
        "budget": {
            "max_jobs": max_jobs,
            "max_episodes": max_episodes,
            "planned_jobs": total_jobs,
            "planned_pairs": len(pair_records),
            "planned_episodes": total_episodes,
        },
        "pairs": pair_records,
        "jobs": jobs,
        "protocol_proposal": {
            "isolated_tier_rule": "Freeze all non-candidate components by content hash; only candidate_tier varies.",
            "full_system_rule": "Compare complete end-to-end bundles under identical world, catalog, map, and reward versions.",
            "pairing_rule": "Each (scenario, seed) runs both AB and BA side assignments; pair at (pair_id) granularity before averaging.",
            "refusal_policy": "Refuse unsupported observation/construction/capability contracts or held-out matchmaking references rather than substituting baselines.",
        },
    }


def format_markdown(plan: dict[str, Any]) -> str:
    b = plan["budget"]
    lines = [
        f"# Versioned Evaluation Plan ({plan['schema']})",
        "",
        f"- **Mode:** `{plan['mode']}` | **Candidate tier:** `{plan['candidate_tier']}`",
        f"- **Launched:** `{plan['launched']}` | **Promotion:** `{plan['promotion']}`",
        f"- **World SHA-256:** `{plan['world']['world_sha256']}` "
        f"(scenario=`{plan['world']['scenario_version']}`, map=`{plan['world']['map_version']}`, "
        f"catalog=`{plan['world']['catalog_version']}`, reward=`{plan['world']['reward_version']}`)",
        f"- **Budget:** {b['planned_jobs']}/{b['max_jobs']} jobs ({b['planned_pairs']} side-balanced pairs), "
        f"{b['planned_episodes']}/{b['max_episodes']} episodes",
        "",
        "## Frozen Bundles",
        "",
    ]
    for key, bundle in sorted(plan["bundles"].items()):
        lines.append(f"- `{key}` (`{bundle['bundle_sha256'][:16]}...`)")
    lines.extend(["", "## Protocol Rules", ""])
    for k, v in plan["protocol_proposal"].items():
        lines.append(f"- **{k}:** {v}")
    lines.append("")
    return "\n".join(lines)


def write_plan_package(spec: dict[str, Any], out_dir: Path) -> dict[str, Any]:
    out_dir = Path(out_dir).resolve()
    if out_dir.exists():
        raise ValueError(f"output directory already exists (refusing overwrite): {out_dir}")
    plan = plan_matchups(spec)
    out_dir.mkdir(parents=True, exist_ok=False)

    manifest_path = out_dir / "manifest.json"
    manifest_bytes = (json.dumps(plan, indent=2) + "\n").encode("utf-8")
    manifest_path.write_bytes(manifest_bytes)
    manifest_sha = hashlib.sha256(manifest_bytes).hexdigest()

    contract = {
        "schema": CONTRACT_SCHEMA,
        "launched": False,
        "explicit_start_required": True,
        "manifest_sha256": manifest_sha,
        "mode": plan["mode"],
        "candidate_tier": plan["candidate_tier"],
        "planned_jobs": plan["budget"]["planned_jobs"],
        "planned_episodes": plan["budget"]["planned_episodes"],
    }
    (out_dir / "contract.json").write_text(json.dumps(contract, indent=2) + "\n", encoding="utf-8")
    (out_dir / "PLAN.md").write_text(format_markdown(plan), encoding="utf-8")
    return {"out_dir": str(out_dir), "manifest_sha256": manifest_sha, "plan": plan}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("spec", type=Path, help="Path to evaluation specification JSON.")
    parser.add_argument("--out", type=Path, required=True, help="NEW output directory for unlaunched plan manifest.")
    args = parser.parse_args(argv)

    spec = _read_json(args.spec)
    result = write_plan_package(spec, args.out)
    print(
        json.dumps(
            {
                "prepared": result["out_dir"],
                "manifest_sha256": result["manifest_sha256"],
                "launched": False,
                "planned_jobs": result["plan"]["budget"]["planned_jobs"],
                "planned_pairs": result["plan"]["budget"]["planned_pairs"],
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
