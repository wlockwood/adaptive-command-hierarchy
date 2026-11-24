"""Checked-in FAKE native/audit/converter/learner children and a fixture builder.

These stand in for the Rust executables ONLY to exercise accounting, ordering, deadline,
failure and compaction paths. They establish wiring and mathematics, never physical
behavior, converter compatibility or qualification. Every output of a fake-mode campaign is
labelled FAKE_CHILDREN_NOT_EVIDENCE. Fault injection is a `faults.json` beside the scripts.
"""
import hashlib
import importlib.util
import io
import json
import random
import struct
import sys
from pathlib import Path

from .clock import iso_after

COMMON = r'''
import hashlib, json, math, random, struct, sys, time
from pathlib import Path
HERE = Path(__file__).resolve().parent
ACTIONS = ['defer', 'mex', 'power', 'llt']
def f32(x): return struct.unpack('<f', struct.pack('<f', x))[0]
def load(p): return json.loads(Path(p).read_text(encoding='utf-8'))
def sha(p): return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def fnv(p):
    h = 0xcbf29ce484222325
    for b in Path(p).read_bytes(): h = ((h ^ b) * 0x100000001b3) & ((1 << 64) - 1)
    return 'fnv1a64:%016x' % h
def faults(tool):
    p = HERE / 'faults.json'
    return json.loads(p.read_text()).get(tool, {}) if p.exists() else {}
def flags(argv):
    return {argv[i]: argv[i + 1] for i in range(0, len(argv), 2)}
def dist(model, inputs, mask):
    par = [f32(x) for x in model['parameters']]
    x = [f32(v) for v in inputs]
    logits = []
    for a in range(4):
        s = a * 52
        logits.append(float(par[s]) + sum(float(par[s + j + 1]) * float(v) for j, v in enumerate(x)))
    hi = max(v for v, m in zip(logits, mask) if m)
    w = [math.exp(v - hi) if m else 0. for v, m in zip(logits, mask)]
    ls = math.log(sum(w))
    lp = [v - hi - ls if m else None for v, m in zip(logits, mask)]
    return logits, [math.exp(v) if v is not None else 0. for v in lp], lp
'''

NATIVE = COMMON + r'''
PAD = 150000
def main(argv, out):
    if argv[:1] == ['--preview']:
        cfg = load(argv[1])
        sides = [dict(side=i, required_initial_jobs=0, bootstrap_jobs=[], host_jobs=[], declared_jobs=[]) for i in (0, 1)]
        inputs = dict(config_sha256=sha(argv[1]), catalog_sha256=sha(cfg['catalog_path']), map_sha256=sha(cfg['map_path']),
                      wind_contract_sha256=None)
        preview = dict(schema_version=1, inputs=inputs, plan_sha256='', wind=None, sides=sides)
        preview['plan_sha256'] = hashlib.sha256(json.dumps(preview, separators=(',', ':'), ensure_ascii=False).encode()).hexdigest()
        print(json.dumps(preview, ensure_ascii=False), file=out)
        return 0
    f = flags(argv)
    scenario, target, qualification = f['--scenario'], Path(f['--out']), f['--qualification']
    cfg = load(scenario)
    key = cfg['name'][-9:]
    mode = faults('native').get(key, '')
    if mode.startswith('sleep:'):
        time.sleep(float(mode.split(':')[1]))
    if mode == 'hang':
        time.sleep(600)
    ledger = Path(qualification).with_suffix('.ledger.jsonl')
    ledger.write_text(json.dumps(dict(call=1, recorded_before_execution=True, case=cfg['name'])) + '\n')
    target.mkdir(parents=True)
    policy = cfg['investment_policy_per_side'][0]
    model, behavior = policy['model'], policy['behavior']
    phys, act = random.Random(cfg['seed'] * 7919 + 1), random.Random(policy['seed'])
    rows, reward = [], (cfg['seed'] % 11) * 0.5
    horizon, interval = cfg['max_ticks'], cfg['adaptive_economy_per_side'][0]['interval_ticks']
    for tick in range(interval, horizon, interval):
        forced = phys.random() < 0.35
        legal = [] if forced else [i for i in (1, 2, 3) if phys.random() < 0.6] or [1]
        mask = [True, False, False, False]
        for i in legal: mask[i] = True
        inputs = [f32(phys.uniform(-1, 1)) for _ in range(51)]
        teacher = legal[0] if legal else 0
        logits, probs, lp = dist(model, inputs, mask)
        if behavior == 'teacher': action = teacher
        elif behavior == 'greedy': action = max((i for i in range(4) if mask[i]), key=lambda i: logits[i])
        else:
            u, acc, action = act.random(), 0., [i for i in range(4) if mask[i]][-1]
            for i in range(4):
                acc += probs[i]
                if mask[i] and u <= acc: action = i; break
        reward += {0: 0., 1: 1., 2: 1.6, 3: -.5}[action]
        rows.append(dict(side=0, tick=tick, inputs=inputs, mask=mask, action=action, teacher_action=teacher, behavior=behavior,
                         logits=logits, log_probability=lp[action]))
    result = dict(schema_version=1, name=cfg['name'], seed=cfg['seed'], ticks=horizon, rejected_actions=0, reward=reward,
                  rows=rows, pad='x' * PAD)
    text = json.dumps(result)
    if mode == 'exit1_partial':
        (target / 'result.json').write_text(text[: len(text) // 2]); return 1
    (target / 'result.json').write_text(text)
    (target / 'inputs').mkdir()
    (target / 'inputs' / 'catalog.json').write_bytes(Path(cfg['catalog_path']).read_bytes())
    if mode == 'no_manifest': return 0
    seed = cfg['seed'] + (1 if mode == 'wrong_seed' else 0)
    manifest = dict(schema_version=1, scenario=scenario, catalog_identity='fnv1a64:bad' if mode == 'wrong_catalog_identity' else fnv(cfg['catalog_path']),
                    executable_identity=fnv(__file__), map_identity=fnv(cfg['map_path']),
                    resolved_config=dict(cfg, seed=seed), **cfg['fake_identities'])
    (target / 'manifest.json').write_text(json.dumps(manifest))
    print('native ok', file=out)
    return 0
if __name__ == '__main__':
    sys.exit(main(sys.argv[1:], sys.stdout))
'''

AUDIT = COMMON + r'''
def main(argv, out):
    f = flags(argv)
    proposal, case, result = load(f['--proposal']), f['--case'], Path(f['--result'])
    mode = faults('audit').get(case, '')
    assert proposal['cases'][0]['name'] == case
    raw = load(result / 'result.json')
    rows = list(raw['rows'])
    if mode == 'drop_row': rows = rows[1:]
    summary = dict(structural_valid=mode != 'structural_false', coverage=dict(decisions=len(rows)), original_rows=rows,
                   outcome_gates=dict(zero_unresolved_jobs=mode != 'gate_false', mandatory_bootstrap_completed=mode != 'soft_gate_false'),
                   forecast_capture=dict(status='unknown' if mode == 'hold_unknown' else 'known'), retention_holds=[],
                   raw_result=dict(sha256=sha(result / 'result.json')),
                   raw_manifest=dict(sha256=sha(result / 'manifest.json')))
    if mode == 'different_raw_bytes': summary['raw_result']['sha256'] = '0' * 64
    if mode == 'missing_raw_manifest': del summary['raw_manifest']
    with open(f['--out'], 'x') as stream: stream.write(json.dumps(summary))
    return 0
if __name__ == '__main__':
    sys.exit(main(sys.argv[1:], sys.stdout))
'''

EVIDENCE = COMMON + r'''
def reward_identity(reward):
    return 'ach-opening-reward:' + hashlib.sha256(json.dumps(reward, sort_keys=True, separators=(',', ':')).encode()).hexdigest()
def main(argv, out):
    f = flags(argv[1:])
    if argv[0] == 'reward-id':
        print(reward_identity(load(f['--reward'])), file=out); return 0
    binding, reward = load(f['--binding']), load(f['--reward'])
    mode = faults('evidence').get(binding['episode_id'], '')
    rec = binding['receipts']
    for path, key in ((f['--result'], 'result_sha256'), (f['--manifest'], 'manifest_sha256'), (f['--actor'], 'actor_sha256'), (f['--catalog'], 'catalog_sha256')):
        if sha(path) != rec[key]:
            print('source SHA256 receipt mismatch', file=sys.stderr); return 2
    manifest, run = load(f['--manifest']), load(f['--result'])
    if binding['reward_identity'] != reward_identity(reward): print('reward contract identity mismatch', file=sys.stderr); return 2
    if manifest['scenario'] != binding['scenario'] or run['seed'] != binding['seed'] or manifest['resolved_config']['seed'] != binding['seed']:
        print('config/result seed or scenario mismatch', file=sys.stderr); return 2
    for k, v in binding['source_identities'].items():
        if manifest.get(k) != v: print('source identity mismatch ' + k, file=sys.stderr); return 2
    if load(f['--actor'])['parameters'] != manifest['resolved_config']['investment_policy_per_side'][0]['model']['parameters']:
        print('actor differs from frozen resolved configuration', file=sys.stderr); return 2
    steps = [dict(side=r['side'], tick=r['tick'], inputs=r['inputs'], mask=r['mask'], action=r['action'],
                  log_probability=r['log_probability'], behavior=r['behavior']) for r in run['rows']]
    if mode == 'omit_forced_row':
        index = next(i for i, s in enumerate(steps) if sum(s['mask']) == 1); del steps[index]
    if mode == 'mask_drift': steps[0]['mask'] = [True, True, True, True]
    if mode == 'teacher_label':
        for s in steps: s['behavior'] = 'teacher'
    episode = dict(episode_id=binding['episode_id'], pair_key='wrong' if mode == 'wrong_pair_key' else binding['pair_key'], side=binding['side'],
                   horizon_ticks=binding['horizon_ticks'], decision_interval_ticks=binding['decision_interval_ticks'],
                   actor_update_index=binding['actor_update_index'] + (1 if mode == 'stale_index' else 0),
                   feature_schema='ach-opening-investment-v1', action_names=ACTIONS,
                   reward_contract='ach-opening-reward:other' if mode == 'wrong_reward_identity' else binding['reward_identity'],
                   reward=run['reward'], rejected_orders=0, unresolved_jobs=0, steps=steps)
    policy = manifest['resolved_config']['investment_policy_per_side'][0]
    reference = None
    if policy['behavior'] == 'teacher':
        reference = dict(pair_key=binding['pair_key'], side=binding['side'], horizon_ticks=binding['horizon_ticks'],
                         decision_interval_ticks=binding['decision_interval_ticks'], reward_contract=binding['reward_identity'],
                         reward=run['reward'], rejected_orders=0, unresolved_jobs=0)
    receipts = dict(rec, actor_sha256='0' * 64) if mode == 'stale_actor' else rec
    text = json.dumps(dict(episode=episode, reference=reference, components=dict(total=run['reward']), receipts=receipts,
                           reward_identity=binding['reward_identity'], actor_samples=sum(1 for s in steps if s['behavior'] == 'sampled' and sum(s['mask']) > 1)), indent=2)
    print(text[: len(text) // 2] if mode == 'truncate_stdout' else text, file=out)
    return 0
if __name__ == '__main__':
    sys.exit(main(sys.argv[1:], sys.stdout))
'''

LEARNER = COMMON + r'''
import os, shutil
def main(argv, out):
    op, f = argv[0], flags(argv[1:])
    target = Path(f['--out'])
    state = load(f['--checkpoint'])
    updates = state['updates']
    mode = faults('learner').get('%s@%d' % (op, updates)) or faults('learner').get(op, '')
    if mode == 'fail' or target.exists():
        print('ach-opening-learn: refused', file=sys.stderr); return 1
    budget, report, learning = dict(state['budget']), None, 'no_update'
    actor = dict(state['actor'])
    if op in ('reserve', 'fail'):
        n = int(f['--count'])
        if op == 'reserve':
            if budget['reserved'] + n > budget['max_episodes']: print('budget exhausted', file=sys.stderr); return 1
            budget['reserved'] += n
        else:
            if n > budget['reserved'] - budget['completed'] - budget['failed']: print('exceeds outstanding', file=sys.stderr); return 1
            budget['failed'] += n
        report = dict(count=n)
    else:
        episodes, refs = load(f['--episodes']), load(f['--references'])
        keys = {(r['pair_key'], r['side']) for r in refs}
        if any((e['pair_key'], e['side']) not in keys for e in episodes): print('no paired reference', file=sys.stderr); return 1
        if len(episodes) > budget['reserved'] - budget['completed'] - budget['failed']: print('batch exceeds reserved', file=sys.stderr); return 1
        eligible = adv = 0
        for e in episodes:
            ref = next(r for r in refs if r['pair_key'] == e['pair_key'])
            a = e['reward'] - ref['reward']
            for s in e['steps']:
                if s['behavior'] == 'sampled' and sum(s['mask']) > 1: eligible += 1; adv += a
        budget['completed'] += len(episodes)
        params = list(actor['parameters'])
        if eligible and adv != 0 and mode != 'no_change':
            params[104] = f32(params[104] + (0.5 if adv > 0 else -0.5))
        actor = dict(actor, parameters=params)
        state['updates'] = updates + 1
        learning = 'sampled_actor_optimization' if eligible else 'critic_only_no_actor_learning'
        report = dict(update_index=updates, episodes=len(episodes), actor_samples=eligible, actor_optimizer_steps=1 if eligible else 0,
                      actor_changed=params != state['actor']['parameters'], approx_kl=0.001)
        if mode == 'wrong_budget': budget['completed'] += 1
    state['budget'], state['actor'] = budget, actor
    shown = dict(actor)
    if mode == 'bad_actor_bits': shown = dict(actor, parameters=[actor['parameters'][0] + 1e-3] + actor['parameters'][1:])
    if mode == 'malformed_actor': shown = dict(actor, parameters=actor['parameters'][:10])
    receipt = dict(schema='ach-opening-learn-receipt-v1', command=op, learning=learning, update_index=state['updates'],
                   budget=dict(max_learning_episodes=budget['max_episodes'], reserved=budget['reserved'], completed=budget['completed'],
                               failed=budget['failed'], outstanding=budget['reserved'] - budget['completed'] - budget['failed']), report=report)
    stage = target.with_name('.' + target.name + '.stage')
    stage.mkdir(parents=True)
    (stage / 'checkpoint.json').write_text(json.dumps(state)); (stage / 'actor.json').write_text(json.dumps(shown))
    (stage / 'receipt.json').write_text(json.dumps(receipt))
    os.rename(stage, target)
    print(target, file=out)
    return 0
if __name__ == '__main__':
    sys.exit(main(sys.argv[1:], sys.stdout))
'''

SCRIPTS = {'native': NATIVE, 'audit': AUDIT, 'evidence': EVIDENCE, 'learner': LEARNER}


def _bytes(name):
    return SCRIPTS[name].replace('\r\n', '\n').encode('utf-8')


def script_hashes():
    return {hashlib.sha256(_bytes(name)).hexdigest() for name in SCRIPTS}


def write_toolchain(directory):
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    paths = {}
    for name in SCRIPTS:
        path = directory / ('fake_%s.py' % name)
        path.write_bytes(_bytes(name))
        paths[name] = path
    return paths


def set_faults(toolchain_dir, faults):
    (Path(toolchain_dir) / 'faults.json').write_text(json.dumps(faults), encoding='utf-8')


_MODULES = {}


def inline_handler(argv, folder, abort):
    """In-process execution of the fake scripts (identical code path to the spawned children)."""
    script = next(a for a in argv if str(a).endswith('.py'))
    args = [str(a) for a in argv[argv.index(script) + 1:]]
    module = _MODULES.get(script)
    if module is None:
        spec = importlib.util.spec_from_file_location('fake_' + Path(script).stem + str(len(_MODULES)), script)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        _MODULES[script] = module
    buffer = io.StringIO()
    old, sys.stderr = sys.stderr, io.StringIO()
    try:
        code = module.main(args, buffer)
    finally:
        sys.stderr = old
    return code, buffer.getvalue()


def f32(x):
    return struct.unpack('<f', struct.pack('<f', x))[0]


def fixture_actor(seed=7):
    rng = random.Random(seed)
    return dict(schema_version=1, feature_schema='ach-opening-investment-v1', input_names=['f%02d' % i for i in range(51)],
                action_names=['defer', 'mex', 'power', 'llt'], hidden=0, parameters=[f32(rng.uniform(-.05, .05)) for _ in range(208)])


def build_spec(work, *, rounds=2, pairs=2, finals=2, workers=2, now=None, train_seconds=3600, final_seconds=7200, mode='fake'):
    """Write portable fixtures under `work` and return an explicit campaign spec (prepare not run)."""
    import time
    now = time.time() if now is None else now
    work = Path(work)
    tools_dir, fx = work / 'tools', work / 'fixture'
    fx.mkdir(parents=True, exist_ok=True)
    tools = write_toolchain(tools_dir)
    horizon, interval = 900, 90
    actor = fixture_actor()
    reward = dict(id='ACH-1272-fake-reward', temporal_scoring=dict(weight=1), energy_per_metal=60., casualty_value_normalizer=1000.,
                  abandoned_value_normalizer=1000., unassigned_seconds_normalizer=600., casualty_weight=1., abandoned_weight=1.,
                  unassigned_weight=.1, horizon_work='allow_recorded_wip')
    identity = 'ach-opening-reward:' + hashlib.sha256(json.dumps(reward, sort_keys=True, separators=(',', ':')).encode()).hexdigest()
    ppo = dict(schema='ach-opening-ppo-v1', reward_contract=identity, advantage_scale=1., advantage_clip=5., clip=.2,
               entropy_coefficient=0., actor_learning_rate=.001, critic_learning_rate=.001, max_grad_norm=1., epochs=1,
               minibatch_size=4096, log_prob_tolerance=.0001, max_episodes_per_update=max(pairs, 4), max_steps_per_episode=256)
    sampled = rounds * pairs
    critic = dict(schema_version=1, feature_schema=actor['feature_schema'], input_names=actor['input_names'], action_names=['value'],
                  hidden=0, parameters=[0.] * 52)
    moments = dict(step=0, first_moment=[0.] * 208, second_moment=[0.] * 208)
    checkpoint = dict(schema='ach-opening-ppo-v1', config=ppo, actor=actor, critic=critic, actor_optimizer=moments,
                      critic_optimizer=dict(step=0, first_moment=[0.] * 52, second_moment=[0.] * 52),
                      budget=dict(max_episodes=sampled, reserved=0, completed=0, failed=0), rng=dict(state=126502001), updates=0)
    files = dict(actor=actor, teacher_actor=actor, checkpoint=checkpoint, ppo=ppo, reward=reward)
    paths = {}
    for name, value in files.items():
        paths[name] = fx / (name + '.json')
        paths[name].write_text(json.dumps(value, indent=1), encoding='utf-8')
    identities = {k: 'fnv1a64:%016x' % (i + 1) for i, k in enumerate(
        ('native_map_identity', 'native_patch_identity', 'native_world_identity', 'native_strategy_identity', 'native_placement_identity'))}
    templates = {}
    for label in ('D-A', 'D-B'):
        catalog, mapfile = fx / (label + '-catalog.json'), fx / (label + '-map.json')
        catalog.write_text(json.dumps(dict(unit_catalog=dict(armmex=dict(metal_cost=50, energy_cost=500)))))
        mapfile.write_text(json.dumps(dict(width=2048, depth=2048, name=label)))
        cfg = dict(name='template-' + label, seed=0, max_ticks=horizon, temporal_scoring=reward['temporal_scoring'], investment_policy=None,
                   investment_policy_per_side=[None, dict(behavior='teacher', seed=1, model=None)],
                   adaptive_economy_per_side=[dict(interval_ticks=interval), dict(interval_ticks=interval)],
                   macro_strategy_per_side=[dict(kind='fixed'), dict(kind='fixed')], fake_identities=identities,
                   catalog_path=str(catalog), map_path=str(mapfile), plans=[[], []], starts=[dict(definition='armcom')] * 2)
        scenario = fx / (label + '-scenario.json')
        scenario.write_text(json.dumps(cfg, indent=1))
        buffer = io.StringIO()
        module = _load_native(tools['native'])
        module.main(['--preview', str(scenario)], buffer)
        preview = fx / (label + '-preview.json')
        preview.write_text(buffer.getvalue())
        templates[label] = dict(scenario=str(scenario), catalog=str(catalog), map=str(mapfile), prepared_preview=str(preview))
    labels = sorted(templates)
    round_specs, sim, act = [], 1000, 5000
    for r in range(rounds):
        plist = []
        for i in range(pairs):
            plist.append(dict(template=labels[i % 2], simulator_seed=sim, action_seed=act))
            sim += 1
            act += 1
        round_specs.append(dict(pairs=plist))
    final = [dict(template=labels[i % 2], simulator_seed=9000 + i) for i in range(finals)]
    python = [sys.executable, '-B']
    MiB = 1 << 20
    return dict(
        format='opening-timing-campaign-spec', schema_version=1, study='ACH-1272-fake-campaign', mode=mode,
        horizon_ticks=horizon, decision_interval_ticks=interval, focal_side=0,
        tools={k: dict(path=str(tools[k]), launcher=python) for k in ('native', 'evidence', 'learner')},
        audit=dict(path=str(tools['audit']), launcher=python, proposal_base=dict(helpers={}, schema_contract={}),
                   required_gates=['zero_unresolved_jobs']),
        model=dict(actor=str(paths['actor']), teacher_actor=str(paths['teacher_actor']), checkpoint=str(paths['checkpoint']),
                   ppo=str(paths['ppo']), reward=str(paths['reward']), reward_identity=identity),
        templates=templates, rounds=round_specs, final=final, non_sampled_action_seed=1240, source_identities=identities,
        credit_requirements=dict(min_actor_samples=1, min_pair_keys=min(2, pairs), min_physical_seeds=min(2, pairs), max_approx_kl=None),
        limits=dict(workers=workers, max_native_calls=2 * sampled + 2 * finals, max_updates=rounds, max_learning_episodes=sampled,
                    native_seconds=60, preview_seconds=30, tool_seconds=30, child_bytes=4 * MiB, case_bytes=8 * MiB,
                    window_bytes=512 * MiB, min_free_bytes=1 * MiB, preview_output_bytes=1 * MiB, converter_output_bytes=1 * MiB,
                    audit_summary_bytes=2 * MiB, learner_output_bytes=1 * MiB, shared_bytes=16 * MiB, closure_bytes=1 * MiB,
                    ledger_bytes=8 * MiB, compact_case_bytes=1 * MiB, max_raw_hold_cases=2),
        deadlines=dict(train_cutoff=iso_after(train_seconds, now), final_cutoff=iso_after(final_seconds, now)),
        retention=dict(compact=True, compact_phases=['train_teacher', 'train_sampled', 'final_teacher', 'final_greedy'],
                       hold_keys=['forecast_capture'], diagnostic_slots=[pairs + 1], pinned_case_ids=[]),
        reference_cache=dict(enabled=False, proof=None), candidate_rule='final_checkpoint')


def _load_native(path):
    spec = importlib.util.spec_from_file_location('fake_native_fixture', str(path))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module
