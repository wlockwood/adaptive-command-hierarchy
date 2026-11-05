"""Offline contract tests: python -B -m unittest discover -s tools -p test_armed_support.py."""
import copy
import unittest

from armed_support import validate_armed_support


def weapon(**overrides):
    result = {"damage": 100, "range": 620, "reload": 1.0, "burst": 1,
              "projectiles": 1, "paralyzer": False, "interceptor": 0,
              "manual_fire": False, "stockpile": False}
    result.update(overrides)
    return result


def definition(weapons):
    return {"metal_cost": 440, "energy_cost": 4700,
            "simulation": {"weapons": weapons}}


def spawn(**overrides):
    result = {"id": "support", "definition": "guard", "side": 0,
              "position": {"x": 258, "z": 180}}
    result.update(overrides)
    return result


class ArmedSupport(unittest.TestCase):
    def check(self, catalog=None, supports=None, **kwargs):
        return validate_armed_support(
            catalog if catalog is not None else {"guard": definition([weapon()])},
            supports if supports is not None else [spawn()], ["withdrawer"],
            {"x": 0, "z": 0}, 128, **kwargs)

    def test_armed_static_support_covers_assembly_and_incoming_entry(self):
        result = self.check(approach={"x": 1000, "z": 0})
        self.assertEqual(result["status"], "covered")
        self.assertTrue(result["assembly_covered"])
        self.assertTrue(result["entry_covered"])
        self.assertEqual(result["entry"], {"x": 128.0, "z": 0.0})
        self.assertEqual(result["resource_value"], {"metal": 440, "energy": 4700})
        self.assertFalse(result["confirmed_fire"])

    def test_radar_marker_is_not_armed_support(self):
        result = self.check({"guard": {**definition([]), "role": "structure", "radar_radius": 2000}})
        self.assertEqual(result["status"], "uncovered")
        self.assertEqual(result["supports"][0]["status"], "rejected")

    def test_weapon_capability_not_factory_builder_or_role_label_decides(self):
        result = self.check({"guard": {**definition([weapon()]), "is_factory": True, "is_builder": True}})
        self.assertEqual(result["status"], "covered")

    def test_enemy_inactive_dead_and_self_support_are_rejected(self):
        for update in [{"side": 1}, {"active": False}, {"health": 0}, {"health_fraction": 0}, {"id": "withdrawer"}]:
            with self.subTest(update=update):
                result = self.check(supports=[spawn(**update)])
                self.assertEqual(result["status"], "uncovered")
                self.assertEqual(result["supports"][0]["status"], "rejected")

    def test_short_range_and_distant_support_do_not_cover_rally(self):
        for catalog, supports in [({"guard": definition([weapon(range=40)])}, [spawn()]),
                                  (None, [spawn(position={"x": 2000, "z": 0})])]:
            with self.subTest(supports=supports):
                self.assertEqual(self.check(catalog, supports)["status"], "uncovered")

    def test_missing_definition_weapon_or_damage_facts_remain_unknown(self):
        cases = [{}, {"guard": {"simulation": {}}},
                 {"guard": definition([{k: v for k, v in weapon().items() if k != "damage"}])}]
        for catalog in cases:
            with self.subTest(catalog=catalog):
                self.assertEqual(self.check(catalog)["status"], "unknown")

    def test_zero_damage_emp_and_interceptor_are_not_direct_damage_support(self):
        for overrides in [{"damage": 0}, {"paralyzer": True}, {"interceptor": 1}, {"range": 0}]:
            with self.subTest(overrides=overrides):
                self.assertEqual(self.check({"guard": definition([weapon(**overrides)])})["status"], "uncovered")

    def test_stockpile_and_manual_fire_require_readiness_facts(self):
        for overrides in [{"stockpile": True}, {"manual_fire": True}]:
            self.assertEqual(self.check({"guard": definition([weapon(**overrides)])})["status"], "unknown")

    def test_entry_can_fail_despite_assembly_coverage(self):
        result = self.check(entry={"x": 1000, "z": 0})
        self.assertTrue(result["assembly_covered"])
        self.assertFalse(result["entry_covered"])
        self.assertEqual(result["status"], "uncovered")

    def test_boundary_is_exact_and_no_sampling_false_positive(self):
        catalog = {"guard": definition([weapon(range=228)])}
        result = self.check(catalog, [spawn(position={"x": 100, "z": 0})])
        self.assertTrue(result["assembly_covered"])
        catalog["guard"]["simulation"]["weapons"][0]["range"] = 227.99
        self.assertFalse(self.check(catalog, [spawn(position={"x": 100, "z": 0})])["assembly_covered"])

    def test_partial_disk_union_is_unknown_without_analytic_certificate(self):
        result = self.check({"guard": definition([weapon(range=180)])}, [
            spawn(id="left", position={"x": -100, "z": 0}),
            spawn(id="right", position={"x": 100, "z": 0})])
        self.assertIsNone(result["assembly_covered"])
        self.assertEqual(result["status"], "unknown")

    def test_missing_range_invalid_friendly_side_and_health_remain_unknown(self):
        gun = weapon(); del gun["range"]
        self.assertEqual(self.check({"guard": definition([gun])})["status"], "unknown")
        for update in [{"side": None}, {"side": False}, {"health": None}, {"health_fraction": 2}]:
            with self.subTest(update=update):
                self.assertEqual(self.check(supports=[spawn(**update)])["status"], "unknown")

    def test_resource_unknown_is_not_zero_or_implicit_conversion(self):
        catalog = {"guard": definition([weapon()])}
        del catalog["guard"]["energy_cost"]
        result = self.check(catalog)
        self.assertEqual(result["resource_value"], {"metal": 440, "energy": None})

    def test_explicit_station_certificate_does_not_claim_entire_assembly_circle(self):
        supports = [spawn(position={"x": 700, "z": 0})]
        stations = [{"id": "front", "position": {"x": 110, "z": 0}, "radius": 20}]
        result = self.check(supports=supports, entry={"x": 128, "z": 0}, assembly_stations=stations)
        self.assertEqual(result["status"], "covered")
        self.assertFalse(result["assembly_covered"])
        self.assertTrue(result["stations_covered"])
        self.assertEqual(result["assembly_scope"], "explicit_station_disks")
        self.assertTrue(result["station_coverage"][0]["covered"])
        default = self.check(supports=supports, entry={"x": 128, "z": 0})
        self.assertEqual(default["status"], "uncovered")
        self.assertEqual(default["assembly_scope"], "entire_disk")

    def test_uncovered_station_body_disk_rejects_otherwise_covered_entry(self):
        supports = [spawn(position={"x": 700, "z": 0})]
        result = self.check(supports=supports, entry={"x": 128, "z": 0},
                            assembly_stations=[{"id": "rear", "position": {"x": 100, "z": 0}, "radius": 30}])
        self.assertTrue(result["entry_covered"])
        self.assertFalse(result["stations_covered"])
        self.assertEqual(result["status"], "uncovered")

    def test_empty_outside_duplicate_or_unknown_radius_station_sets_cannot_certify(self):
        invalid = [[], [{"id": "outside", "position": {"x": 130, "z": 0}, "radius": 1}],
                   [{"id": "a", "position": {"x": 0, "z": 0}}],
                   [{"id": "a", "position": {"x": 0, "z": 0}, "radius": 1}] * 2]
        for stations in invalid:
            with self.subTest(stations=stations), self.assertRaises(ValueError):
                self.check(assembly_stations=stations)

    def test_accepts_full_catalog_named_spawns_and_does_not_mutate_inputs(self):
        catalog = {"unit_catalog": {"guard": definition([weapon()])}}
        supports = [spawn(name="named")]; del supports[0]["id"]
        before = copy.deepcopy((catalog, supports))
        result = self.check(catalog, supports)
        self.assertEqual(result["supports"][0]["id"], "named")
        self.assertEqual((catalog, supports), before)

    def test_invalid_geometry_or_ambiguous_identity_cannot_pass(self):
        with self.assertRaises(ValueError):
            self.check(approach={"x": 0, "z": 0}, entry={"x": 128, "z": 0})
        result = self.check(supports=[spawn(), spawn()])
        self.assertNotEqual(result["status"], "covered")
        result = self.check(supports=[spawn(position={"x": float("nan"), "z": 0})])
        self.assertEqual(result["status"], "unknown")


if __name__ == "__main__":
    unittest.main()
