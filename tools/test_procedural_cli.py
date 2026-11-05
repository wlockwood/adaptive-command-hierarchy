"""Configuration precedence for the runnable sampled encounter workflow."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from test_prepare_procedural_battles import fixtures


class ProceduralCLI(unittest.TestCase):
    def test_file_settings_are_used_and_explicit_cli_overrides(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);catalog,pools,_,_=fixtures(root)
            config=root/'settings.json';config.write_text(json.dumps({'seed':71,'cases':4,'min_units':3,'max_units':8}))
            command=[sys.executable,'-B',str(Path(__file__).with_name('prepare-procedural-battles.py')),
                '--catalog',str(catalog),'--pools',str(pools),'--config',str(config),'--max-units','11','--out',str(root/'out')]
            p=subprocess.run(command,capture_output=True,text=True)
            self.assertEqual(p.returncode,0,p.stderr)
            settings=json.loads((root/'out/manifest.json').read_text())['settings']
            self.assertEqual((settings['seed'],settings['cases'],settings['min_units'],settings['max_units']),(71,4,3,11))


if __name__=='__main__':unittest.main()
