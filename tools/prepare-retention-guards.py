"""Verify or copy the exposed, byte-pinned 40-cell historical retention archive.

No episodes are executed. Normal use requires only this tool and its checked-in
archive; historical runs are provenance, never runtime dependencies.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ARCHIVE = ROOT / "examples/bar-retention-guards"
INDEX_SHA256 = "7075f5d0eb65f74f7c2b925dfd065623f62fe2c03ad994cb4f0621d469624c6d"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode()


def physical_identity(value):
    # Only resource locations are excluded. Keep names, default seeds, goals,
    # stats, geometry, sensor settings, and every executor option intact.
    return digest(encode({k: v for k, v in value.items()
                          if k not in ("catalog_path", "map_path")}))


def local_path(root, relative):
    path = (root / relative).resolve()
    if Path(relative).is_absolute() or not path.is_relative_to(root.resolve()):
        raise ValueError(f"archive path escapes root: {relative}")
    return path


def checked_archive(source):
    source = Path(source)
    raw = (source / "source-index.json").read_bytes()
    if digest(raw) != INDEX_SHA256:
        raise ValueError("source index SHA256 mismatch")
    index = json.loads(raw)
    payloads = {"source-index.json": raw}
    for relative, expected in index["files"].items():
        data = local_path(source, relative).read_bytes()
        if digest(data) != expected:
            raise ValueError(f"SHA256 mismatch: {relative}")
        payloads[relative] = data
    if len(index["scenarios"]) != 20 or len(index["cells"]) != 40:
        raise ValueError("retention archive must contain 20 scenarios / 40 cells")
    identities = set()
    for scenario in index["scenarios"]:
        original = json.loads(payloads[scenario["preserved_original"]])
        portable = json.loads(payloads[scenario["scenario"]])
        if (digest(payloads[scenario["preserved_original"]]) != scenario["original_sha256"]
                or digest(payloads[scenario["scenario"]]) != scenario["portable_sha256"]):
            raise ValueError("scenario provenance hash mismatch")
        if physical_identity(original) != scenario["physical_sha256"]:
            raise ValueError("original physical identity mismatch")
        if physical_identity(portable) != scenario["physical_sha256"]:
            raise ValueError("portable scenario changed beyond resource paths")
        expected = dict(original)
        expected.update(scenario["resource_path_rewrites"])
        if expected != portable:
            raise ValueError("unexpected scenario rewrite")
        if not scenario["resource_path_rewrites"] and (
                payloads[scenario["preserved_original"]] != payloads[scenario["scenario"]]):
            raise ValueError("unrewritten scenario bytes differ")
        if scenario["physical_sha256"] in identities:
            raise ValueError("duplicate physical scenario")
        identities.add(scenario["physical_sha256"])
        for key, resource in scenario["resources"].items():
            resolved = local_path(source, str(Path(scenario["scenario"]).parent / portable[key]))
            expected_path = local_path(source, resource["archive_path"])
            if resolved != expected_path or digest(resolved.read_bytes()) != resource["sha256"]:
                raise ValueError("portable resource resolution mismatch")
    scenarios = {s["scenario"]: s for s in index["scenarios"]}
    cells = set()
    for cell in index["cells"]:
        identity = (cell["scenario"], cell["seed"], cell["side"])
        if identity in cells or cell["scenario"] not in scenarios:
            raise ValueError("duplicate or unknown retention cell")
        if not cell["baseline_parity"] or cell["actual_exit_code"] != 0:
            raise ValueError("unverified historical baseline")
        cells.add(identity)
    for scenario in scenarios:
        seeds = sorted(c[1] for c in cells if c[0] == scenario)
        if len(seeds) != 2 or seeds != scenarios[scenario]["seeds"]:
            raise ValueError("each physical scenario must have exactly two seeds")
        if scenarios[scenario]["optimization_partition"] not in ("train", "development"):
            raise ValueError("invalid optimization partition")
    return index, payloads


def prepare(source, output):
    output = Path(output)
    if output.exists():
        raise FileExistsError(f"refusing to overwrite: {output}")
    index, payloads = checked_archive(source)
    output.mkdir(parents=True)
    for relative, data in payloads.items():
        path = local_path(output, relative)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    checked_archive(output)
    return index


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ARCHIVE)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args()
    if args.verify:
        if args.out:
            parser.error("--verify does not accept --out")
        index, _ = checked_archive(args.source)
    elif args.out:
        index = prepare(args.source, args.out)
    else:
        parser.error("provide --out or --verify")
    print(f"Verified {len(index['scenarios'])} scenarios / {len(index['cells'])} exposed retention cells")


if __name__ == "__main__":
    main()
