import copy
import unittest
from test_construction_pressure_availability import evidence, CATALOG
from construction_pressure_availability import analyze

def station_evidence():
    e=evidence();t=e['threats'][0];t['position']=[150,0]
    t['fire_gate']={}
    t['closing']=dict(witness='approach_station_v1',observed_at=10,
        model_sha256='b'*64, source='actor_public_route',complete_path=True,path_clear=True,
        target_compatible=True,movement_class='bot',target_key=copy.deepcopy(e['project']['key']),
        bound_basis='conditional_observed_approach',path=[[150,0],[80,0]],
        previous_tick=9,previous_position=[153,0],previous_unit=900,previous_identity='pawn',
        previous_visibility='line_of_sight',previous_position_error=0,
        reach_interval_ticks=[70/90*30,90],valid_until=100,
        attack_station=[80,0],target_position=[0,0],target_body_included=True,
        known_body_inventory_complete=True,native_effective_range=100,
        unknown_heading_method='worst_turn_stop_disk_v1',map_sha256='c'*64,
        position_encoding='native_f32',
        catalog_sha256=e['criteria']['catalog_sha256'],source_unit=900,target_unit=300,
        fire_opportunity='unknown')
    t['closing'].update(future_public_fire_path_compatible=True,fire_path_model='positive_gravity_arc_above_clear_chord_v1')
    e['criteria']['horizon_ticks']=100
    return e

class StationContractTests(unittest.TestCase):
    def status(self,e):return analyze(e,CATALOG)['credible_closing_threat']['status']
    def test_clear_station_need_not_enter_occupied_center(self):
        self.assertEqual(self.status(station_evidence()),'available')
        self.assertEqual(analyze(station_evidence(),CATALOG)['instantaneous_fire_opportunity']['status'],'unknown')
    def test_missing_or_wrong_station_bindings_fail_closed(self):
        for field,value in [('target_body_included',False),('known_body_inventory_complete',False),
             ('attack_station',[0,0]),('target_position',[1,0]),('native_effective_range',79),
             ('map_sha256','bad'),('catalog_sha256','d'*64),('source_unit',901),('target_unit',301),
             ('unknown_heading_method','instant'),('witness','unknown_version'),
             ('future_public_fire_path_compatible',False),('fire_path_model','range_only')]:
            with self.subTest(field=field):
                e=station_evidence();e['threats'][0]['closing'][field]=value
                self.assertEqual(self.status(e),'unknown')
    def test_native_f32_rounding_is_bounded_without_arbitrary_speed_tolerance(self):
        e=station_evidence();t=e['threats'][0];t['position']=[2094.060791015625,861.7186889648438]
        t['closing']['path'][0]=t['position'];t['closing']['previous_position']=[2096.8369140625,862.5574340820312]
        # Use a short matching station for source speed90, then exceed its real quantization interval.
        t['closing']['attack_station']=[2070,840];t['closing']['path'][-1]=[2070,840]
        e['project']['frame_position']=[2000,840];t['closing']['target_position']=[2000,840]
        self.assertEqual(self.status(e),'available')
        t['closing']['previous_position']=[2100,862]
        self.assertEqual(self.status(e),'unknown')
    def test_station_path_time_cannot_subtract_weapon_range_twice(self):
        e=station_evidence();e['threats'][0]['closing']['reach_interval_ticks']=[0,1]
        self.assertEqual(self.status(e),'unknown')
    def test_center_endpoint_legacy_is_preserved(self):
        e=station_evidence();t=e['threats'][0];t['closing'].pop('witness');t['closing']['path'][-1]=[0,0]
        self.assertEqual(self.status(e),'available')
    def test_declared_station_episode_cannot_downgrade_to_legacy_center(self):
        e=station_evidence();e['closing_witness_contract']='approach_station_v1'
        e['threats'][0]['closing'].pop('witness');e['threats'][0]['closing']['path'][-1]=[0,0]
        self.assertEqual(self.status(e),'unknown')

class UnknownAttributionReceiptTests(unittest.TestCase):
    def response(self,mutate=None):
        e=evidence();e['response']['reason']='unknown_exact_threat_attribution'
        if mutate:mutate(e)
        return analyze(e,CATALOG)['response']
    def test_exact_cancel_receipt_acceptance_remains_separate_from_unknown_causation(self):
        r=self.response()
        self.assertEqual(r['status'],'unknown_threat_correlation')
        self.assertIs(r['native_acceptance_recorded_separately'],True)
    def test_missing_receipt_fields_cannot_claim_native_acceptance(self):
        for field in ['proposal','acknowledged_proposal','applied_tick','accepted']:
            with self.subTest(field=field):
                r=self.response(lambda e:e['response'].pop(field))
                self.assertIs(r['native_acceptance_recorded_separately'],False)
    def test_wrong_proposal_or_ack_cannot_claim_native_acceptance(self):
        for field,value in [('proposal',22),('proposal',0),('proposal',True),
                            ('acknowledged_proposal',22),('acknowledged_proposal',None),('acknowledged_proposal',True)]:
            with self.subTest(field=field,value=value):
                r=self.response(lambda e:e['response'].__setitem__(field,value))
                self.assertIs(r['native_acceptance_recorded_separately'],False)
    def test_invalid_application_tick_cannot_claim_native_acceptance(self):
        for value in [None,9,71,12.0,True]:
            with self.subTest(value=value):
                r=self.response(lambda e:e['response'].__setitem__('applied_tick',value))
                self.assertIs(r['native_acceptance_recorded_separately'],False)
    def test_cancel_requires_matching_cancellation_lifecycle(self):
        for field,value in [('terminal_state','completed'),('terminal_tick',13),('terminal_tick',None)]:
            with self.subTest(field=field,value=value):
                r=self.response(lambda e:e['project'].__setitem__(field,value))
                self.assertIs(r['native_acceptance_recorded_separately'],False)
    def test_retreat_receipt_and_unsupported_kind_remain_distinct(self):
        r=self.response(lambda e:e['response'].__setitem__('kind','retreat'))
        self.assertIs(r['native_acceptance_recorded_separately'],True)
        self.assertEqual(r['status'],'unknown_threat_correlation')
        r=self.response(lambda e:e['response'].__setitem__('kind','unrelated'))
        self.assertIs(r['native_acceptance_recorded_separately'],False)

if __name__=='__main__':unittest.main()
