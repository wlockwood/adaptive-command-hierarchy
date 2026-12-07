"""Render the complete, previously audited Strategy v3 scout matrix."""
from collections import Counter
import json
from pathlib import Path

from tools import ach_multiwave_census as census
from tools import strategy_v3_scout_gate as scout


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    native = root / 'v3-scout-1-native'; receipt = census.read(native / 'receipt.json')
    audit_path = root / 'v3-scout-1-no-go-audit-v4/receipt.json'; audit = census.read(audit_path)
    if (audit['native_receipt_sha256'] != census.sha256(native / 'receipt.json')
            or receipt['registered'] != 56 or len(receipt['completed']) != 8
            or receipt['failed'] or receipt['sealed_calls'] != 0):
        raise ValueError('scout matrix is not the independently audited 56-game run')
    lines = ['# Strategy v3 scout 1 — full results', '',
             'The first scout is a NO-GO. All 56 registered games completed; no cases or arms were removed. '
             'Scores and counts describe these games and do not establish direct kill attribution.', '',
             '| Case | Arm | Score | Objectives | Casualty metal | Factory survived | '
             'Completed armpw / armrock / armwar | Completed armmex / power / armllt | Delivery audit |',
             '| --- | --- | ---: | ---: | ---: | :---: | --- | --- | --- |']
    totals = {arm: Counter() for arm in scout.ARMS}; observations = []
    for case_id in sorted(receipt['completed']):
        ref = receipt['completed'][case_id]; path = Path(ref['result'])
        if census.sha256(path) != ref['sha256']: raise ValueError('case receipt changed')
        case = census.read(path)
        for arm in scout.ARMS:
            summary = case['arms'][arm]; path = Path(summary['result'])
            if census.sha256(path) != receipt['artifacts'][str(path)]: raise ValueError('native result changed')
            raw = census.read(path); side = next(row for row in raw['sides'] if row['side'] == 0)
            complete = Counter(job['definition'] for job in side['jobs'] if job.get('completed_tick') is not None)
            totals[arm].update(complete)
            power = complete['armsolar'] + complete['armwin']
            factory = any(unit['role'] == 'factory' and unit['active'] and unit['health'] > 0 for unit in side['units'])
            lines.append(f"| {case_id} | {arm} | {summary['score']:.2f} | {len(summary['successful_objectives'])} | "
                         f"{summary['casualty_metal']:.1f} | {'yes' if factory else 'no'} | "
                         f"{complete['armpw']} / {complete['armrock']} / {complete['armwar']} | "
                         f"{complete['armmex']} / {power} / {complete['armllt']} | {summary['audit']['disposition']} |")
            if arm == 'identity':
                polls = [row['policy'] for row in side['macro_strategy']['decisions']
                         if row.get('policy') and sum(row['policy']['mask']) > 1 and row['policy']['tick'] < 5500]
                if not polls: raise ValueError('missing early identity free poll')
                observations.append((case_id, len(polls), min(p['tick'] for p in polls),
                                     max(p['inputs_v3'][32] for p in polls), max(p['inputs_v3'][33] for p in polls),
                                     max(p['inputs_v3'][34] for p in polls), min(p['inputs_v3'][3] for p in polls)))
    lines += ['', 'Completed jobs include units or buildings that were later destroyed. Power combines armsolar and armwin.',
              '', '## Production and construction totals', '',
              '| Arm | armpw | armrock | armwar | armmex | armsolar | armwin | armllt |',
              '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |']
    for arm in scout.ARMS:
        c = totals[arm]
        lines.append('| ' + arm + ' | ' + ' | '.join(str(c[n]) for n in
                     ('armpw', 'armrock', 'armwar', 'armmex', 'armsolar', 'armwin', 'armllt')) + ' |')
    lines += ['', '## Early identity observations', '',
              'Free polls before tick 5500 are summarized below; the energy-crunch gate separately required a free poll before tick 4500. '
              'Counts are scaled actor-visible features, not hidden enemy state.', '',
              '| Case | Free polls | First tick | Max turret | Max mobile combat | Commander seen | Min net energy flow |',
              '| --- | ---: | ---: | ---: | ---: | ---: | ---: |']
    for name, count, tick, turret, mobile, commander, energy in observations:
        lines.append(f'| {name} | {count} | {tick} | {turret:.3f} | {mobile:.3f} | {commander:.0f} | {energy:.3f} |')
    oracle, observed = audit['oracle'], audit['observability']
    lines += ['', f"Best geometry-held-out accuracy: centroid {observed['classifiers']['centroid']['accuracy']:.1%}; "
              f"logistic {observed['classifiers']['logistic']['accuracy']:.1%}. "
              f"Missing early free polls: {observed['missing_early_free_polls']}; "
              f"missing typed evidence: {observed['missing_typed_evidence']}.", '',
              f"Regime winners: {json.dumps(oracle['winners'], sort_keys=True)}. "
              f"Oracle versus best fixed: {oracle['oracle_vs_best_fixed']:+.3f}; "
              f"versus baseline: {oracle['oracle_vs_baseline']:+.3f}. "
              f"Oracle objectives {oracle['oracle_objectives']} versus baseline {oracle['baseline_objectives']}.", '',
              f"Independent audit SHA-256: `{census.sha256(audit_path)}`. Zero sealed calls.", '']
    with (root / 'SCOUT-1-REPORT.md').open('x', encoding='utf-8', newline='\n') as stream:
        stream.write('\n'.join(lines))
    print('Rendered 56 audited arms and eight observation summaries.')


if __name__ == '__main__':
    main()
