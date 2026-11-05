"""Bounded, single-writer scheduling state for the hybrid experiment."""
import copy
import hashlib
import json

LEGACY_SAMPLING='legacy_first_completed_v1'
COHORT_SAMPLING='preselected_cohort_v1'
HALT_POLICY='halt_pipeline_v1'
RETIRE_POLICY='retire_cohort_v1'
FAILURE_POLICIES=(HALT_POLICY,RETIRE_POLICY)
HISTORY_LIMIT=64


class SlotBudget:
    def __init__(self,limits):
        if not limits or any(type(v)!=int or v<0 for v in limits.values()) or not 1<=sum(limits.values())<=32:
            raise ValueError('worker budgets must total 1..32 slots')
        self.limits=dict(limits);self.jobs={}
    def used(self,branch=None):return sum(cost for owner,cost in self.jobs.values() if branch is None or owner==branch)
    def free(self,branch):return self.limits[branch]-self.used(branch)
    def acquire(self,job,branch,cost=1):
        if job in self.jobs or branch not in self.limits or type(cost)!=int or cost<1 or cost>self.free(branch):
            raise ValueError('duplicate job or worker budget exhausted')
        self.jobs[job]=(branch,cost)
    def release(self,job):del self.jobs[job]


class PipelineQueue:
    def __init__(self,snapshot,snapshot_hash,target=32):
        if type(target)!=int or not 2<=target<=128:raise ValueError('update requires 2..128 completed matches')
        self.state=dict(version=0,snapshot=str(snapshot),snapshot_sha256=snapshot_hash,target=target,ready=[],
                        updating=None,updates=0,used_episodes=0,used_ticks=0,completed_matches=0,discarded_experiences=0)
    @classmethod
    def from_state(cls,state):
        obj=cls(state['snapshot'],state['snapshot_sha256'],state['target']);obj.state=copy.deepcopy(state)
        if len(obj.state['ready'])>2*obj.state['target']:raise ValueError('experience queue exceeds bound')
        if type(obj.state['version'])!=int or obj.state['version']<0:raise ValueError('invalid model version')
        return obj
    def snapshot(self):return copy.deepcopy(self.state)
    def complete(self,job,snapshot_hash,experience,native_ticks):
        if type(native_ticks)!=int or native_ticks<0:raise ValueError('invalid native ticks')
        if any(item['job_id']==job for item in self.state['ready']):raise ValueError('duplicate experience')
        self.state['completed_matches']+=1
        if snapshot_hash!=self.state['snapshot_sha256'] or len(self.state['ready'])>=2*self.state['target']:
            self.state['discarded_experiences']+=1;return False
        self.state['ready'].append(dict(job_id=job,path=str(experience),native_ticks=native_ticks))
        return True
    def can_update(self):return self.state['updating'] is None and len(self.state['ready'])>=self.state['target']
    def begin_update(self):
        if not self.can_update():raise ValueError('update not ready or already active')
        chosen=self.state['ready'][:self.state['target']]
        self.state['updating']=copy.deepcopy(chosen)
        return [item['path'] for item in chosen]
    def commit_update(self,snapshot,snapshot_hash,version):
        selected=self.state['updating']
        if not selected or version!=self.state['version']+1:raise ValueError('unexpected committed model version')
        self.state['discarded_experiences']+=len(self.state['ready'])-len(selected)
        self.state['used_episodes']+=len(selected);self.state['used_ticks']+=sum(item['native_ticks'] for item in selected)
        self.state.update(version=version,snapshot=str(snapshot),snapshot_sha256=snapshot_hash,ready=[],updating=None,
                          updates=self.state['updates']+1)


def digest(value):
    return hashlib.sha256(json.dumps(value,sort_keys=True,separators=(',',':'),allow_nan=False).encode()).hexdigest()


def plain_int(value):return type(value) is int


class CohortQueue(PipelineQueue):
    """Opt-in on-policy sampling over a membership declared before any launch.

    The cohort (case, seed, sampling seed, parent snapshot and actor hashes) is
    frozen by ``open_cohort``. Only that membership can supply the update, in
    member order, so completion time can neither select nor reorder learning
    data. A member may be retried (same identity) up to ``max_attempts`` times;
    after that the whole cohort has permanently failed and is handled by the
    declared failure policy. There is no replacement and no partial update.
    """
    def __init__(self,snapshot,snapshot_hash,target=32,*,actor_sha256,failure_policy=HALT_POLICY,max_attempts=2):
        if failure_policy not in FAILURE_POLICIES:raise ValueError('unknown cohort failure policy')
        if not plain_int(max_attempts) or not 1<=max_attempts<=8:raise ValueError('cohort attempts must be 1..8')
        if not isinstance(actor_sha256,str) or not actor_sha256:raise ValueError('cohort requires the parent actor hash')
        super().__init__(snapshot,snapshot_hash,target)
        self.state.update(sampling=COHORT_SAMPLING,actor_sha256=actor_sha256,failure_policy=failure_policy,max_attempts=max_attempts,
            cohort_index=0,cohort=None,cohort_history=[],
            cohort_totals=dict(opened=0,consumed=0,failed=0,retired=0,stale_refusals=0,interrupted_attempts=0))
    @classmethod
    def from_state(cls,state):
        if state.get('sampling')!=COHORT_SAMPLING:raise ValueError('state is not a preselected-cohort queue')
        obj=cls(state['snapshot'],state['snapshot_sha256'],state['target'],actor_sha256=state['actor_sha256'],
                failure_policy=state['failure_policy'],max_attempts=state['max_attempts'])
        obj.state=copy.deepcopy(state)
        if len(obj.state['ready'])>obj.state['target']:raise ValueError('experience queue exceeds cohort bound')
        if type(obj.state['version'])!=int or obj.state['version']<0:raise ValueError('invalid model version')
        if obj.state['cohort'] is not None:obj.verify_cohort()
        return obj
    # --- identities -----------------------------------------------------
    @staticmethod
    def _identity(row,parent,cohort_index):return digest(dict(row,parent=parent,cohort_index=cohort_index))
    def verify_cohort(self):
        cohort=self.state['cohort'];members=cohort['members']
        if len(members)!=self.state['target'] or set(cohort['progress'])!={m['member_id'] for m in members}:
            raise ValueError('declared cohort membership changed')
        for row in members:
            body={k:v for k,v in row.items() if k!='identity_sha256'}
            if row['identity_sha256']!=self._identity(body,cohort['parent'],cohort['index']):raise ValueError('declared cohort member identity changed')
        if cohort['cohort_sha256']!=digest(dict(schema_version=1,index=cohort['index'],parent=cohort['parent'],
                members=[m['identity_sha256'] for m in members])):raise ValueError('declared cohort identity changed')
    def open_cohort(self,members,now=None):
        s=self.state
        if s['cohort'] is not None or s['updating'] is not None:raise ValueError('a cohort is already open or an update is active')
        if len(members)!=s['target']:raise ValueError('cohort must declare exactly the update size')
        index=s['cohort_index']
        parent=dict(version=s['version'],snapshot=s['snapshot'],snapshot_sha256=s['snapshot_sha256'],actor_sha256=s['actor_sha256'])
        frozen=[];seen=set()
        for i,member in enumerate(members):
            for key in ('scenario','scenario_sha256'):
                if not isinstance(member.get(key),str) or not member[key]:raise ValueError('cohort member needs '+key)
            for key in ('seed','sampler_seed'):
                if not plain_int(member.get(key)):raise ValueError('cohort member needs integer '+key)
            key=(member['scenario'],member['seed'],member['sampler_seed'])
            if key in seen:raise ValueError('duplicate cohort member identity')
            seen.add(key)
            row=dict(index=i,member_id=f'c{index:06d}-m{i:03d}',scenario=member['scenario'],scenario_sha256=member['scenario_sha256'],
                     seed=member['seed'],sampler_seed=member['sampler_seed'])
            row['input_sha256']=copy.deepcopy(member.get('input_sha256',{member['scenario']:member['scenario_sha256']}))
            if not isinstance(row['input_sha256'],dict) or row['input_sha256'].get(row['scenario'])!=row['scenario_sha256']:
                raise ValueError('cohort input hashes must bind the scenario')
            row['identity_sha256']=self._identity(row,parent,index);frozen.append(row)
        s['cohort']=dict(index=index,parent=parent,members=frozen,
            cohort_sha256=digest(dict(schema_version=1,index=index,parent=parent,members=[m['identity_sha256'] for m in frozen])),
            status='collecting',opened_at=now,completed_at=None,failure=None,
            progress={m['member_id']:dict(status='pending',attempts=0,interruptions=0,running_job=None,jobs=[],attempt_log=[],
                                           experience=None,native_ticks=None,result_job=None,unused=False) for m in frozen})
        s['cohort_totals']['opened']+=1
        return copy.deepcopy(s['cohort'])
    # --- member lifecycle -----------------------------------------------
    def _find(self,job):
        cohort=self.state['cohort']
        if cohort is not None:
            for member_id,progress in cohort['progress'].items():
                if job in progress['jobs']:return member_id,progress
        raise ValueError('job is not a member attempt of the declared cohort')
    def collecting(self):return self.state['cohort'] is not None and self.state['cohort']['status']=='collecting'
    def next_launchable(self):
        if not self.collecting():return None
        cohort=self.state['cohort']
        for row in cohort['members']:
            if cohort['progress'][row['member_id']]['status']=='pending':return copy.deepcopy(row)
        return None
    def launch_member(self,member_id,job,now=None):
        cohort=self.state['cohort']
        if not self.collecting() or member_id not in cohort['progress']:raise ValueError('member is not launchable')
        progress=cohort['progress'][member_id]
        if progress['status']!='pending' or any(job in p['jobs'] for p in cohort['progress'].values()):
            raise ValueError('member already launched or job id reused')
        progress.update(status='running',attempts=progress['attempts']+1,running_job=job)
        progress['jobs'].append(job);progress['attempt_log'].append(dict(job_id=job,started_at=now,ended_at=None,outcome=None))
    def _end(self,progress,outcome,now,reason=None):
        entry=progress['attempt_log'][-1];entry.update(ended_at=now,outcome=outcome)
        if reason is not None:entry['reason']=str(reason)[:300]
        progress['running_job']=None
    def _cancel_pending(self):
        for progress in self.state['cohort']['progress'].values():
            if progress['status']=='pending':progress['status']='cancelled'
    def _failed_attempt(self,member_id,reason,now):
        cohort=self.state['cohort'];progress=cohort['progress'][member_id]
        if cohort['status']=='failed':
            progress['status']='failed' if progress['attempts']>=self.state['max_attempts'] else 'cancelled';return
        if progress['attempts']<self.state['max_attempts']:progress['status']='pending';return
        progress['status']='failed'
        cohort.update(status='failed',failure=dict(member_id=member_id,reason=str(reason)[:300],attempts=progress['attempts'],at=now))
        self.state['cohort_totals']['failed']+=1;self._cancel_pending()
    def complete(self,job,snapshot_hash,experience,native_ticks,now=None):
        if type(native_ticks)!=int or native_ticks<0:raise ValueError('invalid native ticks')
        member_id,progress=self._find(job);cohort=self.state['cohort']
        if progress['running_job']!=job:raise ValueError('duplicate or superseded cohort result')
        if snapshot_hash!=cohort['parent']['snapshot_sha256']:
            # Off-policy data is refused and the attempt is charged; membership never changes.
            self.state['cohort_totals']['stale_refusals']+=1
            self._end(progress,'stale_refused',now,'result is not from the cohort parent snapshot')
            self._failed_attempt(member_id,'stale snapshot result',now);return False
        self._end(progress,'complete',now)
        progress.update(status='complete',experience=str(experience),native_ticks=native_ticks,result_job=job)
        self.state['completed_matches']+=1
        if cohort['status']=='failed':progress['unused']=True;return False
        self.state['ready']=[dict(job_id=p['result_job'],path=p['experience'],native_ticks=p['native_ticks'])
            for row in cohort['members'] for p in [cohort['progress'][row['member_id']]] if p['status']=='complete']
        if all(p['status']=='complete' for p in cohort['progress'].values()):cohort.update(status='complete',completed_at=now)
        return True
    def is_unused(self,job):
        """True for a completed result held by a failed cohort; its disposition belongs to the cohort failure policy."""
        try:member_id,progress=self._find(job)
        except ValueError:return False
        return progress['unused'] and progress['result_job']==job
    def fail(self,job,reason,now=None):
        member_id,progress=self._find(job)
        if progress['running_job']!=job:raise ValueError('duplicate or superseded cohort failure')
        self._end(progress,'failed',now,reason);self._failed_attempt(member_id,reason,now)
    def release(self,job,now=None):
        """Return an interrupted attempt (controller stop, no child exit) to its member without charging it."""
        member_id,progress=self._find(job)
        if progress['running_job']!=job:raise ValueError('duplicate or superseded cohort release')
        self._end(progress,'interrupted',now);progress['attempts']-=1;progress['interruptions']+=1
        self.state['cohort_totals']['interrupted_attempts']+=1
        progress['status']='cancelled' if self.state['cohort']['status']=='failed' else 'pending'
    def release_unowned(self,owned_jobs,now=None):
        cohort=self.state['cohort'];released=[]
        if cohort is None:return released
        for progress in cohort['progress'].values():
            job=progress['running_job']
            if job is not None and job not in owned_jobs:self.release(job,now);released.append(job)
        return released
    # --- learner --------------------------------------------------------
    def can_update(self):
        cohort=self.state['cohort']
        return self.state['updating'] is None and cohort is not None and cohort['status']=='complete'
    def commit_update(self,snapshot,snapshot_hash,version,*,actor_sha256):
        if not isinstance(actor_sha256,str) or not actor_sha256:raise ValueError('cohort update requires the new actor hash')
        cohort=self.state['cohort']
        if cohort is None or cohort['status']!='complete':raise ValueError('unexpected committed model version')
        super().commit_update(snapshot,snapshot_hash,version)
        self.state['actor_sha256']=actor_sha256;self.state['cohort_totals']['consumed']+=1
        self._close(cohort,'consumed',None)
    def _close(self,cohort,disposition,now):
        self.state['cohort_history'].append(self._summary(cohort,disposition,now))
        del self.state['cohort_history'][:-HISTORY_LIMIT]
        self.state['cohort']=None;self.state['cohort_index']+=1
    # --- failure disposition ---------------------------------------------
    def halted(self):
        cohort=self.state['cohort']
        return cohort is not None and cohort['status']=='failed' and self.state['failure_policy']==HALT_POLICY
    def drained(self):
        cohort=self.state['cohort']
        return cohort is None or all(p['running_job'] is None for p in cohort['progress'].values())
    def close_failed(self,now=None):
        """retire_cohort_v1: once its children have exited, discard the failed cohort whole and return its experience paths."""
        cohort=self.state['cohort']
        if cohort is None or cohort['status']!='failed' or self.state['failure_policy']!=RETIRE_POLICY or not self.drained():return None
        paths=[p['experience'] for row in cohort['members'] for p in [cohort['progress'][row['member_id']]] if p['status']=='complete']
        self.state['discarded_experiences']+=len(paths);self.state['ready']=[]
        self.state['cohort_totals']['retired']+=1;self._close(cohort,'retired_failed',now)
        return paths
    # --- reporting ------------------------------------------------------
    def _summary(self,cohort,disposition,now):
        counts={}
        for p in cohort['progress'].values():counts[p['status']]=counts.get(p['status'],0)+1
        spans=[]
        for row in cohort['members']:
            log=cohort['progress'][row['member_id']]['attempt_log']
            if log and log[-1]['ended_at'] is not None and log[0]['started_at'] is not None:spans.append(log[-1]['ended_at']-log[0]['started_at'])
        return dict(index=cohort['index'],cohort_sha256=cohort['cohort_sha256'],parent_version=cohort['parent']['version'],
            disposition=disposition,members=len(cohort['members']),member_status=counts,failure=cohort['failure'],
            attempts=sum(p['attempts'] for p in cohort['progress'].values()),opened_at=cohort['opened_at'],closed_at=now,
            member_wall_seconds=dict(min=min(spans) if spans else None,max=max(spans) if spans else None))
    def report(self,now=None):
        s=self.state;cohort=s['cohort']
        base=dict(sampling=COHORT_SAMPLING,failure_policy=s['failure_policy'],max_attempts=s['max_attempts'],
                  cohort_index=s['cohort_index'],totals=dict(s['cohort_totals']),recent=s['cohort_history'][-4:])
        if cohort is None:return dict(base,cohort=None,waiting_on=None)
        progress=cohort['progress'];ids=lambda status:[m for m,p in progress.items() if p['status']==status]
        def age(p):
            log=p['attempt_log'];start=log[-1]['started_at'] if log else None
            return None if now is None or start is None else max(0,now-start)
        running=ids('running');waiting=None
        if cohort['status']=='collecting' and (running or ids('pending')):waiting='members'
        elif cohort['status']=='complete':waiting='learner'
        return dict(base,cohort=dict(index=cohort['index'],status=cohort['status'],cohort_sha256=cohort['cohort_sha256'],
            parent_version=cohort['parent']['version'],size=len(cohort['members']),complete=len(ids('complete')),
            pending_ids=ids('pending'),running=[dict(member_id=m,job_id=progress[m]['running_job'],attempt=progress[m]['attempts'],
                running_seconds=age(progress[m])) for m in running],failed_ids=ids('failed'),cancelled_ids=ids('cancelled'),
            retried_ids=[m for m,p in progress.items() if p['attempts']+p['interruptions']>1],
            opened_at=cohort['opened_at'],failure=cohort['failure']),waiting_on=waiting)


def queue_from_state(state):
    """Dispatch a persisted pipeline queue; states without a sampling key are always the legacy queue."""
    if state.get('sampling') is None:return PipelineQueue.from_state(state)
    if state['sampling']==COHORT_SAMPLING:return CohortQueue.from_state(state)
    raise ValueError('unknown pipeline sampling mode')
