"""Metadata-only panel overlap checks; inventory completeness is a separate gate.

This helper never opens case assets and does not authorize native capture.
Callers must independently establish and pin the complete prior inventory.
"""
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re

REGIMES = ('greedy_eco', 'fortified_front', 'early_rush', 'energy_crunch')
FAMILIES = ('open', 'contested-resource')
SPLITS = ('training', 'development', 'qualification')


def _manifest_paths(root):
    def onerror(error):
        raise error
    root = Path(root).resolve(strict=True)
    paths = []
    for directory, _, names in os.walk(root, followlinks=False, onerror=onerror):
        for name in names:
            lower = name.lower()
            if lower.endswith('.json') and ('manifest' in lower or lower in
                    ('training.json', 'development.json', 'qualification.json', 'scout.json')):
                paths.append(Path(directory) / name)
    return sorted(paths)


def inventory_manifests(root):
    """Pin and inspect named manifest metadata, without opening case assets.

    This inventory is not a completeness proof: historical panels with other
    filenames or exposure records require a separately established inventory.
    """
    pins, seeds, geometries = {}, set(), set()

    def collect(value):
        if isinstance(value, list):
            for entry in value:
                collect(entry)
        elif isinstance(value, dict):
            for key, entry in value.items():
                if key in ('seed', 'source_seed') and type(entry) is int:
                    seeds.add(entry)
                elif key == 'seeds' and isinstance(entry, list):
                    seeds.update(seed for seed in entry if type(seed) is int)
                elif key == 'map_geometry_sha256' and isinstance(entry, str):
                    geometries.add(entry)
                elif key == 'geometries' and isinstance(entry, list):
                    geometries.update(item for item in entry if isinstance(item, str))
                collect(entry)

    for path in _manifest_paths(root):
        data = path.read_bytes()
        pins[str(path)] = hashlib.sha256(data).hexdigest()
        collect(json.loads(data.decode('utf-8-sig')))
    return {'pins': pins, 'seeds': seeds, 'geometries': geometries,
            'inventory_complete': False}


def verify_inventory(root, inventory):
    """Fail if a named metadata file appeared, disappeared, or changed."""
    paths = _manifest_paths(root)
    if {str(path) for path in paths} != set(inventory['pins']):
        raise ValueError('manifest inventory changed')
    for path in paths:
        if hashlib.sha256(path.read_bytes()).hexdigest() != inventory['pins'][str(path)]:
            raise ValueError('manifest inventory changed')


def check_panels(panels, registry, prior_manifests):
    """Reject reuse of any seed or geometry supplied in the pinned inventory."""
    if set(panels) != set(SPLITS):
        raise ValueError('all three panels are required')
    prior_seeds, prior_geometries = set(), set()
    for record in registry:
        prior_seeds.update(record.get('seeds', []))
        prior_geometries.update(record.get('geometries', []))
    for manifest in prior_manifests:
        for row in manifest['cases']:
            prior_seeds.add(row['seed'])
            prior_geometries.add(row['map_geometry_sha256'])
    seeds, geometries, ids = set(), set(), set()
    counts = {}
    for split in SPLITS:
        cases = panels[split]['cases']
        if len(cases) != 16:
            raise ValueError('each panel requires 16 cases')
        balance = Counter((row['regime'], row['family']) for row in cases)
        if balance != Counter({(r, f): 2 for r in REGIMES for f in FAMILIES}):
            raise ValueError('each panel must contain two cases per regime and family')
        for row in cases:
            seed, geometry, case_id = row['seed'], row['map_geometry_sha256'], row['case_id']
            if (row['split'] != split or type(seed) is not int or seed < 0
                    or not isinstance(case_id, str) or not case_id
                    or not isinstance(geometry, str) or not re.fullmatch('[0-9a-f]{64}', geometry)):
                raise ValueError('invalid case identity')
            if seed in seeds or seed in prior_seeds or geometry in geometries or geometry in prior_geometries:
                raise ValueError('seed or geometry overlaps another panel or prior inventory')
            if case_id in ids:
                raise ValueError('duplicate case id')
            seeds.add(seed)
            geometries.add(geometry)
            ids.add(case_id)
        counts[split] = len(cases)
    return {'case_counts': counts, 'unique_seeds': len(seeds), 'unique_geometries': len(geometries),
            'inventory_complete': False}
