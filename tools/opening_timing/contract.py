"""Experiment spec -> finite campaign contract -> validation. Launches nothing.

Every experiment input is an explicit field: there are no defaults for seeds,
epochs, advantages, reward profile, budgets, caps or cutoffs. `prepare` pins the
files the spec names; `validate_contract` re-derives everything it can (schedule,
budgets, forecast, joins) so a hand-edited contract cannot drift from its schedule.
"""
import json
import shutil
import time
from pathlib import Path

from . import credit
from .clock import check_window
from .util import (need, pin, verify, read_json, exact_keys, uint, sha256_file, finite)

SPEC_FORMAT = 'opening-timing-campaign-spec'
CONTRACT_FORMAT = 'opening-timing-campaign-contract'
REVIEW_DECISION = 'ACCEPTED_ACH1272_CAMPAIGN_CONTRACT'
MODES = ('native', 'fake')
MAX_WORKERS, MAX_CALLS, MAX_ROUNDS, MAX_PAIRS = 8, 512, 64, 64
PPO_KEYS = ('schema', 'reward_contract', 'advantage_scale', 'advantage_clip', 'clip', 'entropy_coefficient',
            'actor_learning_rate', 'critic_learning_rate', 'max_grad_norm', 'epochs', 'minibatch_size',
            'log_prob_tolerance', 'max_episodes_per_update', 'max_steps_per_episode')
REWARD_KEYS = ('id', 'temporal_scoring', 'energy_per_metal', 'casualty_value_normalizer', 'abandoned_value_normalizer',
               'unassigned_seconds_normalizer', 'casualty_weight', 'abandoned_weight', 'unassigned_weight', 'horizon_work')
CHECKPOINT_KEYS = ('schema', 'config', 'actor', 'critic', 'actor_optimizer', 'critic_optimizer', 'budget', 'rng', 'updates')
LIMIT_KEYS = ('workers', 'max_native_calls', 'max_updates', 'max_learning_episodes', 'native_seconds',
              'preview_seconds', 'tool_seconds', 'child_bytes', 'case_bytes', 'window_bytes', 'min_free_bytes',
              'preview_output_bytes', 'converter_output_bytes', 'audit_summary_bytes', 'learner_output_bytes',
              'shared_bytes', 'closure_bytes', 'ledger_bytes', 'compact_case_bytes', 'max_raw_hold_cases')
TOP_SPEC = ('format', 'schema_version', 'study', 'mode', 'horizon_ticks', 'decision_interval_ticks', 'focal_side',
            'tools', 'audit', 'model', 'templates', 'rounds', 'final', 'non_sampled_action_seed', 'source_identities',
            'credit_requirements', 'limits', 'deadlines', 'retention', 'reference_cache', 'candidate_rule')
PHASES = ('train_teacher', 'train_sampled', 'final_teacher', 'final_greedy')
# opening_evidence.rs convert_opening_evidence requires these keys in the binding; the first
# three below are computed per call by the runner (FNV-1a-64 of the exact files), the rest are Root-supplied.
RUNNER_IDENTITIES = ('catalog_identity', 'executable_identity', 'map_identity')
SUPPLIED_IDENTITIES = ('native_map_identity', 'native_patch_identity', 'native_world_identity',
                       'native_strategy_identity', 'native_placement_identity')


def case_id(slot):
    return 'call-%04d' % slot


# ---------------------------------------------------------------- schedule

def build_schedule(c):
    """Canonical, deterministic slot order. Sample ordering everywhere follows this list."""
    slots = []

    def add(**fields):
        slots.append(dict(slot=len(slots) + 1, id=case_id(len(slots) + 1), **fields))

    updates = len(c['rounds'])
    for r, rnd in enumerate(c['rounds']):
        for i, pair in enumerate(rnd['pairs']):
            add(phase='train_teacher', role='train', round=r, pair=i, template=pair['template'],
                simulator_seed=pair['simulator_seed'], behavior='teacher', action_seed=c['non_sampled_action_seed'],
                actor_role='teacher', actor_update_index=0)
        for i, pair in enumerate(rnd['pairs']):
            add(phase='train_sampled', role='train', round=r, pair=i, template=pair['template'],
                simulator_seed=pair['simulator_seed'], behavior='sampled', action_seed=pair['action_seed'],
                actor_role='current', actor_update_index=r)
    for i, item in enumerate(c['final']):
        add(phase='final_teacher', role='final', round=updates, pair=i, template=item['template'],
            simulator_seed=item['simulator_seed'], behavior='teacher', action_seed=c['non_sampled_action_seed'],
            actor_role='teacher', actor_update_index=0)
    for i, item in enumerate(c['final']):
        add(phase='final_greedy', role='final', round=updates, pair=i, template=item['template'],
            simulator_seed=item['simulator_seed'], behavior='greedy', action_seed=c['non_sampled_action_seed'],
            actor_role='candidate', actor_update_index=updates)
    return slots


def derived_counts(c):
    sampled = sum(len(r['pairs']) for r in c['rounds'])
    return dict(updates=len(c['rounds']), learning_episodes=sampled, native_calls=2 * sampled + 2 * len(c['final']))


def forecast(c):
    """Worst case from declared caps only. Unknowns are never assumed small."""
    L, slots = c['limits'], c['schedule']
    keep = set(c['retention']['diagnostic_slots'])
    by_id = {s['id']: s['slot'] for s in slots}
    keep |= {by_id[i] for i in c['retention']['pinned_case_ids']}
    if not c['retention']['compact']:
        keep = {s['slot'] for s in slots}
    compact_cases = len(slots) - len(keep)
    learner_ops = 2 * len(c['rounds']) + 1
    # whole-state rows: ~8 rows per slot + a dozen per round; each row carries the O(slots) state
    journal = (8 * len(slots) + 12 * len(c['rounds']) + 32) * (2048 + 120 * len(slots))
    peak = (L['workers'] * L['case_bytes'] + (len(keep) + L['max_raw_hold_cases']) * L['case_bytes']
            + compact_cases * L['compact_case_bytes'] + L['shared_bytes'] + L['closure_bytes']
            + learner_ops * L['learner_output_bytes'] + L['ledger_bytes'])
    return dict(basis='declared caps only (no measured calibration assumed)', cases=len(slots),
                raw_retained_cases=len(keep), compact_cases=compact_cases, raw_hold_allowance=L['max_raw_hold_cases'],
                learner_operations=learner_ops, peak_bytes_upper_bound=peak, window_bytes=L['window_bytes'],
                journal_bytes_upper_bound=journal, fits=peak <= L['window_bytes'] and journal + 16384 <= L['ledger_bytes'])


# -------------------------------------------------------------- validation

def _tool(value, where):
    exact_keys(value, ('path', 'launcher'), where)
    need(isinstance(value['launcher'], list) and all(isinstance(a, str) for a in value['launcher']), where + ' launcher')
    return value


def _resolve_tool(value, where):
    _tool(value, where)
    result = dict(pin(value['path']), launcher=list(value['launcher']))
    if value['launcher']:
        result['launcher_pin'] = pin(value['launcher'][0])
    return result


def _check_spec(spec):
    exact_keys(spec, TOP_SPEC, 'spec')
    need(spec['format'] == SPEC_FORMAT and spec['schema_version'] == 1, 'spec format')
    need(isinstance(spec['study'], str) and spec['study'].strip(), 'study name')
    need(spec['mode'] in MODES, 'mode must be native or fake')
    need(spec['candidate_rule'] == 'final_checkpoint', 'only the pre-declared final_checkpoint rule is supported')
    exact_keys(spec['tools'], ('native', 'evidence', 'learner'), 'tools')
    for name, tool in spec['tools'].items():
        _tool(tool, 'tools.' + name)
    exact_keys(spec['audit'], ('path', 'launcher', 'proposal_base', 'required_gates'), 'audit')
    need(isinstance(spec['audit']['proposal_base'], dict) and isinstance(spec['audit']['required_gates'], list)
         and all(isinstance(g, str) for g in spec['audit']['required_gates']), 'audit fields')
    exact_keys(spec['model'], ('actor', 'teacher_actor', 'checkpoint', 'ppo', 'reward', 'reward_identity'), 'model')
    need(isinstance(spec['model']['reward_identity'], str) and spec['model']['reward_identity'].startswith('ach-opening-reward:'),
         'reward identity must be the CLI-computed ach-opening-reward:<sha256>')
    exact_keys(spec['reference_cache'], ('enabled', 'proof'), 'reference_cache')
    exact_keys(spec['limits'], LIMIT_KEYS, 'limits')
    exact_keys(spec['deadlines'], ('train_cutoff', 'final_cutoff'), 'deadlines')
    exact_keys(spec['credit_requirements'], ('min_actor_samples', 'min_pair_keys', 'min_physical_seeds', 'max_approx_kl'),
               'credit_requirements')
    exact_keys(spec['retention'], ('compact', 'compact_phases', 'hold_keys', 'diagnostic_slots', 'pinned_case_ids'), 'retention')
    need(isinstance(spec['rounds'], list) and isinstance(spec['final'], list) and isinstance(spec['templates'], dict)
         and isinstance(spec['source_identities'], dict), 'rounds/final/templates/source_identities types')


def _check_cache(cache):
    need(cache['enabled'] is False and cache['proof'] is None,
         'Teacher reward cache is a disabled extension point: it needs a source proof of independence from actor '
         'parameters, invariance tests and a separately authorized Native comparison. Default: recollect references.')


def _seeds(c):
    sim_train, sim_final, action, pairs = [], [], [], set()
    for r, rnd in enumerate(c['rounds']):
        exact_keys(rnd, ('pairs',), 'round %d' % r)
        need(isinstance(rnd['pairs'], list) and 1 <= len(rnd['pairs']) <= MAX_PAIRS, 'round pair count')
        for pair in rnd['pairs']:
            exact_keys(pair, ('template', 'simulator_seed', 'action_seed'), 'train pair')
            need(pair['template'] in c['templates'], 'unknown template ' + str(pair['template']))
            uint(pair['simulator_seed'], 'simulator_seed')
            uint(pair['action_seed'], 'action_seed')
            key = (pair['template'], pair['simulator_seed'])
            need(key not in pairs, 'physical pair repeated (references would conflict)')
            pairs.add(key)
            sim_train.append(pair['simulator_seed'])
            action.append(pair['action_seed'])
    for item in c['final']:
        exact_keys(item, ('template', 'simulator_seed'), 'final case')
        need(item['template'] in c['templates'], 'unknown final template')
        uint(item['simulator_seed'], 'final simulator_seed')
        sim_final.append(item['simulator_seed'])
    uint(c['non_sampled_action_seed'], 'non_sampled_action_seed')
    need(len(set(action)) == len(action), 'sampled action seeds must be unique')
    need(len(set(sim_final)) == len(sim_final), 'final physical seeds must be unique')
    need(set(sim_train).isdisjoint(sim_final), 'train and final physical seeds overlap')
    need(set(action).isdisjoint(sim_train + sim_final + [c['non_sampled_action_seed']]),
         'action and physical RNG streams must be separate')
    need(c['non_sampled_action_seed'] not in sim_train + sim_final, 'Teacher/Greedy action seed collides with a physical seed')
    need(c['final'], 'at least one final case required')


def _check_limits(c):
    L = c['limits']
    exact_keys(L, LIMIT_KEYS, 'limits')
    for key in LIMIT_KEYS:
        uint(L[key], 'limits.' + key, 0, 2 ** 53 - 1)
    for key in LIMIT_KEYS:
        if key not in ('max_raw_hold_cases',):
            need(L[key] >= 1, 'limits.%s must be positive' % key)
    need(L['workers'] <= MAX_WORKERS, 'workers above hard maximum')
    counts = derived_counts(c)
    need(L['max_native_calls'] == counts['native_calls'] <= MAX_CALLS, 'max_native_calls must equal the exact schedule size')
    need(L['max_updates'] == counts['updates'] <= MAX_ROUNDS, 'max_updates must equal the number of rounds')
    need(L['max_learning_episodes'] == counts['learning_episodes'], 'max_learning_episodes must equal sampled episodes')
    need(L['child_bytes'] <= L['case_bytes'] <= L['window_bytes'], 'byte cap ordering')
    need(L['compact_case_bytes'] <= L['case_bytes'], 'compact bound above raw bound')
    need(L['max_raw_hold_cases'] <= len(c['schedule']), 'raw hold allowance')


def _check_credit_and_retention(c):
    req = exact_keys(c['credit_requirements'], ('min_actor_samples', 'min_pair_keys', 'min_physical_seeds', 'max_approx_kl'),
                     'credit_requirements')
    for key in ('min_actor_samples', 'min_pair_keys', 'min_physical_seeds'):
        uint(req[key], key, 1, 4096)
    need(req['max_approx_kl'] is None or (finite(req['max_approx_kl']) and req['max_approx_kl'] > 0), 'max_approx_kl')
    ret = exact_keys(c['retention'], ('compact', 'compact_phases', 'hold_keys', 'diagnostic_slots', 'pinned_case_ids'), 'retention')
    need(type(ret['compact']) is bool, 'retention.compact')
    need(all(p in PHASES for p in ret['compact_phases']), 'unknown compact phase')
    need(all(isinstance(k, str) for k in ret['hold_keys']), 'hold_keys')
    slots = {s['slot'] for s in c['schedule']}
    need(all(type(s) is int and s in slots for s in ret['diagnostic_slots']), 'diagnostic slot outside schedule')
    ids = {s['id'] for s in c['schedule']}
    need(all(i in ids for i in ret['pinned_case_ids']), 'pinned case outside schedule')


def _check_files(c):
    for ref in _all_pins(c):
        verify(ref)


def _all_pins(c):
    refs = [c['tools'][k] for k in ('native', 'evidence', 'learner')] + [c['audit']]
    out = []
    for tool in refs:
        out.append({k: tool[k] for k in ('path', 'sha256')})
        if tool.get('launcher_pin'):
            out.append(tool['launcher_pin'])
    # The audit proposal can load modules beyond its main executable/script.
    # Bind those files, including explicitly listed sibling imports, every time
    # the same campaign rechecks its inputs.
    proposal = c['audit']['proposal_base']
    for field in ('helpers', 'helper_dependencies'):
        helpers = proposal.get(field, {})
        need(isinstance(helpers, dict) and len(helpers) <= 64, 'invalid audit ' + field)
        out.extend(helpers.values())
    out += list(c['model'][k] for k in ('actor', 'teacher_actor', 'checkpoint', 'ppo', 'reward'))
    for t in c['templates'].values():
        out += [t[k] for k in ('scenario', 'catalog', 'map', 'prepared_preview')]
    return out


def _check_model_joins(c):
    m, counts = c['model'], derived_counts(c)
    actor = read_json(m['actor']['path'])
    credit.model_check(actor)
    credit.model_check(read_json(m['teacher_actor']['path']))
    ppo = read_json(m['ppo']['path'])
    exact_keys(ppo, PPO_KEYS, 'ppo config (every PPO input must be explicit)')
    need(ppo['schema'] == 'ach-opening-ppo-v1' and ppo['reward_contract'] == m['reward_identity'], 'PPO/reward identity binding')
    for key in ('epochs', 'minibatch_size', 'max_episodes_per_update', 'max_steps_per_episode'):
        need(type(ppo[key]) is int and ppo[key] >= 1, 'ppo.' + key)
    for key in PPO_KEYS[2:9] + ('log_prob_tolerance',):
        need(finite(ppo[key]), 'ppo.' + key)
    need(ppo['advantage_scale'] > 0 and ppo['advantage_clip'] > 0, 'advantage scale/clip')
    need(ppo['max_episodes_per_update'] >= max(len(r['pairs']) for r in c['rounds']), 'PPO batch limit below a round')
    reward = read_json(m['reward']['path'])
    exact_keys(reward, REWARD_KEYS, 'reward profile (every coefficient must be explicit)')
    need(reward['horizon_work'] in ('require_terminal', 'allow_recorded_wip'), 'horizon_work')
    state = read_json(m['checkpoint']['path'])
    need(isinstance(state, dict) and set(CHECKPOINT_KEYS) <= set(state), 'checkpoint schema')
    need(state['schema'] == 'ach-opening-ppo-v1' and state['updates'] == 0, 'checkpoint must be a fresh update-0 optimizer')
    need(credit.same_actor(state['actor'], actor), 'checkpoint actor differs from the registered actor (f32 bits)')
    need(state['config'] == ppo, 'checkpoint config differs from the pinned PPO config')
    need(state['budget'] == dict(max_episodes=counts['learning_episodes'], reserved=0, completed=0, failed=0),
         'checkpoint must be fresh with exactly the declared learning-episode budget')
    return ppo, reward


def _check_templates(c, ppo, reward):
    for label, t in c['templates'].items():
        exact_keys(t, ('scenario', 'catalog', 'map', 'prepared_preview'), 'template ' + label)
        cfg = read_json(t['scenario']['path'])
        need(cfg['investment_policy_per_side'][0] is None and cfg.get('investment_policy') is None, 'template must leave the candidate policy unbound')
        need(cfg['max_ticks'] == c['horizon_ticks'], 'template horizon')
        need(cfg['temporal_scoring'] == reward['temporal_scoring'], 'native/reward scoring mismatch')
        need(cfg['adaptive_economy_per_side'][c['focal_side']]['interval_ticks'] == c['decision_interval_ticks'], 'cadence drift')
        preview = read_json(t['prepared_preview']['path'])
        need(isinstance(preview, dict) and 'sides' in preview and 'wind' in preview, 'prepared preview shape')


def validate_contract(c, now=None, files=True):
    """Everything that can be proved without launching anything. Raises Refused."""
    exact_keys(c, ('format', 'schema_version', 'study', 'mode', 'horizon_ticks', 'decision_interval_ticks', 'focal_side',
                   'tools', 'audit', 'model', 'templates', 'rounds', 'final', 'non_sampled_action_seed',
                   'source_identities', 'credit_requirements', 'limits', 'deadlines', 'retention', 'reference_cache',
                   'candidate_rule', 'schedule', 'explicit_inputs', 'forecast'), 'contract')
    need(c['format'] == CONTRACT_FORMAT and c['schema_version'] == 1, 'contract format')
    need(c['mode'] in MODES, 'mode')
    need(c['candidate_rule'] == 'final_checkpoint', 'candidate rule')
    uint(c['horizon_ticks'], 'horizon_ticks', 1, 9000)
    uint(c['decision_interval_ticks'], 'decision_interval_ticks', 1, 300)
    need(c['decision_interval_ticks'] <= c['horizon_ticks'] and c['focal_side'] in (0, 1) and type(c['focal_side']) is int, 'clock/side')
    need(isinstance(c['source_identities'], dict) and all(isinstance(k, str) and isinstance(v, str) and v for k, v in c['source_identities'].items()),
         'source identities')
    need(set(SUPPLIED_IDENTITIES) <= set(c['source_identities']) and not set(RUNNER_IDENTITIES) & set(c['source_identities']),
         'source_identities must hold the five native_* identities and not the runner-computed catalog/executable/map ones')
    need(isinstance(c['rounds'], list) and 1 <= len(c['rounds']) <= MAX_ROUNDS, 'round count')
    _check_cache(c['reference_cache'])
    _seeds(c)
    need(c['schedule'] == build_schedule(c), 'schedule does not match the rounds/final plan')
    _check_limits(c)
    _check_credit_and_retention(c)
    need(c['forecast'] == forecast(c) and c['forecast']['fits'], 'storage forecast does not fit the declared window (unknowns are not assumed small)')
    for key in ('train_cutoff', 'final_cutoff'):
        need(isinstance(c['deadlines'].get(key), str), 'explicit offset-bearing ' + key)
    need(set(c['deadlines']) == {'train_cutoff', 'final_cutoff'}, 'deadline fields')
    if now is not None:
        check_window(c['deadlines']['train_cutoff'], c['deadlines']['final_cutoff'], now)
    if c['mode'] == 'fake':
        from . import fakes
        for name in ('native', 'evidence', 'learner'):
            need(c['tools'][name]['sha256'] in fakes.script_hashes(), 'fake mode requires the checked-in fake tools')
        need(c['audit']['sha256'] in fakes.script_hashes(), 'fake mode requires the checked-in fake audit')
    if files:
        _check_files(c)
        ppo, reward = _check_model_joins(c)
        _check_templates(c, ppo, reward)
        need(c['explicit_inputs'] == explicit_inputs(ppo, reward), 'explicit input echo differs from pinned files')
    return c


def explicit_inputs(ppo, reward):
    return dict(ppo={k: ppo[k] for k in PPO_KEYS}, reward={k: reward[k] for k in REWARD_KEYS})


# --------------------------------------------------------------- prepare

def build_contract(spec):
    _check_spec(spec)
    c = {k: spec[k] for k in TOP_SPEC}
    c['format'] = CONTRACT_FORMAT
    c['tools'] = {k: _resolve_tool(v, 'tools.' + k) for k, v in spec['tools'].items()}
    audit = _resolve_tool(dict(path=spec['audit']['path'], launcher=spec['audit']['launcher']), 'audit')
    c['audit'] = dict(audit, proposal_base=spec['audit']['proposal_base'], required_gates=list(spec['audit']['required_gates']))
    c['model'] = dict({k: pin(spec['model'][k]) for k in ('actor', 'teacher_actor', 'checkpoint', 'ppo', 'reward')},
                      reward_identity=spec['model']['reward_identity'])
    c['templates'] = {}
    for label, t in spec['templates'].items():
        exact_keys(t, ('scenario', 'catalog', 'map', 'prepared_preview'), 'template ' + label)
        c['templates'][label] = {k: pin(t[k]) for k in t}
    c['schedule'] = build_schedule(c)
    _check_credit_and_retention(c)
    c['forecast'] = forecast(c)
    ppo = read_json(c['model']['ppo']['path'])
    reward = read_json(c['model']['reward']['path'])
    exact_keys(ppo, PPO_KEYS, 'ppo config')
    exact_keys(reward, REWARD_KEYS, 'reward profile')
    c['explicit_inputs'] = explicit_inputs(ppo, reward)
    return c


def contract_bytes(c):
    return (json.dumps(c, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()


def prepare(spec, out, now=None):
    """Write <out>/contract.json from an explicit spec. Pins files; launches nothing."""
    now = time.time() if now is None else now
    contract = build_contract(spec)
    validate_contract(contract, now=now)
    out = Path(out)
    need(not out.exists(), 'prepare requires a new output directory; never reuse or edit a prepared package')
    out.mkdir(parents=True)
    try:
        data = contract_bytes(contract)
        with (out / 'contract.json').open('xb') as handle:
            handle.write(data)
        sha = sha256_file(out / 'contract.json')
        report = dict(status='PREPARED_NOT_AUTHORIZED', contract=dict(path=str((out / 'contract.json').resolve()), sha256=sha),
                      native_calls=contract['limits']['max_native_calls'], updates=contract['limits']['max_updates'],
                      forecast=contract['forecast'], launched_processes=0,
                      next='Root review + a receipt binding this contract_sha256; then `run`. Preparation grants no authority.')
        with (out / 'PREPARED.json').open('xb') as handle:
            handle.write((json.dumps(report, sort_keys=True, indent=2) + '\n').encode())
    except BaseException:
        shutil.rmtree(out, ignore_errors=True)
        raise
    return report


def load_contract(root, expected_sha=None):
    path = Path(root) / 'contract.json'
    sha = sha256_file(path)
    need(expected_sha is None or sha == expected_sha, 'contract digest differs from the reviewed digest')
    return read_json(path), sha


def check(root, expected_sha=None, now=None, deep=False):
    """Read-only readiness report. `deep` also fingerprints large inputs (slow, pure Python)."""
    now = time.time() if now is None else now
    contract, sha = load_contract(root, expected_sha)
    validate_contract(contract, now=now)
    free = shutil.disk_usage(Path(root)).free
    L = contract['limits']
    need(free >= L['min_free_bytes'] + contract['forecast']['peak_bytes_upper_bound'],
         'free space below the declared floor plus the worst-case window')
    if deep:
        from .util import fnv1a64_file
        for key in ('native',):
            fnv1a64_file(contract['tools'][key]['path'])
    return dict(status='CHECK_PASSED_NOT_AUTHORIZED', contract_sha256=sha, mode=contract['mode'], native_calls=L['max_native_calls'],
                updates=L['max_updates'], cases=len(contract['schedule']), free_bytes=free, forecast=contract['forecast'],
                launched_processes=0)


def verify_review(path, contract_sha, study):
    """A Root receipt is mandatory for native mode; it must bind this exact contract."""
    receipt = read_json(path)
    need(isinstance(receipt, dict) and receipt.get('decision') == REVIEW_DECISION and receipt.get('study') == study
         and receipt.get('contract_sha256') == contract_sha, 'Root review receipt does not bind this exact contract')
    return pin(path)
