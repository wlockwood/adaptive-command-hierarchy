"""Side-scope protocol tests. Pure helpers and controlled FAKE children, zero Worlds."""
import copy
import json
from pathlib import Path
import unittest
import opening_pilot_executor as ex
import opening_pilot_plan as pilot
from test_opening_pilot_executor import Base, FAKE_NATIVE, FAKE_EVIDENCE, write_json, sha

SCOPE="candidate_side_fixed_opponent"
def template():
    return {"adaptive_economy":{"interval_ticks":120,"max_expansions":4},
            "investment_policy_per_side":[None,{"behavior":"greedy","seed":77,"model":{"version":"fixed"}}]}

class MaterializationTests(unittest.TestCase):
    def test_only_candidate_policy_and_clock_change_without_aliasing_or_mutating_template(self):
        before=template();original=copy.deepcopy(before);candidate={"behavior":"sampled","seed":19,"model":{"version":"new"}}
        actual,opponent=ex._fixed_opponent_scenario(before,0,candidate,90)
        self.assertEqual(before,original)
        self.assertNotIn("investment_policy",actual)
        self.assertNotIn("adaptive_economy",actual)
        self.assertEqual(actual["investment_policy_per_side"][0],candidate)
        self.assertEqual(actual["investment_policy_per_side"][1],original["investment_policy_per_side"][1])
        self.assertEqual(actual["adaptive_economy_per_side"][0]["interval_ticks"],90)
        self.assertEqual(actual["adaptive_economy_per_side"][1]["interval_ticks"],120)
        self.assertEqual(opponent["side"],1)
        self.assertEqual(opponent["policy_sha256"],ex.digest(original["investment_policy_per_side"][1]))
        actual["adaptive_economy_per_side"][0]["max_expansions"]=1
        self.assertEqual(actual["adaptive_economy_per_side"][1]["max_expansions"],4)
        candidate["seed"]=999
        self.assertEqual(actual["investment_policy_per_side"][0]["seed"],19)

    def test_reverse_candidate_and_explicitly_disabled_opponent_economy_are_preserved(self):
        cfg={"adaptive_economy_per_side":[None,{"interval_ticks":120}],"investment_policy_per_side":[None,None]}
        actual,opponent=ex._fixed_opponent_scenario(cfg,1,{"behavior":"teacher","seed":2},60)
        self.assertIsNone(actual["adaptive_economy_per_side"][0])
        self.assertIsNone(actual["investment_policy_per_side"][0])
        self.assertEqual(actual["adaptive_economy_per_side"][1]["interval_ticks"],60)
        self.assertEqual(opponent["side"],0)

    def test_ambiguous_or_already_bound_candidate_and_missing_economy_refuse(self):
        for kind in ["global_policy","bound_candidate","global_and_local_economy","missing_economy","bad_array"]:
            cfg=template()
            if kind=="global_policy":cfg["investment_policy"]={"behavior":"teacher","seed":1}
            elif kind=="bound_candidate":cfg["investment_policy_per_side"][0]={"behavior":"teacher","seed":1}
            elif kind=="global_and_local_economy":cfg["adaptive_economy_per_side"]=[{},None]
            elif kind=="missing_economy":cfg.pop("adaptive_economy")
            else:cfg["investment_policy_per_side"]=[None]
            with self.subTest(kind=kind),self.assertRaises(ex.ExecutorError):
                ex._fixed_opponent_scenario(cfg,0,{"behavior":"teacher","seed":2},90)

    def test_event_driven_learning_and_invalid_side_are_refused(self):
        cfg=template();cfg["builder_scheduling"]={"event_driven_refill":True}
        with self.assertRaises(ex.ExecutorError):ex._fixed_opponent_scenario(cfg,0,{"behavior":"teacher","seed":1},90)
        for side in [True,-1,2]:
            with self.assertRaises(ex.ExecutorError):ex._fixed_opponent_scenario(template(),side,{},90)

    def test_opponent_policy_needs_its_economy_and_global_incremental_planner_is_not_rewritten(self):
        for case in ['opponent_economy','incremental']:
            cfg=template()
            if case=='opponent_economy':
                economy=cfg.pop('adaptive_economy');cfg['adaptive_economy_per_side']=[economy,None]
            else:cfg['builder_scheduling']={'incremental_extractors':{'max_additional':2}}
            with self.subTest(case=case),self.assertRaises(ex.ExecutorError):
                ex._fixed_opponent_scenario(cfg,0,{'behavior':'teacher','seed':1},90)

class ScopedProtocolTests(Base):
    def scoped_environment(self):
        for row in self.env.manifest["layouts"]:
            for entry in row["configs"].values():
                path=self.env.bundle/entry["path"];cfg=json.loads(path.read_text())
                cfg["adaptive_economy"]["interval_ticks"]=120
                cfg["investment_policy_per_side"]=[None,{"behavior":"greedy","seed":77,"model":copy.deepcopy(self.env.actor)}]
                write_json(path,cfg);entry["sha256"]=sha(path.read_bytes())
        write_json(self.env.manifest_path,self.env.manifest)
        native=FAKE_NATIVE.replace('cfg["investment_policy"]','active_policy')
        native=native.replace('cfg = json.load(open(scenario, encoding="utf-8"))',
            'cfg = json.load(open(scenario, encoding="utf-8"))\nactive_policy = cfg["investment_policy_per_side"][json.load(open(os.path.join(inv_dir,"registration.json")))["focal_side"]]')
        evidence=FAKE_EVIDENCE.replace('policy = manifest["resolved_config"]["investment_policy"]',
            'policy = manifest["resolved_config"]["investment_policy_per_side"][binding["side"]]')
        evidence=evidence.replace('manifest["resolved_config"]["adaptive_economy"]["interval_ticks"]',
            'manifest["resolved_config"]["adaptive_economy_per_side"][binding["side"]]["interval_ticks"]')
        (self.env.frozen/'fake_native.py').write_text(native,encoding='utf-8')
        (self.env.frozen/'fake_evidence.py').write_text(evidence,encoding='utf-8')
        self.env.native_sha=sha((self.env.frozen/'fake_native.py').read_bytes())
        write_json(self.env.root/'qualification.json',self.env.qualification())
        self.env.spec=self.env.build_spec();self.env.spec['policy_scope']=SCOPE;self.env.write_spec()
        self.env.plan_dir=self.env.root/'scoped-run'
        pilot.write_plan(self.env.build_plan_spec(),self.env.plan_dir)
        self.env.control({})

    def test_new_scope_has_a_distinct_pair_identity_and_truthful_preflight(self):
        legacy=self.env.executor(mode='check_only')
        old=legacy._pair_identity('lay1#A',0,11)
        self.env.spec['policy_scope']=SCOPE;self.env.write_spec()
        scoped=self.env.executor(mode='check_only');new=scoped._pair_identity('lay1#A',0,11)
        self.assertNotIn('policy_scope',old)
        self.assertEqual(new['policy_scope'],SCOPE)
        self.assertNotEqual(ex.digest(old),ex.digest(new))
        self.assertEqual(new['fixed_opponent']['side'],1)
        self.assertTrue(any('fixed opponent' in s.lower() for s in scoped.report['limitations']))
        self.assertEqual(self.env.launches(),[])

    def test_fake_reference_learning_update_never_replaces_the_opponent(self):
        self.scoped_environment();executor=self.env.executor()
        ids=self.env.pair(executor)
        receipt=executor.update_batch(ids)
        self.assertEqual(receipt['new_checkpoint']['update_index'],1)
        result=executor.run_learning_episode(self.env.job('after-update','lay1#A',11,0,889))
        self.assertEqual(result['status'],'success')
        observed=[]
        for path in (self.env.plan_dir/'invocations').glob('*/registration.json'):
            reg=json.loads(path.read_text());cfg=json.loads(Path(reg['scenario']['path']).read_text())
            self.assertEqual(reg['policy_scope'],SCOPE)
            self.assertEqual(cfg['investment_policy_per_side'][1],{'behavior':'greedy','seed':77,'model':self.env.actor})
            self.assertEqual(cfg['adaptive_economy_per_side'][1]['interval_ticks'],120)
            self.assertEqual(cfg['adaptive_economy_per_side'][0]['interval_ticks'],90)
            self.assertEqual(reg['fixed_opponent']['policy_sha256'],ex.digest(cfg['investment_policy_per_side'][1]))
            observed.append((reg['behavior'],reg['actor_update_index'],cfg['investment_policy_per_side'][0]))
        self.assertTrue(any(kind=='teacher' for kind,_,_ in observed))
        self.assertTrue(any(index==1 and p['model']!=self.env.actor for _,index,p in observed))

if __name__=='__main__':unittest.main()
