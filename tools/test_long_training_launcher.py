"""Prepared launcher must continue its newest committed actor and freeze limits."""
import contextlib
import datetime
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock,patch

ROOT=Path(__file__).resolve().parents[1]
SPEC=importlib.util.spec_from_file_location('long_launcher',ROOT/'tools/launch-long-training.py')
launcher=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(launcher)


class LongTrainingLauncher(unittest.TestCase):
    def write(self,path,value):
        path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps(value));return path
    def source(self,root,name,when,weight):
        p=root/name;plan=self.write(p/'plan.json',{'identity':name});actor={'feature_schema':'ach-platoon-features-v3','weight':weight}
        checkpoint=self.write(p/'batch/learning/checkpoint.json',{'actor':actor})
        self.write(p/'state.json',{'stage':'stopped','plan_sha256':launcher.sha(plan),'completed':[
            {'run':str(checkpoint.parent),'raw_actor_sha256':launcher.hashlib.sha256(json.dumps(actor,sort_keys=True).encode()).hexdigest(),'completed_utc':when}]})
        return p,actor
    def test_selects_latest_committed_actor_across_prior_launches(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);base,_=self.source(root,'base','2026-10-25T14:00:00+00:00',1)
            newer,actor=self.source(root,'newer','2026-10-26T07:30:00+00:00',2)
            self.write(root/'launches/old/launch.json',{'output':str(newer)})
            profile={'source_campaign':str(base),'source_plan_sha256':launcher.sha(base/'plan.json')}
            source,state,checkpoint,selected,actor_hash=launcher.select_source(profile,root)
            self.assertEqual(source,newer);self.assertEqual(selected,actor)
    def test_rejects_changed_checkpoint_instead_of_silently_falling_back(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);base,_=self.source(root,'base','2026-10-25T14:00:00+00:00',1)
            newer,_=self.source(root,'newer','2026-10-26T07:30:00+00:00',2)
            self.write(root/'launches/old/launch.json',{'output':str(newer)})
            self.write(newer/'batch/learning/checkpoint.json',{'actor':{'feature_schema':'ach-platoon-features-v3'}})
            profile={'source_campaign':str(base),'source_plan_sha256':launcher.sha(base/'plan.json')}
            with self.assertRaisesRegex(ValueError,'actor hash'):launcher.select_source(profile,root)
    def test_duration_is_positive_finite_and_not_limited_to_one_week(self):
        now=datetime.datetime(2026,10,26,tzinfo=datetime.timezone.utc)
        for hours in [1/3600,24,48,200,1000]:
            cutoff=launcher.deadline_after(hours,now)
            self.assertAlmostEqual((cutoff-now).total_seconds(),hours*3600)
        for hours in [0,-1,float('nan'),float('inf')]:
            with self.subTest(hours=hours),self.assertRaises(ValueError):launcher.deadline_after(hours,now)
    def test_watchdog_limits_and_selected_actor_are_in_launch_command(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);base,_=self.source(root,'base','2026-10-25T14:00:00+00:00',1)
            profile=dict(source_campaign=str(base),source_plan_sha256=launcher.sha(base/'plan.json'),input_sha256={},hours=24,
                workers=32,continuation='actor',training_scope='platoon',trainer='trainer',catalog='catalog',pools='pools',
                seed=1,iterations_per_batch=1,episode_schedule='longest_estimated_work_first_v1',initial_phase_fusion='dev_train_first_rollout_v1',
                stall_seconds=300,batch_seconds=1800)
            self.write(root/'profile.json',profile)
            def run(command,**kwargs):return Mock(returncode=0,stdout='0\n')
            with patch.object(launcher,'REPO',root),\
                 patch.object(launcher.sys,'argv',['launch','--prepared-dir',str(root),'--hours','200']),patch.object(launcher.subprocess,'run',side_effect=run) as prepare,\
                 patch.object(launcher.subprocess,'call',return_value=0),contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(launcher.main(),0)
            command=prepare.call_args_list[-1].args[0]
            self.assertEqual(command[command.index('--stall-seconds')+1],'300')
            self.assertEqual(command[command.index('--batch-seconds')+1],'1800')


if __name__=='__main__':unittest.main()
