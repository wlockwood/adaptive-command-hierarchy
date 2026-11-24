"""Journaled fixed-PPO lanes; native calls are bounded and precharged."""
from __future__ import annotations

import copy
import json
import math
import os
from pathlib import Path
import time

import overnight_fixed_training as fixed
from resilient_training_process import OwnedProcess
import resilient_training_pause as pause_control
from resilient_training_state import Journal, OutputLock, reserve


def optional(path):
    try:
        return fixed.read(path)
    except (OSError, ValueError):
        return None


class WorkWatch:
    """Actual work high-water marks, never heartbeat age or phase-name churn."""
    def __init__(self, activity, checkpoint, clock, stall, runtime):
        self.activity, self.checkpoint = activity, checkpoint
        self.clock, self.stall, self.runtime = clock, stall, runtime
        self.started = self.last_progress = clock()
        self.phases, self.commit = {}, 0
        self.reset_allowed = set()
        self.max_gap = 0
        self.activity_view = {}
        self.pause_mark, self.paused_seconds = None, 0.

    def set_paused(self, paused):
        """Explicit operator pause: the paused interval is not awake runtime nor stall age."""
        if paused:
            if self.pause_mark is None:
                self.pause_mark = self.clock()
        else:
            self.account_pause()
            self.pause_mark = None

    def account_pause(self):
        """Shift both timers forward by the pause just elapsed, so prior stall age is preserved, never reset."""
        if self.pause_mark is None:
            return 0.
        now = self.clock()
        elapsed = max(0., now-self.pause_mark)
        self.pause_mark = now
        self.started += elapsed
        self.last_progress += elapsed
        self.paused_seconds += elapsed
        return elapsed

    def poll(self):
        if self.pause_mark is not None:
            self.account_pause()
            return None  # a suspended attempt can produce neither progress nor evidence of a stall
        now = self.clock()
        self.max_gap = max(self.max_gap, now-self.last_progress)
        if now-self.started >= self.runtime:
            return 'attempt_awake_limit'
        activity = optional(self.activity)
        checkpoint = optional(self.checkpoint) if self.checkpoint else None
        if checkpoint and type(checkpoint.get('completed_iterations')) is int:
            commit = checkpoint['completed_iterations']
            if commit > self.commit:
                self.commit, self.last_progress = commit, now
                self.reset_allowed = set(self.phases)
        if activity:
            self.activity_view = activity
            phase = activity.get('phase')
            # There are finitely many native phase names; arbitrary new names
            # cannot manufacture fresh progress high-water marks.
            if phase in ('rollouts', 'training_evaluation', 'development_evaluation',
                         'initial_reference', 'initial_phases'):
                numbers = tuple(activity.get(k, 0) for k in ('finished_episodes', 'native_ticks'))
                if all(type(n) is int and n >= 0 for n in numbers):
                    prior = self.phases.get(phase, (0, 0))
                    # A committed update permits exactly one real counter reset
                    # per known phase. Seeing a phase name alone grants nothing.
                    if phase in self.reset_allowed and any(a < b for a, b in zip(numbers, prior)):
                        prior = (0, 0)
                        self.phases[phase] = prior
                        self.reset_allowed.remove(phase)
                    if any(a > b for a, b in zip(numbers, prior)):
                        self.last_progress = now
                        self.phases[phase] = tuple(max(a, b) for a, b in zip(numbers, prior))
        if now-self.last_progress > self.stall:
            return 'no_native_or_commit_progress'
        return None


def recovery_action(lane, committed, target, max_recoveries, consecutive):
    if committed >= target:
        lane.update(last_commit=committed, failures=0)
        return 'committed'
    if committed > lane['last_commit']:
        lane['failures'] = 0
    lane['last_commit'] = committed
    lane['failures'] += 1
    if lane['failures'] > consecutive or lane['recoveries'] >= max_recoveries:
        return 'retire'
    lane['recoveries'] += 1
    return 'retry'


def validate_final(outcome, expected):
    scenario = [r for r in outcome.get('bundle_inputs', []) if r.get('role') == 'pipeline_scenario']
    score = outcome.get('score')
    if not (outcome.get('operation') == 'evaluate' and outcome.get('outcome_valid') is True
            and outcome.get('resource_valid') is True
            and all(outcome.get(k) == expected[k] for k in ('policy_sha256', 'seed', 'side'))
            and len(scenario) == 1 and scenario[0]['sha256'] == expected['scenario_sha256']
            and type(score) in (int, float) and math.isfinite(score)
            and ('reward_profile' not in expected or outcome.get('reward_profile') == expected['reward_profile'])
            and type(outcome.get('success')) is bool):
        raise ValueError('invalid or mismatched final evaluation')
    return dict(score=score, success=outcome['success'])


def final_reward_profile(checkpoint, prior_results, bound_profile=None):
    profile = checkpoint.get('config', {}).get('reward_profile')
    if profile not in ('resource_value_v1', 'resource_value_v2', 'resource_value_v3'):
        raise ValueError('final evaluation requires a resource reward profile in the checkpoint')
    # Older schedulers evaluated every final row as V1. Never mix those rows
    # with newly corrected V2/V3 results in a partially finished campaign.
    if bound_profile is not None and bound_profile != profile:
        raise ValueError('final reward profile changed after evaluation started')
    if prior_results and bound_profile is None and profile != 'resource_value_v1':
        raise ValueError('existing final results may use the old V1 contract; start a fresh evaluation rather than mixing reward profiles')
    return profile


class Scheduler:
    def __init__(self, root, manifest, clock=None, wall=None, factory=OwnedProcess):
        self.root, self.manifest = Path(root), manifest
        self.controls = manifest['controls']
        self.clock, self.wall = clock or fixed.make_awake_clock(), wall or time.time
        self.factory, self.running = factory, {}
        self.lane_manifests = [fixed.read(Path(lane['root'])/'manifest.json') for lane in manifest['lanes']]
        self.lock = OutputLock(self.root/'scheduler.lock')
        try:
            self.journal = Journal(self.root)
            self.state = copy.deepcopy(self.journal.state) if self.journal.state else dict(
                attempts=0, episodes=0, training_attempts=0, training_episodes=0,
                pending={}, started_wall=self.wall(), terminal=False, blocked=None,
                lanes=[dict(stage='reserve', run=None, startups=0, last_commit=0,
                    failures=0, recoveries=0, gate=False, snapshot={}, training_reason=None,
                    final_results={}, final_attempts={}, final_failed=[], retry_at=0)
                    for _ in manifest['lanes']])
            if self.journal.state is None:
                self.save('initialized')
            self.next_status = self.next_resource = self.next_review = 0
            self.loop_sequence = 0
            self.pause = pause_control.PauseController(self.root, self.clock, epoch=self.wall)
            self.pause_mark = (self.clock(), self.wall())
            self.resume_review = False
            # The guardian proves its previous tree empty before restarting us.
            for job in list(self.state['pending'].values()):
                self.finish(job, 'scheduler_interrupted')
        except BaseException:
            self.lock.close()
            raise

    def save(self, event, **fields):
        self.journal.commit(self.state, event, **fields)

    def cancel(self, identity, owned, reason):
        """Terminate one owned tree. A suspended tree is killed directly, never resumed first."""
        owned.stop()
        self.pause.forget(identity, reason)

    def lane_root(self, index):
        return Path(self.manifest['lanes'][index]['root'])

    def checkpoint(self, index):
        lane = self.state['lanes'][index]
        if not lane['run']:
            return None
        path = Path(lane['run'])/'checkpoint.json'
        if not path.exists():
            return None
        value = fixed.read(path)
        count = value.get('completed_iterations')
        required = ('actor', 'best_actor', 'critic', 'actor_optimizer', 'critic_optimizer', 'rng', 'config')
        if (type(count) is not int or not 0 <= count <= self.controls['iterations']
                or any(k not in value for k in required)):
            raise ValueError('invalid committed checkpoint')
        manifest = self.lane_manifests[index]
        identity = value.get('build_identity', {})
        expected = manifest['build_identity']
        if any(identity.get(k) != v for k, v in expected.items() if k != 'stage'):
            raise ValueError('checkpoint build identity changed')
        lane['snapshot'] = {k: value.get(k) for k in ('completed_iterations', 'completed_episodes',
                           'native_ticks', 'best_iteration', 'best_development_score')}
        return value

    def gate(self, index, checkpoint):
        lane = self.state['lanes'][index]
        manifest = self.lane_manifests[index]
        initial_record = fixed.read(Path(lane['run'])/'initial-state.json')
        initial = initial_record['checkpoint']
        if not (initial_record['executable_sha256'] == fixed.sha(manifest['trainer'])
                and initial_record['config_source_sha256'] == fixed.sha(manifest['config'])
                and initial['completed_iterations'] == 0
                and initial['completed_episodes'] == manifest['accounting']['startup']
                and fixed.parameter_bytes(initial['actor']) == fixed.parameter_bytes(fixed.read(manifest['initial_policy']))):
            raise ValueError('invalid fresh initial-state lineage')
        for name in ('actor_optimizer', 'critic_optimizer'):
            optimizer = initial[name]
            if optimizer['step'] != 0 or any(v != 0 for key in ('first_moment', 'second_moment') for v in optimizer[key]):
                raise ValueError('fresh optimizer state was not zero')
        first = None
        with (Path(lane['run'])/'training.jsonl').open() as stream:
            for line in stream:
                row = json.loads(line)
                if row['iteration'] == 1:
                    first = row
                    break
        if first is None or checkpoint['completed_episodes'] != manifest['accounting']['gate']:
            raise ValueError('missing committed first-update accounting')
        proof = fixed.headroom(
            initial,
            checkpoint,
            first,
            max_dev_score_drop=self.controls.get('max_dev_score_drop'),
        )
        fixed.persist(self.lane_root(index)/'headroom-gate.json', proof)
        return proof['passed']

    def stop_training(self, index, reason):
        lane = self.state['lanes'][index]
        lane['training_reason'] = reason
        lane['stage'] = 'ready_final' if lane['gate'] and lane['last_commit'] > 0 else 'failed'

    def finish(self, job, reason):
        index = job['lane']
        lane = self.state['lanes'][index]
        folder = Path(job['folder'])
        result = dict(id=job['id'], lane=index, kind=job['kind'], reason=reason,
                      observations=job.get('observations'), utc=fixed.stamp())
        if job['kind'] == 'train':
            try:
                checkpoint = self.checkpoint(index)
                committed = checkpoint['completed_iterations'] if checkpoint else 0
                if committed > job['target']:
                    raise ValueError('checkpoint passed reserved update target')
                action = recovery_action(lane, committed, job['target'], self.controls['recoveries'],
                                         self.controls['consecutive_recoveries'])
                if action == 'committed':
                    lane['last_commit_awake'] = self.clock()
                    if not lane['gate']:
                        lane['gate'] = self.gate(index, checkpoint)
                        if not lane['gate']:
                            action = 'retire'
                            reason = 'headroom_gate_failed'
                    if action == 'committed':
                        lane['stage'] = 'training'
                        start = (lane.get('last_archive_iteration', 0)//10+1)*10
                        for archived in range(start, committed+1, 10):
                            archive = Path(lane['run'])/'actor-archive'/f'iteration-{archived:06d}.json'
                            if not archive.is_file() or not archive.with_suffix('.metadata.json').is_file():
                                continue
                            digest = __import__('hashlib').sha256(fixed.parameter_bytes(fixed.read(archive))).hexdigest()
                            lane['identical_archives'] = lane.get('identical_archives', 0)+1 if digest == lane.get('last_actor_sha256') else 1
                            lane['last_actor_sha256'] = digest
                            lane['last_archive_iteration'] = archived
                        if committed >= self.controls['iterations']:
                            self.stop_training(index, 'iteration_cap')
                        elif lane.get('identical_archives', 0) >= 3:
                            self.stop_training(index, 'three_identical_archived_actors')
                        elif self.wall() >= self.controls['train_deadline']:
                            self.stop_training(index, 'training_deadline')
                if action == 'retry':
                    if self.wall() >= self.controls['train_deadline']:
                        self.stop_training(index, 'training_deadline')
                    else:
                        lane.update(stage='recovering', retry_at=self.clock()+min(30, 2**lane['failures']))
                elif action == 'retire':
                    self.stop_training(index, reason)
                result.update(action=action, committed_updates=committed, reason=reason)
            except (ValueError, KeyError, TypeError, OSError) as error:
                lane['stage'] = 'failed'
                lane['training_reason'] = 'checkpoint_or_gate_invalid: '+str(error)
                result['validation_error'] = str(error)
        else:
            key = job['final_key']
            try:
                outcome = fixed.read(Path(job['output'])/'result.json')
                if fixed.sha(job['policy']) != job['expected']['policy_sha256']:
                    raise ValueError('frozen final actor changed')
                values = validate_final(outcome, job['expected'])
                lane['final_results'][key] = dict(key=key, **values)
                result['validated'] = True
            except (ValueError, KeyError, TypeError, OSError) as error:
                result['validation_error'] = str(error)
                if lane['final_attempts'][key] >= 1+self.controls['final_retries']:
                    lane['final_failed'].append(key)
        if folder.exists():
            fixed.persist(folder/'receipt.json', result)
        if reason not in ('exited', 'deadline', 'not_started_deadline'):
            self.state['last_error'] = dict(attempt=job['id'], reason=reason, utc=result['utc'])
        self.state['pending'].pop(job['id'])
        self.save('attempt_finished', **result)

    def charge_and_launch(self, job):
        if self.pause.launches_blocked:
            return False  # callers also gate, so nothing was charged or mutated for this job
        # Verification can span an explicit suspension; recheck cutoff afterwards.
        fixed.verify(self.lane_manifests[job['lane']]['pins'])
        if self.wall() >= job['deadline']:
            return False
        reserve(self.state, job, self.manifest['limits'])
        self.save('attempt_reserved', id=job['id'])
        if self.wall() >= job['deadline']:
            self.finish(job, 'not_started_deadline')
            return False
        try:
            environment = dict(os.environ, ACH_TRAIN_ACTIVITY_FILE=job['activity'])
            owned = self.factory(job['argv'], self.root, Path(job['folder']), env=environment, deadline=job['deadline'])
            watch = WorkWatch(Path(job['activity']),
                Path(job['run'])/'checkpoint.json' if job['kind'] == 'train' else None,
                self.clock, self.controls['stall_seconds'], self.controls['attempt_seconds'])
            self.running[job['id']] = (owned, watch)
            return True
        except (OSError, ValueError) as error:
            self.finish(job, 'launch_failed: '+str(error))
            return False

    def job_base(self, index, kind, episodes, deadline):
        identity = f'a{self.state["attempts"]+1:09d}'
        folder = self.root/'attempts'/identity
        return dict(id=identity, lane=index, kind=kind, episodes=episodes, deadline=deadline,
                    folder=str(folder), activity=str(folder/'activity.json'))

    def launch_training(self, index):
        lane, manifest = self.state['lanes'][index], self.lane_manifests[index]
        checkpoint = self.checkpoint(index)
        committed = checkpoint['completed_iterations'] if checkpoint else 0
        if checkpoint:
            target = min(self.controls['iterations'], committed+(1 if not lane['gate'] else self.controls['chunk']))
            argv = [manifest['trainer'], '--gradient-resume', lane['run'], '--iterations', str(target-committed)]
            episodes = (target-committed)*(self.controls['train_cases']+self.controls['development_cases'])
        else:
            lane['run'] = str(self.lane_root(index)/f'learning-{lane["startups"]:03d}')
            lane['startups'] += 1
            target = 1
            argv = [manifest['trainer'], '--gradient-config', manifest['config'], '--out', lane['run'], '--iterations', '1']
            episodes = manifest['accounting']['gate']
        lane['stage'] = 'training'
        job = self.job_base(index, 'train', episodes, self.controls['train_deadline'])
        job.update(argv=argv, target=target, run=lane['run'], from_commit=committed)
        self.charge_and_launch(job)

    def launch_final(self, index, key):
        lane, manifest = self.state['lanes'][index], self.lane_manifests[index]
        checkpoint = self.checkpoint(index)
        profile = final_reward_profile(checkpoint, lane['final_results'], lane.get('final_reward_profile'))
        winner_name = 'research-winner.json' if checkpoint['config'].get('research_only') is True else 'winner.json'
        if lane.get('final_reward_profile') is None:
            lane['final_reward_profile'] = profile
            self.save('final_reward_profile_bound', lane=index, reward_profile=profile)
        final = self.lane_root(index)/'final'
        final.mkdir(exist_ok=True)
        if lane['stage'] == 'ready_final':
            fixed.persist(final/winner_name, checkpoint['best_actor'])
            lane['winner_sha256'] = fixed.sha(final/winner_name)
            lane['stage'] = 'final'
            self.save('winner_frozen', lane=index, sha256=lane['winner_sha256'])
        label, number = key.split('-')[-2:]
        row = manifest['panels']['final'][int(number)]
        policy = manifest['initial_policy'] if label == 'initial' else str(final/winner_name)
        if label == 'winner' and fixed.sha(policy) != lane['winner_sha256']:
            raise ValueError('frozen winner changed')
        job = self.job_base(index, 'final', 1, self.controls['final_deadline'])
        request = dict(schema_version=1, operation='evaluate', policy=policy, scenario=row['path'],
                       seed=row['seed'], side=0, reward_profile=profile)
        path = final/(job['id']+'-request.json')
        fixed.persist(path, request)
        output = final/(job['id']+'-result')
        job.update(final_key=key, policy=policy, output=str(output),
            expected=dict(policy_sha256=fixed.sha(policy), scenario_sha256=row['sha256'], seed=row['seed'], side=0,
                          reward_profile=profile),
            argv=[manifest['trainer'], '--pipeline-job', str(path), '--out', str(output)])
        lane['final_attempts'][key] = lane['final_attempts'].get(key, 0)+1
        self.charge_and_launch(job)

    def summary(self):
        lanes = self.state['lanes']
        updates = sum(lane['last_commit'] for lane in lanes)
        episodes = sum(lane['snapshot'].get('completed_episodes', 0) or 0 for lane in lanes)
        elapsed = max(1, self.wall()-self.state['started_wall'])
        paused = self.pause.paused
        active = 0 if paused else sum(watch.activity_view.get('active_workers', 0) for _, watch in self.running.values())
        return dict(utc=fixed.stamp(), terminal=self.state['terminal'], blocked=self.state['blocked'],
            completed_updates=updates, committed_episodes=episodes, episodes_per_wall_second=episodes/elapsed,
            charged_attempts=self.state['attempts'], charged_episodes=self.state['episodes'],
            active_workers=active, reserved_workers=self.controls['workers'],
            remaining_reserves=sum(lane['stage'] == 'reserve' for lane in lanes),
            recoveries=sum(lane['recoveries'] for lane in lanes),
            last_error=self.state.get('last_error'),
            next_action='terminal receipt available' if self.state['terminal'] else
                        'paused by operator; resume or stop' if paused else
                        'collect native work and recover failed attempts',
            control_state=self.pause.control_state, pause=self.pause.snapshot(),
            suspended_workers=len(self.running) if paused else 0,
            running=[dict(attempt=identity, lane=self.state['pending'][identity]['lane'],
                kind=self.state['pending'][identity]['kind'], phase=watch.activity_view.get('phase'),
                finished_episodes=watch.activity_view.get('finished_episodes'),
                total_episodes=watch.activity_view.get('total_episodes'),
                active_workers=watch.activity_view.get('active_workers', 0),
                suspended=paused, paused_seconds=watch.paused_seconds,
                unchanged_awake_seconds=self.clock()-watch.last_progress)
                for identity, (_, watch) in self.running.items()],
            train_deadline=self.controls['train_deadline'], final_deadline=self.controls['final_deadline'],
            lanes=[dict({k: v for k, v in lane.items() if k not in ('final_results', 'final_attempts')},
                        last_commit_age_awake_seconds=max(0, self.clock()-lane['last_commit_awake'])
                        if 'last_commit_awake' in lane else None) for lane in lanes], promotion=False)

    def heartbeat(self):
        self.loop_sequence += 1
        fixed.persist(self.root/'scheduler-heartbeat.json', dict(pid=os.getpid(), loop_sequence=self.loop_sequence,
            loop_awake=self.clock(), utc=fixed.stamp(), terminal=self.state['terminal'],
            control_state=self.pause.control_state))

    def report(self):
        if self.state['terminal']:
            self.pause.close()
        now, wall = self.clock(), self.wall()
        pause = max(0, wall-self.pause_mark[1]-(now-self.pause_mark[0]))
        self.pause_mark = (now, wall)
        self.resume_review |= pause >= 30
        if now >= self.next_status or self.state['terminal']:
            fixed.persist(self.root/'status.json', self.summary())
            self.next_status = now+10
        if now >= self.next_review or self.resume_review:
            with (self.root/'health-reviews.jsonl').open('ab') as stream:
                stream.write(json.dumps(self.summary(), sort_keys=True).encode()+b'\n')
                stream.flush()
                os.fsync(stream.fileno())
            self.next_review, self.resume_review = now+1800, False

    def block(self, reason):
        self.state['blocked'] = reason
        for identity, (owned, _) in list(self.running.items()):
            self.cancel(identity, owned, 'campaign_blocked: '+reason)  # cleanup uncertainty propagates; never launch a replacement
            self.running.pop(identity)
            self.finish(self.state['pending'][identity], 'campaign_blocked: '+reason)
        for index, lane in enumerate(self.state['lanes']):
            if lane['stage'] not in ('completed', 'failed', 'unused'):
                lane['stage'] = 'failed'
                lane['training_reason'] = 'campaign_blocked: '+reason
        self.state['terminal'] = True
        self.save('blocked', reason=reason)

    def tick(self):
        if self.state['terminal']:
            self.report()
            self.heartbeat()
            return True
        now = self.clock()
        if now >= self.next_resource:
            if fixed.tree_bytes(self.root) > self.manifest['cap_bytes']:
                self.block('output_cap')
            elif __import__('shutil').disk_usage(self.root).free < self.manifest['min_free_bytes']:
                self.block('disk_floor')
            self.next_resource = now+10
        if self.state['terminal']:
            self.report()
            self.heartbeat()
            return True
        for identity, (owned, watch) in list(self.running.items()):
            job = self.state['pending'][identity]
            reason = None
            code = owned.poll()
            if code is not None:
                reason = 'exited' if code == 0 else 'process_failed'
            elif self.wall() >= job['deadline']:
                reason = 'deadline'  # absolute cutoffs keep running while paused
            elif self.pause.paused:
                reason = None  # explicit pause is not evidence of a hung attempt
            else:
                reason = watch.poll()
            if reason:
                watch.account_pause()
                job['observations'] = dict(max_no_progress_seconds=watch.max_gap,
                                           awake_seconds=self.clock()-watch.started,
                                           paused_seconds=watch.paused_seconds)
                self.cancel(identity, owned, reason)
                self.running.pop(identity)
                self.finish(job, reason)
        if self.wall() >= self.controls['train_deadline']:
            for index, lane in enumerate(self.state['lanes']):
                if lane['stage'] == 'reserve':
                    lane['stage'] = 'unused'
                elif lane['stage'] in ('training', 'recovering'):
                    self.stop_training(index, 'training_deadline')
        if self.wall() >= self.controls['final_deadline']:
            self.block('absolute_deadline')
            self.report()
            self.heartbeat()
            return True
        previous_control = self.pause.control_state
        try:
            self.pause.service(self.running)
        except pause_control.PauseFault as error:
            self.block('pause_fault: '+str(error))  # fail closed; trees are terminated, never resumed
        else:
            if self.pause.stop_pending:
                self.block('operator_stop')
        if self.state['terminal']:
            self.report()
            self.heartbeat()
            return True
        if self.pause.control_state != previous_control:
            self.next_status = 0
        training = [job['lane'] for job in self.state['pending'].values() if job['kind'] == 'train']
        if self.wall() < self.controls['train_deadline'] and not self.pause.launches_blocked:
            active = [i for i, lane in enumerate(self.state['lanes']) if lane['stage'] in ('training', 'recovering')]
            reserves = [i for i, lane in enumerate(self.state['lanes']) if lane['stage'] == 'reserve']
            candidates = active + reserves[:max(0, self.controls['slots'] - len(active))]
            for index in candidates:
                if len(training) >= self.controls['slots']:
                    break
                lane = self.state['lanes'][index]
                if index in training or lane['retry_at'] > self.clock():
                    continue
                try:
                    self.launch_training(index)
                except (ValueError, KeyError) as error:
                    # Invalid frozen input/budget is global, not an excuse to sample another lane.
                    self.block('launch_validation: '+str(error))
                    break
                training = [job['lane'] for job in self.state['pending'].values() if job['kind'] == 'train']
        # Final outcomes cannot influence reserve activation. Defer finals until
        # no optimization remains or its wall deadline has arrived.
        optimization_remains = any(lane['stage'] in ('reserve', 'training', 'recovering') for lane in self.state['lanes'])
        if not optimization_remains and not self.state['terminal']:
            for index, lane in enumerate(self.state['lanes']):
                if lane['stage'] not in ('ready_final', 'final'):
                    continue
                keys = [f'final-{label}-{i:02d}' for label in ('initial', 'winner')
                        for i in range(self.controls['final_cases'])]
                for key in keys:
                    if self.pause.launches_blocked or len(self.running) >= self.controls['workers']:
                        break
                    pending = any(job['lane'] == index and job.get('final_key') == key for job in self.state['pending'].values())
                    if key not in lane['final_results'] and key not in lane['final_failed'] and not pending:
                        self.launch_final(index, key)
                if not any(job['lane'] == index for job in self.state['pending'].values()) and all(
                        key in lane['final_results'] or key in lane['final_failed'] for key in keys):
                    values = list(lane['final_results'].values())
                    comparison = fixed.final_comparison(values, self.controls['final_cases']) if not lane['final_failed'] else None
                    fixed.persist(self.lane_root(index)/'final/summary.json', dict(results=values,
                        comparison=comparison, failed_keys=lane['final_failed'], promotion=False))
                    lane['stage'] = 'completed' if comparison is not None else 'failed'
                    self.save('lane_final', lane=index, complete=comparison is not None)
        if not self.running and all(lane['stage'] in ('completed', 'failed', 'unused') for lane in self.state['lanes']):
            self.state['terminal'] = True
            self.save('terminal')
        self.report()
        # Renew only AFTER a complete scheduler turn, never from a reporting thread.
        self.heartbeat()
        return self.state['terminal']

    def run(self):
        try:
            while not self.tick():
                time.sleep(.5)
            return completion_code(self.state)
        finally:
            try:
                for identity, (owned, _) in list(self.running.items()):
                    self.cancel(identity, owned, "scheduler_shutdown")
            finally:
                self.pause.close()
                self.lock.close()


def completion_code(state):
    normal = ('iteration_cap', 'training_deadline', 'three_identical_archived_actors', None)
    return 0 if (not state['blocked'] and any(lane['stage'] == 'completed' for lane in state['lanes'])
                 and all(lane['stage'] != 'failed' and lane['training_reason'] in normal
                         for lane in state['lanes'])) else 2
