import unittest

from tools import strategy_v3_panel_gate as gate
from tools.strategy_v3_scout_gate import DOCTRINES, REGIMES


def arm(score, posture=None):
    return {'score': score, 'objectives': 2, 'factory_survived': True,
            'casualty_metal': 100., 'integrity': True, 'overrides': int(posture is not None),
            'posture': posture, 'posture_counts': {posture: 1} if posture else {}}


def rows():
    result = []
    for i, regime in enumerate(REGIMES):
        for n in range(4):
            arms = {'baseline': arm(10), 'identity': arm(10), 'learned': arm(14, DOCTRINES[i])}
            arms.update({name: arm(12 if name == DOCTRINES[0] else 11) for name in DOCTRINES})
            result.append({'case_id': f'{regime}-{n}', 'regime': regime,
                           'geometry': f'{regime}-{n}', 'seed': i * 4 + n,
                           'identity_parity': True, 'arms': arms})
    return result


class PanelGateTests(unittest.TestCase):
    def test_dev_compares_the_same_actor_to_the_best_fixed_doctrine(self):
        report = gate.development(rows())
        self.assertTrue(report['passed'])
        self.assertEqual(report['best_fixed'], DOCTRINES[0])
        changed = rows()
        for row in changed:
            row['arms'][DOCTRINES[0]]['score'] = 13.5
        self.assertFalse(gate.development(changed)['passed'])

    def test_bad_parity_or_fixed_integrity_blocks_dev(self):
        cases = rows(); cases[0]['identity_parity'] = False
        self.assertFalse(gate.development(cases)['passed'])
        cases = rows(); cases[0]['arms'][DOCTRINES[1]]['integrity'] = False
        self.assertFalse(gate.development(cases)['passed'])

    def test_qualification_uses_frozen_development_fixed_arm(self):
        cases = rows()
        for row in cases:
            row['arms'] = {name: row['arms'][name] for name in ('baseline', 'identity', 'learned', DOCTRINES[0])}
        self.assertTrue(gate.qualification(cases, DOCTRINES[0])['passed'])
        for row in cases[:7]:
            row['arms']['learned']['score'] = 10
        self.assertFalse(gate.qualification(cases, DOCTRINES[0])['passed'])


if __name__ == '__main__':
    unittest.main()
