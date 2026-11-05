"""Pure exporter checks; never starts a native executable."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import armed_support
import export_armed_definition_table as export
from test_armed_support import weapon, definition


class Export(unittest.TestCase):
    def catalog(self):
        cases = {"ordinary": [weapon()], "unarmed": [], "emp": [weapon(paralyzer=True)],
                 "interceptor": [weapon(interceptor=1)], "air": [weapon(only_target_categories=["VTOL"])],
                 "manual": [weapon(manual_fire=True)], "stockpile": [weapon(stockpile=True)],
                 "missing": [{"range": 99}], "mixed": [weapon(), weapon(manual_fire=True)]}
        return {"catalog_version": 2, "game_version": "pinned synthetic test", "unit_catalog":
                {name: definition(mounts) for name, mounts in cases.items()}}

    def prepare(self, tmp, catalog=None):
        path = Path(tmp) / "catalog.json"
        path.write_text(json.dumps(catalog or self.catalog()), encoding="utf-8")
        return path

    def test_status_and_weapon_facts_match_authoritative_helper(self):
        with tempfile.TemporaryDirectory() as tmp:
            catalog = self.catalog(); path = self.prepare(tmp, catalog)
            table = export.build_table(path)
            for name, profile in catalog["unit_catalog"].items():
                row = table["definitions"][name]
                authoritative = armed_support.validate_armed_support(catalog,
                    [{"id": "definition-only", "definition": name, "side": 0, "position": {"x": 0, "z": 0}}],
                    [], {"x": 0, "z": 0}, 0)["supports"][0]
                for key in ("status", "reasons", "weapon_ranges"):
                    self.assertEqual(row[key], authoritative[key])
                for fact, original in zip(row["weapons"], profile["simulation"]["weapons"]):
                    status, reach, reason = armed_support._weapon_fact(original)
                    self.assertEqual((fact["status"], fact["range"], fact["reason"]), (status, reach, reason))
                    self.assertEqual(fact["source_facts"], original)
            for name in ("emp", "interceptor", "air", "unarmed"):
                self.assertEqual(table["definitions"][name]["status"], "rejected")
            for name in ("manual", "stockpile", "missing"):
                self.assertEqual(table["definitions"][name]["status"], "unknown")
                self.assertEqual(table["definitions"][name]["weapon_ranges"], [])

    def test_determinism_pins_and_missing_definition(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self.prepare(tmp); raw = Path(tmp) / "raw.json"; raw.write_bytes(b'{"version":"test"}')
            one = export.build_table(path, ["ordinary", "absent"], source_db=raw)
            two = export.build_table(path, ["absent", "ordinary", "ordinary"], source_db=raw)
            self.assertEqual(export.encode(one), export.encode(two))
            self.assertEqual(one["source"]["catalog"]["sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
            self.assertEqual(one["source"]["database"]["sha256"], hashlib.sha256(raw.read_bytes()).hexdigest())
            self.assertEqual(one["definitions"]["absent"]["status"], "unknown")
            self.assertFalse(one["authority"]["current_health"])
            self.assertFalse(one["authority"]["readiness"])
            self.assertFalse(one["authority"]["coverage"])
            self.assertFalse(one["authority"]["rally_selection"])
            out = Path(tmp) / "table.json"
            export.write_new(out, one)
            with self.assertRaises(FileExistsError):
                export.write_new(out, two)

    def test_unsupported_and_duplicate_json_are_explicit_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            for bad in ({"catalog_version": 9, "unit_catalog": {}}, {"unit_catalog": []}):
                with self.assertRaisesRegex(ValueError, "unsupported"):
                    export.build_table(self.prepare(tmp, bad))
            path = Path(tmp) / "duplicates.json"
            path.write_text('{"catalog_version":2,"unit_catalog":{"x":{},"x":{}}}')
            with self.assertRaisesRegex(ValueError, "duplicate"):
                export.build_table(path)

    def test_malformed_and_target_specific_facts_do_not_become_eligible(self):
        catalog = self.catalog()
        catalog["unit_catalog"].update({
            "sub": definition([weapon(only_target_categories=["SUB"])]),
            "target_specific": definition([weapon(damage=0, damage_by_armour={"tank": 10})]),
            "bad_target": definition([weapon(only_target_categories="VTOL")]),
            "malformed_mount": definition([None]), "missing_simulation": {},
            "role_only": {"role": "structure", "nominal_dps": 500, "range": 9999}})
        with tempfile.TemporaryDirectory() as tmp:
            table = export.build_table(self.prepare(tmp, catalog))
            self.assertEqual(table["definitions"]["sub"]["status"], "rejected")
            for name in ("target_specific", "bad_target", "malformed_mount", "missing_simulation", "role_only"):
                row = table["definitions"][name]
                self.assertEqual(row["status"], "unknown")
                self.assertEqual(row["weapon_ranges"], [])
                self.assertTrue(row["unsupported_or_unknown_weapon_facts"])

    def test_cli_emits_exclusive_output_and_pins_current_helper(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self.prepare(tmp); out = Path(tmp) / "table.json"
            self.assertEqual(export.main(["--catalog", str(path), "--definition", "ordinary", "--out", str(out)]), 0)
            table = json.loads(out.read_text())
            helper = table["source"]["eligibility_helper"]
            self.assertEqual(hashlib.sha256(Path(helper["path"]).read_bytes()).hexdigest(), helper["sha256"])
            self.assertEqual(table["source"]["database_catalog_linkage"], "unverified")


if __name__ == "__main__":
    unittest.main()
