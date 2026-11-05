"""Portable explicit-helper selection and identity checks; no engine/World."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import types
import unittest
from unittest.mock import patch
from normalize_pressure import main,run_geometry,sha

HERE=Path(__file__).resolve().parent

class HelperPlumbingTests(unittest.TestCase):
    def test_consumed_input_drift_cannot_publish_a_success_summary(self):
        # No native fixture is needed: mutate an external helper input while
        # the helper is running, before any result may be published.
        for changed_input in ['model','catalog','map','result','replay']:
            with self.subTest(changed_input=changed_input),tempfile.TemporaryDirectory() as temp:
                root=Path(temp);run=root/'capture';(run/'inputs').mkdir(parents=True)
                paths={key:run/name for key,name in dict(result='result.json',replay='replay.json',catalog='inputs/catalog.json',map='inputs/map.json').items()}
                for path in paths.values():path.write_text('{}')
                model=root/'model.json';model.write_bytes((HERE/'model-v1.json').read_bytes());paths['model']=model
                helper=root/'helper';helper.write_bytes(b'fixture helper');out=root/'out'
                capture=types.SimpleNamespace(replay={'ticks_per_second':30},decisions={},progress=[(0,0)],terminals=[],native_receipts=lambda:[])
                def drift(*args):
                    paths[changed_input].write_bytes(paths[changed_input].read_bytes()+b' ')
                    return [],sha(helper.read_bytes())
                argv=['normalize_pressure.py','--helper',str(helper),'--run',str(run),'--job','10','--model',str(model),'--out',str(out)]
                with patch('sys.argv',argv),patch('normalize_pressure.Capture',return_value=capture),patch('normalize_pressure.run_geometry',side_effect=drift):
                    with self.assertRaisesRegex(ValueError,'input bytes changed'):
                        main()
                self.assertFalse((out/'summary.json').exists(),'drift must refuse before publishing success-shaped evidence')

    def test_cli_requires_explicit_helper_before_creating_output(self):
        with tempfile.TemporaryDirectory() as temp:
            out=Path(temp)/'out'
            p=subprocess.run([sys.executable,'-I',str(HERE/'normalize_pressure.py'),'--run',temp,'--job','10','--out',str(out)],capture_output=True,text=True)
            self.assertEqual(p.returncode,2);self.assertIn('--helper',p.stderr);self.assertFalse(out.exists())
    def test_cli_refuses_missing_or_directory_helper_before_output(self):
        with tempfile.TemporaryDirectory() as temp:
            for helper in [Path(temp)/'missing',Path(temp)]:
                out=Path(temp)/'out'
                p=subprocess.run([sys.executable,'-I',str(HERE/'normalize_pressure.py'),'--helper',str(helper),'--run',temp,'--job','10','--out',str(out)],capture_output=True,text=True)
                self.assertEqual(p.returncode,2);self.assertFalse(out.exists())
    def test_explicit_path_with_spaces_is_invoked_and_pinned(self):
        with tempfile.TemporaryDirectory() as temp:
            helper=Path(temp)/'selected helper';helper.write_bytes(b'fixture bytes')
            with patch('normalize_pressure.subprocess.run',return_value=types.SimpleNamespace(returncode=0,stdout='{"status":"unknown"}\n',stderr='')) as call:
                outputs,digest=run_geometry(helper,Path('catalog.json'),Path('map.json'),Path('model.json'),[{'source':'fixture'}])
            self.assertEqual(call.call_args.args[0][0],str(helper.resolve()))
            self.assertEqual(json.loads(call.call_args.kwargs['input']),{'source':'fixture'})
            self.assertEqual(outputs,[{'status':'unknown'}]);self.assertEqual(digest,sha(b'fixture bytes'))
    def test_helper_drift_during_query_refuses_receipt(self):
        with tempfile.TemporaryDirectory() as temp:
            helper=Path(temp)/'helper';helper.write_bytes(b'before')
            def changed(*args,**kwargs):
                helper.write_bytes(b'after');return types.SimpleNamespace(returncode=0,stdout='{}\n',stderr='')
            with patch('normalize_pressure.subprocess.run',side_effect=changed):
                with self.assertRaisesRegex(ValueError,'helper bytes changed'):
                    run_geometry(helper,Path('catalog'),Path('map'),Path('model'),[{}])
    def test_helper_response_count_mismatch_refuses(self):
        with tempfile.TemporaryDirectory() as temp:
            helper=Path(temp)/'helper';helper.write_bytes(b'fixture')
            with patch('normalize_pressure.subprocess.run',return_value=types.SimpleNamespace(returncode=0,stdout='',stderr='')):
                with self.assertRaisesRegex(ValueError,'helper count'):
                    run_geometry(helper,Path('catalog'),Path('map'),Path('model'),[{}])

if __name__=='__main__':unittest.main()
