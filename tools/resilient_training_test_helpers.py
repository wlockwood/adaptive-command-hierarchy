"""Checked-in fake native boundary for scheduler tests; never imported by production."""
import copy
from pathlib import Path

import overnight_fixed_training as fixed
from resilient_training import budgets


def fixture(root, lanes=2, iterations=3):
    controls = dict(slots=1, reserves=lanes-1, workers=2, workers_per_lane=2, iterations=iterations,
        chunk=1, recoveries=3, consecutive_recoveries=2, scheduler_recoveries=2,
        final_retries=1, train_cases=2, development_cases=1, final_cases=1,
        train_deadline=259200., final_deadline=262800., stall_seconds=300.,
        attempt_seconds=600., lease_seconds=60.)
    rows = []
    trainer = root/'trainer.fake'
    trainer.write_text('fake trainer')
    policy = root/'initial.json'
    fixed.persist(policy, dict(parameters=[0.]))
    for index in range(lanes):
        folder = root/'lanes'/f'lane-{index:02d}'
        folder.mkdir(parents=True)
        case = folder/'case.json'
        config = folder/'config.json'
        fixed.persist(case, dict(index=index))
        fixed.persist(config, dict(initial_policy=str(policy), side=0, reward_profile='resource_value_v1'))
        manifest = dict(pins={}, trainer=str(trainer), config=str(config), initial_policy=str(policy),
            build_identity={}, panels={'final': [dict(path=str(case), sha256=fixed.sha(case), seed=7)]},
            accounting=fixed.accounting(2, 1, 1, iterations))
        fixed.persist(folder/'manifest.json', manifest)
        rows.append(dict(root=str(folder)))
    return dict(controls=controls, lanes=rows, limits=budgets(train=2, development=1, final=1,
        iterations=iterations, chunk=1, lanes=lanes, recoveries=3, final_retries=1),
        cap_bytes=10**9, min_free_bytes=0)


class FakeOwned:
    starts = []
    modes = {}

    def __init__(self, argv, cwd, folder, **kwargs):
        self.cleaned = False
        self.folder = Path(folder)
        self.folder.mkdir(parents=True)
        self.argv = argv
        self.starts.append(self)
        self.code = 0
        mode = next((value for key, value in self.modes.items() if any(key in str(a) for a in argv)), None)
        if mode == 'hang':
            self.code = None
            return
        if mode == 'fail':
            self.code = 1
            return
        if '--pipeline-job' in argv:
            request = fixed.read(argv[argv.index('--pipeline-job')+1])
            output = Path(argv[argv.index('--out')+1])
            output.mkdir()
            fixed.persist(output/'result.json', dict(operation='evaluate', policy_sha256=fixed.sha(request['policy']),
                seed=request['seed'], side=request['side'], score=100., success=True, reward_profile=request['reward_profile'],
                outcome_valid=True, resource_valid=True,
                bundle_inputs=[dict(role='pipeline_scenario', sha256=fixed.sha(request['scenario']))]))
            return
        if '--gradient-config' in argv:
            run = Path(argv[argv.index('--out')+1])
            run.mkdir()
            configpath = Path(argv[argv.index('--gradient-config')+1])
            config = fixed.read(configpath)
            checkpoint = dict(completed_iterations=0, completed_episodes=5, native_ticks=100,
                best_iteration=0, best_development_score=100., build_identity={}, config=config,
                actor=dict(parameters=[0.]), best_actor=dict(parameters=[0.]), critic={}, rng={'state': 1},
                actor_optimizer=dict(step=0, first_moment=[0.], second_moment=[0.]),
                critic_optimizer=dict(step=0, first_moment=[0.], second_moment=[0.]))
            fixed.persist(run/'initial-state.json', dict(checkpoint=copy.deepcopy(checkpoint),
                executable_sha256=fixed.sha(argv[0]), config_source_sha256=fixed.sha(configpath)))
        else:
            run = Path(argv[argv.index('--gradient-resume')+1])
            checkpoint = fixed.read(run/'checkpoint.json')
        checkpoint['completed_iterations'] += int(argv[argv.index('--iterations')+1])
        checkpoint['completed_episodes'] += 3
        checkpoint['actor']['parameters'] = [float(checkpoint['completed_iterations'])]
        checkpoint['actor_optimizer']['step'] += 1
        row = dict(iteration=checkpoint['completed_iterations'], actor_advantage=dict(eligible=3, raw_nonzero=2))
        with (run/'training.jsonl').open('a') as stream:
            import json
            stream.write(json.dumps(row)+'\n')
        fixed.persist(run/'checkpoint.json', checkpoint)
        if mode == 'crash_after_commit':
            self.code = 1

    def poll(self):
        return self.code

    def stop(self):
        self.cleaned = True


def reset():
    FakeOwned.starts = []
    FakeOwned.modes = {}
