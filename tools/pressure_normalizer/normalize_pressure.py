"""Executable passive real-capture -> public schema-v2 evidence normalizer.

Only the selected actor's own roster/current contacts and native own construction
events feed availability. Referee/opponent actor state never repairs witnesses.
Native HP loss is an independent evaluator outcome channel, not actor evidence.
No simulator/control API is imported. Outputs must be NEW exclusive paths.
"""
from __future__ import annotations
import argparse
import bisect
import copy
import hashlib
import json
import math
from pathlib import Path
import subprocess
import sys

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE))
READER_DIR=HERE if (HERE/'pressure_availability.py').is_file() else HERE.parent
# Staged sibling reader wins; integrated tools/pressure_normalizer finds its
# canonical parent reader. The catalog helper is a separate pure executable.
for ancestor in HERE.parents:
    if (ancestor/'tools/armed_support.py').is_file():
        sys.path.append(str(ancestor/'tools'))
        break
def sha(data):return hashlib.sha256(data).hexdigest()
def ident(v):
    if isinstance(v,bool):raise ValueError('Boolean identity')
    n=int(v)
    if n<=0 or str(n)!=str(v):raise ValueError('noncanonical full identity')
    return n
def pos(v):
    p=[v['x'],v['z']]
    if any(type(x) not in (int,float) or not math.isfinite(x) for x in p):raise ValueError('position')
    return p
def unique(rows,key):
    out={}
    for row in rows:
        k=key(row)
        if k in out:raise ValueError('duplicate identity/tick')
        out[k]=row
    return out

def run_geometry(helper,catalog_path,map_path,model_path,queries):
    """Invoke only the caller-selected pure Cargo binary; pin its consumed bytes."""
    helper=helper.resolve(strict=True)
    if not helper.is_file():raise ValueError('helper must be a regular executable file')
    before=sha(helper.read_bytes())
    process=subprocess.run([str(helper),str(catalog_path),str(map_path),str(model_path)],
        input=''.join(json.dumps(q,allow_nan=False)+'\n' for q in queries),text=True,capture_output=True,timeout=180)
    if sha(helper.read_bytes())!=before:raise ValueError('helper bytes changed during geometry query')
    if process.returncode:raise ValueError('pure helper failed: '+process.stderr)
    outputs=[json.loads(x) for x in process.stdout.splitlines()]
    if len(outputs)!=len(queries):raise ValueError('helper count')
    return outputs,before

class Capture:
    def __init__(self,result,replay,side,job):
        if side not in (0,1):raise ValueError('two-side fixture required')
        self.result,self.replay,self.side=result,replay,side
        self.decisions=unique((d for d in replay['decisions'] if d['side']==side),lambda d:d['tick'])
        self.frames=unique(replay['frames'],lambda f:f['tick'])
        self.siderow=next(s for s in result['sides'] if s['side']==side)
        self.job=unique(self.siderow['jobs'],lambda j:j['job'])[job]
        self.trace=[x['event'] for x in result['construction_trace']['events'] if x['side']==side and x['event']['job']==job]
        self.placed=[e for e in self.trace if isinstance(e['kind'],dict) and 'placed' in e['kind']]
        if len(self.placed)!=1:raise ValueError('one actual placed project required')
        binding=self.placed[0]['kind']['placed']
        if binding!={'project':self.job['project'],'frame':self.job['frame']}:raise ValueError('placed/final job mismatch')
        self.progress=[(e['tick'],e['kind']['progress']) for e in self.trace if isinstance(e['kind'],dict) and 'progress' in e['kind']]
        if not self.progress or any(x['project']!=self.job['project'] for _,x in self.progress):raise ValueError('project progress identity')
        self.progress.sort(key=lambda x:x[0]);self.progress_ticks=[t for t,_ in self.progress]
        self.terminals=[(e['tick'],kind) for e in self.trace if isinstance(e['kind'],dict) for kind in ('canceled','completed','lost') if kind in e['kind'] and e['kind'][kind].get('project')==self.job['project']]
        if len(self.terminals)>1:raise ValueError('conflicting project terminals')
        self.acks={}
        self.issued_ids=set()
        for tick,d in self.decisions.items():
            for issued in d['issued']:
                value=ident(issued['id'])
                if value in self.issued_ids:raise ValueError('duplicate issued ProposalId')
                self.issued_ids.add(value)
            for ack in d.get('feedback',{}).get('commands',[]):
                self.acks.setdefault(ident(ack['proposal']),[]).append((tick,ack))

    def actor(self,tick):
        frame=self.frames[tick]
        rows=[a for a in frame['actors'] if a['side']==self.side]
        if len(rows)!=1:raise ValueError('exact current selected actor required')
        return rows[0]

    def token(self,d,unit):
        rows=[x for x in d['ownership'] if ident(x['unit'])==unit]
        if len(rows)!=1:return None
        return dict(builder_owner=ident(rows[0]['owner']),builder_epoch=ident(rows[0]['epoch']))

    def native_receipts(self):
        """Actual proposal/token/feedback joins; acceptance never means arrival."""
        receipts=[];builder=ident(self.job['builder'])
        for tick,d in sorted(self.decisions.items()):
            if tick<self.placed[0]['tick']:continue
            token=self.token(d,builder)
            for issued in d['issued']:
                cmd=issued['command'];kind=cmd['kind']
                if kind not in ('cancel_construction','cancel_orders','combat_intent'):continue
                if ident(cmd.get('builder',cmd.get('unit')))!=builder:continue
                if kind=='cancel_construction' and (ident(cmd['job'])!=self.job['job'] or ident(cmd['project'])!=self.job['project']):continue
                proposal=ident(issued['id']);matches=self.acks.get(proposal,[])
                bound=token is not None and token==dict(builder_owner=ident(issued['owner']),builder_epoch=ident(issued['epoch']))
                applied=None
                if len(matches)==1:
                    at,ack=matches[0]
                    if (bound and ident(ack['proposal'])==proposal and ack['accepted'] is True and tick<at<=issued['valid_until']
                            and self.token(self.decisions[at],builder)==token):applied=at
                receipts.append(dict(proposal=proposal,issue_tick=tick,kind=kind,unit=builder,
                    job=self.job['job'],project=self.job['project'],frame=self.job['frame'],
                    token=token,issued=copy.deepcopy(issued),feedback=copy.deepcopy(matches),
                    exact_native_acceptance=applied is not None,applied_tick=applied,
                    physical_arrival='unknown',zero_velocity='unknown'))
        return receipts

    def episode(self,tick,target,contract,catalog,model_sha,map_sha):
        d=self.decisions[tick];actor=self.actor(tick)
        units=unique(actor['units'],lambda u:ident(u['id']))
        frame,builder=ident(self.job['frame']),ident(self.job['builder'])
        token=self.token(d,builder)
        if token is None:raise ValueError('current exact builder ownership/token missing')
        key=dict(side=self.side,job=self.job['job'],project=self.job['project'],frame=frame,builder=builder,**token)
        fu,bu=units.get(frame),units.get(builder)
        index=bisect.bisect_right(self.progress_ticks,tick)-1
        progress=self.progress[index][1]['progress'] if index>=0 else None
        terminal,state=self.terminals[0] if self.terminals else (None,None)
        current=(fu is not None and bu is not None and fu['definition']==self.job['definition']
                 and fu['side']==self.side and bu['side']==self.side and fu['active'] is False
                 and fu['health']>0 and bu['health']>0 and index>=0)
        project=dict(key=key,observed_key=copy.deepcopy(key) if current else None,tick=tick,
            first_progress_tick=self.progress[0][0],progress=progress,frame_live=bool(fu and fu['health']>0),
            builder_live=bool(bu and bu['health']>0),frame_position=pos(fu['position']) if fu else None,
            builder_position=pos(bu['position']) if bu else None,terminal_tick=terminal,terminal_state=state,
            frame_definition=fu['definition'] if fu else None,builder_definition=bu['definition'] if bu else None)
        episode=dict(schema_version=2,closing_witness_contract='approach_station_v1',project=project,threats=[],response=None,events=[],events_complete=False,
            provenance=dict(availability='selected actor own roster/current contacts; own native construction trace and ownership',
                side=self.side,map_sha256=map_sha,model_sha256=model_sha,
                native_hp='evaluator native exact-target damage; not actor availability',
                fire_gates='not captured; unknown',launches='not normalized from opposing owner/referee state'))
        # Independent exact-target HP events retain missing shooter; never promote to attributed hits.
        for e in self.result['construction_trace']['damage']:
            if e['target'] in (frame,builder) and e['tick']<=contract['evaluation_horizon_ticks']:
                episode['events'].append(dict(kind='hp_loss',source='native_target_hp',tick=e['tick'],
                    target=e['target'],shooter=e.get('attacker'),amount=e['amount']))
        episode['outcomes']=dict(original_frame=copy.deepcopy(self.job),
            builder_last_own_sample=next((copy.deepcopy(u) for f in reversed(self.replay['frames']) for a in f['actors'] if a['side']==self.side for u in a['units'] if ident(u['id'])==builder),None),
            capture_truncated=self.result['construction_trace'].get('truncated') is not False)
        receipts=self.native_receipts()
        selected=[r for r in receipts if r['issue_tick']==tick and r['kind']=='cancel_construction']
        if len(selected)==1:
            row=selected[0];reasons=[r for r in self.siderow['economic_decisions'] if r['tick']==tick and r['job']==self.job['job'] and ident(r['builder'])==builder and r.get('definition')==self.job['definition']]
            witness=reasons[0].get('pressure_witness') if len(reasons)==1 else None
            # Generic strings do NOT identify which threat caused the selected response.
            causal=(isinstance(witness,dict) and witness.get('key')==key and witness.get('tick')==tick
                    and witness.get('reason')=='observed_armed_pressure'
                    and isinstance(witness.get('threat_ids'),list)
                    and all(type(i) is int and i>0 for i in witness['threat_ids'])
                    and len(set(witness['threat_ids']))==len(witness['threat_ids']))
            episode['response']=dict(key=copy.deepcopy(key),decision_tick=tick,applied_tick=row['applied_tick'],
                kind='cancel',proposal=row['proposal'],acknowledged_proposal=row['proposal'] if row['exact_native_acceptance'] else None,
                accepted=row['exact_native_acceptance'],reason='observed_armed_pressure' if causal else 'unknown_exact_threat_attribution',
                threat_ids=witness['threat_ids'] if causal else [],recorded_reasons=copy.deepcopy(reasons))
        queries=[]
        if not current:return episode,queries
        previous=self.actor(tick-1) if tick-1 in self.frames else None
        previous_contacts=unique(previous['contacts'],lambda c:ident(c['id'])) if previous else {}
        contacts=unique(actor['contacts'],lambda c:ident(c['id']))
        bodies=[dict(id=ident(u['id']),definition=u['definition'],position=pos(u['position']),position_error=0) for u in units.values() if u['health']>0]
        # Unidentified/stale contacts retain their presence as unknown body geometry.
        bodies.extend(dict(id=ident(c['id']),definition=c.get('identity') if c.get('visibility')=='line_of_sight' and c.get('age_seconds')==0 else None,
            position=pos(c['position']),position_error=c.get('position_error')) for c in contacts.values())
        target_id=frame if target=='frame' else builder
        tu=units[target_id]
        for unit,c in sorted(contacts.items()):
            identity=c.get('identity');weapons=catalog.get('unit_catalog',{}).get(identity,{}).get('simulation',{}).get('weapons',[])
            # One exact weapon per contact, deterministic first ordinary mount. Unsupported stays unknown.
            weapon=next((i for i,w in enumerate(weapons) if w.get('paralyzer') is False and w.get('interceptor')==0 and w.get('manual_fire') is False and w.get('stockpile') is False),0)
            threat=dict(unit=unit,side=1-self.side,identity=identity,weapon=weapon,position=pos(c['position']),
                visibility=c.get('visibility'),observed_at=tick if c.get('age_seconds')==0 else None,
                position_error=c.get('position_error'),alive=type(c.get('health_fraction')) in (int,float) and math.isfinite(c['health_fraction']) and c['health_fraction']>0,
                target=target_id,fire_gate={})
            episode['threats'].append(threat)
            prev=previous_contacts.get(unit)
            if (not prev or c.get('visibility')!='line_of_sight' or c.get('age_seconds')!=0 or c.get('position_error')!=0
                    or prev.get('identity')!=identity or prev.get('visibility')!='line_of_sight' or prev.get('age_seconds')!=0 or prev.get('position_error')!=0):continue
            query=dict(mover=dict(id=unit,definition=identity,position=pos(c['position'])),weapon=weapon,
                target=dict(id=target_id,definition=tu['definition'],position=pos(tu['position']),height_scale=progress if target=='frame' else 1),bodies=bodies)
            proof=dict(witness='approach_station_v1',observed_at=tick,model_sha256=model_sha,source='actor_public_route',
                movement_class=catalog['unit_catalog'].get(identity,{}).get('movement_class'),target_key=copy.deepcopy(key),
                bound_basis='conditional_observed_approach',previous_tick=tick-1,previous_position=pos(prev['position']),
                previous_unit=unit,previous_identity=identity,previous_visibility=prev['visibility'],previous_position_error=prev['position_error'],
                known_body_inventory_complete=True,unknown_heading_method='worst_turn_stop_disk_v1',map_sha256=map_sha,
                position_encoding='native_f32',
                catalog_sha256=contract['catalog_sha256'],source_unit=unit,target_unit=target_id,fire_opportunity='unknown')
            queries.append((len(episode['threats'])-1,query,proof))
        return episode,queries

def attach(episode,queries,outputs):
    if len(outputs)!=len(queries):raise ValueError('helper response count')
    for (index,_,proof),out in zip(queries,outputs):
        threat=episode['threats'][index];threat['route_diagnostic']=out
        if out.get('status')=='geometry_and_conditional_drive_supported':
            proof.update({k:v for k,v in out.items() if k not in ('status','scope','fire_opportunity')})
            proof['valid_until']=episode['project']['tick']+proof['reach_interval_ticks'][1]
            threat['closing']=proof

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--run',type=Path,required=True);ap.add_argument('--job',type=int,required=True)
    ap.add_argument('--side',type=int,default=0);ap.add_argument('--tick',type=int)
    ap.add_argument('--target',choices=['frame','builder','both'],default='both')
    ap.add_argument('--helper',type=Path,required=True,help='explicit path to Cargo-built ach-pressure-geometry; no automatic build or tools-local binary')
    ap.add_argument('--contract',type=Path,help='optional root-frozen public v2 contract; exact model/source/clocks must match')
    ap.add_argument('--model',type=Path,default=HERE/'model-v1.json');ap.add_argument('--out',type=Path,required=True)
    args=ap.parse_args()
    if not args.helper.is_file():ap.error('--helper must name an existing regular executable file')
    args.helper=args.helper.resolve(strict=True)
    run=args.run.resolve();args.out.mkdir(parents=True,exist_ok=False)
    paths={k:run/v for k,v in dict(result='result.json',replay='replay.json',catalog='inputs/catalog.json',map='inputs/map.json').items()}
    blobs={k:p.read_bytes() for k,p in paths.items()};model_bytes=args.model.read_bytes();model=json.loads(model_bytes)
    contract=dict(schema_version=2,id='ACH-1168-passive-station-model-v1-UNREGISTERED',registered_before_observation=False,
        catalog_sha256=sha(blobs['catalog']),reach_model_sha256=sha(model_bytes),
        reaction_horizon_ticks=model['reaction_horizon_ticks'],max_frame_gap_ticks=model['max_frame_gap_ticks'],
        ticks_per_second=model['ticks_per_second'],evaluation_horizon_ticks=model['evaluation_horizon_ticks'])
    if args.contract:
        from pressure_availability import _validate_contract_v2
        supplied=_validate_contract_v2(json.loads(args.contract.read_bytes()))
        if any(supplied[k]!=v for k,v in contract.items() if k not in ('id','registered_before_observation')):
            raise ValueError('root contract conflicts with pinned source/model/clocks')
        contract=supplied
    capture=Capture(json.loads(blobs['result']),json.loads(blobs['replay']),args.side,args.job)
    if capture.replay['ticks_per_second']!=contract['ticks_per_second']:raise ValueError('clock mismatch')
    ticks=[args.tick] if args.tick is not None else [t for t in sorted(capture.decisions) if capture.progress[0][0]<t<=contract['evaluation_horizon_ticks'] and (not capture.terminals or t<capture.terminals[0][0])]
    targets=['frame','builder'] if args.target=='both' else [args.target]
    records=[];allqueries=[]
    for tick in ticks:
        for target in targets:
            ep,queries=capture.episode(tick,target,contract,json.loads(blobs['catalog']),sha(model_bytes),sha(blobs['map']))
            records.append((tick,target,ep,queries));allqueries.extend(q for _,q,_ in queries)
    if len(allqueries)>4096:raise ValueError('offline helper query bound')
    outputs,helper_digest=run_geometry(args.helper,paths['catalog'],paths['map'],args.model.resolve(),allqueries)
    # The helper reads model/map/catalog from disk, while Python uses the
    # already captured bytes. Refuse drift before publishing any evidence.
    if (sha(args.model.read_bytes())!=sha(model_bytes)
            or any(sha(p.read_bytes())!=sha(blobs[k]) for k,p in paths.items())):
        raise ValueError('input bytes changed during passive normalization')
    from pressure_availability import analyze
    if Path(sys.modules[analyze.__module__].__file__).resolve()!=READER_DIR/'pressure_availability.py':
        raise ValueError('public reader import resolved outside pinned reader directory')
    results=[];cursor=0
    for tick,target,ep,queries in records:
        attach(ep,queries,outputs[cursor:cursor+len(queries)]);cursor+=len(queries)
        report=analyze(ep,contract,catalog_bytes=blobs['catalog'])
        name=f'{tick}-{target}'
        (args.out/(name+'-episode.json')).write_text(json.dumps(ep,indent=2,allow_nan=False)+'\n')
        (args.out/(name+'-report.json')).write_text(json.dumps(report,indent=2,allow_nan=False)+'\n')
        results.append(dict(tick=tick,target=target,availability_candidate=report['availability_candidate'],
            closing=report['credible_closing_threat']['status'],fire=report['instantaneous_fire_opportunity']['status']))
    summary=dict(schema_version=1,registered=contract['registered_before_observation'],native_calls=0,records=results,native_command_receipts=capture.native_receipts(),
        pins={k:dict(path=str(paths[k]),sha256=sha(v)) for k,v in blobs.items()},
        helper_sha256=helper_digest,helper_path=str(args.helper),helper_cargo_binary='ach-pressure-geometry',model_sha256=sha(model_bytes),
        source_pins={p.name:sha(p.read_bytes()) for p in [Path(__file__),READER_DIR/'construction_pressure_availability.py',READER_DIR/'pressure_availability.py']},
        assertions='hashes bind consumed bytes, not process provenance; historical output remains diagnostic/nonqualifying')
    (args.out/'contract.json').write_text(json.dumps(contract,indent=2)+'\n')
    (args.out/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
    if records and Path(sys.modules['construction_pressure_availability'].__file__).resolve()!=READER_DIR/'construction_pressure_availability.py':
        raise ValueError('internal consumer import resolved outside pinned reader directory')
    print(json.dumps(dict(records=len(results),helper_queries=len(allqueries),availability_candidates=sum(r['availability_candidate'] for r in results),native_calls=0)))

if __name__=='__main__':main()
