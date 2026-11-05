"""Deterministic offline nominal ground-weapon eligibility; no runtime authority.

Example: python tools/export_armed_definition_table.py --catalog CATALOG.json
         --definition armllt --definition armrad --out NEW-table.json
Only catalog-v2 is supported. Raw database provenance may be pinned separately;
its derivation relationship to the catalog remains explicitly unverified.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

import armed_support


def encode(value):
    return (json.dumps(value, sort_keys=True, indent=2, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")


def _unique_pairs(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON key: " + key)
        result[key] = value
    return result


def _read(path):
    path = Path(path).resolve(strict=True)
    data = path.read_bytes()
    value = json.loads(data, object_pairs_hook=_unique_pairs,
                       parse_constant=lambda token: (_ for _ in ()).throw(ValueError("nonfinite JSON: " + token)))
    return value, {"path": str(path), "sha256": hashlib.sha256(data).hexdigest()}


def _code_pin(path):
    path = Path(path).resolve(strict=True)
    return {"path": str(path), "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}


def build_table(catalog_path, definitions=None, *, source_db=None):
    catalog, catalog_pin = _read(catalog_path)
    if (not isinstance(catalog, dict) or type(catalog.get("catalog_version")) is not int
            or catalog["catalog_version"] != 2 or not isinstance(catalog.get("unit_catalog"), dict)):
        raise ValueError("unsupported catalog: requires catalog_version 2 and unit_catalog mapping")
    names = sorted(set(catalog["unit_catalog"] if definitions is None else definitions))
    if any(not isinstance(name, str) or not name for name in names):
        raise ValueError("definition names must be nonempty strings")
    source = {"catalog": {**catalog_pin, "catalog_version": catalog["catalog_version"],
                          "game_version": catalog.get("game_version"), "protocol": catalog.get("protocol")},
              "database": None, "database_catalog_linkage": "unverified",
              "eligibility_helper": _code_pin(armed_support.__file__), "exporter": _code_pin(__file__)}
    if source_db is not None:
        database, database_pin = _read(source_db)
        source["database"] = {**database_pin, "declared_metadata":
                              {key: database[key] for key in ("version", "schema_version", "game_version", "source", "commit")
                               if isinstance(database, dict) and key in database}}
    rows = {}
    for name in names:
        # Reuse the canonical definition aggregation with a neutral synthetic
        # support record. Its position/side/default health are NOT table facts.
        certificate = armed_support.validate_armed_support(catalog,
            [{"id": "definition-only", "definition": name, "side": 0, "position": {"x": 0, "z": 0}}],
            [], {"x": 0, "z": 0}, 0)
        support = certificate["supports"][0]
        profile = catalog["unit_catalog"].get(name)
        simulation = profile.get("simulation") if isinstance(profile, dict) else None
        weapons = simulation.get("weapons") if isinstance(simulation, dict) else None
        facts = []
        for index, weapon in enumerate(weapons if isinstance(weapons, list) else []):
            status, reach, reason = armed_support._weapon_fact(weapon)
            facts.append({"index": index, "status": status, "range": reach, "reason": reason, "source_facts": weapon})
        rows[name] = {"definition": name, "status": support["status"], "reasons": support["reasons"],
                      "weapon_ranges": support["weapon_ranges"], "weapons": facts, "source_definition": profile,
                      "unsupported_or_unknown_weapon_facts": any(f["status"] == "unknown" for f in facts)
                          or not isinstance(weapons, list)}
    return {"format": "ach-armed-definition-table", "schema_version": 1, "source": source,
            "eligibility_scope": "source-defined nominal direct-HP ground weapon capability only",
            "authority": {"current_health": False, "readiness": False, "coverage": False,
                          "rally_selection": False, "ownership_or_release": False, "native_fire": False},
            "unknown_definition_policy": "unknown; never implicitly eligible",
            "limitations": ["Missing or unsupported weapon facts remain unknown, never zero or eligibility.",
                            "Manual-fire and stockpile mounts require live readiness/order facts; no eligible range is exported for them.",
                            "No current health, availability, target visibility, mount, obstruction, route, survival or arrival is established.",
                            "Optional raw database hash pins bytes only; catalog derivation linkage is unverified."],
            "definitions": rows}


def write_new(path, table):
    data = encode(table)
    with Path(path).open("xb") as handle:
        handle.write(data)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", required=True, type=Path)
    parser.add_argument("--source-db", type=Path)
    parser.add_argument("--definition", action="append")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    table = build_table(args.catalog, args.definition, source_db=args.source_db)
    write_new(args.out, table)
    print(json.dumps({"output": str(args.out), "definitions": len(table["definitions"]), "native_calls": 0,
                      "sha256": hashlib.sha256(encode(table)).hexdigest()}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
