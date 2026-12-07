"""Publish the verified A3 stop receipt and update the Phase B handoff."""
from collections import Counter
import json
from pathlib import Path

from tools import ach_multiwave_census as census


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    native = root / 'v3-scout-1-native'; audit_path = root / 'v3-scout-1-no-go-audit-v4/receipt.json'
    audit = census.read(audit_path); gate = census.read(native / 'gate.json'); receipt = census.read(native / 'receipt.json')
    if (gate['status'] != 'no_go' or audit['gate_sha256'] != census.sha256(native / 'gate.json')
            or audit['native_receipt_sha256'] != census.sha256(native / 'receipt.json')
            or audit['counts'] != {'games': 56, 'integrity_pass': 46, 'rejected_actions': 1,
                                   'audit_verified': 47, 'identity_parity': 8, 'audit_incomplete': 9}
            or receipt['registered'] != 56 or receipt['sealed_calls'] != 0
            or not audit['protected_files_match'] or audit['sealed_calls'] != 0):
        raise ValueError('scout evidence differs from the independently verified NO-GO')
    counts = audit['counts']; oracle = audit['oracle']; observed = audit['observability']
    if (oracle['best_fixed'] != 'fortify_defense' or set(oracle['winners'].values()) != {'fortify_defense'}
            or oracle['oracle_vs_best_fixed'] != 0 or observed['classifiers']['logistic']['accuracy'] != .5):
        raise ValueError('scout oracle or observation evidence changed')
    fortified = {row['case_id']: row for row in audit['cases'] if row['regime'] == 'fortified_front'}
    first = fortified['scout1-fortified_front-01']; second = fortified['scout1-fortified_front-02']
    if (len(first['enemy_turret_jobs']) != 2
            or [job['completed_tick'] for job in first['enemy_turret_jobs']] != [2453, 3198]
            or first['first_turret_poll'] is not None
            or second['enemy_turret_jobs'] or second['first_turret_poll'] is not None
            or not second['enemy_initial_egress_deferrals']):
        raise ValueError('fortified fixture evidence changed')
    result = census.read(Path(receipt['completed']['scout1-fortified_front-01']['result']))
    combat = {}
    for arm in ('raider_pressure', 'siege_push'):
        summary = result['arms'][arm]; path = Path(summary['result'])
        if census.sha256(path) != receipt['artifacts'][str(path)]: raise ValueError('native result changed')
        raw = census.read(path); casualties = raw['referee']['casualties']
        own = Counter(row['definition'] for row in casualties if row['side'] == 0)
        combat[arm] = {'own_armpw': own['armpw'], 'own_armrock': own['armrock'], 'own_armwar': own['armwar'],
                       'enemy_armllt': sum(row['side'] == 1 and row['definition'] == 'armllt' for row in casualties),
                       'audit': summary['audit']['disposition']}
    if combat != {'raider_pressure': {'own_armpw': 16, 'own_armrock': 0, 'own_armwar': 7,
                                     'enemy_armllt': 0, 'audit': 'incomplete'},
                  'siege_push': {'own_armpw': 4, 'own_armrock': 15, 'own_armwar': 1,
                                 'enemy_armllt': 2, 'audit': 'verified'}}:
        raise ValueError('fortified physical outcome changed')
    protected = census.read(root / 'protected-before.json')['files']
    census.verify_pins({Path(name): digest for name, digest in protected.items()})
    if len(protected) != 93: raise ValueError('protected-file list changed')
    report = f'''# Strategy v3 A3 — NO-GO

The first preregistered scout completed all 56 games. Do not start training, development, or sealed qualification from this result. The second scout iteration remains unspent: the first exposed several independent failures, and no validated change currently supports spending another 56 calls on the already registered cases.

- Identity parity: **8/8** exact; protected hashes: **93/93** unchanged; sealed calls: **0**.
- Hard causal integrity: **{counts['integrity_pass']}/56**. Nine arms had incomplete delivery audits and one other arm had a rejected action. The rejection was a side-0 extractor job at `(1504, 2672)` in `scout1-energy_crunch-01 / fortify_defense`; its saved record does not identify the placement cause.
- Doctrine tradeoff: `fortify_defense` won all four regime means. The regime oracle was **{oracle['oracle_vs_best_fixed']:+.3f}** against the best fixed doctrine (required +4), and **{oracle['oracle_vs_baseline']:+.3f}** against baseline (required +5). Oracle objectives were **{oracle['oracle_objectives']}**, below baseline's **{oracle['baseline_objectives']}**. The result does not establish an adaptive opportunity over the best fixed doctrine.
- Observability: the best leave-geometry-out classifier reached **50%** (required 75%); all eight cases had an early free poll. Both fortified cases lacked an early turret signal, and neither had a turret signal in any free identity poll.
- Fixture diagnosis: in `fortified_front-01`, two enemy turrets completed at ticks 2453 and 3198 but identity never recorded a turret-bearing free poll. In `fortified_front-02`, the enemy's initial extractor was deferred because the planned factory apron was blocked; no enemy turret job was dispatched. The saved data do not establish why the first case lacked a disclosed turret contact.

In the first fortified case, the raider arm lost 16 armpw and 7 armwar and destroyed no enemy armllt; the siege arm lost 4 armpw, 15 armrock and 1 armwar while two enemy armllt were destroyed. These are whole-game counts, not direct kill attribution or controlled exchange ratios; the raider delivery audit was incomplete.

Evidence: `v3-scout-1-native/gate.json`, `v3-scout-1-native/receipt.json`, and `v3-scout-1-no-go-audit-v4/receipt.json`. All 56 arms were independently re-audited; no additional games were run for the audit. The earlier schema 2 placement control did not reproduce the old failure: its job at that site was canceled before placement.

The numerical six-arm v3 fitter is implemented and tested. The v3 capture/CLI path remains disabled pending a passing scout and exhaustive preregistration of the three new panels; no v3 training was performed. Recorded historical manifest inputs were checked for overlap; native seed derivations never retained in prior records remain unknown.
'''
    target = root / 'A3-NO-GO.md'
    proposal = root / 'PHASE-B-PROPOSAL.md'; text = proposal.read_text(encoding='utf-8')
    old = 'Status: Part A is in progress; the first preregistered v3 scout is underway and its gate has not yet been evaluated.'
    new = 'Status: Part A stopped at the first v3 scout gate with a verified NO-GO; no v3 policy was qualified or promoted.'
    if text.count(old) != 1: raise ValueError('unexpected Phase B status')
    insert = '''The first v3 scout completed 56/56 games with 8/8 identity parity, but only 46/56 arms met the full integrity check: nine delivery audits were incomplete and one other arm rejected a build. `fortify_defense` won all four regime means, so the oracle advantage over the best fixed doctrine was 0.000; oracle objectives were 49 versus 54 for baseline. The best typed classifier reached 50%, and neither fortified case produced a turret-bearing identity free poll. In one case the enemy's first build was deferred by a blocked factory apron, leaving no turret jobs. These findings favor calibration and fixture validation before a larger learning campaign. Evidence: `A3-NO-GO.md` and `v3-scout-1-no-go-audit-v4/receipt.json` in this run directory.\n\n'''
    marker = '## B1 — Dynamic post-opening loop'
    if text.count(marker) != 1: raise ValueError('unexpected Phase B structure')
    text = text.replace(old, new).replace(marker, insert + marker)
    text += '''\nIn the first fortified v3 case, the raider arm lost 16 armpw and 7 armwar and destroyed no enemy armllt; the siege arm lost 4 armpw, 15 armrock and 1 armwar while two enemy armllt were destroyed. These are whole-game counts, not direct kill attribution or controlled exchange ratios, and the raider delivery audit was incomplete. They justify measuring component matchups; they do not replace that calibration.\n'''
    temp = proposal.with_name(proposal.name + '.tmp')
    if target.exists() or temp.exists() or (root / 'final-no-go-summary-v1.json').exists():
        raise ValueError('NO-GO handoff output already exists')
    with target.open('x', encoding='utf-8', newline='\n') as stream: stream.write(report)
    with temp.open('x', encoding='utf-8', newline='\n') as stream: stream.write(text)
    temp.replace(proposal)
    census.persist(root / 'final-no-go-summary-v1.json', {'gate_sha256': census.sha256(native / 'gate.json'),
        'audit_sha256': census.sha256(audit_path), 'report_sha256': census.sha256(target),
        'phase_b_sha256': census.sha256(proposal), 'scout_games': 56, 'scout_iterations': 1,
        'training_games': 0, 'development_games': 0, 'sealed_calls': 0, 'protected_files_match': True})
    print('Published the A3 NO-GO and updated the Phase B handoff.', flush=True)


if __name__ == '__main__':
    main()
