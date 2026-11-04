"""Loopback transport, immutable demonstrations and bounded native workshop jobs."""
from __future__ import annotations

import copy
import datetime as dt
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import math
from pathlib import Path
import re
import threading
from urllib.parse import parse_qs, unquote, urlsplit
import uuid

ROOT = Path(__file__).resolve().parent.parent
ASSETS = Path(__file__).with_name('defense-workshop')
IDENTIFIER = re.compile(r'^[0-9a-f]{32}$')


def canonical(value):
    return json.dumps(value,sort_keys=True,separators=(',', ':'),allow_nan=False).encode('utf-8')


def fingerprint(layout):
    return hashlib.sha256(canonical({k:v for k,v in layout.items() if k not in ('name','notes')})).hexdigest()


def now():
    return dt.datetime.now(dt.timezone.utc).isoformat()


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class Conflict(ValueError):
    pass


class WorkshopService:
    def __init__(self,bundle_path,data_directory,executable,*,validate_fn=None,run_fn=None,settings_fn=None,replay_fn=None,compare_fn=None):
        if any(v is None for v in (validate_fn,run_fn,settings_fn,replay_fn)):
            import defense_workshop_core as core
            validate_fn=validate_fn or core.validate_layout
            run_fn=run_fn or core.run_evaluation
            settings_fn=settings_fn or core.validate_settings
            replay_fn=replay_fn or core.load_replay
        self.validate_fn,self.run_fn,self.settings_fn,self.replay_fn=validate_fn,run_fn,settings_fn,replay_fn
        self.compare_fn=compare_fn
        self.bundle_path=Path(bundle_path).resolve()
        self.bundle=json.loads(self.bundle_path.read_text(encoding='utf-8'))
        if self.bundle.get('schema_version')!=1 or not self.bundle.get('cases') or not self.bundle.get('maps'):
            raise ValueError('A prepared schema-1 workshop bundle is required')
        self.bundle_hash=sha(self.bundle_path)
        self.executable=Path(executable).resolve()
        if not self.executable.is_file():raise ValueError('Native defense evaluator executable is missing')
        self.executable_hash=sha(self.executable)
        self.data=Path(data_directory).resolve()
        self.examples=self.data/'examples';self.outputs=self.data/'jobs'
        self.examples.mkdir(parents=True,exist_ok=True);self.outputs.mkdir(parents=True,exist_ok=True)
        self.jobs={};self.lock=threading.RLock();self.closed=False
        self.input_hashes=self._input_hashes()

    def _input_hashes(self):
        paths={self.bundle_path,self.executable}
        for record in self.bundle['maps'].values():
            paths.update(Path(record[k]).resolve() for k in ('path','catalog_path'))
        return {str(p):sha(p) for p in paths if p.is_file()}

    def _verify_inputs(self):
        if self._input_hashes()!=self.input_hashes:raise Conflict('Workshop inputs changed; restart the workshop before evaluating or saving')

    def validate(self,layout):
        if not isinstance(layout,dict):raise ValueError('layout must be an object')
        for key,limit in (('name',160),('notes',8000)):
            if not isinstance(layout.get(key,''),str) or len(layout.get(key,''))>limit:raise ValueError(f'{key} must be text of at most {limit} characters')
        result=self.validate_fn(copy.deepcopy(layout),self.bundle)
        return result

    def _valid_layout(self,layout):
        result=self.validate(layout)
        if not result['valid']:raise ValueError('; '.join(result.get('errors',[])) or 'Layout is invalid')
        return result['layout']

    def bootstrap(self):
        public_fields={'id','title','map_id','mission','anchor','region','attack_goal','attackers','protected_nodes','extractor_radius','max_ticks','budget','threat','display_metal_per_second','metal_income','bounds','description','deposits','extractor_rates','total_metal_per_second','prompt','frontage','defender_facing'}
        return dict(schema_version=1,cases=[{k:v for k,v in c.items() if k in public_fields} for c in self.bundle['cases']],
            units=self.bundle['units'],defaults=dict(start_percent=50,step_percent=10,max_percent=300,seed=31,max_ticks=3600,mode='survival',occupation_seconds=10),
            assessment_modes=['survival','outpost'],guide_url='/guide',examples=self.list_examples())

    def map_bytes(self,map_id):
        record=self.bundle['maps'].get(map_id)
        if record is None:raise KeyError('Unknown map')
        return Path(record['path']).read_bytes()

    @staticmethod
    def _id(value):
        if not isinstance(value,str) or not IDENTIFIER.fullmatch(value):raise KeyError('Unknown ID')
        return value

    def example(self,identifier):
        path=self.examples/(self._id(identifier)+'.json')
        if not path.is_file():raise KeyError('Unknown example')
        return json.loads(path.read_text(encoding='utf-8'))

    def list_examples(self):
        result=[]
        for path in self.examples.glob('*.json'):
            if not IDENTIFIER.fullmatch(path.stem):continue
            item=json.loads(path.read_text(encoding='utf-8'));layout=item['layout']
            result.append(dict(id=item['id'],name=layout.get('name') or 'Untitled defense',case_id=layout['case_id'],
                faction=layout['faction'],created_utc=item['created_utc'],evaluated=bool(item.get('evaluation')),
                has_assessment=bool((item.get('evaluation') or {}).get('assessment')),defense_count=len(layout['defenders'])))
        return sorted(result,key=lambda r:r['created_utc'],reverse=True)

    def save_example(self,payload):
        self._verify_inputs()
        layout=self._valid_layout(payload.get('layout'))
        evaluation=None
        if payload.get('evaluation_id'):
            job=self.job(payload['evaluation_id'])
            if job['status'] in ('queued','running'):raise Conflict('Wait for the evaluation to finish before saving its results')
            if job['layout_sha256']!=fingerprint(layout):raise Conflict('This evaluation belongs to an older layout; test this layout again or save it without evaluation')
            if job.get('input_sha256')!=self.input_hashes or job.get('bundle_sha256')!=self.bundle_hash or job.get('executable_sha256')!=self.executable_hash:
                raise Conflict('This evaluation used different workshop inputs; test again before attaching its results')
            evaluation={k:job[k] for k in ('id','status','settings','waves','layout_sha256')}
            assessment=job.get('summary',{}).get('assessment')
            if assessment is not None:evaluation['assessment']=copy.deepcopy(assessment)
        identifier=uuid.uuid4().hex
        example=dict(schema_version=1,format='ach.defense_workshop_example',id=identifier,created_utc=now(),layout=layout,
            provenance=dict(bundle_sha256=self.bundle_hash,executable_sha256=self.executable_hash,input_sha256=self.input_hashes,human_demonstration=True),evaluation=evaluation)
        with (self.examples/(identifier+'.json')).open('xb') as stream:stream.write(canonical(example)+b'\n')
        return example

    def compare(self,payload):
        job=self.job(payload.get('job_id'))
        example=self.example(payload.get('example_id'))
        if job['status'] in ('queued','running'):raise Conflict('Wait for the outpost assessment to finish before comparing it')
        current=job.get('summary',{}).get('assessment')
        reference=(example.get('evaluation') or {}).get('assessment')
        if not current or not reference:raise Conflict('Both evaluations need an outpost assessment; legacy survival examples remain available as layouts')
        compare_fn=self.compare_fn
        if compare_fn is None:
            from defense_workshop_assessment import compare_assessments
            compare_fn=compare_assessments
        comparison=compare_fn(copy.deepcopy(current),copy.deepcopy(reference))
        comparison.update(current_job_id=job['id'],reference_example=dict(id=example['id'],name=example['layout'].get('name') or 'Untitled defense'))
        return comparison

    def _public_job(self,job):
        return copy.deepcopy({k:v for k,v in job.items() if not k.startswith('_')})

    def _persist(self,job):
        path=self.outputs/(job['id']+'.json');temporary=path.with_suffix('.tmp')
        temporary.write_bytes(canonical(self._public_job(job))+b'\n');temporary.replace(path)

    def job(self,identifier):
        self._id(identifier)
        with self.lock:
            if identifier in self.jobs:return self._public_job(self.jobs[identifier])
        path=self.outputs/(identifier+'.json')
        if not path.is_file():raise KeyError('Unknown evaluation')
        job=json.loads(path.read_text(encoding='utf-8'))
        if job['status'] in ('queued','running'):
            job.update(status='interrupted',error='The workshop stopped before this evaluation finished; recorded waves remain available')
        return job

    def start_job(self,payload):
        self._verify_inputs()
        layout=self._valid_layout(payload.get('layout'))
        if not layout['defenders']:raise ValueError('Place at least one defense before testing')
        settings=self.settings_fn(payload.get('settings',{}))
        with self.lock:
            if self.closed:raise Conflict('The workshop is shutting down')
            if any(j['status'] in ('queued','running') for j in self.jobs.values()):raise Conflict('An evaluation is already running; wait or cancel it first')
            identifier=uuid.uuid4().hex
            job=dict(id=identifier,status='queued',created_utc=now(),layout=layout,layout_sha256=fingerprint(layout),settings=settings,
                progress=dict(completed_waves=0,current_percent=None),waves=[],input_sha256=copy.deepcopy(self.input_hashes),
                bundle_sha256=self.bundle_hash,executable_sha256=self.executable_hash,_cancel=threading.Event())
            self.jobs[identifier]=job;self._persist(job)
            thread=threading.Thread(target=self._run_job,args=(job,),name='defense-workshop-'+identifier[:8],daemon=True)
            job['_thread']=thread;thread.start()
            return self._public_job(job)

    def _run_job(self,job):
        def on_wave(wave):
            with self.lock:
                job['waves'].append(copy.deepcopy(wave))
                job['progress']=dict(completed_waves=len(job['waves']),current_percent=wave['percent'])
                self._persist(job)
        try:
            with self.lock:job['status']='running';job['started_utc']=now();self._persist(job)
            result=self.run_fn(copy.deepcopy(job['layout']),copy.deepcopy(job['settings']),copy.deepcopy(self.bundle),self.executable,
                self.outputs/job['id'],job['_cancel'],on_wave)
            self._verify_inputs()
            with self.lock:
                job['summary']={k:v for k,v in result.items() if k not in ('waves','layout')}
                job['waves']=copy.deepcopy(result.get('waves',job['waves']))
                job['status']='cancelled' if job['_cancel'].is_set() or result.get('status')=='cancelled' else 'complete'
                job['ended_utc']=now();self._persist(job)
        except Exception as error:
            with self.lock:
                job.update(status='cancelled' if job['_cancel'].is_set() else 'failed',error=str(error),ended_utc=now())
                self._persist(job)

    def cancel_job(self,identifier):
        self._id(identifier)
        with self.lock:
            if identifier not in self.jobs:return self.job(identifier)
            job=self.jobs[identifier]
            job['_cancel'].set();job['cancellation_requested']=True;self._persist(job)
            return self._public_job(job)

    def replay(self,identifier,index):
        job=self.job(identifier)
        if type(index) is not int or not 0<=index<len(job['waves']):raise KeyError('Unknown wave')
        return self.replay_fn(self.outputs/identifier,index)

    def close(self):
        with self.lock:
            self.closed=True;jobs=list(self.jobs.values())
            for job in jobs:job['_cancel'].set()
        for job in jobs:
            if job.get('_thread'):job['_thread'].join(timeout=10)


def create_server(app,*,host='127.0.0.1',port=8877):
    if host not in ('127.0.0.1','localhost'):raise ValueError('Workshop binds to loopback only')
    class Handler(BaseHTTPRequestHandler):
        server_version='ACH-Defense-Workshop/1'

        def log_message(self,format,*args):
            if args and str(args[0]).startswith('POST'):super().log_message(format,*args)

        def _origin_ok(self):
            port=self.server.server_port
            allowed={f'127.0.0.1:{port}',f'localhost:{port}'}
            host=self.headers.get('Host','')
            origin=self.headers.get('Origin')
            return host in allowed and (origin is None or origin in {'http://'+h for h in allowed}) and self.headers.get('Sec-Fetch-Site')!='cross-site'

        def _send(self,status,value=None,*,raw=None,content_type='application/json; charset=utf-8'):
            body=raw if raw is not None else canonical(value) if value is not None else b''
            self.send_response(status)
            self.send_header('Content-Type',content_type);self.send_header('Content-Length',str(len(body)))
            self.send_header('Cache-Control','no-store');self.send_header('X-Content-Type-Options','nosniff')
            self.send_header('Content-Security-Policy',"default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; object-src 'none'; frame-ancestors 'none'")
            self.end_headers();self.wfile.write(body)

        def do_GET(self):
            if not self._origin_ok():return self._send(403,dict(error='Open the workshop using its localhost address'))
            route=unquote(urlsplit(self.path).path)
            try:
                if route=='/api/bootstrap':return self._send(200,app.bootstrap())
                if route in ('/guide','/guide/','/guide/outpost','/guide/reference'):
                    from defense_workshop_guide import guide_page
                    page={'/guide':'start','/guide/':'start','/guide/outpost':'outpost','/guide/reference':'reference'}[route]
                    return self._send(200,raw=guide_page(page),content_type='text/html; charset=utf-8')
                if route.startswith('/guide-assets/'):
                    from defense_workshop_guide import guide_asset
                    return self._send(200,raw=guide_asset(route[len('/guide-assets/'):]),content_type='image/png')
                if route=='/api/examples':return self._send(200,dict(examples=app.list_examples()))
                if route.startswith('/api/maps/'):return self._send(200,raw=app.map_bytes(route[len('/api/maps/'):]))
                if route.startswith('/api/examples/'):return self._send(200,app.example(route[len('/api/examples/'):]))
                parts=route.strip('/').split('/')
                if len(parts)==3 and parts[:2]==['api','jobs']:return self._send(200,app.job(parts[2]))
                if len(parts)==4 and parts[:2]==['api','jobs'] and parts[3]=='replay':
                    query=parse_qs(urlsplit(self.path).query)
                    return self._send(200,app.replay(parts[2],int(query.get('wave',['0'])[0])))
                assets={'/':'index.html','/index.html':'index.html','/workshop.js':'workshop.js','/workshop.css':'workshop.css','/guide.css':'guide.css'}
                if route=='/favicon.ico':return self._send(204)
                if route in assets:
                    path=ASSETS/assets[route];kind={'html':'text/html','js':'text/javascript','css':'text/css'}[path.suffix[1:]]
                    return self._send(200,raw=path.read_bytes(),content_type=kind+'; charset=utf-8')
                raise KeyError('Not found')
            except KeyError as error:self._send(404,dict(error=str(error).strip("'")))
            except (ValueError,TypeError) as error:self._send(400,dict(error=str(error)))
            except OSError as error:self._send(500,dict(error='Workshop file unavailable: '+str(error)))

        def do_POST(self):
            if not self._origin_ok():return self._send(403,dict(error='Cross-origin changes are not allowed'))
            if self.headers.get('Content-Type','').split(';')[0]!='application/json':return self._send(415,dict(error='Send JSON'))
            try:
                length=int(self.headers.get('Content-Length','0'))
                if not 0<length<=2*1024*1024:raise ValueError('Request body must be between 1 byte and 2 MB')
                def reject_constant(value):raise ValueError('JSON numbers must be finite')
                def finite_float(value):
                    number=float(value)
                    if not math.isfinite(number):raise ValueError('JSON numbers must be finite')
                    return number
                def bounded_integer(value):
                    if len(value.lstrip('-'))>20:raise ValueError('An integer value is outside the supported range')
                    number=int(value)
                    if abs(number)>2**64-1:raise ValueError('An integer value is outside the supported range')
                    return number
                payload=json.loads(self.rfile.read(length),parse_constant=reject_constant,parse_float=finite_float,parse_int=bounded_integer)
                if not isinstance(payload,dict):raise ValueError('Request must be a JSON object')
                route=unquote(urlsplit(self.path).path)
                if route=='/api/validate':return self._send(200,app.validate(payload.get('layout')))
                if route=='/api/examples':return self._send(201,app.save_example(payload))
                if route=='/api/evaluate':return self._send(202,app.start_job(payload))
                if route=='/api/compare':return self._send(200,app.compare(payload))
                parts=route.strip('/').split('/')
                if len(parts)==4 and parts[:2]==['api','jobs'] and parts[3]=='cancel':return self._send(200,app.cancel_job(parts[2]))
                raise KeyError('Not found')
            except Conflict as error:self._send(409,dict(error=str(error)))
            except KeyError as error:self._send(404,dict(error=str(error).strip("'")))
            except (ValueError,TypeError,UnicodeDecodeError) as error:self._send(400,dict(error=str(error)))
            except OSError as error:self._send(500,dict(error='Workshop storage unavailable: '+str(error)))

    server=ThreadingHTTPServer((host,port),Handler)
    server.daemon_threads=True
    return server
