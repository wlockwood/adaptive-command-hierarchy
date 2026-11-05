import importlib.util
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('wind_opening', HERE / 'prepare-wind-opening.py')
w = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = w
spec.loader.exec_module(w)


class WindExportTests(unittest.TestCase):
    def test_source_lookup_and_restrictions(self):
        c = w.read_contract(w.po.DEFAULT_BAR_ROOT, w.po.DEFAULT_SCRIPTS)
        self.assertEqual(len(c['average_lookup']), 450)
        for lo, hi, expected in [(0, 0, 0), (4, 4, 4), (20, 20, 20), (0, 20, 14.9), (30, 30, 25)]:
            self.assertEqual(w.expected_wind(c, lo, hi), expected)
        self.assertFalse(w.wind_allowed(c, 0, 0))
        self.assertFalse(w.wind_allowed(c, 4, 4))
        self.assertTrue(w.wind_allowed(c, 0, 20))
        for lo, hi in [(-1, 20), (20, 0), (0, float('nan'))]:
            with self.assertRaises(ValueError):
                w.expected_wind(c, lo, hi)

    def test_changed_semantics_refused(self):
        text = (pathlib.Path(w.po.DEFAULT_BAR_ROOT) / w.WIND_FILE).read_text()
        w.audit_wind_functions(text)
        with self.assertRaises(ValueError):
            w.audit_wind_functions(text.replace('maxWind * 0.75', 'maxWind * 0.5'))
        with self.assertRaises(ValueError):
            w.audit_wind_functions(text.replace('/ 2) < 5', '/ 2) < 4'))

    def test_source_build_and_reproducibility(self):
        db = w.po.load_helpers()['unit_db']
        original_load, original_path = db.load_db, db.DB_PATH
        sibling_hash = w.po.sha256_file(original_path)
        result = w.build(allow_dirty=True)
        second = w.build(allow_dirty=True)
        self.assertEqual(result, second)
        self.assertIs(db.load_db, original_load)
        self.assertEqual(db.DB_PATH, original_path)
        self.assertEqual(w.po.sha256_file(original_path), sibling_hash)
        with tempfile.TemporaryDirectory() as temp:
            w.write_outputs(result, temp, w.po.DEFAULT_BAR_ROOT)
            for name, key in w.FILES.items():
                self.assertEqual((pathlib.Path(temp)/name).read_bytes(), w.po.dump(result[key]).encode())
        unit = result['catalog']['unit_catalog']['armwin']
        self.assertEqual((unit['metal_cost'], unit['energy_cost'], unit['build_time']), (40, 175, 1600))
        self.assertEqual(unit['wind_generator'], 1)
        w.validate_result(result)
        unit['wind_generator'] = 25
        with self.assertRaises(ValueError):
            w.validate_result(result)

    def test_write_protections(self):
        for forbidden in [w.po.ROOT / 'examples/bar-opening/inputs', w.po.ROOT / 'examples/bar-opening/terrain-inputs', pathlib.Path(w.po.DEFAULT_BAR_ROOT) / 'wind-test']:
            with self.assertRaises(ValueError):
                w.check_destination(forbidden, w.po.DEFAULT_BAR_ROOT)
        with tempfile.TemporaryDirectory() as temp:
            out = pathlib.Path(temp) / 'export'
            w.check_destination(out, w.po.DEFAULT_BAR_ROOT)
            out.mkdir()
            (out / 'unrelated.txt').write_text('preserve')
            with self.assertRaises(ValueError):
                w.check_destination(out, w.po.DEFAULT_BAR_ROOT)


if __name__ == '__main__':
    unittest.main()

