"""Actor-visible v3 scout observability calculation; does not authorize capture."""
import math

from tools.analyze_strategy_v2_observations import active_prefix_summary, classify_by_geometry
from tools.strategy_v3_scout_gate import REGIMES


def evaluate(cases):
    """Assess all eight cases, using only recorded identity-actor policy polls."""
    if (len(cases) != 8 or len({case['case_id'] for case in cases}) != 8
            or len({case['geometry'] for case in cases}) != 8
            or any(sum(case['regime'] == regime for case in cases) != 2 for regime in REGIMES)):
        raise ValueError('eight balanced, distinct-geometry cases required')
    rows, missing_early, missing_typed = [], [], []
    for case in cases:
        polls = case['polls']
        for poll in polls:
            if (len(poll['mask']) != 5 or any(type(x) is not bool for x in poll['mask'])
                    or len(poll['inputs_v3']) != 37
                    or any(type(x) not in (int, float) or not math.isfinite(x) for x in poll['inputs_v3'])):
                raise ValueError('invalid v3 actor poll')
        free = [poll for poll in polls if sum(poll['mask']) > 1]
        deadline = 4500 if case['regime'] == 'energy_crunch' else 5500
        early = [poll for poll in free if 2000 <= poll['tick'] < deadline]
        if not early:
            missing_early.append(case['case_id'])
        typed_index = {'fortified_front': 32, 'early_rush': 33}.get(case['regime'])
        if typed_index is not None and not any(poll['inputs_v3'][typed_index] > 0 for poll in early):
            missing_typed.append(case['case_id'])
        if free:
            summary = active_prefix_summary([dict(poll, inputs=poll['inputs_v3']) for poll in free], 37)
            rows.append({'regime': case['regime'], 'geometry': case['geometry'], 'inputs': summary})
    result = {'missing_early_free_polls': sorted(missing_early),
              'missing_typed_evidence': sorted(missing_typed), 'classifiers': None, 'passed': False}
    if len(rows) != 8:
        return result
    result['classifiers'] = classify_by_geometry(rows)
    result['passed'] = (not missing_early and not missing_typed
                        and max(v['accuracy'] for v in result['classifiers'].values()) >= .75)
    return result
