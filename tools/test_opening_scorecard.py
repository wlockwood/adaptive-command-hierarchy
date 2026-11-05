"""Pure synthetic scorecard tests: no existing runs, simulator or training."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("opening_scorecard", Path(__file__).with_name("opening_scorecard.py"))
score = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(score)


def economy(generated=40):
    return {"metal_generated": generated, "energy_generated": 80,
            "metal_spent": 25, "energy_spent": 250, "metal_stored": 1000,
            "energy_stored": 900, "metal_overflow": 3, "energy_overflow": 4,
            "idle_builder_seconds": 5, "stalled_build_power_seconds": 6}


def fixture(root):
    root.mkdir()
    catalog = {"unit_catalog": {
        "not_a_commander_name": {"is_builder": True, "is_mobile": True, "metal_make": 2, "energy_make": 30},
        "not_a_mex_name": {"extracts_metal": .001, "is_building": True},
        "not_a_factory_name": {"is_factory": True, "is_builder": True, "is_building": True},
        "not_a_tower_name": {"is_building": True, "simulation": {"weapons": [{"damage": 10}]}},
        "not_a_bot_name": {"is_mobile": True, "simulation": {"weapons": [{"damage": 5}]}},
    }}
    cat = root / "catalog.json"
    cat.write_text(json.dumps(catalog), encoding="utf-8")
    manifest = {"schema_version": 1, "resolved_config": {"catalog_path": str(cat),
        "starts": [{"definition": "not_a_commander_name"}, {"definition": "not_a_commander_name"}]},
        "catalog_identity": "sha256:" + hashlib.sha256(cat.read_bytes()).hexdigest()}
    result = {"schema_version": 1, "name": "synthetic-mirror", "seed": 5, "ticks": 3000,
              "issued_actions": 4, "rejected_actions": 0, "events": [], "sides": [], "samples": []}
    for side in [0, 1]:
        result["sides"].append({"side": side, "initial_resources": {"metal": 1000, "energy": 1000},
            "economy": economy(), "generation": [
                {"unit": side + 1, "definition": "not_a_commander_name", "generated": {"metal": 30, "energy": 80}},
                {"unit": side + 10, "definition": "not_a_mex_name", "generated": {"metal": 10, "energy": 0}}],
            "jobs": [{"job": 1, "builder": side + 1, "definition": "not_a_mex_name", "frame": side + 10,
                      "state": "lost", "spent": {"metal": 25, "energy": 250}, "completed_tick": 400,
                      "first_income_tick": 410, "productive_ticks": 100}],
            "plan_completed": False, "objectives": []})
    for tick in [900, 2400]:
        result["samples"].append({"tick": tick, "sides": [{"side": side, "economy": economy(tick),
            "income": {"metal": 2, "energy": 30}, "jobs": []} for side in [0, 1]]})
    (root / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
    save(root, result)
    return result


def save(root, result):
    (root / "result.json").write_text(json.dumps(result), encoding="utf-8")


class ScorecardTests(unittest.TestCase):
    def test_temporal_and_utility_are_separate_recorded_channels(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "run"
            result = fixture(root)
            result['sides'][0].update(temporal={
                'schema_version':1,'ticks_per_second':30,'observed_through_tick':3000,
                'elapsed_seconds':100,'cumulative_generated':{'metal':40,'energy':80},
                'cumulative_overflow':{'metal':3,'energy':4},'usable_generated':{'metal':37,'energy':76},
                'metal_generated_time':2100,'energy_generated_time':4200,
                'metal_usable_time':1950,'energy_usable_time':4000,
                'metal_overflow_time':150,'energy_overflow_time':200,
                'combat_dps_seconds':500,'combat_hp_seconds':7000},
                commander_travel=123.5,
                builder_utilization={'productive_builder_seconds':20,'travel_builder_seconds':15,
                    'unassigned_builder_seconds':5,'assigned_nonproductive_builder_seconds':7,'productive_build_power_seconds':2000,
                    'available_build_power_seconds':4000,'health_repaired':12,
                    'metal_reclaimed':8,'energy_reclaimed':1},
                builder_assignments=[{'tick':40,'builder':'99','work':'repair','destination':{'x':20,'z':30},'reason':'damaged owned asset'}],
                energy_opening={'wind_min':0,'wind_max':20,'wind_build_allowed':True,
                    'expected_wind_output':14.9,'early_power':['armsolar','armwin'],'later_power':['armwin'],
                    'estimated_builder_travel':100,'cluster_radius':120,'reason':'source expected wind'})
            save(root,result)
            card=score.build_scorecard([root]); side=card['runs'][0]['actor_legal']['sides'][0]
            self.assertEqual(side['temporal']['metal_usable_time'],1950)
            self.assertEqual(side['temporal']['combat_dps_seconds'],500)
            self.assertEqual(side['builder_utilization']['build_power_utilization_fraction'],.5)
            self.assertEqual(side['builder_utilization']['health_repaired'],12)
            self.assertEqual(side['builder_utilization']['assigned_nonproductive_builder_seconds'],7)
            self.assertEqual(side['builder_assignments'][0]['tick'],40)
            self.assertEqual(side['commander_travel'],123.5)
            self.assertEqual(side['energy_opening']['expected_wind_output'],14.9)
            self.assertNotIn('combined_score',json.dumps(card))
            self.assertIn('resource-seconds',score._markdown(card))
            self.assertIn('DPS-seconds',score._markdown(card))

    def test_old_runs_do_not_invent_temporal_or_utility_evidence(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp)/'run';fixture(root)
            side=score.build_scorecard([root])['runs'][0]['actor_legal']['sides'][0]
            for field in ['temporal','temporal_score','builder_utilization','builder_assignments','commander_travel','energy_opening']:
                self.assertIsNone(side[field])

    def test_recorded_temporal_score_and_reclaim_accounting(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp)/'run';result=fixture(root)
            values={'usable_metal':.2,'usable_energy':.3,'combat_dps':.4,'combat_hp':.5}
            result['sides'][0]['temporal_score']={'schema_version':1,'normalized':values,'weighted':values,'total':1.4}
            result['sides'][0]['builder_utilization']={'metal_reclaimed':8,'energy_reclaimed':2}
            save(root,result)
            card=score.build_scorecard([root]);side=card['runs'][0]['actor_legal']['sides'][0]
            self.assertEqual(side['temporal_score']['weighted'],values)
            self.assertEqual(side['temporal_score']['total'],1.4)
            self.assertEqual(side['acquisition_accounting']['reclaimed'],{'metal':8,'energy':2})
            self.assertIn('including reclaim',side['acquisition_accounting']['native_generated_counter'])
            self.assertIn('Recorded weighted temporal score',score._markdown(card))

    def test_invalid_recorded_temporal_scores_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            for index, invalid in enumerate([-1,float('nan'),float('inf')]):
                root=Path(temp)/str(index);result=fixture(root)
                values={'usable_metal':invalid,'usable_energy':.3,'combat_dps':.4,'combat_hp':.5}
                result['sides'][0]['temporal_score']={'schema_version':1,'normalized':values,'weighted':values,'total':1.4}
                save(root,result)
                with self.assertRaises(ValueError):score.build_scorecard([root])

    def test_temporal_future_and_negative_utility_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            for index, fields in enumerate([
                {'temporal':{'schema_version':1,'ticks_per_second':30,'observed_through_tick':3001}},
                {'builder_utilization':{'productive_builder_seconds':-1}},
                {'builder_assignments':[{'tick':3001,'builder':'1','work':'repair'}]},
            ]):
                root=Path(temp)/str(index);result=fixture(root);result['sides'][0].update(fields);save(root,result)
                with self.assertRaises(ValueError):score.build_scorecard([root])

    def test_source_facts_grouping_starting_bank_and_side_pair(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "run"
            fixture(root)
            card = score.build_scorecard([root])
            sides = card["runs"][0]["actor_legal"]["sides"]
            self.assertEqual([s["side"] for s in sides], [0, 1])
            for side in sides:
                self.assertEqual(side["horizon_economy"]["metal"]["generated"], 40)
                self.assertEqual(side["initial_resources"]["metal"], 1000)
                self.assertEqual(side["generation_by_source"]["commander"]["metal"], 30)
                self.assertEqual(side["generation_by_source"]["extractors"]["metal"], 10)
                self.assertEqual(side["first_mex_income_tick"], 410)
                self.assertEqual(side["sunk_terminal_spend_by_class"]["economy"], {"metal": 25, "energy": 250})
                self.assertEqual(side["job_counts"]["lost"], 1)
            self.assertEqual(sides[0]["horizon_economy"], sides[1]["horizon_economy"])

    def test_checkpoints_never_select_future_or_attribute_horizon_generation_earlier(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "run"
            fixture(root)
            side = score.build_scorecard([root])["runs"][0]["actor_legal"]["sides"][0]
            checkpoint, horizon = side["checkpoints"]
            self.assertEqual((checkpoint["tick"], checkpoint["sample_tick"]), (1800, 900))
            self.assertEqual(checkpoint["economy"]["metal"]["generated"], 900)
            self.assertEqual(checkpoint["recorded_income_rate"]["energy"], 30)
            self.assertIsNone(checkpoint["generation_by_source"])
            self.assertEqual((horizon["tick"], horizon["sample_tick"]), (3000, 3000))

    def test_missing_catalog_and_metrics_remain_unknown_not_named_guesses(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "run"
            result = fixture(root)
            (root / "catalog.json").unlink()
            del result["sides"][0]["economy"]["energy_spent"]
            save(root, result)
            side = score.build_scorecard([root])["runs"][0]["actor_legal"]["sides"][0]
            self.assertIsNone(side["horizon_economy"]["energy"]["spent"])
            self.assertIsNone(side["generation_by_source"]["commander"])
            self.assertEqual(side["generation_by_source"]["unknown"]["metal"], 40)
            self.assertIsNone(side["spend_by_class"]["defense"])
            self.assertIsNone(side["first_mex_income_tick"])
            self.assertTrue(side["missing_evidence"])

    def test_factory_producer_role_and_terminal_sunk_spend_are_not_native_total(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "run"
            result = fixture(root)
            result["sides"][0]["jobs"] = [
                {"job": 1, "builder": 1, "definition": "not_a_factory_name", "frame": 20, "state": "completed", "spent": {"metal": 10, "energy": 20}},
                {"job": 2, "builder": 20, "definition": "not_a_bot_name", "frame": 21, "state": "canceled", "spent": {"metal": 4, "energy": 8}}]
            save(root, result)
            side = score.build_scorecard([root])["runs"][0]["actor_legal"]["sides"][0]
            self.assertEqual(side["jobs"][1]["kind"], "production")
            self.assertEqual(side["sunk_terminal_spend_by_class"]["mobile"], {"metal": 4, "energy": 8})
            self.assertEqual(side["horizon_economy"]["metal"]["spent"], 25)

    def test_inputs_hashed_and_source_catalog_mismatch_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "run"
            fixture(root)
            record = score.build_scorecard([root])["runs"][0]
            self.assertEqual(record["inputs"]["result"]["sha256"], hashlib.sha256((root / "result.json").read_bytes()).hexdigest())
            (root / "catalog.json").write_text('{"unit_catalog":{}}', encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "identity"):
                score.build_scorecard([root])

    def test_nonfinite_negative_and_duplicate_side_evidence_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            for index, mutate in enumerate([
                lambda r: r["sides"][0]["economy"].update(metal_generated=float("nan")),
                lambda r: r["sides"][0]["economy"].update(metal_spent=-1),
                lambda r: r["sides"].append(r["sides"][0]),
            ]):
                root = Path(temp) / str(index)
                result = fixture(root)
                mutate(result)
                save(root, result)
                with self.assertRaises(ValueError): score.build_scorecard([root])

    def test_write_is_new_destination_only_and_no_defense_or_exchange_scalar(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "run"
            fixture(root)
            original = (root / "result.json").read_bytes()
            out = Path(temp) / "report"
            card = score.write_scorecard([root], out)
            run = card["runs"][0]
            for field in ["enemy_trade", "asset_retention_under_attack", "defense_utility"]:
                self.assertIsNone(run["referee"][field])
            self.assertEqual((root / "result.json").read_bytes(), original)
            self.assertTrue((out / "scorecard.json").is_file())
            self.assertTrue((out / "report.md").is_file())
            self.assertNotIn("scalar_reward", json.dumps(card))
            self.assertNotIn("exchange_rate", json.dumps(card))
            with self.assertRaises(FileExistsError): score.write_scorecard([root], out)

    def test_unknown_physical_outcome_is_not_failure_and_multiple_runs_stay_separate(self):
        with tempfile.TemporaryDirectory() as temp:
            roots = [Path(temp) / label for label in ["a", "b"]]
            for root in roots:
                result = fixture(root)
                result["sides"][0]["objectives"] = [{"platoon": 1, "physical_success": None}]
                save(root, result)
            card = score.build_scorecard(roots)
            self.assertEqual(len(card["runs"]), 2)
            self.assertTrue(all(run["referee"]["objectives"][0]["physical_success"] is None for run in card["runs"]))

    def test_boolean_schema_and_negative_unselected_sample_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            for index, mutate in enumerate([
                lambda r: r.update(schema_version=True),
                lambda r: r["samples"][1]["sides"][0]["economy"].update(metal_spent=-1),
            ]):
                root = Path(temp) / str(index)
                result = fixture(root)
                mutate(result)
                save(root, result)
                with self.assertRaises(ValueError): score.build_scorecard([root])


if __name__ == "__main__": unittest.main()
