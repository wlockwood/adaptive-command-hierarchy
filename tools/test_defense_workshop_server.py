"""HTTP/storage/job tests; native physics belongs to the evaluator contracts."""
import copy
import http.client
import json
from pathlib import Path
import sys
import tempfile
import threading
import time
import unittest


class WorkshopServerTests(unittest.TestCase):
    def setUp(self):
        import defense_workshop_server as server
        self.server_module = server
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        map_path = self.root/'map.json'
        map_path.write_text(json.dumps(dict(width=1024,depth=1024,metal_nodes=[])),encoding='utf-8')
        self.bundle = dict(schema_version=1,cases=[dict(id='choke',title='A choke',map_id='map-a',mission='deny_region',region=dict(min=[600,100],max=[700,900]),budget=dict(resource_value=1000,build_work=10000))],maps={'map-a':dict(path=str(map_path),catalog_path='private-catalog.json')},units=[])
        bundle_path = self.root/'bundle.json'
        bundle_path.write_text(json.dumps(self.bundle),encoding='utf-8')
        def validate(layout,bundle):
            if layout.get('case_id')!='choke':return dict(valid=False,errors=['Unknown challenge'],warnings=[])
            return dict(valid=True,layout=copy.deepcopy(layout),cost=dict(metal=100,energy=600,build_work=10,resource_value=110),errors=[],warnings=[])
        self.release = threading.Event()
        def run(layout,settings,bundle,executable,output,cancel,on_wave):
            Path(output).mkdir()
            while not self.release.is_set() and not cancel.is_set():time.sleep(.01)
            wave=dict(index=0,percent=50,target_cost=55,actual_cost=40,outcome='unknown',qualified=False)
            on_wave(wave)
            return dict(status='cancelled' if cancel.is_set() else 'complete',waves=[wave])
        self.app=server.WorkshopService(bundle_path,self.root/'data',sys.executable,validate_fn=validate,run_fn=run,settings_fn=lambda value:value)
        self.addCleanup(self.app.close)
        self.http=server.create_server(self.app,port=0)
        self.addCleanup(self.http.server_close)
        self.thread=threading.Thread(target=self.http.serve_forever,daemon=True)
        self.thread.start()
        self.addCleanup(self.http.shutdown)
        self.layout=dict(schema_version=1,case_id='choke',faction='armada',name='First defense',notes='',defenders=[dict(definition='armllt',position=[100,100],facing='west')])

    def request(self,method,path,payload=None,headers=None,raw=None):
        connection=http.client.HTTPConnection('127.0.0.1',self.http.server_port,timeout=5)
        body=raw if raw is not None else json.dumps(payload).encode() if payload is not None else None
        combined={'Content-Type':'application/json'};combined.update(headers or {})
        connection.request(method,path,body,combined)
        response=connection.getresponse();data=response.read();connection.close()
        return response.status,json.loads(data) if data else None

    def test_bootstrap_map_and_unknown_path(self):
        status,data=self.request('GET','/api/bootstrap')
        self.assertEqual(status,200)
        self.assertEqual(data['defaults']['start_percent'],50)
        self.assertNotIn('maps',data)
        self.assertEqual(self.request('GET','/api/maps/map-a')[1]['width'],1024)
        self.assertEqual(self.request('GET','/api/maps/../../bundle.json')[0],404)

    def test_in_app_guide_is_read_only_and_has_fixed_routes(self):
        self.assertEqual(self.request('GET','/api/bootstrap')[1]['guide_url'],'/guide')
        for route in ('/guide','/guide/outpost','/guide/reference'):
            connection=http.client.HTTPConnection('127.0.0.1',self.http.server_port,timeout=5)
            connection.request('GET',route)
            response=connection.getresponse();body=response.read().decode('utf-8');connection.close()
            self.assertEqual(response.status,200)
            self.assertIn('<main',body)
            self.assertIn('Back to workshop',body)
        self.assertEqual(self.request('GET','/guide-assets/../../receipt.json')[0],404)
        self.assertEqual(self.request('POST','/guide',{})[0],404)

    def test_save_is_immutable_and_validates_input(self):
        status,first=self.request('POST','/api/examples',dict(layout=self.layout))
        self.assertEqual(status,201)
        changed=dict(self.layout,name='Second defense')
        _,second=self.request('POST','/api/examples',dict(layout=changed))
        self.assertNotEqual(first['id'],second['id'])
        self.assertEqual(self.request('GET','/api/examples/'+first['id'])[1]['layout']['name'],'First defense')
        self.assertEqual(len(self.request('GET','/api/examples')[1]['examples']),2)
        self.assertEqual(self.request('POST','/api/examples',dict(layout=dict(self.layout,case_id='bad')))[0],400)

    def test_rejects_cross_origin_and_nonfinite_json(self):
        self.assertEqual(self.request('POST','/api/examples',dict(layout=self.layout),{'Origin':'https://evil.example'})[0],403)
        self.assertEqual(self.request('POST','/api/examples',raw=b'{"layout":NaN}')[0],400)
        self.assertEqual(self.request('GET','/api/bootstrap',headers={'Host':'evil.example'})[0],403)
        overflowing=b'{"layout":'+json.dumps(self.layout).encode()+b',"unused":1e999}'
        self.assertEqual(self.request('POST','/api/examples',raw=overflowing)[0],400)
        oversized=json.dumps(dict(layout=self.layout,unused=10**400)).encode()
        self.assertEqual(self.request('POST','/api/examples',raw=oversized)[0],400)

    def test_evaluation_cannot_be_rebound_after_bundle_changes(self):
        _,job=self.request('POST','/api/evaluate',dict(layout=self.layout,settings={}))
        self.release.set()
        for _ in range(100):
            if self.app.job(job['id'])['status']=='complete':break
            time.sleep(.01)
        changed=copy.deepcopy(self.bundle);changed['cases'][0]['title']='Different source preparation'
        bundle_path=self.root/'bundle.json'
        bundle_path.write_text(json.dumps(changed),encoding='utf-8')
        other=self.server_module.WorkshopService(bundle_path,self.root/'data',sys.executable,
            validate_fn=self.app.validate_fn,run_fn=self.app.run_fn,settings_fn=lambda value:value)
        self.addCleanup(other.close)
        with self.assertRaises(self.server_module.Conflict):
            other.save_example(dict(layout=self.layout,evaluation_id=job['id']))

    def test_single_active_job_cancel_and_stale_evaluation_binding(self):
        status,job=self.request('POST','/api/evaluate',dict(layout=self.layout,settings={}))
        self.assertEqual(status,202)
        self.assertEqual(self.request('POST','/api/evaluate',dict(layout=self.layout,settings={}))[0],409)
        self.assertEqual(self.request('POST','/api/jobs/'+job['id']+'/cancel',{})[0],200)
        for _ in range(100):
            latest=self.request('GET','/api/jobs/'+job['id'])[1]
            if latest['status']=='cancelled':break
            time.sleep(.01)
        self.assertEqual(latest['status'],'cancelled')
        altered=dict(self.layout,defenders=[dict(definition='armllt',position=[200,200],facing='west')])
        self.assertEqual(self.request('POST','/api/examples',dict(layout=altered,evaluation_id=job['id']))[0],409)

    def test_outpost_report_is_saved_and_comparison_is_guarded(self):
        report=dict(schema_version=1,format='ach.outpost_assessment',context=dict(case_id='choke'),
                    coverage=dict(total=1),goals={},profiles=[],trials=[])
        def run(layout,settings,bundle,executable,output,cancel,on_wave):
            Path(output).mkdir()
            return dict(status='complete',waves=[],assessment=report)
        self.app.run_fn=run
        self.app.compare_fn=lambda current,reference:dict(compatible=current['context']==reference['context'],matched_trials=1)
        _,job=self.request('POST','/api/evaluate',dict(layout=self.layout,settings={}))
        for _ in range(100):
            if self.app.job(job['id'])['status']=='complete':break
            time.sleep(.01)
        status,example=self.request('POST','/api/examples',dict(layout=self.layout,evaluation_id=job['id']))
        self.assertEqual(status,201)
        self.assertEqual(example['evaluation']['assessment'],report)
        self.assertTrue(self.request('GET','/api/examples')[1]['examples'][0]['has_assessment'])
        status,comparison=self.request('POST','/api/compare',dict(job_id=job['id'],example_id=example['id']))
        self.assertEqual(status,200)
        self.assertTrue(comparison['compatible'])
        self.assertEqual(self.request('POST','/api/compare',dict(job_id='../../bad',example_id=example['id']))[0],404)

    def test_legacy_example_cannot_be_claimed_as_outpost_comparison(self):
        _,example=self.request('POST','/api/examples',dict(layout=self.layout))
        _,job=self.request('POST','/api/evaluate',dict(layout=self.layout,settings={}))
        self.release.set()
        for _ in range(100):
            if self.app.job(job['id'])['status']=='complete':break
            time.sleep(.01)
        self.assertEqual(self.request('POST','/api/compare',dict(job_id=job['id'],example_id=example['id']))[0],409)

if __name__=='__main__':unittest.main(verbosity=2)
