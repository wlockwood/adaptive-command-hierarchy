import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

FILE=Path(__file__).with_name('prepare-hybrid-training.py')
if FILE.exists():
    spec=importlib.util.spec_from_file_location('prepare_hybrid_test',FILE);prepare=importlib.util.module_from_spec(spec);spec.loader.exec_module(prepare)
else:prepare=None


def write(path,value):
    path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps(value),encoding='utf8')


def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()


class PrepareTests(unittest.TestCase):
    def fixture(self,tmp):
        root=Path(tmp)/'qualified';root.mkdir();data=root/'frozen';data.mkdir()
        for name in ('trainer.exe','catalog.json','pools.json'):(data/name).write_bytes(b'qualified bytes')
        legacy=root/'legacy-profile.json';write(legacy,{'source_campaign':'fixture-only'})
        write(root/'sampling.json',{'seed':7,'cases':4})
        profile={'schema_version':1,'source_profile':str(legacy),'trainer':str(data/'trainer.exe'),'catalog':str(data/'catalog.json'),
                 'pools':str(data/'pools.json'),'sampling_config':str(root/'sampling.json'),'workers':32,'seed':7,'update_episodes':2,
                 'panel_cases':4,'job_seconds':30,'evaluation_interval_seconds':10,'lineage_prepared_dirs':[str(Path(tmp)/'older')]}
        profile['input_sha256']={str(p):sha(p) for p in [data/'trainer.exe',data/'catalog.json',data/'pools.json',legacy,root/'sampling.json']}
        # Old source-tool hashes may differ; new profiles must bind CURRENT scripts.
        profile['input_sha256'][str(FILE.with_name('run-hybrid-training.py'))]='old tool hash'
        write(root/'profile.json',profile)
        write(root/'ready-sha256.json',{name:sha(root/name) for name in ('profile.json','sampling.json')})
        actor={'schema_version':1,'feature_schema':'ach-platoon-features-v3','input_names':['x'],
               'action_names':['direct','screen','pincer','regroup'],'hidden':1,'parameters':[0]*10}
        return root,actor

    def test_prepare_copies_qualified_data_and_binds_current_tools(self):
        self.assertIsNotNone(prepare,'new profile preparer is required')
        with tempfile.TemporaryDirectory() as tmp:
            root,actor=self.fixture(tmp);before={str(p):p.read_bytes() for p in root.rglob('*') if p.is_file()};out=Path(tmp)/'new'
            with patch.object(prepare.legacy,'select_source',return_value=(root,{},root/'checkpoint.json',actor,'unused')):
                result=prepare.prepare_profile(root,out,workers=4)
            self.assertEqual(result['workers'],4);self.assertTrue(result['retention']['enabled'])
            self.assertEqual(result['lineage_prepared_dirs'][0],str(root.resolve()))
            self.assertEqual(json.loads(Path(result['baseline_actor']).read_text()),actor)
            for key in ('trainer','catalog','pools'):
                self.assertEqual(Path(result[key]).read_bytes(),Path(json.loads((root/'profile.json').read_text())[key]).read_bytes())
                self.assertTrue(Path(result[key]).is_relative_to(out))
            self.assertEqual(result['actor_contract']['input_names'],['x'])
            for filename,digest in result['input_sha256'].items():self.assertEqual(sha(Path(filename)),digest)
            for name,digest in json.loads((out/'ready-sha256.json').read_text()).items():self.assertEqual(sha(out/name),digest)
            self.assertEqual(before,{str(p):p.read_bytes() for p in root.rglob('*') if p.is_file()})

    def test_changed_data_and_ready_profile_refuse_before_creating_output(self):
        self.assertIsNotNone(prepare)
        with tempfile.TemporaryDirectory() as tmp:
            root,actor=self.fixture(tmp);out=Path(tmp)/'new'
            (root/'frozen/trainer.exe').write_bytes(b'changed')
            with self.assertRaises(ValueError):prepare.prepare_profile(root,out)
            self.assertFalse(out.exists())
        with tempfile.TemporaryDirectory() as tmp:
            root,actor=self.fixture(tmp);out=Path(tmp)/'new';profile=json.loads((root/'profile.json').read_text());profile['workers']=4;write(root/'profile.json',profile)
            with self.assertRaises(ValueError):prepare.prepare_profile(root,out)
            self.assertFalse(out.exists())

    def test_invalid_budgets_existing_output_and_invalid_actor_refuse(self):
        self.assertIsNotNone(prepare)
        with tempfile.TemporaryDirectory() as tmp:
            root,actor=self.fixture(tmp);out=Path(tmp)/'new'
            for kwargs in ({'workers':3},{'soft_bytes':5,'hard_bytes':4},{'minimum_free_bytes':-1}):
                with self.assertRaises(ValueError):prepare.prepare_profile(root,out,**kwargs)
            out.mkdir()
            with self.assertRaises(ValueError):prepare.prepare_profile(root,out)
            self.assertEqual(list(out.iterdir()),[])
            with patch.object(prepare.legacy,'select_source',return_value=(root,{},root/'checkpoint.json',{},'unused')):
                with self.assertRaises(ValueError):prepare.prepare_profile(root,Path(tmp)/'invalid')
            self.assertFalse((Path(tmp)/'invalid').exists())

    def test_missing_data_binding_and_ready_path_escape_refuse(self):
        self.assertIsNotNone(prepare)
        with tempfile.TemporaryDirectory() as tmp:
            root,actor=self.fixture(tmp);profile=json.loads((root/'profile.json').read_text());profile['input_sha256'].pop(profile['catalog']);write(root/'profile.json',profile)
            ready=json.loads((root/'ready-sha256.json').read_text());ready['profile.json']=sha(root/'profile.json');write(root/'ready-sha256.json',ready)
            with self.assertRaises(ValueError):prepare.prepare_profile(root,Path(tmp)/'new')
            self.assertFalse((Path(tmp)/'new').exists())
        with tempfile.TemporaryDirectory() as tmp:
            root,actor=self.fixture(tmp);outside=Path(tmp)/'outside';outside.write_text('unchanged')
            ready=json.loads((root/'ready-sha256.json').read_text());ready['../outside']=sha(outside);write(root/'ready-sha256.json',ready)
            with self.assertRaises(ValueError):prepare.prepare_profile(root,Path(tmp)/'new')
            self.assertEqual(outside.read_text(),'unchanged')

    def test_prepare_does_not_launch_processes_and_applies_custom_retention(self):
        self.assertIsNotNone(prepare)
        with tempfile.TemporaryDirectory() as tmp:
            root,actor=self.fixture(tmp);history=Path(tmp)/'retained'
            with patch.object(prepare.legacy,'select_source',return_value=(root,{},root/'checkpoint.json',actor,'unused')),patch('subprocess.run',side_effect=AssertionError('native process forbidden')),patch('subprocess.Popen',side_effect=AssertionError('native process forbidden')):
                profile=prepare.prepare_profile(root,Path(tmp)/'new',soft_bytes=1,hard_bytes=2,history_limit_bytes=3,minimum_free_bytes=4,history_root=history)
            self.assertEqual(profile['retention'],{'schema':1,'enabled':True,'soft_bytes':1,'hard_bytes':2,'history_limit_bytes':3,'minimum_free_bytes':4,'history_root':str(history)})
            self.assertEqual(profile['source_profile'],str(root/'legacy-profile.json'))

    def test_cli_help_requires_no_native_process(self):
        import subprocess
        import sys
        self.assertIsNotNone(prepare)
        result=subprocess.run([sys.executable,'-B',str(FILE),'--help'],capture_output=True,text=True)
        self.assertEqual(result.returncode,0,result.stderr);self.assertIn('--history-limit-gib',result.stdout)

if __name__=='__main__':unittest.main()
