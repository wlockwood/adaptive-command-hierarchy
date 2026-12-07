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


def geometry_identity(world):
    """Identify structural layout without names, wind, or extractor yield values."""
    if not isinstance(world, dict) or not all(key in world for key in ('width', 'depth', 'metal_nodes')):
        raise ValueError('map lacks geometry fields')
    # Only physical layout fields identify geometry. Provenance, extraction
    # rules, weather and other economy metadata cannot make old terrain fresh.
    geometry = {key: world[key] for key in ('width', 'depth', 'heights', 'passability',
                                              'water_level', 'metal_nodes', 'geothermal_nodes',
                                              'static_blockers') if key in world}
    if not isinstance(geometry['metal_nodes'], list):
        raise ValueError('invalid metal node geometry')
    def normalize(value):
        if isinstance(value, dict):
            return {key: normalize(item) for key, item in value.items()}
        if isinstance(value, list):
            return [normalize(item) for item in value]
        if type(value) is float and value.is_integer():
            return int(value)
        return value
    geometry['metal_nodes'] = [{key: value for key, value in node.items() if key != 'yield_value'}
                               for node in geometry['metal_nodes']]
    geometry.setdefault('geothermal_nodes', [])
    geometry.setdefault('static_blockers', [])
    blocker_fields = ('x', 'y', 'z', 'min_x', 'min_z', 'max_x', 'max_z',
                      'blocks_movement', 'blocks_fire', 'fire_height')
    geometry['static_blockers'] = [{key: node[key] for key in blocker_fields if key in node}
                                   for node in geometry['static_blockers']]
    geometry = normalize(geometry)
    for key in ('metal_nodes', 'geothermal_nodes', 'static_blockers', 'passability'):
        if isinstance(geometry.get(key), list):
            geometry[key].sort(key=lambda node: json.dumps(node, sort_keys=True, separators=(',', ':')))
    raw = json.dumps(geometry, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()
    return hashlib.sha256(raw).hexdigest()


def _manifest_paths(root, exclude=()):
    def onerror(error):
        raise error
    root = Path(root).resolve(strict=True)
    excluded = {Path(path).resolve(strict=True) for path in exclude}
    if any(path == root or root not in path.parents for path in excluded):
        raise ValueError('excluded roots must be descendants of the inventory root')
    paths = []
    def allowed(path):
        resolved = path.resolve()
        return (root in resolved.parents
                and not any(resolved == folder or folder in resolved.parents for folder in excluded))
    for directory, children, names in os.walk(root, followlinks=False, onerror=onerror):
        # Windows junctions are not always reported by is_symlink(), even with
        # followlinks=False. Never follow links outside the run inventory or
        # into the excluded new campaign.
        children[:] = [name for name in children if allowed(Path(directory) / name)]
        for name in names:
            lower = name.lower()
            if lower.endswith('.json') and (any(word in lower for word in ('manifest', 'panel', 'corpus', 'cases', 'input', 'reservation', 'receipt', 'registry')) or lower in
                    ('training.json', 'development.json', 'qualification.json', 'scout.json', 'inputs.json')):
                candidate = Path(directory) / name
                if allowed(candidate):
                    paths.append(candidate)
    return sorted(paths)


def inventory_manifests(root, *, exclude=()):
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
                elif key in ('map_geometry_sha256', 'source_geometry_sha256', 'geometry_sha256', 'geometry') and isinstance(entry, str) and re.fullmatch('[0-9a-f]{64}', entry):
                    geometries.add(entry)
                elif key == 'geometries' and isinstance(entry, list):
                    geometries.update(item for item in entry if isinstance(item, str))
                collect(entry)

    for path in _manifest_paths(root, exclude):
        data = path.read_bytes()
        pins[str(path)] = hashlib.sha256(data).hexdigest()
        collect(json.loads(data.decode('utf-8-sig')))
    return {'root': str(Path(root).resolve(strict=True)),
            'exclude': [str(Path(path).resolve(strict=True)) for path in exclude],
            'pins': pins, 'seeds': seeds, 'geometries': geometries,
            'inventory_complete': False}


def verify_inventory(root, inventory, *, exclude=()):
    """Fail if a named metadata file appeared, disappeared, or changed."""
    paths = _manifest_paths(root, exclude)
    if {str(path) for path in paths} != set(inventory['pins']):
        raise ValueError('manifest inventory changed')
    for path in paths:
        if hashlib.sha256(path.read_bytes()).hexdigest() != inventory['pins'][str(path)]:
            raise ValueError('manifest inventory changed')


def prior_strategy_geometries(inventory):
    """Derive normalized geometry from hash-pinned prior Strategy map assets.

    This covers the recognized Strategy manifest schemas only and is not an
    exhaustive inventory of unrelated historical panel formats.
    """
    root = Path(inventory['root']).resolve(strict=True)
    geometries, map_pins = set(), {}
    for name, digest in inventory['pins'].items():
        path = Path(name)
        raw = path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError('prior manifest changed')
        manifest = json.loads(raw.decode('utf-8-sig'))
        if not isinstance(manifest, dict) or manifest.get('schema') not in (
                'ach-multiwave-corpus-v1', 'ach-strategy-regime-qualification-v1'):
            continue
        for case in manifest['cases']:
            asset = Path(case['map'])
            asset = (asset if asset.is_absolute() else path.parent / asset).resolve(strict=True)
            if root not in asset.parents:
                raise ValueError('prior map lies outside inventory root')
            content = asset.read_bytes()
            actual = hashlib.sha256(content).hexdigest()
            if actual != case['map_sha256']:
                raise ValueError('prior map differs from its manifest pin')
            map_pins[str(asset)] = actual
            geometries.add(geometry_identity(json.loads(content.decode('utf-8-sig'))))
    return {'geometries': geometries, 'map_pins': map_pins, 'inventory_complete': False}


def _legacy_synthetic_map_bytes(content):
    """Recover the old defense-map wire format; callers must verify its hash."""
    world = json.loads(content.decode('utf-8-sig'))
    provenance = world.get('ach_provenance') if isinstance(world, dict) else None
    if not isinstance(provenance, dict) or provenance.get('kind') != 'synthetic_controlled':
        return None
    provenance = dict(provenance, format='ach.synthetic.defense', format_version=1,
                      assembler_revision=1, extraction_scale=None, identity=None, movement_schema=[])
    world.pop('ach_provenance')
    world.pop('content_hash', None)
    world['provenance'] = provenance
    canonical = lambda value: (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + '\n').encode()
    world['content_hash'] = 'synthetic:defense:' + hashlib.sha256(canonical(world)).hexdigest()
    return canonical(world)


def prior_case_geometries(inventory, progress=None, *, mode='all', external_roots=()):
    """Resolve explicit case/map references without inspecting any new panel."""
    if mode not in ('all', 'direct', 'linked'):
        raise ValueError('unsupported prior map inventory mode')
    root = Path(inventory['root']).resolve(strict=True)
    external_roots = [Path(path).resolve(strict=True) for path in external_roots]
    excluded = [Path(path).resolve(strict=True) for path in inventory.get('exclude', [])]
    geometries, map_pins, case_pins, reconstructed = set(), {}, {}, {}

    def safe(path):
        path = path.resolve(strict=True)
        if root not in path.parents or any(path == folder or folder in path.parents for folder in excluded):
            raise ValueError(f'prior asset lies outside the allowed inventory: {path}')
        return path

    checked = 0
    for name, digest in inventory['pins'].items():
        manifest_path = safe(Path(name))
        raw = manifest_path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError('prior manifest changed')
        manifest = json.loads(raw.decode('utf-8-sig'))
        if not isinstance(manifest, dict) or not isinstance(manifest.get('cases'), list):
            continue
        for row in manifest['cases']:
            if not isinstance(row, dict):
                continue
            if not isinstance(row.get('map_file'), str):
                if mode == 'linked':
                    continue
                direct = row.get('map')
                if not isinstance(direct, str) or not direct.lower().endswith('.json'):
                    continue
                direct_path = Path(direct)
                choices = ([direct_path] if direct_path.is_absolute() else
                           [manifest_path.parent / direct_path, manifest_path.parent / 'maps' / direct_path,
                            manifest_path.parent / 'inputs' / direct_path])
                found = {safe(candidate) for candidate in choices if candidate.is_file()}
                if not found and external_roots and direct_path.name == direct:
                    receipt_path = manifest_path.parent.parent / 'receipt.json'
                    receipt_digest = inventory['pins'].get(str(receipt_path))
                    if receipt_digest is not None:
                        receipt_bytes = receipt_path.read_bytes()
                        if hashlib.sha256(receipt_bytes).hexdigest() != receipt_digest:
                            raise ValueError('prior map receipt changed')
                        receipt = json.loads(receipt_bytes.decode('utf-8-sig'))
                        expected = receipt.get('map_sha256', {}).get(direct)
                        if receipt.get('manifest_sha256') == digest and isinstance(expected, str):
                            for external_root in external_roots:
                                candidate = (external_root / direct).resolve()
                                if external_root in candidate.parents and candidate.is_file():
                                    content = candidate.read_bytes()
                                    if hashlib.sha256(content).hexdigest() != expected:
                                        legacy = _legacy_synthetic_map_bytes(content)
                                        if legacy is None or hashlib.sha256(legacy).hexdigest() != expected:
                                            raise ValueError(f'external prior map differs from receipt: {receipt_path} / {candidate}')
                                        reconstructed[str(receipt_path) + ' / ' + direct] = expected
                                    found.add(candidate)
                if not found:
                    raise ValueError(f'prior direct map is missing: {manifest_path} / {direct}')
                for map_path in found:
                    if str(map_path) not in map_pins:
                        content = map_path.read_bytes()
                        actual = hashlib.sha256(content).hexdigest()
                        if row.get('map_sha256') is not None and actual != row['map_sha256']:
                            raise ValueError('prior direct map differs from manifest pin')
                        map_pins[str(map_path)] = actual
                        geometries.add(geometry_identity(json.loads(content.decode('utf-8-sig'))))
                checked += 1
                if progress is not None and checked % 1000 == 0:
                    progress(checked, len(map_pins))
                continue
            if mode == 'direct':
                continue
            if not isinstance(row.get('file'), str):
                raise ValueError('prior map reference lacks a case path')
            candidates = [manifest_path.parent / row['file'], manifest_path.parent / 'fresh' / row['file']]
            matched = []
            for candidate in candidates:
                if not candidate.is_file():
                    continue
                case_path = safe(candidate)
                case_bytes = case_path.read_bytes()
                case = json.loads(case_bytes.decode('utf-8-sig'))
                if type(row.get('seed')) is int and case.get('seed') != row['seed']:
                    continue
                if not isinstance(case.get('map_path'), str):
                    raise ValueError('prior case lacks map path')
                map_path = safe(case_path.parent / case['map_path'])
                if map_path.name.casefold() != Path(row['map_file']).name.casefold():
                    raise ValueError('prior case map does not match its manifest')
                matched.append((case_path, case_bytes, map_path))
            if len(matched) != 1:
                raise ValueError('prior case path is missing or ambiguous')
            case_path, case_bytes, map_path = matched[0]
            case_pins[str(case_path)] = hashlib.sha256(case_bytes).hexdigest()
            if str(map_path) not in map_pins:
                content = map_path.read_bytes()
                map_pins[str(map_path)] = hashlib.sha256(content).hexdigest()
                geometries.add(geometry_identity(json.loads(content.decode('utf-8-sig'))))
            checked += 1
            if progress is not None and checked % 1000 == 0:
                progress(checked, len(map_pins))
    return {'geometries': geometries, 'map_pins': map_pins, 'case_pins': case_pins,
            'reconstructed_map_pins': reconstructed,
            'references_checked': checked, 'inventory_complete': False}


def verify_prior_assets(inventory):
    for name, digest in {**inventory.get('case_pins', {}), **inventory['map_pins']}.items():
        if hashlib.sha256(Path(name).read_bytes()).hexdigest() != digest:
            raise ValueError('prior case or map changed')


def registry_structural_geometries(registry, map_pins):
    """Resolve every raw registry map hash to an unchanged physical map."""
    paths_by_digest = {}
    for name, digest in map_pins.items():
        paths_by_digest.setdefault(digest, name)
    geometries = set()
    for record in registry:
        for digest in record.get('maps', []):
            if not isinstance(digest, str) or not re.fullmatch('[0-9a-f]{64}', digest):
                raise ValueError('invalid registry map hash')
            name = paths_by_digest.get(digest)
            if name is None:
                raise ValueError(f'registry map cannot be resolved: {digest}')
            content = Path(name).read_bytes()
            if hashlib.sha256(content).hexdigest() != digest:
                raise ValueError('registry map changed')
            geometries.add(geometry_identity(json.loads(content.decode('utf-8-sig'))))
    return geometries


def check_scout(rows, registry, prior_seeds, prior_legacy_geometries, prior_structural_geometries):
    """Compare every scout seed and both geometry identities to prior evidence.

    The caller must separately prove that the supplied inventory is complete.
    """
    if (len(rows) != 8 or len({row['case_id'] for row in rows}) != 8
            or {(row['regime'], row['family']) for row in rows}
            != {(regime, family) for regime in REGIMES for family in FAMILIES}):
        raise ValueError('scout requires one case per regime and family')
    seen_seed, seen_legacy, seen_structural = set(prior_seeds), set(prior_legacy_geometries), set(prior_structural_geometries)
    for record in registry:
        seen_seed.update(record.get('seeds', []))
        seen_legacy.update(record.get('geometries', []))
    for row in rows:
        seed, legacy, structural = row['seed'], row['map_geometry_sha256'], row['structural_geometry_sha256']
        if (type(seed) is not int or seed < 0 or not isinstance(legacy, str)
                or not re.fullmatch('[0-9a-f]{64}', legacy) or not isinstance(structural, str)
                or not re.fullmatch('[0-9a-f]{64}', structural)):
            raise ValueError('invalid scout seed or geometry')
        if seed in seen_seed or legacy in seen_legacy or structural in seen_structural:
            raise ValueError('scout seed or geometry overlaps prior evidence')
        seen_seed.add(seed); seen_legacy.add(legacy); seen_structural.add(structural)
    return {'cases': len(rows), 'prior_inventory_complete': False}


def check_panels(panels, registry, prior_manifests, *, prior_structural_geometries=()):
    """Reject reuse of any seed or geometry supplied in the pinned inventory."""
    if set(panels) != set(SPLITS):
        raise ValueError('all three panels are required')
    prior_seeds, prior_geometries = set(), set()
    prior_structural_geometries = set(prior_structural_geometries)
    for record in registry:
        prior_seeds.update(record.get('seeds', []))
        prior_geometries.update(record.get('geometries', []))
    for manifest in prior_manifests:
        for row in manifest['cases']:
            prior_seeds.add(row['seed'])
            prior_geometries.add(row['map_geometry_sha256'])
            if row.get('structural_geometry_sha256') is not None:
                prior_structural_geometries.add(row['structural_geometry_sha256'])
    seeds, geometries, structural_geometries, ids = set(), set(), set(), set()
    counts = {}
    for split in SPLITS:
        cases = panels[split]['cases']
        if len(cases) != 16:
            raise ValueError('each panel requires 16 cases')
        balance = Counter((row['regime'], row['family']) for row in cases)
        if balance != Counter({(r, f): 2 for r in REGIMES for f in FAMILIES}):
            raise ValueError('each panel must contain two cases per regime and family')
        for row in cases:
            seed, geometry, structural, case_id = (row['seed'], row['map_geometry_sha256'],
                                                   row['structural_geometry_sha256'], row['case_id'])
            if (row['split'] != split or type(seed) is not int or seed < 0
                    or not isinstance(case_id, str) or not case_id
                    or not isinstance(geometry, str) or not re.fullmatch('[0-9a-f]{64}', geometry)
                    or not isinstance(structural, str) or not re.fullmatch('[0-9a-f]{64}', structural)):
                raise ValueError('invalid case identity')
            if (seed in seeds or seed in prior_seeds or geometry in geometries or geometry in prior_geometries
                    or structural in structural_geometries or structural in prior_structural_geometries):
                raise ValueError('seed or geometry overlaps another panel or prior inventory')
            if case_id in ids:
                raise ValueError('duplicate case id')
            seeds.add(seed)
            geometries.add(geometry)
            structural_geometries.add(structural)
            ids.add(case_id)
        counts[split] = len(cases)
    return {'case_counts': counts, 'unique_seeds': len(seeds), 'unique_geometries': len(geometries),
            'inventory_complete': False}
