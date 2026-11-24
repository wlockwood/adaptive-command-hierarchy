"""Bounded on-policy opening campaign: collect, credit-check, update, lock, evaluate.

Flow per round r (all slots canonical, launched in order, completed in any order):
  Teacher references (current Teacher actor, update 0) -> optimizer `reserve` of the
  round's learning episodes BEFORE any Sampled call -> Sampled calls with the current
  actor (update r) paired to the same physical seed -> credit-presence precheck ->
  one `ach-opening-learn update` -> new immutable actor/checkpoint pins.
After the last round the final checkpoint is locked as the candidate (a rule fixed in
the contract), then final Teacher references and Greedy candidate calls run. Nothing
that optimizes or selects reads a final-role record.

Interfaces to the Rust CLIs and the native audit are inferred from the pilot controller
and the CLI sources (see the report); this module never builds or discovers them.
"""
import copy
import hashlib
import json
import shutil
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from . import credit, compaction
from .contract import validate_contract, verify_review, _all_pins
from .process import OwnedRunner
from .store import Store, AlreadyStopped, PrechargeFailed
from .util import (Refused, need, digest, pin, verify, read_json, write_new, tree_bytes, fnv1a64_file,
                   parse_json, f32, sha256_file)

COMPLETE = 'COMPLETE_TIMING_CAMPAIGN'
POLICY_REASONS = {'compaction_disabled_by_contract', 'phase_not_compactable', 'selected_diagnostic_capture',
                  'explicitly_pinned_case'}


def validate_audit_receipts(audit, raw_receipt):
    """Join the audit and conversion to the same registered raw bytes."""
    need(isinstance(audit, dict), 'raw audit summary must be an object')
    for field in ('raw_result', 'raw_manifest'):
        claim = audit.get(field)
        expected = raw_receipt[field.removeprefix('raw_') + '_sha256']
        need(isinstance(claim, dict) and claim.get('sha256') == expected,
             field + ' audit digest differs from the registered raw bytes')


def validate_audit_rows(audit, episode):
    rows = audit.get('original_rows')
    need(isinstance(rows, list) and len(rows) == len(episode['steps']),
         'converter omitted or added rows relative to the raw audit')
    for row, step in zip(rows, episode['steps']):
        need(isinstance(row, dict)
             and all(row.get(k) == step[k] for k in ('side', 'tick', 'mask', 'action', 'behavior')),
             'raw/evidence row mismatch')
        need([f32(x) for x in row['inputs']] == [f32(x) for x in step['inputs']]
             and f32(row['log_probability']) == f32(step['log_probability']), 'raw/evidence f32 inputs or logp mismatch')


class Stop(Exception):
    def __init__(self, reason):
        super().__init__(reason)
        self.reason = reason


class ChildFailed(Refused):
    def __init__(self, label, result):
        super().__init__('first %s process failure: %s' % (label, result.get('status')))
        self.label, self.result = label, result


class Ctx:
    def __init__(self, slot, directory, deadline):
        self.slot, self.dir, self.deadline = slot, directory, deadline
        self.native_started = False
        self.tree_terminal = True


def validate_preview(prepared, reference, catalog_pin, map_pin):
    need(isinstance(prepared, dict) and set(prepared) == {'schema_version', 'inputs', 'plan_sha256', 'wind', 'sides'}
         and prepared['schema_version'] == 1, 'preview schema')
    inputs = prepared['inputs']
    need(isinstance(inputs, dict) and set(inputs) == {'config_sha256', 'catalog_sha256', 'map_sha256', 'wind_contract_sha256'},
         'preview input schema')
    need(inputs['catalog_sha256'] == catalog_pin['sha256'] and inputs['map_sha256'] == map_pin['sha256'], 'preview exact asset bytes')
    blank = dict(prepared, plan_sha256='')
    covering = hashlib.sha256(json.dumps(blank, separators=(',', ':'), ensure_ascii=False, allow_nan=False).encode()).hexdigest()
    need(covering == prepared['plan_sha256'], 'source covering plan digest')
    need(prepared['sides'] == reference['sides'] and prepared['wind'] == reference['wind'],
         'prepared primitive plans differ from the frozen preparation preview')
    return dict(effective_config_sha256=inputs['config_sha256'], covering_plan_sha256=prepared['plan_sha256'])


class Campaign:
    def __init__(self, root, contract, contract_sha, *, runner=None, wall=time.time, free=None, review=None):
        self.root = Path(root).resolve()
        self.c = contract
        self.sha = contract_sha
        self.L = contract['limits']
        self.wall = wall
        self.runner = runner or OwnedRunner(wall=wall)
        self.free = free or (lambda: shutil.disk_usage(self.root).free)
        self.review = review
        self.abort = threading.Event()
        self.quiet = threading.Event()  # never set: optimizer/settlement children are not interrupted by sibling aborts
        self.dispense = threading.Lock()
        self.mutex = threading.Lock()
        self.records = {}
        self.store = None
        self.deadlines = None
        self.fnv = {}
        self.live = {}
        self.update_index = 0
        self.candidate = None
        self.rounds = []
        self.final_report = None
        self.scope = None

    # ------------------------------------------------------------ preflight
    def preflight(self):
        from .clock import check_window
        c, L = self.c, self.L
        need(not any((self.root / n).exists() for n in ('journal.jsonl', 'terminal.json', 'cases', 'optimizer')),
             'existing campaign output: automatic resume, retry or adoption is forbidden; prepare a new campaign')
        validate_contract(c, now=self.wall())
        train, final = check_window(c['deadlines']['train_cutoff'], c['deadlines']['final_cutoff'], self.wall())
        self.deadlines = dict(train=train, final=final)
        if c['mode'] == 'native':
            need(self.review is not None, 'native execution requires a Root review receipt binding this contract')
            verify_review(self.review, self.sha, c['study'])
        need(self.free() >= L['min_free_bytes'] + c['forecast']['peak_bytes_upper_bound'], 'free space below floor plus worst-case window')
        m = c['model']
        self.ppo = read_json(m['ppo']['path'])
        self.reward_id = m['reward_identity']
        self.models = dict(teacher=read_json(m['teacher_actor']['path']), current=read_json(m['actor']['path']))
        self.live = dict(actor=m['actor'], checkpoint=m['checkpoint'])
        self.templates = {}
        for label, t in c['templates'].items():
            self.templates[label] = dict(cfg=read_json(t['scenario']['path']), preview=read_json(t['prepared_preview']['path']), pins=t)
        self.exe_fnv = fnv1a64_file(c['tools']['native']['path'])
        for label, t in c['templates'].items():
            self.fnv[label] = dict(catalog=fnv1a64_file(t['catalog']['path']), map=fnv1a64_file(t['map']['path']))
        self.scope = dict(side=c['focal_side'], horizon_ticks=c['horizon_ticks'], decision_interval_ticks=c['decision_interval_ticks'],
                          max_steps=self.ppo['max_steps_per_episode'], log_prob_tolerance=float(f32(self.ppo['log_prob_tolerance'])))
        self.sampled_total = c['limits']['max_learning_episodes']

    # --------------------------------------------------------------- guards
    def guard(self, ctx=None):
        L = self.L
        need(self.free() >= L['min_free_bytes'] + L['closure_bytes'] + L['ledger_bytes'], 'free-space floor')
        need(tree_bytes(self.root) <= L['window_bytes'] - L['closure_bytes'], 'global closure reserve')
        shared = sum(tree_bytes(p) for p in self.root.iterdir() if p.name not in ('cases', 'optimizer'))
        need(shared <= L['shared_bytes'], 'shared metadata cap')
        if ctx is not None:
            need(tree_bytes(ctx.dir) <= L['case_bytes'], 'case byte cap')

    def verify_inputs(self):
        for ref in _all_pins(self.c):
            verify(ref)
        for ref in self.live.values():
            verify(ref)
        if self.candidate:
            verify(self.candidate['actor'])

    def argv(self, tool, *args):
        return [*tool['launcher'], tool['path'], *[str(a) for a in args]]

    # ------------------------------------------------------------- children
    def child(self, label, argv, folder, *, slot_id, deadline, seconds, limit, measure, ctx=None, abort=None):
        self.guard(ctx)
        self.verify_inputs()

        def observed():
            self.guard(ctx)
            return measure()

        durable = label == 'native' or label.startswith('learner-')  # journal rows only for spent/stateful children
        result = self.runner.run(
            argv, folder, cwd=self.root, env=self._env(), wall_deadline=deadline, awake_seconds=seconds, byte_limit=limit,
            measure=observed, min_free_bytes=self.L['min_free_bytes'] + self.L['closure_bytes'] + self.L['ledger_bytes'],
            free_bytes=self.free, abort=self.abort if abort is None else abort,
            before_launch=(lambda: self.store.commit('launch_intent', slot=slot_id, label=label)) if durable else None,
            on_launch=(lambda pid: self.store.commit('owned_pid', slot=slot_id, label=label, pid=pid)) if durable else None)
        if ctx is not None and label == 'native':
            ctx.native_started = result['started']
        if ctx is not None:
            ctx.tree_terminal &= bool(result['tree_terminal'])
        try:
            write_new(Path(folder).parent / (Path(folder).name + '.result.json'), result)
        except OSError:
            pass
        self.guard(ctx)
        if result['status'] != 'exited' or result['returncode'] != 0:
            raise ChildFailed(label, result)
        return result

    @staticmethod
    def _env():
        import os
        return {**os.environ, 'PYTHONDONTWRITEBYTECODE': '1'}

    def stdout_json(self, folder, bound, what):
        path = Path(folder) / 'stdout.log'
        need(path.is_file(), what + ' produced no stdout (partial/missing output)')
        need(path.stat().st_size <= bound, what + ' output bound exceeded')
        return path, parse_json(path.read_bytes())

    # ----------------------------------------------------------- case setup
    def actor_for(self, slot):
        role = slot['actor_role']
        if role == 'teacher':
            return self.c['model']['teacher_actor'], self.models['teacher']
        if role == 'current':
            need(slot['actor_update_index'] == self.update_index, 'stale actor: slot expects update %d, campaign is at %d'
                 % (slot['actor_update_index'], self.update_index))
            return self.live['actor'], self.models['current']
        need(self.candidate is not None, 'final slot before candidate lock: final cases never precede the locked candidate')
        need(slot['actor_update_index'] == self.candidate['update_index'], 'stale candidate update index')
        return self.candidate['actor'], self.candidate['model']

    def pair_key(self, slot):
        t = self.templates[slot['template']]
        cfg, side = t['cfg'], self.c['focal_side']
        other = 1 - side

        def opponent(name):
            value = cfg.get(name)
            return value[other] if isinstance(value, list) and len(value) == 2 else None

        identities = self.identities(slot['template'])
        return digest(dict(template=digest(cfg), label=slot['template'], simulator_seed=slot['simulator_seed'], side=side,
                           horizon=self.c['horizon_ticks'], interval=self.c['decision_interval_ticks'], source=identities,
                           reward=self.reward_id,
                           fixed_opponent=dict(policy=opponent('investment_policy_per_side'), economy=opponent('adaptive_economy_per_side'),
                                               macro=opponent('macro_strategy_per_side'))))

    def identities(self, label):
        return dict(self.c['source_identities'], catalog_identity=self.fnv[label]['catalog'],
                    executable_identity=self.exe_fnv, map_identity=self.fnv[label]['map'])

    def deadline_for(self, slot):
        return self.deadlines['train'] if slot['role'] == 'train' else self.deadlines['final']

    def begin_case(self, slot):
        directory = self.root / 'cases' / slot['id']
        directory.mkdir(parents=True)
        (directory / 'attempts').mkdir()
        t = self.templates[slot['template']]
        actor_pin, actor_model = self.actor_for(slot)
        cfg = copy.deepcopy(t['cfg'])
        need(cfg['investment_policy_per_side'][self.c['focal_side']] is None, 'candidate policy already bound')
        cfg['seed'] = slot['simulator_seed']
        cfg['investment_policy_per_side'][self.c['focal_side']] = dict(
            behavior=slot['behavior'], seed=slot['action_seed'], model=copy.deepcopy(actor_model))
        cfg['name'] = self.c['study'] + '-' + slot['id']
        cfg['catalog_path'], cfg['map_path'] = t['pins']['catalog']['path'], t['pins']['map']['path']
        scenario = directory / 'scenario.json'
        write_new(scenario, cfg)
        write_new(directory / 'qualification.json', dict(
            schema_version=1, max_calls=1, max_captures=0,
            expectations=[self.c['study'] + ' ' + slot['id'] + ' under the exact campaign ledger; no retry, no capture, no promotion']))
        ctx = Ctx(slot, directory, self.deadline_for(slot))
        ctx.actor_pin, ctx.actor_model = actor_pin, actor_model
        ctx.pair_key = self.pair_key(slot)
        payload = dict(directory=directory, record=dict(
            contract_sha256=self.sha, actor=actor_pin, checkpoint=self.live['checkpoint'], reward_identity=self.reward_id,
            scenario=pin(scenario), qualification=pin(directory / 'qualification.json'), pair_key=ctx.pair_key,
            template=t['pins']))
        decision = self.store.precharge(slot, ctx.deadline, payload)
        return ctx if decision == 'launch' else None

    # --------------------------------------------------------- case pipeline
    def process_case(self, ctx):
        slot, d, L, c = ctx.slot, ctx.dir, self.L, self.c
        t = self.templates[slot['template']]
        scenario, qual = d / 'scenario.json', d / 'qualification.json'
        native = c['tools']['native']
        # 1. Effective-plan preview of this exact scenario, compared with the frozen preparation preview.
        folder = d / 'attempts' / 'preview'
        self.child('preview', self.argv(native, '--preview', scenario), folder, slot_id=slot['id'], deadline=ctx.deadline,
                   seconds=L['preview_seconds'], limit=L['preview_output_bytes'], measure=lambda: tree_bytes(folder), ctx=ctx)
        preview_path, prepared = self.stdout_json(folder, L['preview_output_bytes'], 'preview')
        binding = validate_preview(prepared, t['preview'], t['pins']['catalog'], t['pins']['map'])
        # 2. Register before any World exists.
        registration = dict(case=dict(slot, pair_key=ctx.pair_key), scenario=pin(scenario), preview=pin(preview_path),
                            actor=ctx.actor_pin, checkpoint=self.live['checkpoint'], reward_identity=self.reward_id,
                            source_identities=self.identities(slot['template']), primitive_binding=binding,
                            qualification=pin(qual), assets=[dict(t['pins']['catalog'], output_name='catalog.json'),
                                                             dict(t['pins']['map'], output_name='map.json')])
        write_new(d / 'registration.json', registration)
        self.store.commit('registered_before_world', slot=slot['id'])
        # 3. Native call (the single spent attempt).
        out = d / 'result'
        folder = d / 'attempts' / 'native'
        self.child('native', self.argv(native, '--scenario', scenario, '--out', out, '--qualification', qual), folder,
                   slot_id=slot['id'], deadline=ctx.deadline, seconds=L['native_seconds'], limit=L['child_bytes'],
                   measure=lambda: tree_bytes(out), ctx=ctx)
        for name in ('result.json', 'manifest.json'):
            need((out / name).is_file(), 'partial native output: missing ' + name)
        raw_receipt = dict(result_sha256=sha256_file(out / 'result.json'), manifest_sha256=sha256_file(out / 'manifest.json'),
                           actor_sha256=ctx.actor_pin['sha256'], catalog_sha256=t['pins']['catalog']['sha256'])
        # 4. Owned audit of the complete raw evidence.
        audit_cfg = c['audit']
        proposal = dict(audit_cfg['proposal_base'], runtime=dict(executable={k: native[k] for k in ('path', 'sha256')}),
                        qualification=registration['qualification'],
                        cases=[dict(name=slot['id'], scenario=registration['scenario'], preview=registration['preview'],
                                    assets=registration['assets'])])
        write_new(d / 'audit-proposal.json', proposal)
        summary = d / 'raw-audit.json'
        folder = d / 'attempts' / 'audit'
        self.child('audit', self.argv(audit_cfg, '--proposal', d / 'audit-proposal.json', '--case', slot['id'], '--result', out,
                                      '--out', summary), folder, slot_id=slot['id'], deadline=ctx.deadline, seconds=L['tool_seconds'],
                   limit=L['case_bytes'], measure=lambda: tree_bytes(d), ctx=ctx)
        need(summary.is_file() and summary.stat().st_size <= L['audit_summary_bytes'], 'bounded raw audit summary')
        audit = read_json(summary)
        validate_audit_receipts(audit, raw_receipt)
        need(audit.get('structural_valid') is True, 'raw audit refused the evidence')
        gates = audit.get('outcome_gates') or {}
        for gate in audit_cfg['required_gates']:
            need(gates.get(gate) is True, 'required audit gate failed: ' + gate)
        # 5. The real Rust converter.
        bind = dict(episode_id=slot['id'], pair_key=ctx.pair_key, scenario=str(scenario), side=c['focal_side'],
                    seed=slot['simulator_seed'], horizon_ticks=c['horizon_ticks'], decision_interval_ticks=c['decision_interval_ticks'],
                    actor_update_index=slot['actor_update_index'], source_identities=self.identities(slot['template']),
                    receipts=raw_receipt, reward_identity=self.reward_id)
        write_new(d / 'binding.json', bind)
        folder = d / 'attempts' / 'evidence'
        self.child('evidence', self.argv(c['tools']['evidence'], 'convert', '--binding', d / 'binding.json',
                                         '--reward', c['model']['reward']['path'], '--result', out / 'result.json',
                                         '--manifest', out / 'manifest.json', '--actor', ctx.actor_pin['path'],
                                         '--catalog', t['pins']['catalog']['path']), folder, slot_id=slot['id'], deadline=ctx.deadline,
                   seconds=L['tool_seconds'], limit=L['converter_output_bytes'], measure=lambda: tree_bytes(folder), ctx=ctx)
        evidence_path, checked = self.stdout_json(folder, L['converter_output_bytes'], 'converter')
        need(checked.get('receipts') == raw_receipt, 'converter receipts differ from the registered raw files')
        case = dict(slot, pair_key=ctx.pair_key)
        episode = credit.validate_episode(checked, case, ctx.actor_model, ctx.actor_pin['sha256'], self.reward_id,
                                          slot['behavior'], self.scope)
        need(episode['episode_id'] == slot['id'], 'episode identity')
        validate_audit_rows(audit, episode)
        if slot['behavior'] == 'teacher':
            need(isinstance(checked.get('reference'), dict), 'Teacher reference missing')
        else:
            need(checked.get('reference') is None, 'non-Teacher evidence cannot be its own reference')
        forced = sum(1 for s in episode['steps'] if sum(s['mask']) <= 1)
        accepted = dict(slot=slot, pair_key=ctx.pair_key, actor=ctx.actor_pin, checkpoint=self.live['checkpoint'],
                        evidence=pin(evidence_path), audit=pin(summary), registration=pin(d / 'registration.json'),
                        raw_receipts=raw_receipt, reward=episode['reward'], rows=len(episode['steps']), forced_rows=forced,
                        actor_eligible_rows=sum(1 for s in episode['steps'] if credit.eligible(s)))
        write_new(d / 'accepted.json', accepted)
        self.store.mark(slot['id'], 'accepted', reward=episode['reward'])
        with self.mutex:
            self.records[slot['id']] = dict(slot=slot, case=case, checked=checked, accepted=accepted, model=ctx.actor_model,
                                            actor_sha=ctx.actor_pin['sha256'])
        # 6. Only now (validated, committed, writer tree proved terminal) may raw bytes be discarded.
        self.retain(ctx, audit)

    def retain(self, ctx, audit):
        slot, d = ctx.slot, ctx.dir
        eligible, reasons = compaction.eligibility(self.c, slot, audit, ctx.tree_terminal)
        state = self.store.state['compaction']
        if eligible:
            freed = compaction.compact_case(self.root, d)
            need(tree_bytes(d) <= self.L['compact_case_bytes'], 'compact_bound_exceeded')
            decision = 'compacted'
            with self.store.lock:
                state['compacted'] += 1
                state['bytes_discarded'] += freed
        else:
            holds = [r for r in reasons if r not in POLICY_REASONS]
            decision = 'raw_hold' if holds else 'raw_retained'
            with self.store.lock:
                state['raw_holds' if holds else 'raw_retained'] += 1
        write_new(d / 'retention.json', dict(decision=decision, reasons=reasons, raw_replayable=decision != 'compacted',
                                             forecast_or_coverage_status_relabeled=False))
        self.store.commit('retention', slot=slot['id'], decision=decision)
        need(state['raw_holds'] <= self.L['max_raw_hold_cases'], 'raw_hold_budget_exhausted')

    # ---------------------------------------------------------------- phases
    def run_phase(self, slots, label):
        self.store.set_phase(label)
        queue = list(slots)
        if not queue:
            return
        with ThreadPoolExecutor(max_workers=min(self.L['workers'], len(queue))) as pool:
            for future in [pool.submit(self.worker, queue) for _ in range(min(self.L['workers'], len(queue)))]:
                future.result()
        if self.store.stopped:
            raise Stop(self.store.state['stop'])
        missing = [s['id'] for s in slots if self.store.state['slots'][s['id']] != 'accepted']
        if missing:
            raise Stop('INCOMPLETE_PHASE:' + ','.join(missing))

    def worker(self, queue):
        while True:
            slot = ctx = None
            try:
                with self.dispense:  # slot pop + durable precharge stay in canonical order
                    if self.abort.is_set() or not queue:
                        return
                    slot = queue.pop(0)
                    ctx = self.begin_case(slot)
                if ctx is None:
                    self.fail('DEADLINE_CROSSED_DURING_PRECHARGE:' + slot['id'], slot, None, None)
                    return
                self.process_case(ctx)
            except AlreadyStopped:
                return
            except BaseException as error:
                self.fail(None, slot, ctx, error)
                return

    def fail(self, reason, slot, ctx, error):
        """First failure wins; siblings are terminated and marked interrupted. Nothing is retried."""
        status = 'failed'
        if isinstance(error, ChildFailed):
            rstatus = error.result['status']
            if rstatus == 'aborted':
                status = 'interrupted'
            elif rstatus in ('deadline', 'not_started_deadline'):
                reason = 'DEADLINE_CROSSED:' + slot['id'] + ':' + error.label
                status = 'not_started_deadline' if rstatus == 'not_started_deadline' and ctx is not None and not ctx.native_started else 'failed'
        if isinstance(error, PrechargeFailed):
            reason, status = 'PRECHARGE_FAILED:' + slot['id'], None
        if reason is None and status != 'interrupted':
            reason = 'FIRST_FAILURE:%s:%s:%s' % (slot['id'] if slot else '-', type(error).__name__, str(error)[:300])
        if status != 'interrupted' and reason:
            self.store.stop(reason)
        self.abort.set()
        if slot is not None and status is not None and self.store.state['slots'][slot['id']] == 'charged':
            try:
                self.store.mark(slot['id'], status, error=str(error)[:300] if error else None)
            except BaseException:
                self.store.state['slots'][slot['id']] = status

    # ------------------------------------------------------------- optimizer
    def learner(self, op, name, extra, expected_budget, deadline, folder_args=None):
        """One bounded learner operation; any irregularity leaves settlement pending (never repeated)."""
        base = self.root / 'optimizer' / name
        base.mkdir(parents=True)
        out = base / 'out'
        tool = self.c['tools']['learner']
        self.store.state['optimizer']['operations'].append(dict(op=op, name=name, status='intent'))
        self.store.commit('optimizer_intent', op=op, name=name)
        argv = self.argv(tool, op, '--checkpoint', self.live['checkpoint']['path'], *extra, '--out', out)
        try:
            self.child('learner-' + op, argv, base / 'attempt', slot_id='optimizer:' + name, deadline=deadline,
                       seconds=self.L['tool_seconds'], limit=self.L['learner_output_bytes'], measure=lambda: tree_bytes(base),
                       abort=self.quiet)  # learner steps run alone, after workers stopped; the worker abort must not kill settlement
            for f in ('actor.json', 'checkpoint.json', 'receipt.json'):
                need((out / f).is_file(), 'missing learner output ' + f)
            receipt = read_json(out / 'receipt.json')
            need(receipt.get('command') == op, 'learner operation drift')
            state = read_json(out / 'checkpoint.json')
            actor = read_json(out / 'actor.json')
            need(credit.same_actor(state['actor'], actor), 'learner actor.json differs from checkpoint actor (f32 bits)')
            need(receipt.get('budget') == expected_budget, 'optimizer budget receipt differs from the ledger-derived expectation')
        except BaseException as error:
            self.store.state['optimizer']['status'] = 'settlement_pending:%s:%s' % (op, type(error).__name__)
            self.store.state['optimizer']['operations'][-1]['status'] = 'unsettled'
            self.store.commit('optimizer_unsettled', op=op)
            raise
        self.store.state['optimizer']['operations'][-1]['status'] = 'done'
        return out, receipt, actor, state

    def budget(self, reserved, completed, failed):
        return dict(max_learning_episodes=self.sampled_total, reserved=reserved, completed=completed, failed=failed,
                    outstanding=reserved - completed - failed)

    def reserve(self, r, n):
        o = self.store.state['optimizer']
        need(o['status'] in ('not_reserved', 'updated'), 'optimizer not ready to reserve')
        reserved = o['reserved'] + n
        out, receipt, actor, state = self.learner('reserve', 'r%02d-reserve' % r, ['--count', n],
                                                  self.budget(reserved, o['completed'], 0), self.deadlines['final'])
        need(receipt['update_index'] == r and credit.same_actor(actor, self.models['current']), 'reserve changed the actor or update index')
        self.live['checkpoint'] = pin(out / 'checkpoint.json')
        o.update(status='reserved', reserved=reserved, checkpoint=self.live['checkpoint'])
        self.store.commit('optimizer_reserved', round=r, count=n)

    def settle_failed(self, r, n):
        o = self.store.state['optimizer']
        if o['status'] != 'reserved':
            return
        try:
            out, receipt, _, _ = self.learner('fail', 'r%02d-fail' % r, ['--count', n],
                                              self.budget(o['reserved'], o['completed'], o['failed'] + n), self.deadlines['final'])
            self.live['checkpoint'] = pin(out / 'checkpoint.json')
            o.update(status='settled_failed', failed=o['failed'] + n, checkpoint=self.live['checkpoint'])
            self.store.commit('optimizer_failed_reservation_settled', round=r, count=n)
        except BaseException:
            pass  # status already settlement_pending; never repeated

    def credit_and_update(self, r, teachers, samplers):
        c, o = self.c, self.store.state['optimizer']
        pairs = []
        for t, s in zip(teachers, samplers):
            rt, rs = self.records[t['id']], self.records[s['id']]
            need((t['template'], t['simulator_seed'], t['pair']) == (s['template'], s['simulator_seed'], s['pair']), 'reference is not the same-source pair')
            need(rt['case']['pair_key'] == rs['case']['pair_key'], 'reference pair key differs')
            pairs.append(dict(case=rs['case'], sample=rs['checked'],
                              teacher=dict(checked=rt['checked'], model=rt['model'], actor_sha=rt['actor_sha'])))
        need([p['case']['slot'] for p in pairs] == sorted(p['case']['slot'] for p in pairs), 'canonical sample ordering')
        report = credit.credit_report(pairs, self.models['current'], self.ppo, c['credit_requirements'], self.scope, self.reward_id,
                                      self.live['actor']['sha256'])
        write_new(self.root / ('round-%02d-credit.json' % r), report)
        summary = dict(round=r, credit=report['status'], reasons=report['reasons'], actor_samples=report['actor_samples'])
        self.rounds.append(summary)
        if not report['credit_present']:
            raise Stop('NO_ACTOR_CREDIT:round-%d:%s' % (r, ','.join(report['reasons'])))
        base = self.root / 'optimizer' / ('r%02d-update-inputs' % r)
        base.mkdir(parents=True)
        write_new(base / 'episodes.json', [p['sample']['episode'] for p in pairs])
        write_new(base / 'references.json', [p['teacher']['checked']['reference'] for p in pairs])
        n = len(pairs)
        o['status'] = 'update_pending'
        out, receipt, actor, state = self.learner('update', 'r%02d-update' % r,
                                                  ['--episodes', base / 'episodes.json', '--references', base / 'references.json'],
                                                  self.budget(o['reserved'], o['reserved'], o['failed']), self.deadlines['final'])
        probe = credit.probe(self.models['current'], actor, [p['sample'] for p in pairs], receipt, report, r + 1,
                             self.budget(o['reserved'], o['reserved'], o['failed']))
        write_new(self.root / ('round-%02d-probe.json' % r), probe)
        kl = receipt['report'].get('approx_kl')
        limit = c['credit_requirements']['max_approx_kl']
        # The update is committed by the learner; adopt its immutable actor and checkpoint, then judge it.
        self.live['actor'], self.live['checkpoint'] = pin(out / 'actor.json'), pin(out / 'checkpoint.json')
        self.models['current'] = actor
        self.update_index = r + 1
        o.update(status='updated', completed=o['reserved'], checkpoint=self.live['checkpoint'], actor=self.live['actor'], update_index=r + 1)
        self.store.commit('optimizer_updated', round=r, actor_sha256=self.live['actor']['sha256'])
        summary.update(mechanism_established=probe['mechanism_established'], approx_kl=kl, update_index=r + 1)
        if not probe['mechanism_established']:
            raise Stop('NO_ACTOR_POLICY_EFFECT:round-%d' % r)
        if limit is not None and not (isinstance(kl, (int, float)) and kl == kl and kl <= limit):
            raise Stop('KL_LIMIT_OR_MISSING:round-%d' % r)

    # ----------------------------------------------------------------- rounds
    def slots(self, phase, r=None):
        return [s for s in self.c['schedule'] if s['phase'] == phase and (r is None or s['round'] == r)]

    def run_round(self, r):
        teachers, samplers = self.slots('train_teacher', r), self.slots('train_sampled', r)
        self.run_phase(teachers, 'round-%d-teacher-references' % r)
        self.reserve(r, len(samplers))
        self.run_phase(samplers, 'round-%d-sampled' % r)
        self.credit_and_update(r, teachers, samplers)

    def lock_candidate(self):
        n = len(self.c['rounds'])
        need(self.update_index == n and self.store.state['optimizer']['status'] == 'updated', 'candidate rule needs every update completed')
        self.candidate = dict(actor=self.live['actor'], checkpoint=self.live['checkpoint'], update_index=n, model=self.models['current'])
        self.store.state['candidate'] = dict(actor=self.live['actor'], checkpoint=self.live['checkpoint'], update_index=n,
                                             rule=self.c['candidate_rule'])
        self.store.commit('candidate_locked', actor_sha256=self.live['actor']['sha256'])

    def run_final(self):
        teachers, greedy = self.slots('final_teacher'), self.slots('final_greedy')
        self.run_phase(teachers, 'final-teacher-references')
        self.run_phase(greedy, 'final-greedy-candidate')
        pairs = []
        for t, g in zip(teachers, greedy):
            rt, rg = self.records[t['id']], self.records[g['id']]
            need(rt['case']['pair_key'] == rg['case']['pair_key'], 'final pair mismatch')
            delta = rg['checked']['episode']['reward'] - rt['checked']['episode']['reward']
            pairs.append(dict(pair_key=rt['case']['pair_key'], teacher=rt['accepted']['evidence'], greedy=rg['accepted']['evidence'],
                              teacher_reward=rt['checked']['episode']['reward'], greedy_reward=rg['checked']['episode']['reward'],
                              paired_reward_delta=delta, outcome='gain' if delta > 0 else 'loss' if delta < 0 else 'neutral'))
        report = dict(pairs=pairs, candidate=self.store.state['candidate'], promotion=False,
                      scope='Paired fixed-layout timing observations of a pre-locked candidate; no broad qualification.')
        write_new(self.root / 'final-report.json', report)
        self.final_report = pin(self.root / 'final-report.json')

    # ---------------------------------------------------------------- execute
    def execute(self):
        self.preflight()
        (self.root / 'cases').mkdir(exist_ok=False)
        (self.root / 'optimizer').mkdir(exist_ok=False)
        self.store = Store(self.root, self.c, self.sha, wall=self.wall)
        status = COMPLETE
        started = time.time()
        try:
            self.store.state['optimizer'].update(checkpoint=self.live['checkpoint'], actor=self.live['actor'])
            for r in range(len(self.c['rounds'])):
                self.run_round(r)
            self.lock_candidate()
            self.run_final()
        except Stop as stop:
            status = stop.reason
            self.store.stop(stop.reason)
        except BaseException as error:
            status = 'FIRST_FAILURE:%s:%s' % (type(error).__name__, str(error)[:300])
            self.store.stop(status)
        finally:
            self.abort.set()
            if self.store.stopped:
                status = self.store.state['stop']
            o = self.store.state['optimizer']
            if o['status'] == 'reserved':  # reserved episodes with no update: consume them as failed, once
                n = o['reserved'] - o['completed'] - o['failed']
                self.settle_failed(self.update_index, n)
            try:
                result = self.store.terminal(status, dict(
                    rounds=self.rounds, final_report=self.final_report, child_launches=len(getattr(self.runner, 'launches', [])),
                    runner='owned_process_trees' if getattr(self.runner, 'owns_process_trees', False) else 'in_process_test_double',
                    elapsed_seconds=round(time.time() - started, 3)))
            finally:
                self.store.close()
        return result
