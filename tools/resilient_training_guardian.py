"""Small outer watchdog; replacement requires proven owned-tree cleanup."""
from __future__ import annotations

import json
import os
from pathlib import Path
import sys
import time

import overnight_fixed_training as fixed
from resilient_training_process import OwnedProcess, loop_lease_expired
from resilient_training_scheduler import optional, completion_code
from resilient_training_state import Journal, OutputLock


def scheduler_fault(code, heartbeat, native_pid, *, now, started, lease):
    if code is not None:
        return 'scheduler_exit_'+str(code)
    if heartbeat and heartbeat.get('pid') == native_pid:
        if loop_lease_expired(heartbeat, now, lease):
            return 'scheduler_loop_lease'
    elif now-started > lease*3:
        return 'scheduler_boot_timeout'
    return None


def terminal_recovery_status(authority, previous):
    result = dict(previous or {})
    result.update(utc=fixed.stamp(), terminal=True, blocked=authority['blocked'], active_workers=0,
        completed_updates=sum(lane['last_commit'] for lane in authority['lanes']),
        committed_episodes=sum(lane['snapshot'].get('completed_episodes', 0) or 0 for lane in authority['lanes']),
        charged_attempts=authority['attempts'], charged_episodes=authority['episodes'],
        lanes=authority['lanes'], promotion=False, reconstructed_from='terminal recovery journal')
    return result


def guard(root, manifest, digest, factory=OwnedProcess):
    root = Path(root)
    clock = fixed.make_awake_clock()
    controls = manifest['controls']
    owned = None
    with OutputLock(root/'guardian.lock'), fixed.KeepAwake():
        previous = optional(root/'guardian-state.json')
        if previous and previous.get('running'):
            raise ValueError('prior guardian ended without a cleanup receipt; inspect ownership before manual relaunch')
        count = previous.get('recoveries', 0) if previous else 0
        def publish(**fields):
            fixed.persist(root/'guardian-state.json', dict(utc=fixed.stamp(), recoveries=count, **fields))
        try:
            while time.time() < controls['final_deadline']:
                folder = root/'scheduler-attempts'/f'{count:03d}'
                publish(running=True, next_action='launch_scheduler', pid=os.getpid())
                owned = factory([sys.executable, '-B', str(root/'frozen/scripts/resilient_training.py'),
                    '_scheduler', '--root', str(root), '--contract-sha256', digest], root, folder,
                    deadline=controls['final_deadline'])
                started, fault = clock(), None
                while True:
                    native = optional(folder/'native.json') or {}
                    heartbeat = optional(root/'scheduler-heartbeat.json')
                    code = owned.poll()
                    if code is not None:
                        owned.stop()
                        # A clean process exit alone is never a success receipt.
                        authority = Journal(root).state
                        if authority and authority['terminal']:
                            status = terminal_recovery_status(authority, optional(root/'status.json'))
                            fixed.persist(root/'status.json', status)
                            publish(running=False, terminal=True, status=status, scheduler_exit=code)
                            return completion_code(authority)
                    if time.time() >= controls['final_deadline']:
                        fault = 'absolute_deadline'
                        break
                    fault = scheduler_fault(code, heartbeat, native.get('pid'), now=clock(),
                                            started=started, lease=controls['lease_seconds'])
                    if fault:
                        break
                    time.sleep(.5)
                owned.stop()  # raises on unknown cleanup; never cross this boundary
                owned = None
                with (root/'guardian-events.jsonl').open('ab') as stream:
                    stream.write(json.dumps(dict(utc=fixed.stamp(), reason=fault, recoveries=count,
                        last_heartbeat_control_state=(heartbeat or {}).get('control_state'),
                        cleanup='owned tree confirmed empty')).encode()+b'\n')
                    stream.flush()
                    os.fsync(stream.fileno())
                if fault == 'absolute_deadline' or count >= controls['scheduler_recoveries']:
                    publish(running=False, terminal=True, blocked=fault, next_action='inspect preserved evidence')
                    status = optional(root/'status.json') or {}
                    status.update(terminal=True, blocked=fault, promotion=False, active_workers=0,
                                  utc=fixed.stamp(), guardian_recoveries=count)
                    fixed.persist(root/'status.json', status)
                    return 2
                count += 1
                publish(running=False, next_action='recover_scheduler', reason=fault)
                delay_end = clock()+min(30, 2**count)
                while clock() < delay_end and time.time() < controls['final_deadline']:
                    time.sleep(.25)
            publish(running=False, terminal=True, blocked='absolute_deadline')
            return 2
        except BaseException as error:
            # If cleanup fails, the exception receipt explicitly prevents reuse.
            unknown = False
            if owned:
                try:
                    owned.stop()
                except BaseException as cleanup:
                    unknown = True
                    error = RuntimeError(str(error)+'; tree cleanup unknown: '+str(cleanup))
                owned = None
            publish(running=unknown, terminal=True, blocked=repr(error),
                    ownership='unknown' if unknown else 'owned tree confirmed empty')
            status = optional(root/'status.json') or {}
            status.update(terminal=True, blocked=repr(error), active_workers=None if unknown else 0,
                          ownership='unknown' if unknown else 'owned tree confirmed empty',
                          utc=fixed.stamp(), promotion=False)
            fixed.persist(root/'status.json', status)
            raise error
        finally:
            if owned:
                owned.stop()
