"""Physical Git/link and relocated experiment-driver compatibility checks."""
import ast
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


REPO = Path(__file__).resolve().parents[1]


class GitCompatibilityTests(unittest.TestCase):
    @unittest.skipUnless(sys.platform == 'win32', 'NTFS junction behavior')
    def test_directory_junction_preserves_regular_tracked_json_but_file_symlink_changes_type(self):
        with tempfile.TemporaryDirectory(prefix='ach-git-links-') as tmp:
            base = Path(tmp); repo = base / 'source'; repo.mkdir()
            payload = base / 'external'; payload.mkdir()
            def git(*args):
                return subprocess.run(['git', '-C', str(repo), *args], check=True,
                                      capture_output=True, text=True).stdout.strip()
            git('init', '-q'); git('config', 'user.email', 'test@example.invalid')
            git('config', 'user.name', 'Link test'); git('config', 'core.autocrlf', 'false')
            dataset = repo / 'dataset'; dataset.mkdir()
            original = b'{"frozen":true}\n'; tracked = dataset / 'tracked.json'
            tracked.write_bytes(original); git('add', '.'); git('commit', '-qm', 'fixture')
            shutil.move(str(dataset), str(payload / 'dataset'))
            subprocess.run(['cmd', '/c', 'mklink', '/J', str(dataset), str(payload / 'dataset')],
                           check=True, capture_output=True)
            self.assertEqual(git('status', '--porcelain'), '')
            self.assertEqual(git('hash-object', 'dataset/tracked.json'), git('rev-parse', 'HEAD:dataset/tracked.json'))
            self.assertEqual(tracked.read_bytes(), original)
            os.rmdir(dataset); dataset.mkdir()
            tracked.symlink_to(payload / 'dataset/tracked.json')
            for mode in ('true', 'false'):
                git('config', 'core.symlinks', mode)
                self.assertEqual(git('status', '--porcelain'), 'T dataset/tracked.json')


class ExperimentDriverTests(unittest.TestCase):
    def test_unconfigured_experiment_bundle_finds_its_source_checkout(self):
        import importlib.util
        helper = REPO / 'design-docs/experiments/_ach_paths.py'
        spec = importlib.util.spec_from_file_location('experiment_paths_under_test', helper)
        module = importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp);(source / 'tools').mkdir();(source / 'Cargo.toml').write_text('[workspace]\n')
            script = source / 'design-docs/experiments/ach-1018/driver.py'
            script.parent.mkdir(parents=True)
            with mock.patch.object(sys, 'path', sys.path[:]):
                self.assertEqual(module.code_root(script), source)

    def test_data_override_keeps_experiment_source_discovery_at_checkout(self):
        import importlib.util
        spec = importlib.util.spec_from_file_location('experiment_paths_under_test', REPO / 'design-docs/experiments/_ach_paths.py')
        module = importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp);(source / 'tools').mkdir();(source / 'Cargo.toml').write_text('[workspace]\n')
            script = source / 'design-docs/experiments/ach-1018/driver.py'
            script.parent.mkdir(parents=True)
            with mock.patch.dict(os.environ, {'ACH_DATA_ROOT': str(source / 'external')}), mock.patch.object(sys, 'path', sys.path[:]):
                self.assertEqual(module.code_root(script), source)

    def test_root_initialization_finds_source_from_relocated_experiment_bundle(self):
        import json
        drivers = sorted((REPO / 'design-docs/experiments').glob('**/*.py'))
        checked = 0
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp); source = base / 'source'; source.mkdir()
            data = base / 'data'; data.mkdir()
            (data / 'storage.json').write_text(json.dumps(dict(schema=1, code_root=str(source), data_root=str(data))))
            destination = data / 'inputs/experiments'
            destination.mkdir(parents=True)
            helper = REPO / 'design-docs/experiments/_ach_paths.py'
            if helper.exists(): shutil.copyfile(helper, destination / helper.name)
            for driver in drivers:
                tree = ast.parse(driver.read_text(encoding='utf-8-sig'))
                end = next((i for i, node in enumerate(tree.body)
                            if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == 'ROOT' for t in node.targets)
                            and isinstance(node.value, (ast.Call, ast.Subscript))), None)
                if end is None: continue
                moved = destination / driver.relative_to(REPO / 'design-docs/experiments')
                moved.parent.mkdir(exist_ok=True)
                namespace = dict(__file__=str(moved), __name__='root_initialization_only')
                old_path = sys.path[:]
                try:
                    exec(compile(ast.Module(body=tree.body[:end + 1], type_ignores=[]), str(moved), 'exec'), namespace)
                finally:
                    sys.path[:] = old_path
                    sys.modules.pop('_ach_paths', None)
                self.assertEqual(namespace['ROOT'], source, driver.relative_to(REPO).as_posix())
                checked += 1
        self.assertGreaterEqual(checked, 12)


if __name__ == '__main__': unittest.main()
