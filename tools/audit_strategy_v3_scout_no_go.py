"""Independently verify a completed v3 NO-GO and retain failure details."""
from collections import Counter
import json
from pathlib import Path

from tools import ach_multiwave_census as census
from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_strategy as panel
from tools import strategy_v3_fit_primitives as v3
from tools import strategy_v3_scout_gate as scout


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    native = root / 'v3-scout-1-native'; gate_path = native / 'gate.json'; gate = census.read(gate_path)
    if gate['status'] != 'no_go': raise ValueError('expected a completed scout NO-GO')
    out = root / 'v3-scout-1-no-go-audit-v4'; out.mkdir(exist_ok=False)
    cases, oracle, observed = matched.audit_v3_scout_evidence(gate, out / 'independent')
    if oracle['passed'] and observed['passed']:
        raise ValueError('forensic audit did not reproduce the NO-GO')
    receipt = census.read(native / 'receipt.json')
    identity = v3.export(v3.initialize(0, 0)); models = {'baseline': None, 'identity': identity,
                                                        **v3.fixed_preferences(identity)}
    counts, acts, rows = Counter(), Counter(), []
    for name in sorted(cases):
        record = receipt['completed'][name]; path = Path(record['result'])
        if census.sha256(path) != record['sha256']: raise ValueError('case result changed')
        result = census.read(path); raw = {}; arms = {}
        for arm in scout.ARMS:
            summary = result['arms'][arm]; path = Path(summary['result'])
            if census.sha256(path) != receipt['artifacts'][str(path)]: raise ValueError('native result changed')
            value = census.read(path); raw[arm] = value
            side = next(row for row in value['sides'] if row['side'] == 0)
            decisions = [row['policy'] for row in side['macro_strategy']['decisions'] if row.get('policy')]
            overrides = sum(bool(row.get('applies_doctrine')) for row in decisions)
            ok = panel.integrity(value, summary, require_policy=arm != 'baseline',
                                 policy=models[arm], require_verified=True)
            counts['games'] += 1; counts['integrity_pass'] += ok
            counts['rejected_actions'] += value['rejected_actions']
            counts['audit_' + summary['audit']['disposition']] += 1; acts[arm] += overrides
            rejected = [{'side': item['side'], 'job': job} for item in value['sides']
                        for job in item['jobs'] if job['state'] == 'rejected']
            arms[arm] = {'integrity': ok, 'score': summary['score'],
                         'objectives': len(summary['successful_objectives']),
                         'audit': summary['audit'], 'rejected_actions': value['rejected_actions'],
                         'rejected_jobs': rejected, 'doctrine_overrides': overrides,
                         'result_sha256': census.sha256(path)}
        parity = (matched.identity_projection(raw['baseline']) == matched.identity_projection(raw['identity'])
                  and result['arms']['identity']['strategy_overrides'] == 0
                  and all(result['arms']['baseline'][key] == result['arms']['identity'][key]
                          for key in matched.PARITY_FIELDS))
        counts['identity_parity'] += parity
        case = cases[name]
        identity_side = next(row for row in raw['identity']['sides'] if row['side'] == 0)
        polls = [row['policy'] for row in identity_side['macro_strategy']['decisions']
                 if row.get('policy') and sum(row['policy']['mask']) > 1]
        enemy = next(row for row in raw['identity']['sides'] if row['side'] == 1)
        rows.append({'case_id': name, 'regime': case['meta']['regime'], 'family': case['meta']['family'],
                     'identity_parity': parity, 'arms': arms,
                     'first_free_poll': min((row['tick'] for row in polls), default=None),
                     'first_turret_poll': next((row['tick'] for row in polls if row['inputs_v3'][32] > 0), None),
                     'enemy_turret_jobs': [job for job in enemy['jobs'] if job['definition'] == 'armllt'],
                     'enemy_initial_egress_deferrals': ([row for row in enemy['economic_decisions']
                                                         if row['tick'] == 0 and 'egress deferred' in row['decision']]
                                                        if 'economic_decisions' in enemy else None)})
    if counts['games'] != 56 or counts['identity_parity'] != 8:
        raise ValueError('independent parity or call count differs')
    protected = census.read(root / 'protected-before.json')['files']
    census.verify_pins({Path(name): digest for name, digest in protected.items()})
    report = {'schema': 'ach-strategy-v3-scout-no-go-audit-v1', 'gate_sha256': census.sha256(gate_path),
              'native_receipt_sha256': census.sha256(native / 'receipt.json'), 'counts': dict(counts),
              'auditor_sha256': census.sha256(Path(__file__)),
              'matched_auditor_sha256': census.sha256(Path(matched.__file__)),
              'doctrine_overrides': dict(acts), 'oracle': gate['oracle'], 'observability': gate['observability'],
              'cases': rows, 'protected_files_match': len(protected) == 93, 'sealed_calls': 0,
              'note': 'Independent audit of all registered arms; no new native games.'}
    census.persist(out / 'receipt.json', report)
    print('Independent NO-GO audit:', dict(counts), flush=True)


if __name__ == '__main__':
    main()
