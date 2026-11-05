"""Read-only real capture joins and adversarial public geometry. No World."""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from normalize_pressure import Capture, attach, sha
from pressure_availability import analyze

HERE=Path(__file__).resolve().parent
READER_DIR=HERE if (HERE/'construction_pressure_availability.py').is_file() else HERE.parent
RUN=Path(os.environ['ACH_PRESSURE_CAPTURE']) if os.environ.get('ACH_PRESSURE_CAPTURE') else None
HELPER=Path(os.environ['ACH_PRESSURE_GEOMETRY_HELPER']) if os.environ.get('ACH_PRESSURE_GEOMETRY_HELPER') else None

class RealNormalizerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if RUN is None or HELPER is None:
            raise unittest.SkipTest('set ACH_PRESSURE_CAPTURE and ACH_PRESSURE_GEOMETRY_HELPER for real-capture integration tests')
        cls.result=json.loads((RUN/'result.json').read_bytes());cls.replay=json.loads((RUN/'replay.json').read_bytes())
        cls.catalog_bytes=(RUN/'inputs/catalog.json').read_bytes();cls.catalog=json.loads(cls.catalog_bytes)
        cls.map=json.loads((RUN/'inputs/map.json').read_bytes());cls.model=json.loads((HERE/'model-v1.json').read_bytes())
        cls.model_sha=sha((HERE/'model-v1.json').read_bytes());cls.map_sha=sha((RUN/'inputs/map.json').read_bytes())
        cls.contract=dict(schema_version=2,id='historical-diagnostic-NOT-REGISTERED',registered_before_observation=False,
            catalog_sha256=sha(cls.catalog_bytes),reach_model_sha256=cls.model_sha,reaction_horizon_ticks=300,
            max_frame_gap_ticks=1,ticks_per_second=30,evaluation_horizon_ticks=6000)
        cls.capture=Capture(cls.result,cls.replay,0,10)

    def episode(self,cap=None,target='frame'):
        return (cap or self.capture).episode(3255,target,self.contract,self.catalog,self.model_sha,self.map_sha)

    def helper(self,query,*,catalog=None,map_value=None):
        with tempfile.TemporaryDirectory() as temp:
            temp=Path(temp);cp=temp/'catalog.json';mp=temp/'map.json'
            cp.write_text(json.dumps(catalog if catalog is not None else self.catalog));mp.write_text(json.dumps(map_value if map_value is not None else self.map))
            p=subprocess.run([str(HELPER.resolve()),str(cp),str(mp),str(HERE/'model-v1.json')],input=json.dumps(query)+'\n',capture_output=True,text=True,timeout=30)
            self.assertEqual(p.returncode,0,p.stderr)
            return json.loads(p.stdout)

    def test_real_native_cancel_and_retreat_receipts_exact(self):
        rows={r['proposal']:r for r in self.capture.native_receipts()}
        for proposal,issue,applied in [(21,3255,3256),(22,3330,3331),(23,3330,3331)]:
            r=rows[proposal];self.assertEqual((r['issue_tick'],r['applied_tick']),(issue,applied));self.assertTrue(r['exact_native_acceptance'])
            self.assertEqual(r['unit'],4294967308);self.assertEqual(r['token'],dict(builder_owner=3,builder_epoch=1))
            self.assertEqual(r['physical_arrival'],'unknown');self.assertEqual(r['zero_velocity'],'unknown')

    def test_wrong_ack_id_or_conflict_cannot_confirm(self):
        for replacement in [[],[(3256,dict(proposal='99',accepted=True))],[(3256,dict(proposal='21',accepted=True))]*2]:
            cap=copy.copy(self.capture);cap.acks=dict(cap.acks);cap.acks[21]=replacement
            self.assertFalse(next(r for r in cap.native_receipts() if r['proposal']==21)['exact_native_acceptance'])

    def test_native_rejected_ack_cannot_confirm(self):
        cap=copy.copy(self.capture);cap.acks=dict(cap.acks);cap.acks[21]=[(3256,dict(proposal='21',accepted=False))]
        self.assertFalse(next(r for r in cap.native_receipts() if r['proposal']==21)['exact_native_acceptance'])

    def test_wrong_issue_token_cannot_confirm(self):
        cap=copy.copy(self.capture);cap.decisions=dict(cap.decisions);cap.decisions[3255]=copy.deepcopy(cap.decisions[3255]);cap.decisions[3255]['issued'][0]['epoch']=2
        self.assertFalse(next(r for r in cap.native_receipts() if r['proposal']==21)['exact_native_acceptance'])

    def test_current_project_and_reason_do_not_invent_threat_causation(self):
        ep,queries=self.episode();self.assertEqual(ep['project']['key']['project'],18)
        self.assertEqual(ep['project']['key']['frame'],4294967315);self.assertTrue(ep['response']['accepted'])
        self.assertEqual(ep['response']['threat_ids'],[]);self.assertEqual(ep['response']['reason'],'unknown_exact_threat_attribution')
        self.assertEqual(len(queries),1)

    def test_foreign_actor_and_referee_poison_cannot_repair_or_change_evidence(self):
        replay=dict(self.replay);replay['frames']=[dict(f,referee={'hidden':'poison'},actors=[a if a['side']==0 else dict(side=1,units='ILLEGAL POISON',contacts='POISON') for a in f['actors']]) for f in self.replay['frames']]
        cap=Capture(self.result,replay,0,10)
        self.assertEqual(self.episode(),self.episode(cap))

    def test_real_station_proof_is_not_path_into_target_center(self):
        ep,queries=self.episode();out=self.helper(queries[0][1]);self.assertEqual(out['status'],'geometry_and_conditional_drive_supported')
        self.assertTrue(out['target_body_included']);self.assertNotEqual(out['path'][-1],ep['project']['frame_position'])
        self.assertEqual(out['path'][-1],out['attack_station']);self.assertEqual(out['fire_opportunity'],'unknown')
        attach(ep,queries,[out]);report=analyze(ep,self.contract,catalog_bytes=self.catalog_bytes)
        self.assertEqual(report['instantaneous_fire_opportunity']['status'],'unknown')
        self.assertEqual(report['credible_closing_threat']['status'],'available')
        self.assertFalse(report['qualification_eligible']);self.assertEqual(report['response']['status'],'unknown_threat_correlation')

    def test_removed_or_mismatched_target_body_fails_closed(self):
        _,queries=self.episode();q=queries[0][1];target=q['target']['id']
        q['bodies']=[b for b in q['bodies'] if b['id']!=target]
        self.assertEqual(self.helper(q)['status'],'unknown')
        _,queries=self.episode();q=queries[0][1];next(b for b in q['bodies'] if b['id']==target)['position']=[0,0]
        self.assertEqual(self.helper(q)['status'],'unknown')

    def test_unknown_known_contact_body_fails_closed(self):
        _,queries=self.episode();q=queries[0][1];q['bodies'].append(dict(id=12345,definition=None,position=[3000,3000],position_error=0))
        self.assertEqual(self.helper(q)['status'],'unknown')

    def test_missing_public_blocker_inventory_fails_closed(self):
        _,queries=self.episode();m=dict(self.map);m.pop('static_blockers')
        self.assertEqual(self.helper(queries[0][1],map_value=m)['status'],'unknown')

    def test_public_blocker_covering_start_stops_route(self):
        _,queries=self.episode();m=dict(self.map);m['static_blockers']=[dict(min=dict(x=0,z=0),max=dict(x=4096,z=4096),blocks_movement=True,crushable=False)]
        self.assertEqual(self.helper(queries[0][1],map_value=m)['status'],'unknown')

    def test_every_range_station_behind_known_fire_wall_is_unknown(self):
        _,queries=self.episode();m=dict(self.map);x,z=queries[0][1]['target']['position']
        # A four-wall ring: movement masks/routes remain clear, every candidate shot crosses a wall.
        boxes=[(x-51,z-51,x+51,z-49),(x-51,z+49,x+51,z+51),
               (x-51,z-51,x-49,z+51),(x+49,z-51,x+51,z+51)]
        m['static_blockers']=[dict(min=dict(x=a,z=b),max=dict(x=c,z=d),blocks_movement=False,crushable=False) for a,b,c,d in boxes]
        self.assertEqual(self.helper(queries[0][1],map_value=m)['status'],'unknown')

    def test_known_terrain_ring_blocks_future_fire_compatibility(self):
        _,queries=self.episode();m=copy.deepcopy(self.map);g=m['heights'];x,z=queries[0][1]['target']['position']
        col=round((x-g['origin_x'])/g['step_x']);row=round((z-g['origin_z'])/g['step_z'])
        for dz in (-1,0,1):
            for dx in (-1,0,1):
                if dx or dz:g['values'][(row+dz)*g['cols']+col+dx]=1000
        self.assertEqual(self.helper(queries[0][1],map_value=m)['status'],'unknown')

    def test_unsupported_or_zero_drive_facts_stay_unknown(self):
        _,queries=self.episode()
        for field,value in [('acceleration',0),('braking',0),('turn_rate',0),('turn_in_place',False)]:
            with self.subTest(field=field):
                c=copy.deepcopy(self.catalog);c['unit_catalog']['armpw']['simulation'][field]=value
                self.assertEqual(self.helper(queries[0][1],catalog=c)['status'],'unknown')

    def test_missing_drive_or_target_source_facts_stay_unknown(self):
        _,queries=self.episode()
        for field in ['acceleration','braking','turn_rate']:
            c=copy.deepcopy(self.catalog);c['unit_catalog']['armpw']['simulation'].pop(field)
            self.assertEqual(self.helper(queries[0][1],catalog=c)['status'],'unknown')
        c=copy.deepcopy(self.catalog);c['unit_catalog']['armmex'].pop('armour_class')
        self.assertEqual(self.helper(queries[0][1],catalog=c)['status'],'unknown')
        c=copy.deepcopy(self.catalog);c['unit_catalog']['armmex'].pop('floater')
        self.assertEqual(self.helper(queries[0][1],catalog=c)['status'],'unknown')

    def test_isolated_cli_uses_pinned_staged_reader(self):
        with tempfile.TemporaryDirectory() as temp:
            out=Path(temp)/'new-output'
            process=subprocess.run(['python','-I',str(HERE/'normalize_pressure.py'),'--helper',str(HELPER.resolve()),'--run',str(RUN),'--job','10','--tick','3255','--out',str(out)],capture_output=True,text=True,timeout=30)
            self.assertEqual(process.returncode,0,process.stderr)
            summary=json.loads((out/'summary.json').read_text())
            self.assertEqual(summary['source_pins']['construction_pressure_availability.py'],sha((READER_DIR/'construction_pressure_availability.py').read_bytes()))
            report=json.loads((out/'3255-frame-report.json').read_text())
            self.assertEqual(report['credible_closing_threat']['status'],'available')
            self.assertFalse(report['qualification_eligible']);self.assertEqual(summary['native_calls'],0)
            self.assertEqual(summary['helper_path'],str(HELPER.resolve()))
            self.assertEqual(summary['helper_sha256'],sha(HELPER.read_bytes()))

    def test_unsupported_mount_facts_stay_unknown(self):
        _,queries=self.episode()
        for field,value in [('turret_yaw_speed',0),('turret_pitch_speed',None),('main_direction',[1,0,0]),('energy_cost',1),('metal_cost',None)]:
            with self.subTest(field=field):
                c=copy.deepcopy(self.catalog)
                if value is None:c['unit_catalog']['armpw']['simulation']['weapons'][0].pop(field,None)
                else:c['unit_catalog']['armpw']['simulation']['weapons'][0][field]=value
                self.assertEqual(self.helper(queries[0][1],catalog=c)['status'],'unknown')

    def test_target_armor_categories_are_exact_source_facts(self):
        _,queries=self.episode();c=copy.deepcopy(self.catalog);c['unit_catalog']['armmex']['target_categories']=['AIR']
        self.assertEqual(self.helper(queries[0][1],catalog=c)['status'],'unknown')

if __name__=='__main__':unittest.main()
