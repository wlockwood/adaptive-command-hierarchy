"""Domain arithmetic, authoring legality and finite execution regression checks."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

import defense_workshop_core as core


class WorkshopCoreTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.map = dict(width=1024, depth=1024, water_level=0,
            heights=dict(cols=65, rows=65, step_x=16, step_z=16, values=[10]*4225),
            metal_nodes=[dict(x=800,z=800)], static_blockers=[],
            passability=[dict(movement_class='bot2',cols=64,rows=64,
                              cell_size_x=16,cell_size_z=16,passable=[True]*4096)])
        native = dict(footprint=[2,2], max_slope=.2, max_water_depth=0,
                      metal_cost=120, energy_cost=600,build_time=300,
                      movement_class='bot2',simulation=dict(radius=8))
        self.catalog = dict(unit_catalog={n:copy.deepcopy(native) for n in ('gun','wall','stationary_armart','pawn','mex')})
        self.catalog['unit_catalog']['pawn'].update(metal_cost=26,energy_cost=60)
        self.map_path=self.root/'map.json'; self.map_path.write_text(json.dumps(self.map))
        self.catalog_path=self.root/'catalog.json'; self.catalog_path.write_text(json.dumps(self.catalog))
        self.units=[dict(id=n,name=n,faction='armada',footprint=[2,2],range=500,radius=8,
                         max_slope=.2,max_water_depth=0,
                         cost=dict(metal=120,energy=600,build_work=300,resource_value=130))
                    for n in ('gun','wall','stationary_armart')]
        self.case=dict(id='case',map_id='map',mission='protect_extractors',anchor=[700,700],
            region=dict(min=[700,700],max=[900,900]),protected_nodes=[0],extractor_radius=90,
            attackers=[dict(definition='pawn',position=[128,z],facing='east') for z in (128,192,256)],
            attack_goal=[800,800],max_ticks=300,budget=dict(resource_value=2000,build_work=5000))
        self.bundle=dict(schema_version=1,cases=[self.case],units=self.units,
            maps=dict(map=dict(path=str(self.map_path),catalog_path=str(self.catalog_path))),
            extractors=dict(armada='mex'),recipes=dict(armada=dict(raiders=['pawn'],mixed=['pawn','pawn'],
                                                                 assault=['pawn'],artillery=['pawn'])))
        self.layout=dict(schema_version=1,case_id='case',faction='armada',name='Example',notes='',
                         defenders=[dict(definition='gun',position=[512,512],facing='west')])

    def test_percentages_and_strict_settings(self):
        self.assertEqual(core.wave_percentages(70),[50,60,70])
        self.assertEqual(core.wave_percentages()[-1],300)
        for bad in (True,49,55,510,float('nan')):
            with self.assertRaises(ValueError): core.wave_percentages(bad)
        for settings in ({'seed':True},{'max_ticks':18001},{'threat':'shell'},{'map_path':'secret'}, {'stop_on_break':1}):
            with self.assertRaises(ValueError): core.validate_settings(settings)

    def test_outpost_settings_expand_public_approaches_and_disable_break_stop(self):
        legacy=core.validate_settings({})
        self.assertEqual(legacy['mode'],'survival')
        self.assertEqual(legacy['approaches'],['registered'])
        self.assertTrue(legacy['stop_on_break'])
        outpost=core.validate_settings(dict(mode='outpost',stop_on_break=True))
        self.assertEqual(outpost['approaches'],['registered','opposite','left','right'])
        self.assertFalse(outpost['stop_on_break'])
        self.assertEqual(outpost['occupation_seconds'],10)
        for settings in ({'mode':'guess'}, {'approaches':[]}, {'approaches':['registered','registered']},
                         {'approaches':['secret']}, {'occupation_seconds':True},
                         {'occupation_seconds':0}, {'occupation_seconds':61}):
            with self.assertRaises(ValueError): core.validate_settings(settings)

    def test_public_approaches_are_deterministic_distinct_and_outside_region(self):
        seen=[]
        original=copy.deepcopy(self.case)
        for approach in ('registered','opposite','left','right'):
            attackers,staging=core.stage_approach(self.case,['pawn']*3,self.catalog,self.map,approach)
            self.assertEqual((attackers,staging),core.stage_approach(self.case,['pawn']*3,self.catalog,self.map,approach))
            self.assertEqual(staging['approach_id'],approach)
            self.assertIn('nominal_positions',staging)
            self.assertEqual(staging['actual_positions'],[p['position'] for p in attackers])
            for attacker in attackers:
                p=attacker['position'];r=self.case['region']
                self.assertFalse(all(r['min'][a]<=p[a]<=r['max'][a] for a in (0,1)))
                self.assertTrue(all(0<p[a]<1024 for a in (0,1)))
            seen.append(tuple(attackers[0]['position']))
        self.assertEqual(len(set(seen)),4)
        self.assertEqual(self.case,original)

    def test_outpost_full_ladder_pairs_after_break_and_assessment_context(self):
        requests=[]
        def evaluate(runner,request,label,cancel):
            runner.calls+=1;requests.append(copy.deepcopy(request))
            return dict(status='ok',result=dict(fitness_qualified=True,
                extractors=[dict(node_index=0,survived=False)]))
        with patch.object(core._Runner,'evaluate',evaluate):
            summary=core.run_evaluation(self.layout,dict(mode='outpost',max_percent=70,max_ticks=30),
                self.bundle,'fake',self.root/'outpost')
        self.assertEqual(summary['native_calls'],24)
        self.assertEqual(summary['max_native_calls'],24)
        self.assertEqual(summary['stop_reason'],'ceiling')
        self.assertEqual([w['index'] for w in summary['waves']],list(range(12)))
        self.assertEqual([w['level_index'] for w in summary['waves']],[0,1,2]*4)
        self.assertEqual([w['percent'] for w in summary['waves']],[50,60,70]*4)
        self.assertTrue(all(w['outcome']=='broken' and 'assessment' in w for w in summary['waves']))
        for request,control in zip(requests[::2],requests[1::2]):
            self.assertEqual(request['attackers'],control['attackers'])
            self.assertEqual(control['defenders'],[])
        context=summary['assessment']['context']
        self.assertEqual(context['protected_nodes'],[0])
        self.assertEqual(context['region'],self.case['region'])
        self.assertEqual(context['occupation_seconds'],10)
        self.assertEqual(context['approaches'],['registered','opposite','left','right'])

    def test_unsafe_outpost_staging_remains_unknown_without_native_calls(self):
        self.map['passability'][0]['passable']=[False]*4096
        self.map_path.write_text(json.dumps(self.map))
        summary=core.run_evaluation(self.layout,dict(mode='outpost',max_percent=50),
            self.bundle,'missing',self.root/'unsafe')
        self.assertEqual(summary['native_calls'],0)
        self.assertEqual(len(summary['waves']),4)
        self.assertTrue(all(w['outcome']=='unknown' and not w['qualified'] and
                            w['assessment']['status']=='unavailable' for w in summary['waves']))
        for wave in summary['waves']:
            self.assertEqual(wave['staging']['approach_id'],wave['approach_id'])
            self.assertEqual(len(wave['staging']['nominal_positions']),3)
            self.assertIsNone(wave['staging']['actual_positions'])

    def test_opposite_staging_never_falls_back_to_only_safe_registered_corner(self):
        mask=self.map['passability'][0]
        mask['passable']=[False]*4096
        for row in range(6,19):
            for col in range(6,11):mask['passable'][row*64+col]=True
        registered,_=core.stage_approach(self.case,['pawn']*3,self.catalog,self.map,'registered')
        self.assertEqual(registered[0]['position'],[128,128])
        with self.assertRaisesRegex(ValueError,'opposite'):
            core.stage_approach(self.case,['pawn']*3,self.catalog,self.map,'opposite')

    def test_expanded_replay_lookup_is_bounded_by_registered_settings(self):
        output=self.root/'expanded';output.mkdir()
        core._write_json(output/'preregistration.json',dict(map_id='map',
            settings=dict(mode='outpost',max_percent=500)))
        core._write_json(output/'wave-183.json',dict(request_file='wave-183.input.json'))
        core._write_json(output/'wave-183.input.json',dict(max_ticks=30))
        core._write_json(output/'wave-183.result.json',dict(frames=[]))
        self.assertEqual(core.load_replay(output,183)['request']['max_ticks'],30)
        for bad in (184,True,-1,'183'):
            with self.assertRaises(ValueError):core.load_replay(output,bad)
        core._write_json(output/'wave-010.json',dict(request_file='wave-010.input.json'))
        prereg=output/'preregistration.json';prereg.write_text(json.dumps(dict(map_id='map',settings=dict(max_percent=70))))
        with self.assertRaises(ValueError):core.load_replay(output,10)

    def test_full_installed_resource_value_and_independent_work(self):
        cost=core.resource_cost([dict(definition=n) for n in ('gun','wall','stationary_armart')],self.units)
        self.assertEqual(cost,dict(metal=360,energy=1800,build_work=900,resource_value=390))

    def test_packet_floor_never_overshoots_and_cheap_wave_can_be_empty(self):
        for target in (0,26.99,27,53.99,54,100):
            force,cost=core.affordable_force(['pawn'],target,self.catalog)
            self.assertLessEqual(cost['resource_value'],target)
            self.assertEqual(len(force),int(target//27))
        force,cost=core.affordable_force(['pawn','pawn'],53.99,self.catalog)
        self.assertEqual(force,[])

    def test_snap_and_cost_without_mutating_layout(self):
        self.layout['defenders'][0]['position']=[511,515]
        before=copy.deepcopy(self.layout)
        checked=core.validate_layout(self.layout,self.bundle)
        self.assertTrue(checked['valid'],checked)
        self.assertEqual(checked['layout']['defenders'][0]['position'],[512,512])
        self.assertTrue(checked['warnings'])
        self.assertEqual(self.layout,before)

    def test_faction_finite_bounds_overlap_and_work_budget(self):
        mutations=[lambda x:x.update(faction='cortex'),
                   lambda x:x['defenders'][0].update(position=[float('nan'),512]),
                   lambda x:x['defenders'][0].update(position=[0,512]),
                   lambda x:x['defenders'].append(copy.deepcopy(x['defenders'][0])),
                   lambda x:x['defenders'][0].update(position=[800,800]),
                   lambda x:x.update(protected_nodes=[True]),
                   lambda x:x.update(region=dict(min=[-1,0],max=[900,900])),
                   lambda x:x.update(budget=dict(resource_value=1000,build_work=1)),
                   lambda x:x.update(map_path='C:/secret')]
        for mutate in mutations:
            layout=copy.deepcopy(self.layout); mutate(layout)
            self.assertFalse(core.validate_layout(layout,self.bundle)['valid'],layout)

    def test_extreme_json_integers_are_rejected_without_numeric_overflow(self):
        huge=10**400
        self.layout['defenders'][0]['position']=[huge,512]
        self.assertFalse(core.validate_layout(self.layout,self.bundle)['valid'])
        self.layout['defenders'][0]['position']=[512,512]
        self.layout['budget']=dict(resource_value=huge,build_work=5000)
        self.assertFalse(core.validate_layout(self.layout,self.bundle)['valid'])
        for settings in ({'seed':huge},{'max_ticks':huge},{'max_percent':huge}):
            with self.assertRaises(ValueError):core.validate_settings(settings)

    def test_slope_water_and_empty_draft(self):
        self.map['heights']['values']=[-2]*4225
        self.map_path.write_text(json.dumps(self.map))
        self.assertFalse(core.validate_layout(self.layout,self.bundle)['valid'])
        self.map['heights']['values']=[x*20 for z in range(65) for x in range(65)]
        self.map_path.write_text(json.dumps(self.map))
        self.assertFalse(core.validate_layout(self.layout,self.bundle)['valid'])
        self.map['heights']['values']=[10]*4225
        self.map_path.write_text(json.dumps(self.map))
        self.layout['defenders']=[]
        self.assertTrue(core.validate_layout(self.layout,self.bundle)['valid'])
        with self.assertRaises(ValueError):
            core.run_evaluation(self.layout,{},self.bundle,'missing',self.root/'out',None,None)

    def test_dry_ground_satisfies_zero_minimum_water_depth(self):
        for unit in self.catalog['unit_catalog'].values():
            unit['min_water_depth']=0
        self.catalog_path.write_text(json.dumps(self.catalog))
        self.assertTrue(core.validate_layout(self.layout,self.bundle)['valid'])

    def test_bundle_hash_mismatch_is_rejected_before_native_work(self):
        self.bundle['maps']['map']['catalog_sha256']='0'*64
        with self.assertRaises(ValueError):
            core.validate_layout(self.layout,self.bundle)

    def test_conservative_pair_classification(self):
        result=dict(fitness_qualified=True,extractors=[dict(node_index=0,survived=True)])
        survived=dict(status='ok',result=result)
        broken=copy.deepcopy(survived); broken['result']['extractors'][0]['survived']=False
        unknown=copy.deepcopy(broken);unknown['result']['fitness_qualified']=False
        self.assertEqual(core.classify_pair(survived,broken,self.case)[0],'resisted')
        self.assertEqual(core.classify_pair(survived,survived,self.case)[0],'unknown')
        self.assertEqual(core.classify_pair(broken,unknown,self.case)[:2],('broken',True))
        self.assertEqual(core.classify_pair(broken,broken,self.case)[0],'broken')

    def test_deny_region_accepts_large_native_entry_count(self):
        case=dict(self.case,mission='deny_region')
        defended=dict(status='ok',result=dict(fitness_qualified=True,breakthroughs=0))
        control=dict(status='ok',result=dict(fitness_qualified=True,breakthroughs=200))
        self.assertEqual(core.classify_pair(defended,control,case)[0],'resisted')

    def test_bounded_fresh_pairs_replay_and_no_reuse(self):
        def evaluate(runner,request,label,cancel):
            runner.calls+=1
            result=dict(schema_version=1,case_id=request['case_id'],seed=request['seed'],ticks=request['max_ticks'],
                        fitness_qualified=True,extractors=[dict(node_index=0,survived=bool(request['defenders']))],
                        frames=[dict(tick=0,units=[])])
            core._write_json(runner.output/f'{label}.input.json',request)
            core._write_json(runner.output/f'{label}.result.json',result)
            return dict(status='ok',result=result)
        waves=[]
        with patch.object(core._Runner,'evaluate',evaluate):
            summary=core.run_evaluation(self.layout,dict(max_percent=70,max_ticks=30),self.bundle,
                'fake',self.root/'run',None,waves.append)
        self.assertEqual(summary['native_calls'],6)
        self.assertEqual([w['percent'] for w in waves],[50,60,70])
        self.assertTrue(all(w['actual_cost']<=w['target_cost'] for w in waves))
        self.assertEqual(core.load_replay(self.root/'run',0)['request']['max_ticks'],30)
        self.assertTrue((self.root/'run'/'preregistration.json').exists())
        with self.assertRaises(FileExistsError):
            core.run_evaluation(self.layout,dict(max_percent=50),self.bundle,'fake',self.root/'run',None,None)

    def test_unknown_calls_are_not_retried_and_qualified_break_stops(self):
        for qualify,expected_calls in ((False,6),(True,2)):
            def evaluate(runner,request,label,cancel):
                runner.calls+=1
                return dict(status='ok',result=dict(fitness_qualified=qualify,
                    extractors=[dict(node_index=0,survived=False)]))
            with patch.object(core._Runner,'evaluate',evaluate):
                summary=core.run_evaluation(self.layout,dict(max_percent=70,max_ticks=30),self.bundle,
                    'fake',self.root/f'qualify-{qualify}',None,None)
            self.assertEqual(summary['native_calls'],expected_calls)
            self.assertEqual(summary['stop_reason'],'breaking_point' if qualify else 'ceiling')

    def test_assessment_error_does_not_change_legacy_qualified_break(self):
        def evaluate(runner,request,label,cancel):
            runner.calls+=1
            return dict(status='ok',result=dict(fitness_qualified=True,
                extractors=[dict(node_index=0,survived=False)]))
        with patch.object(core._Runner,'evaluate',evaluate), patch(
                'defense_workshop_assessment.assess_pair',side_effect=ValueError('incomplete assessment evidence')):
            summary=core.run_evaluation(self.layout,dict(max_percent=70,max_ticks=30),
                self.bundle,'fake',self.root/'assessment-error')
        self.assertEqual(summary['native_calls'],2)
        self.assertEqual(summary['waves'][0]['outcome'],'broken')
        self.assertEqual(summary['waves'][0]['assessment']['status'],'unavailable')

    def test_unaffordable_wave_spends_no_calls_and_is_not_a_win(self):
        for name in ('gun',):
            next(u for u in self.units if u['id']==name)['cost'].update(metal=1,energy=0)
        summary=core.run_evaluation(self.layout,dict(max_percent=70),self.bundle,'missing',self.root/'cheap',None,None)
        self.assertEqual(summary['native_calls'],0)
        self.assertTrue(all(w['outcome']=='unaffordable' and not w['qualified'] for w in summary['waves']))

    def test_cancellation_before_run_spends_no_slots(self):
        cancelled=threading.Event();cancelled.set()
        summary=core.run_evaluation(self.layout,dict(max_percent=50),self.bundle,'fake',self.root/'cancel',cancelled,None)
        self.assertEqual(summary['status'],'cancelled')
        self.assertEqual(summary['native_calls'],0)

    def test_runner_preregisters_and_cancels_only_owned_child(self):
        script=self.root/'fake.py'
        script.write_text('import time\ntime.sleep(20)\n')
        runner=core._Runner([sys.executable,str(script)],self.root/'runner',2,timeout=2)
        request=dict(case_id='case',max_ticks=30)
        event=threading.Event()
        timer=threading.Timer(.2,event.set); timer.start()
        try: record=runner.evaluate(request,'wave',event)
        finally: timer.join()
        self.assertEqual(record['status'],'cancelled')
        self.assertEqual(runner.calls,1)
        registration=json.loads(runner.ledger.read_text().splitlines()[0])
        self.assertTrue(registration['recorded_before_execution'])
        self.assertTrue((runner.output/'wave.evaluation.json').exists())

    def test_native_executable_is_snapshotted_before_first_call(self):
        executable=self.root/'native.exe';executable.write_bytes(b'original native bytes')
        seen=[]
        def evaluate(runner,request,label,cancel):
            seen.append(Path(runner.command[0]).read_bytes())
            executable.write_bytes(b'changed source executable')
            runner.calls+=1
            return dict(status='failed')
        with patch.object(core._Runner,'evaluate',evaluate):
            core.run_evaluation(self.layout,dict(max_percent=50),self.bundle,executable,self.root/'snap',None,None)
        self.assertEqual(seen,[b'original native bytes']*2)


if __name__=='__main__': unittest.main()
