"""Export fresh BAR source-backed ground faction pools into a NEW directory.

Calls MiniBAR's actual unit DB MCP and tactical source exporter. Does not rebuild
its database or modify prior catalogs. The fixture specifies identities/roles;
all statistics come from source-checked export and are independently checked.
"""
from __future__ import annotations
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_POOL = ROOT / 'tools/fixtures/faction-pools-v1.json'
FACTIONS = {'armada': 'Armada', 'cortex': 'Cortex', 'legion': 'Legion'}


def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def write(path, value):
    Path(path).write_text(json.dumps(value, indent=2, sort_keys=True) + '\n', encoding='utf-8')


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def selected_units(pool):
    return sorted({name for faction in pool['factions'].values()
                   for name in [*faction['combat'], *faction['scouts'], faction['radar'], faction['asset'], faction['product']]})


def validate_pools(pool, records):
    if pool.get('schema_version') != 1 or set(pool.get('factions', {})) != set(FACTIONS):
        raise ValueError('expected schema_version 1 and canonical faction keys')
    for faction, group in pool['factions'].items():
        if not group['combat'] or not group['scouts']:
            raise ValueError(f'{faction}: empty combat/scout pool')
        for role in ['combat', 'scouts', 'radar', 'asset', 'product']:
            names = group[role] if role in ['combat', 'scouts'] else [group[role]]
            if len(names) != len(set(names)):
                raise ValueError(f'{faction}: duplicate {role}')
            for name in names:
                if name not in records:
                    raise ValueError(f'unknown definition: {name}')
                record = records[name]
                if record['faction'] != FACTIONS[faction]:
                    raise ValueError(f'{name}: faction mismatch for {faction}')
                if role in ['combat', 'scouts', 'product']:
                    movement = record.get('movement')
                    if (not record['mobile'] or not movement or movement['move_type'] != 'ground'
                            or movement['speed'] <= 0 or record['builder']['can_build']
                            or record['builder']['can_resurrect'] or record['is_commander']):
                        raise ValueError(f'{name}: expected mobile ground non-builder')
                    if any(w.get('shield') or w.get('stockpile') or w.get('manual_fire') for w in record['weapons']):
                        raise ValueError(f'{name}: unsupported special weapon')
                    if role == 'combat' and not any(w['vs']['land']['can_target'] and w['vs']['land']['damage'] > 0 for w in record['weapons']):
                        raise ValueError(f'{name}: no ground combat weapon')
                elif record['mobile']:
                    raise ValueError(f'{name}: expected static {role}')
                if role == 'radar' and record['sensors']['radar'] <= 0:
                    raise ValueError(f'{name}: no radar')
                if role == 'asset' and group['product'] not in record['builder']['build_options']:
                    raise ValueError(f'{name}: factory cannot build configured product')


def validate_catalog(catalog, records):
    units = catalog['unit_catalog']
    if set(units) != set(records):
        raise ValueError('catalog definitions do not match requested MCP records')
    for name, record in records.items():
        unit = units[name]
        for field, expected in [('health', record['health']), ('metal_cost', record['cost']['metal']),
                                ('energy_cost', record['cost']['energy']), ('build_time', record['cost']['buildtime'])]:
            if unit.get(field) != expected:
                raise ValueError(f'{name}: {field} disagrees with MCP source facts')
        expected_speed = record['movement']['speed'] if record['movement'] else 0
        if unit['simulation']['max_speed'] != expected_speed:
            raise ValueError(f'{name}: speed disagrees with MCP source facts')
        weapons = unit['simulation']['weapons']
        if len(weapons) != len(record['weapons']):
            raise ValueError(f'{name}: weapon count disagrees with MCP source facts')
        for weapon, native in zip(weapons, record['weapons']):
            # Catalog damage is raw default-armour damage; MCP vs.land also
            # applies target eligibility (AA-only mounts have effective land 0).
            # Source conversion keeps missing bogus range at 0 while MCP uses
            # the engine default 10. These inert zero-damage mounts stay visible.
            expected_range = 0 if native.get('bogus') and native['damage_by_armor'].get('default', 0) == 0 and native['range'] == 10 and weapon['range'] == 0 else native['range']
            for field, expected in [('range', expected_range), ('reload', native['reload_s']), ('damage', native['damage_by_armor'].get('default', 0))]:
                if weapon[field] != expected:
                    raise ValueError(f'{name}: weapon {field} disagrees with MCP source facts')


def mcp_facts(minibar, bar_root, names):
    messages = [
        {'jsonrpc': '2.0', 'id': 1, 'method': 'initialize', 'params': {
            'protocolVersion': '2025-06-18', 'capabilities': {}, 'clientInfo': {'name': 'ach-faction-pools', 'version': '1'}}},
        {'jsonrpc': '2.0', 'method': 'notifications/initialized'},
    ]
    for identifier, name, arguments in [(2, 'get_units', {'names': names}),
             (3, 'check_db_freshness', {'units': names, 'bar_root': str(bar_root), 'limit': len(names)})]:
        messages.append({'jsonrpc': '2.0', 'id': identifier, 'method': 'tools/call', 'params': {'name': name, 'arguments': arguments}})
    result = subprocess.run([sys.executable, '-B', str(minibar / 'scripts/unit_db_mcp.py')],
                            input='\n'.join(json.dumps(m) for m in messages) + '\n',
                            text=True, encoding='utf-8', capture_output=True, check=True)
    replies = {}
    for line in result.stdout.splitlines():
        reply = json.loads(line)
        if 'error' in reply or reply.get('result', {}).get('isError'):
            raise ValueError(f'MCP failed: {reply}')
        replies[reply['id']] = reply['result']
    facts, freshness = replies[2]['structuredContent'], replies[3]['structuredContent']
    if facts['unresolved'] or not freshness['up_to_date'] or freshness['units_checked'] != len(names):
        raise ValueError({'unresolved': facts['unresolved'], 'freshness': freshness})
    return facts['units'], freshness


def build(output, minibar, bar_root, pool):
    output, minibar, bar_root = Path(output), Path(minibar), Path(bar_root)
    if output.exists():
        raise ValueError(f'refusing to overwrite existing export: {output}')
    names = selected_units(pool)
    records, freshness = mcp_facts(minibar, bar_root, names)
    validate_pools(pool, records)
    # The upstream exporter enforces source hash/canonical data agreement and
    # rejects naval, carriers and unsupported weapon gadgets. Preserve failures.
    result = subprocess.run([sys.executable, '-B', str(minibar / 'scripts/export_training_catalog.py'),
                             '--bar-root', str(bar_root), '--out', str(output), *names],
                            capture_output=True, text=True, encoding='utf-8')
    if result.returncode:
        raise ValueError(f'source export rejected definitions; see {output / "manifest.json"}: {result.stdout} {result.stderr}')
    manifest = read(output / 'manifest.json')
    if manifest['rejected']:
        raise ValueError(manifest['rejected'])
    catalog = read(output / 'catalog.json')
    validate_catalog(catalog, records)
    write(output / 'unit-db-records.json', {'units': records, 'freshness': freshness})
    metadata = dict(pool)
    metadata['source_provenance'] = {
        'source_revision': manifest['source_revision'], 'unit_database': manifest['unit_database'],
        'freshness': freshness, 'resource_formula': 'metal + energy / 60',
        'catalog_sha256': sha(output / 'catalog.json'),
        'exporter_sha256': sha(minibar / 'scripts/export_training_catalog.py'),
        'make_catalog_sha256': sha(minibar / 'scripts/make_catalog.py'),
        'converter_sha256': sha(minibar / 'scripts/prepare_from_replays.py'),
        'source_units': manifest['units'],
        'limitations': ['Source conversion with bounded tactical approximations, not native BAR equivalence.',
                        'Ground movement only. No air/naval/builders/commanders/shields/carriers/stockpiles in combat pools.',
                        'Radar and factory are explicit static mission assets, outside random combat pools.',
                        'Unit counts and resource parity are encounter generator decisions; pools do not guarantee equal counts or outcomes.',
                        'corcan/corsumo inert bogus mounts retain source-converter range 0; MCP engine-default range is 10. Native import bounds need validation.',
                        'legrail AA mount retains raw default damage 1 and VTOL target filter; MCP effective land damage is 0.'],
        'explicit_exclusions': {'armzeus': 'Source exporter rejects unsupported spark_forkdamage gadget.'},
    }
    write(output / 'faction-pools-v1.json', metadata)
    write(output / 'provenance.json', {'command': sys.argv, 'minibar_root': str(minibar.resolve()),
          'bar_root': str(bar_root.resolve()), 'wrapper_sha256': sha(Path(__file__)),
          'files': {p.name: sha(p) for p in sorted(output.glob('*.json')) if p.name != 'provenance.json'}})
    return metadata


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--minibar-root', type=Path, default=Path('D:/code/BAR/minibar'))
    parser.add_argument('--bar-root', type=Path, default=Path('D:/code/BAR/Beyond-All-Reason'))
    parser.add_argument('--pool', type=Path, default=DEFAULT_POOL)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    metadata = build(args.out, args.minibar_root, args.bar_root, read(args.pool))
    print(json.dumps({'catalog': str(args.out / 'catalog.json'), 'units': len(selected_units(metadata)),
                      'freshness': metadata['source_provenance']['freshness']}))


if __name__ == '__main__':
    main()
