import math
import struct
import unittest
from unittest import mock
from pathlib import Path
import tempfile

from tools import ach_hierarchical_grounding as grounding


class StrategyGroundingTests(unittest.TestCase):
    def test_v3_strategy_arm_opts_in_without_changing_baseline(self):
        from tools import strategy_v3_fit_primitives as v3
        scenario = {'name': 'case', 'macro_strategy_per_side': [{'assignment': 'economy_first'}, None]}
        model = v3.export(v3.initialize(0, 0))
        baseline = grounding.strategy_arm(scenario, 'baseline', (None, None))
        active = grounding.strategy_arm(scenario, 'identity', (model, None))
        self.assertNotIn('doctrine_actuation', baseline['macro_strategy_per_side'][0])
        self.assertTrue(active['macro_strategy_per_side'][0]['doctrine_actuation'])
    def row(self):
        return {
            arm: dict(score=score, audit={"disposition": "verified"}, casualties=0,
                      active_casualties=0, unfinished_casualties=0, casualty_metal=0,
                      resource_violations=[], unserved_requests=0,
                      operations_choices=1, strategy_choices=1,
                      successful_objectives=[["protect_until", 3]])
            for arm, score in zip(("baseline", "strategy", "operations", "both"),
                                  (10, 11, 12, 13), strict=True)
        }

    def test_strategy_must_improve_both_matched_operations_conditions(self):
        panel = [self.row() for _ in range(4)]
        self.assertEqual(grounding.score_strategy_panel(panel)["promote"], ["strategy"])
        for row in panel:
            row["both"]["score"] = row["operations"]["score"]
        self.assertEqual(grounding.score_strategy_panel(panel)["promote"], [])

    def test_strategy_requires_native_evidence_and_retains_protected_sites(self):
        for field, value in (("resource_violations", ["energy"]),
                             ("audit", {"disposition": "incomplete"}),
                             ("strategy_choices", 0), ("operations_choices", 0),
                             ("successful_objectives", [])):
            with self.subTest(field=field):
                panel = [self.row() for _ in range(4)]
                panel[0]["both"][field] = value
                self.assertEqual(grounding.score_strategy_panel(panel)["promote"], [])

    def test_oracle_ignores_score_gains_that_fail_audit_or_lose_an_objective(self):
        base = self.row()["baseline"]
        fixed = dict(base, score=11, strategy_overrides=1)
        rows = {"test": {"baseline": base, "identity": base,
                         "expand_economy": dict(fixed, score=30, successful_objectives=[]),
                         "reinforce_defense": dict(fixed, score=23, audit={"disposition": "incomplete"}),
                         "apply_pressure": fixed,
                         "recover_energy": dict(fixed, score=17, strategy_overrides=0)}}
        report = grounding.score_strategy_headroom(rows, {"test": "early_rush"})
        self.assertEqual(report["by_regime"]["early_rush"]["mean_gain"], 1)
        self.assertEqual(report["oracle"]["test"]["posture"], "apply_pressure")

    def test_calibration_headroom_applies_the_native_loss_and_delivery_limits(self):
        base = self.row()["baseline"]
        alternate = dict(base, strategy_overrides=1)
        cases = {"delayed": {"baseline": base, "identity": base,
                             "expand_economy": dict(alternate, score=11),
                             "reinforce_defense": dict(alternate, score=9),
                             "apply_pressure": dict(alternate, score=15, unserved_requests=1),
                             "recover_energy": dict(alternate, score=13, casualties=1,
                                                    active_casualties=1, casualty_metal=121)}}
        regimes = {"delayed": "delayed_heavy"}
        report = grounding.score_strategy_headroom(cases, regimes)
        self.assertEqual(report["mean_eligible_gain"], 5)
        self.assertEqual(report["mean_promotion_compatible_gain"], 1)
        self.assertEqual(
            grounding.strategy_calibration_returns(cases["delayed"], report["oracle"]["delayed"]),
            (1, -1, None, None),
        )

    def test_destroyed_start_and_authored_products_have_stable_native_identities(self):
        starting_site = {"x": 100, "z": 200}
        spawn_site = {"x": 150, "z": 200}
        scenario = {"starts": [None, {"definition": "commander", "position": starting_site}],
                    "plans": [[], [{"kind": "produce", "definition": "scout", "position": spawn_site}]]}
        outcomes = []
        for command, product in ((21, 42), (64, 89)):
            job = {"job": 1_000_001, "frame": product, "definition": "scout", "requested_position": None,
                   "completed_tick": 30, "activated": True}
            sides = [{"side": 0, "units": []}, {"side": 1, "jobs": [job]}]
            objectives = [{"physical_success": True, "mission": {"success": {"kind": "destroy", "target": unit}}}
                          for unit in (command, product)]
            casualties = [{"side": 1, "unit": unit, "definition": name, "role": role, "was_active": True}
                          for unit, name, role in ((command, "commander", "builder"), (product, "scout", "combat"))]
            outcomes.append(grounding.physical_objective_evidence(sides, objectives, scenario=scenario,
                                                                  casualties=casualties))
            rejected = grounding.physical_objective_evidence(sides, objectives, scenario=scenario, casualties=[])
            self.assertEqual(rejected[1], [("destroy", command), ("destroy", product)])
        self.assertEqual(outcomes[0], outcomes[1])
        self.assertEqual(len(outcomes[0][0]), 2)
        self.assertEqual(outcomes[0][1], [])

    def test_evaluate_keeps_strategy_scoped_to_side_zero_and_preserves_other_settings(self):
        strategy = {"feature_schema": "ach-strategy-policy-v1"}
        operations = {"feature_schema": "ach-operations-policy-v1"}
        stock = {"assignment": "military_first", "bootstrap_economy": True}
        opponent = {"assignment": "economy_first"}
        referee = [{"behavior": "teacher"}, None]
        config = dict(name="early", seed=7, macro_strategy_per_side=[stock, opponent],
                      investment_policy_per_side=referee)

        def native(opening, output, cases, actors, command, expectations, *, scenario_for_arm,
                   before_execution):
            overlays = {arm: scenario_for_arm(config, arm, models)
                        for arm, models in actors.items()}
            self.assertEqual(overlays["baseline"]["macro_strategy_per_side"], [stock, opponent])
            self.assertEqual(overlays["strategy"]["operations_policy_per_side"], [None, None])
            self.assertEqual(overlays["operations"]["operations_policy_per_side"], [operations, None])
            self.assertEqual(overlays["both"]["macro_strategy_per_side"],
                             [dict(stock, posture_policy=strategy), opponent])
            self.assertEqual(overlays["both"]["investment_policy_per_side"], referee)
            self.assertNotIn("posture_policy", stock)
            return {str(i): self.row() for i in range(4)}, {"native_calls": 16}

        with mock.patch.object(grounding, "execute_matrix", side_effect=native), \
                mock.patch.object(grounding, "persist"):
            report = grounding.evaluate_strategy(Path("opening"), Path("output"), {}, strategy,
                                                 operations, None)
        self.assertEqual(report["native_calls"], 16)
        self.assertEqual(report["promote"], ["strategy"])

    def test_native_manifests_split_at_engine_limit_and_preflight_all_arms(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            binary = root / "opening.exe"
            binary.write_bytes(b"native")
            cases = {f"c{i}": (dict(name=f"c{i}", seed=i), {}) for i in range(5)}
            actors = {f"a{i}": object() for i in range(6)}
            calls = []

            def command(args, logs):
                calls.append(args[1])
                if len(calls) == 30:
                    raise RuntimeError("preflight test stops before native work")

            def arm(case, name, actor):
                return dict(case, name=f"{case['name']} [{name}]")

            output = root / "out"
            with self.assertRaisesRegex(RuntimeError, "preflight test"):
                grounding.execute_matrix(binary, output, cases, actors, command, ["test"],
                                         scenario_for_arm=arm)
            self.assertEqual(calls, ["--preview"] * 30)
            manifests = [grounding.read(path) for path in sorted(output.glob("qualification-*.json"))]
            self.assertEqual([row["max_calls"] for row in manifests], [24, 6])
            self.assertEqual({row["matrix_sha256"] for row in manifests},
                             {grounding.sha256(output / "matrix.json")})

    def test_fixed_posture_prefers_identity_before_a_frozen_time_boundary(self):
        names = ["tick_fraction", *(f"baseline_{action}" for action in grounding.STRATEGY_POSTURES)]
        params = [16. if column == action + 2 else 0.
                  for action in range(4) for column in range(len(names) + 1)]
        identity = dict(feature_schema="ach-strategy-policy-v1", hidden=0, input_names=names,
                        action_names=list(grounding.STRATEGY_POSTURES), parameters=params)
        actor = grounding.strategy_posture_preferences(identity, minimum_tick_fraction=.55,
                                                        maximum_tick_fraction=.58)["apply_pressure"]

        def pick(tick):
            def affine(output, offset, values):
                width = len(values) + 1
                coeffs = actor["parameters"][offset + output * width:offset + (output + 1) * width]
                return coeffs[0] + sum(weight * value for weight, value in zip(coeffs[1:], values))

            hidden = [math.tanh(affine(i, 0, [tick, 0, 1, 0, 0])) for i in range(actor["hidden"])]
            return max(range(4), key=lambda i: affine(i, actor["hidden"] * (len(names) + 1), hidden))

        self.assertEqual(pick(.55 - 1 / 9000), 1)
        self.assertEqual(pick(.55), 2)
        self.assertEqual(pick(.58), 2)
        self.assertEqual(pick(.58 + 1 / 9000), 1)

    def test_windowed_residual_preserves_native_actions_inside_and_scripted_actions_outside(self):
        actions = grounding.STRATEGY_POSTURES
        names = ["tick_fraction", "observed_contact", *(f"baseline_{action}" for action in actions)]
        # Select economy for a quiet observation and pressure for a contact.
        model = dict(feature_schema="ach-strategy-policy-v1", hidden=0, input_names=names,
                     action_names=list(actions), parameters=[
                         1., 0., -2., 0., 0., 0., 0.,
                         0., 0., 0., 0., 0., 0., 0.,
                         0., 0., 2., 0., 0., 0., 0.,
                         -1., 0., 0., 0., 0., 0., 0.,
                     ])
        actor = grounding.scope_strategy_residual(model, minimum_tick_fraction=.60,
                                                   maximum_tick_fraction=.85)

        def choice(tick, contact, baseline, mask):
            def f32(number):
                return struct.unpack("f", struct.pack("f", number))[0]

            features = [tick, contact, *(int(baseline == i) for i in range(4))]
            weights = iter(map(f32, actor["parameters"]))

            def affine(sources):
                result = next(weights)
                for source in sources:
                    result = f32(result + f32(next(weights) * f32(source)))
                return result

            hidden = [f32(math.tanh(affine(features))) for _ in range(actor["hidden"])]
            scores = [affine(hidden) for _ in actions]
            return max((i for i in range(4) if mask[i]), key=lambda i: (scores[i], i == baseline))

        allowed = [True] * 4
        for baseline in range(4):
            for tick in (0., .60, .85, 1.):
                self.assertEqual(choice(tick, 1., baseline, allowed), baseline)
        self.assertEqual(choice(.70, 0., 1, allowed), 0)
        self.assertEqual(choice(.70, 1., 1, allowed), 2)
        self.assertEqual(choice(.70, 1., 1, [True, True, False, True]), 1)
        self.assertEqual(choice(.70, .25 + 1e-6, 1, allowed), 2)

        for start, end in ((-.1, .8), (.9, .9), (.0, float("nan"))):
            with self.assertRaises(ValueError):
                grounding.scope_strategy_residual(model, minimum_tick_fraction=start,
                                                   maximum_tick_fraction=end)

        actor = grounding.scope_strategy_residual_windows(model, ((.60, .645), (.72, .77)))
        for tick in (.59, .60, .645, .68, .72, .77, .8):
            with self.subTest(tick=tick):
                self.assertEqual(choice(tick, 1., 1, allowed), 1)
        for tick in (.62, .75):
            self.assertEqual(choice(tick, 1., 1, allowed), 2)
            self.assertEqual(choice(tick, .25 + 1e-6, 1, allowed), 2)
        for invalid in ((), ((.6, .8), (.7, .9)), ((.7, .8), (.6, .7))):
            with self.assertRaises(ValueError):
                grounding.scope_strategy_residual_windows(model, invalid)
