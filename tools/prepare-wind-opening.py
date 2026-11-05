#!/usr/bin/env python3
"""Source-backed wind opening inputs; never changes the original exporter or frozen inputs."""
from __future__ import annotations
import argparse
import importlib.util
import math
import os
from pathlib import Path
import re
import sys
import tempfile

SPEC = importlib.util.spec_from_file_location('opening_base_export', Path(__file__).with_name('prepare-opening.py'))
po = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = po
SPEC.loader.exec_module(po)
DEFAULT_OUT = po.ROOT / 'examples/bar-opening/wind-inputs'
WIND_FILE = 'common/wind_functions.lua'
RESTRICTIONS_FILE = 'common/configs/unit_restrictions_config.lua'
BLOCKING_FILE = 'luarules/gadgets/api_build_blocking.lua'
FILES = {'catalog.json':'catalog', 'provenance.json':'provenance', 'flat-map.json':'flat_map', 'wind-contract.json':'wind_contract', 'consistency-db.json':'consistency_db'}


def compact(text):
    return re.sub(r'\s+', '', re.sub(r'--[^\n]*', '', text))


def require(text, snippet, label):
    if compact(snippet) not in compact(text):
        raise ValueError('source semantics changed: ' + label)


def audit_wind_functions(text):
    for name in ('getAverageWind', 'isWindDisabled'):
        if len(re.findall(r'function\s+windFunctions\.' + name + r'\s*\(', re.sub(r'--[^\n]*', '', text))) != 1:
            raise ValueError('ambiguous wind function: ' + name)
    require(text, '''function windFunctions.getAverageWind()
        local minWind = Game.windMin
        local maxWind = Game.windMax
        local averageWind
        if averageWindLookup[minWind] and averageWindLookup[minWind][maxWind] then
            averageWind = tonumber(averageWindLookup[minWind][maxWind])
        else
            averageWind = math.max(minWind, maxWind * 0.75)
        end
        return averageWind
    end''', 'getAverageWind lookup/fallback')
    require(text, '''function windFunctions.isWindDisabled()
        return ((Game.windMin + Game.windMax) / 2) < 5
    end''', 'wind UI restriction')
    require(text, 'windFunctions.averageWindLookup = averageWindLookup', 'exported lookup')


def read_contract(bar_root, scripts=None):
    bar = Path(bar_root).resolve()
    text = (bar / WIND_FILE).read_text(encoding='utf-8')
    audit_wind_functions(text)
    restrictions = (bar / RESTRICTIONS_FILE).read_text(encoding='utf-8')
    require(restrictions, 'local function isWindDisabled() return ((Game.windMin + Game.windMax) / 2) < 5 end', 'unit restriction threshold')
    require(restrictions, 'if unitDef.windGenerator > 0 then isWind[unitDefID] = true end', 'wind unit classification')
    require(restrictions, 'unitRestrictions.isWindDisabled = isWindDisabled', 'restriction export')
    blocking = (bar / BLOCKING_FILE).read_text(encoding='utf-8')
    require(blocking, '''windDisabled = unitRestrictions.isWindDisabled()''', 'blocking restriction binding')
    require(blocking, '''if windDisabled then for unitDefID in pairs(unitRestrictions.isWind) do GG.BuildBlocking.AddBlockedUnit(unitDefID, teamID, "terrain_wind") end end''', 'wind build blocking')
    match = re.search(r'local\s+averageWindLookup\s*=\s*(\{.*?\n\})', text, re.S)
    if not match:
        raise ValueError('missing complete averageWindLookup literal')
    lua = po.load_helpers(scripts)['bar_lua']
    parser = lua._Parser(lua._tokens(match.group(1)))
    table = parser.value()
    if parser.i != len(parser.t):
        raise ValueError('unexpected lookup expression')
    rows = []
    expected_keys = {(lo, hi) for lo in range(25) for hi in range(lo + 1, 31)}
    for lo, values in table.items():
        for hi, value in values.items():
            if (lo, hi) not in expected_keys:
                raise ValueError('unexpected lookup bounds')
            expected = float(value)
            if not math.isfinite(expected) or not 0 <= expected <= 25:
                raise ValueError('invalid capped lookup output')
            rows.append({'min':int(lo), 'max':int(hi), 'expected':expected})
    if {(r['min'], r['max']) for r in rows} != expected_keys:
        raise ValueError('incomplete wind lookup')
    return {'schema_version':1, 'disable_mean_below':5, 'source_wind_cap':25,
            'average_lookup':sorted(rows, key=lambda r:(r['min'],r['max'])),
            'fallback':'max(min,0.75max) then cap',
            'model':'Deterministic expected output per active turbine; no wind time series or fluctuation parity. Build eligibility is separate from output.',
            'source_files':[po.file_record(bar / path, bar) for path in (WIND_FILE, RESTRICTIONS_FILE, BLOCKING_FILE)]}


def bounds(minimum, maximum):
    if any(isinstance(v, bool) or not isinstance(v, (int,float)) or not math.isfinite(v) for v in (minimum, maximum)) or minimum < 0 or maximum < minimum:
        raise ValueError('wind bounds must be finite, nonnegative and ordered')


def wind_allowed(contract, minimum, maximum):
    bounds(minimum, maximum)
    return (minimum + maximum) / 2 >= contract['disable_mean_below']


def expected_wind(contract, minimum, maximum):
    bounds(minimum, maximum)
    for row in contract['average_lookup']:
        if row['min'] == minimum and row['max'] == maximum:
            return min(contract['source_wind_cap'], row['expected'])
    return min(contract['source_wind_cap'], max(minimum, .75 * maximum))


def validate_result(result):
    po.validate_catalog(result['catalog'])
    unit = result['catalog']['unit_catalog']['armwin']
    if (unit['metal_cost'], unit['energy_cost'], unit['build_time'], unit['wind_generator']) != (40,175,1600,1):
        raise ValueError('armwin source/native contract changed')
    if result['provenance']['catalog_sha256'] != po.digest(po.dump(result['catalog'])):
        raise ValueError('catalog/provenance mismatch')
    if result['provenance']['units']['armwin']['catalog_entry_sha256'] != po.content_hash(unit):
        raise ValueError('armwin entry/provenance mismatch')
    if result['provenance']['wind_contract_sha256'] != po.digest(po.dump(result['wind_contract'])):
        raise ValueError('wind contract/provenance mismatch')
    if result['provenance']['unit_database_consistency_input']['sha256'] != po.digest(po.dump(result['consistency_db'])):
        raise ValueError('source DB/provenance mismatch')
    if 'armwin' not in result['catalog']['unit_catalog']['armcom']['build_options']:
        raise ValueError('wind turbine must remain commander-reachable')


def build(bar_root=None, scripts=None, allow_dirty=False):
    bar = Path(bar_root or po.DEFAULT_BAR_ROOT).resolve()
    contract = read_contract(bar, scripts)
    names = (*po.DEFAULT_UNITS, 'armwin')
    database = po.load_helpers(scripts)['unit_db']
    fresh = database.build_db(str(bar), only=set(names))
    if fresh['errors'] or set(fresh['units']) != set(names):
        raise ValueError('fresh source consistency database incomplete: '+str(fresh['errors']))
    # Keep canonical_record's fresh-source equality checks intact. A module-global
    # DB_PATH replacement alone cannot replace load_db's bound default argument.
    old_path, old_load = database.DB_PATH, database.load_db
    with tempfile.TemporaryDirectory(prefix='ach-wind-source-db-') as temp:
        path = Path(temp) / 'consistency-db.json'
        database.write_db(fresh, str(path))
        database.DB_PATH = str(path)
        database.load_db = lambda selected=None: old_load(str(path) if selected is None else selected)
        try:
            result = po.build(bar, scripts, names, require_all=False, allow_dirty=allow_dirty)
        finally:
            database.DB_PATH, database.load_db = old_path, old_load
    result['consistency_db'] = fresh
    unit = result['catalog']['unit_catalog']['armwin']
    if (unit['metal_cost'],unit['energy_cost'],unit['build_time'],unit['wind_generator']) != (40,175,1600,25):
        raise ValueError('unreviewed source armwin economics or wind cap')
    unit['wind_generator'] = 1
    prov = result['provenance']
    prov['task'] = 'ACH-1123'
    prov['unit_database_consistency_input'] = {
        'path':'examples/bar-opening/wind-inputs/consistency-db.json',
        'sha256':po.digest(po.dump(fresh)),
        'note':'Fresh selected-unit source DB, exported locally; sibling DB unchanged. Canonical source equality checks retained.'}
    result['catalog']['game_version'] += '; ACH-1123 wind coefficient normalization'
    normalization = {'unit':'armwin', 'field':'wind_generator', 'source_cap':25, 'native_coefficient':1,
        'source_file':prov['units']['armwin']['source_file'], 'source_sha256':prov['units']['armwin']['source_sha256'],
        'note':'Recoil caps current wind per turbine; native multiplies configured wind_output. Supply capped source lookup expected output as wind_output with coefficient 1. Deterministic approximation; no wind fluctuations, explosion windboom, or rotor-animation parity.'}
    prov['wind_normalization'] = normalization
    prov['approximations'].append(normalization)
    prov['units']['armwin']['catalog_entry_sha256'] = po.content_hash(unit)
    prov['catalog_sha256'] = po.digest(po.dump(result['catalog']))
    prov['exporters']['tools/prepare-wind-opening.py'] = {'sha256':po.sha256_file(Path(__file__))}
    prov['wind_contract_sha256'] = po.digest(po.dump(contract))
    prov['input_files'] += contract['source_files']
    engine = po.ROOT.parent / 'RecoilEngine/rts/Sim/Units/Unit.cpp'
    if engine.is_file():
        require(engine.read_text(encoding='utf-8'), 'AddResources(SResourcePack(envResHandler.GetCurrentWindStrength()).cap_at(unitDef->windGenerator) * 0.5f);', 'Recoil generation cap')
        prov['wind_engine_evidence'] = {'path':'RecoilEngine/rts/Sim/Units/Unit.cpp', 'sha256':po.sha256_file(engine), 'expression':'SResourcePack(currentWind).cap_at(unitDef->windGenerator) * 0.5f', 'status':'local source inspection; no engine execution'}
    else:
        prov['wind_engine_evidence'] = {'status':'local Recoil source unavailable; cap source validation not performed'}
    result['wind_contract'] = contract
    validate_result(result)
    return result


def check_destination(out_dir, bar_root):
    out, bar = Path(out_dir).resolve(), Path(bar_root).resolve()
    if out == bar or bar in out.parents:
        raise ValueError('refusing writes inside BAR source tree')
    if out == po.ROOT or po.ROOT in out.parents:
        if out != DEFAULT_OUT.resolve():
            raise ValueError('repository writes restricted to new wind-inputs')
    if out.exists() and (not out.is_dir() or any(p.name not in FILES or not p.is_file() for p in out.iterdir())):
        raise ValueError('output contains unrelated files')
    return out


def write_outputs(result, out_dir, bar_root):
    validate_result(result)
    out = check_destination(out_dir, bar_root)
    out.mkdir(parents=True, exist_ok=True)
    for name, key in FILES.items():
        descriptor, temp = tempfile.mkstemp(dir=out, prefix=name, suffix='.tmp')
        with os.fdopen(descriptor,'w',encoding='utf-8',newline='\n') as stream:
            stream.write(po.dump(result[key]))
        os.replace(temp, out/name)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bar-root', default=po.DEFAULT_BAR_ROOT)
    parser.add_argument('--scripts', default=po.DEFAULT_SCRIPTS)
    parser.add_argument('--out', type=Path, default=DEFAULT_OUT)
    parser.add_argument('--allow-dirty', action='store_true')
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args(argv)
    try:
        check_destination(args.out,args.bar_root)
        result = build(args.bar_root,args.scripts,args.allow_dirty)
        if args.check:
            stale = [n for n,k in FILES.items() if not (args.out/n).is_file() or (args.out/n).read_bytes() != po.dump(result[k]).encode()]
            print('up to date' if not stale else 'stale: '+', '.join(stale))
            return int(bool(stale))
        write_outputs(result,args.out,args.bar_root)
        print('wrote '+str(len(result['catalog']['unit_catalog']))+' source-derived units and 450 wind lookup entries to '+str(args.out))
        return 0
    except (ValueError,OSError) as error:
        print('error: '+str(error),file=sys.stderr)
        return 2

if __name__ == '__main__':
    raise SystemExit(main())


