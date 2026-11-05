"""Supervise the unchanged frozen campaign; native consumed slots never retry."""
import argparse
import datetime
import json
import os
from pathlib import Path
import re
import subprocess
import time


def _status(path,value):
    temporary=path.with_suffix('.tmp')
    temporary.write_text(json.dumps(value,indent=2)+'\n',encoding='utf-8')
    for attempt in range(8):
        try:
            os.replace(temporary,path)
            return
        except PermissionError as exc:
            if getattr(exc,'winerror',None) not in (5,32,33) or attempt==7:
                raise
            time.sleep(.05*(attempt+1))


def run_supervised(command,output,working_directory,*,max_restarts=3,retry_delay=1):
    if (not command or any(not isinstance(v,str) or not v for v in command)
            or type(max_restarts) is not int or not 0<=max_restarts<=5 or retry_delay<0):
        raise ValueError('explicit command and bounded restart policy required')
    output=Path(output).resolve();output.mkdir(parents=True,exist_ok=False)
    working_directory=Path(working_directory).resolve()
    status=dict(state='starting',command=command,working_directory=str(working_directory),
                max_restarts=max_restarts,attempts=0,
                note='Only the campaign process restarts with --resume. Previously registered native slots remain consumed.')
    _status(output/'status.json',status)
    for attempt in range(1,max_restarts+2):
        stdout_path=output/f'attempt-{attempt:02}.stdout.txt'
        stderr_path=output/f'attempt-{attempt:02}.stderr.txt'
        with stdout_path.open('xb') as stdout,stderr_path.open('xb') as stderr:
            child=subprocess.Popen(command,cwd=working_directory,stdout=stdout,stderr=stderr)
            status.update(state='running',attempts=attempt,runner_pid=child.pid,
                          started_utc=datetime.datetime.now(datetime.timezone.utc).isoformat())
            _status(output/'status.json',status)
            try:
                code=child.wait()
            except BaseException:
                # This wrapper is launched hidden for unattended work. Preserve
                # the child identity if the wrapper itself is interrupted.
                status.update(state='supervisor_interrupted',runner_pid=child.pid)
                _status(output/'status.json',status)
                raise
        status.update(returncode=code,ended_utc=datetime.datetime.now(datetime.timezone.utc).isoformat())
        if code==0:
            status['state']='runner_completed';_status(output/'status.json',status);return status
        tail=stderr_path.read_text(encoding='utf-8',errors='replace')[-16384:]
        progress_lock=('PermissionError' in tail and 'progress.json' in tail
                       and re.search(r'WinError (5|32|33)\b',tail) is not None)
        if not progress_lock or attempt==max_restarts+1:
            status.update(state='needs_attention',reason='non-progress failure or bounded progress-lock restarts exhausted',stderr_tail=tail)
            _status(output/'status.json',status);return status
        status.update(state='restarting_after_progress_lock',reason=tail)
        _status(output/'status.json',status)
        time.sleep(retry_delay)
    raise AssertionError('unreachable supervisor state')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--launch',type=Path,required=True,help='JSON containing explicit command and working_directory.')
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--max-restarts',type=int,default=3)
    args=parser.parse_args();launch=json.loads(args.launch.read_text(encoding='utf-8-sig'))
    result=run_supervised(launch['command'],args.output,launch['working_directory'],max_restarts=args.max_restarts)
    raise SystemExit(0 if result['state']=='runner_completed' else 1)


if __name__=='__main__':main()
