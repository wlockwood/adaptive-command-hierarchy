import json
import unittest
from unittest.mock import patch

from tools import ach_multiwave_census as census
from tools.audit_operations_delivery import audit_source_trace


def poll(tick, mask, baseline=0, action=None, inputs=(0.5,)):
    return {"tick": tick, "mask": mask, "baseline": baseline,
            "action": baseline if action is None else action, "inputs": list(inputs)}


class MultiwaveCensusTests(unittest.TestCase):
    def test_multiwave_objectives_allow_economic_substitution_but_protect_factories(self):
        factory = ("protect_until", 0, "armlab", 1, 2)
        mex = ("protect_until", 0, "armmex", 3, 4)
        enemy = ("destroy", 1, "armrock", 5, 6)
        extra = ("protect_until", 0, "armmex", 7, 8)
        self.assertTrue(census.multiwave_objectives_retained([factory, mex, enemy], [factory, mex, extra]))
        self.assertFalse(census.multiwave_objectives_retained([factory, mex, enemy], [mex, extra, enemy]))
        self.assertFalse(census.multiwave_objectives_retained([factory, mex, enemy], [factory, mex]))
        self.assertFalse(census.multiwave_objectives_retained([factory, mex, enemy], [factory, enemy, ("destroy", 1, "armwar")]))

    def test_defer_effect_requires_an_authored_job_and_changed_paid_work(self):
        before, after = {"job": 22}, {}
        identity = {"paid_investment_signature": [("armmex", 60, 0)]}
        changed = {"paid_investment_signature": [("armmex", 60, 0), ("armllt", 120, 0)]}
        self.assertTrue(census.quartermaster_defer_effect(before, after, identity, changed))
        self.assertFalse(census.quartermaster_defer_effect(before, after, identity, identity))
        self.assertFalse(census.quartermaster_defer_effect({}, after, identity, changed))
        self.assertFalse(census.quartermaster_defer_effect(before, {"job": 22}, identity, changed))
    def test_layer_readiness_does_not_require_other_layers_decisions(self):
        report = {"run_valid": True, "progression": {"early": {}, "later": {}},
                  "factory_liveness": {"unit": 1}, "constructor_release_fast": True,
                  "late_polls": {"strategy_free": 10, "quartermaster_colegal": 1,
                                 "operations_multiobjective": 0},
                  "polls": {"operations": []}}
        self.assertEqual(census.layer_validity(report),
                         {"strategy": True, "quartermaster": True, "operations": False})
        report["late_polls"]["operations_multiobjective"] = 10
        report["polls"]["operations"] = [dict(poll(7000, [True, True, False, True, False]), producer_free=True)]
        self.assertTrue(census.layer_validity(report)["operations"])
        report["constructor_release_fast"] = False
        self.assertFalse(any(census.layer_validity(report).values()))
    def test_wave_boundaries(self):
        self.assertEqual([census.wave(tick) for tick in (0, 5999, 6000, 11999, 12000,
                                                        16499, 16500, 17999)],
                         ["wave1", "wave1", "wave2", "wave2", "wave3", "wave3", "settlement", "settlement"])
        with self.assertRaises(ValueError):
            census.wave(18000)

    def test_distinct_later_admission_required_for_second_wave(self):
        jobs = [{"job": 1, "admitted_tick": 300, "consumed_tick": 5999},
                {"job": 2, "admitted_tick": 5990, "consumed_tick": 6060},
                {"job": 3, "admitted_tick": 6000, "consumed_tick": 11999},
                {"job": 4, "admitted_tick": 8100, "consumed_tick": 12000}]
        self.assertEqual(census.wave_evidence(jobs)["wave2"]["same_wave_jobs"], [3])
        self.assertEqual(census.wave_evidence(jobs)["wave2"]["consumed_jobs"], [2, 3])
        self.assertEqual(census.wave_evidence(jobs)["wave1"]["same_wave_jobs"], [1])

    def test_progression_witness_uses_distinct_consumptions_and_strict_cutoffs(self):
        def jobs(later_admitted, later_consumed, first_consumed=6000, first_id=1, second_id=2):
            return [{"job": first_id, "admitted_tick": 3500, "consumed_tick": first_consumed},
                    {"job": second_id, "admitted_tick": later_admitted, "consumed_tick": later_consumed}]

        for valid in (jobs(6000, 6948), jobs(5548, 8350, 6350), jobs(6000, 16499)):
            self.assertEqual(census.progression_witness(valid), {"early": valid[0], "later": valid[1]})
        for invalid in (jobs(5548, 6948, 5131), jobs(5548, 8000), jobs(5548, 8349, 6350),
                        jobs(7400, 7499, 7500), jobs(6100, 16500), jobs(6000, 8001, second_id=1)):
            self.assertIsNone(census.progression_witness(invalid))

    def test_factory_must_be_live_after_12000_and_completed_before_it(self):
        catalog = {"unit_catalog": {"armlab": {"is_factory": True}}}
        site = {"job": 3, "frame": 17, "definition": "armlab", "completed_tick": 800, "activated": True,
                "spent": {"metal": 500}}
        terminal = {"unit": 17, "definition": "armlab", "active": True, "health": 200}
        casualty = {"unit": 17, "definition": "armlab", "side": 0, "was_active": True, "tick": 12001}
        side = {"side": 0, "jobs": [site], "units": [terminal]}
        self.assertEqual(census.factory_liveness(side, [], catalog), {"completed_tick": 800, "unit": 17, "lost_tick": None})
        side["units"] = []
        self.assertEqual(census.factory_liveness(side, [casualty], catalog)["lost_tick"], 12001)
        self.assertIsNone(census.factory_liveness(side, [dict(casualty, tick=12000)], catalog))
        self.assertIsNone(census.factory_liveness(side, [dict(casualty, side=1)], catalog))
        site["completed_tick"] = 12001
        self.assertIsNone(census.factory_liveness(side, [casualty], catalog))

    def test_a3_constructor_gate_matches_authored_continuation_and_requires_fast_witness(self):
        step = {"kind": "produce", "definition": "armck", "not_before_tick": 6000}
        continuations = [[step]]
        scenario = {"multiwave": {"continuations": continuations}}
        catalog = {"unit_catalog": {"armck": {"is_builder": True, "is_mobile": True}}}
        jobs = {0: [{"kind": "produce", "definition": "armck"}, step]}
        report = {"observed": True, "releases": [
            {"job": 1, "definition": "armck", "placed_tick": 6004, "release_delay_ticks": 1},
            {"job": 2, "definition": "armck", "placed_tick": 6005, "release_delay_ticks": 120},
        ]}
        self.assertFalse(census.fast_constructor_release(report, scenario, catalog, jobs))
        report["releases"][-1]["release_delay_ticks"] = 119
        self.assertTrue(census.fast_constructor_release(report, scenario, catalog, jobs))
        self.assertFalse(census.fast_constructor_release(report, scenario, catalog, None))
        self.assertFalse(census.fast_constructor_release(dict(report, releases=report["releases"][:1]),
                                                         scenario, catalog, jobs))
        report["observed"] = False
        self.assertFalse(census.fast_constructor_release(report, scenario, catalog, jobs))

    def test_sparse_qm_does_not_block_other_layers_after_full_progression(self):
        trace = {"schema": "operations-delivery-v2", "last_tick": 17999, "overflow": False}
        catalog = {"unit_catalog": {"armlab": {"is_factory": True}}}
        site = {"job": 3, "frame": 17, "definition": "armlab", "completed_tick": 800, "activated": True,
                "spent": {"metal": 500}}
        terminal = {"unit": 17, "definition": "armlab", "active": True, "health": 200}
        side = {"side": 0, "jobs": [site], "units": [terminal],
                "capability_supply": {"observed_delivery": {"source_trace": trace}}}
        strategy = [dict(policy=poll(12000 + i, [True, True, False, False])) for i in range(10)]
        operations = [poll(6000 + i, [True, True, True, False, False]) for i in range(10)]
        side["macro_strategy"] = {"multiwave_operations_polls": operations, "decisions": strategy}
        result = {"schema_version": 2, "ticks": 18000, "sides": [side], "referee": {"casualties": []}}
        summary = {"audit": {"disposition": "verified", "delivered_jobs": [1, 2]}, "resource_violations": [],
                   "strategy_records_truncated": False, "unresolved_objective_targets": []}
        jobs = [{"job": 1, "admitted_tick": 2000, "consumed_tick": 5131},
                {"job": 2, "admitted_tick": 7000, "consumed_tick": 13000}]
        with patch.object(census, "paid_consumptions", return_value=jobs):
            report = census.audit_run(result, summary, catalog)
            self.assertTrue(report["layout_valid"])
            self.assertEqual(report["late_polls"], {"operations_multiobjective": 10, "strategy_free": 10,
                                                    "quartermaster_colegal": 0})
            operations.pop()
            self.assertFalse(census.audit_run(result, summary, catalog)["layout_valid"])

    def test_colegality_counts_the_real_actions_not_only_defer_or_recon(self):
        quartermaster = census.poll_summary("quartermaster", [
            poll(6000, [True, True, False, False]),
            poll(7000, [True, True, True, True]),
            poll(16500, [True, False, True, True]),
        ])
        self.assertEqual(quartermaster["wave2"]["free"], 2)
        self.assertEqual(quartermaster["wave2"]["colegal_polls"], 1)
        self.assertEqual(quartermaster["wave2"]["colegal"],
                         {"mex+power": 1, "mex+llt": 1, "power+llt": 1})
        operations = census.poll_summary("operations", [
            poll(9000, [True, False, False, False, True]),
            poll(9300, [True, True, True, False, False]),
        ])
        self.assertEqual(operations["wave2"]["free"], 2)
        self.assertEqual(operations["wave2"]["colegal"]["defend_urgent+defend_secondary"], 1)
        self.assertEqual(operations["wave2"]["colegal"]["defer+defend_urgent"], 1)
        self.assertEqual(operations["wave2"]["multiobjective"], 1)

    def test_a3_quartermaster_density_includes_defer_plus_one_paid_action(self):
        summary = census.poll_summary("quartermaster", [poll(6000, [True, True, False, False])], include_defer=True)
        self.assertEqual(summary["wave2"]["colegal_polls"], 1)
        self.assertEqual(summary["wave2"]["colegal"]["defer+mex"], 1)

    def test_worst_seed_ceiling_separates_inconsistent_or_unmeasured_alternatives(self):
        cases = [{"geometry": "open", "seed": i} for i in (1, 2, 3)]
        cases += [{"geometry": "split", "seed": i} for i in (4, 5, 6)]
        choices = []
        for case, gain in zip(cases, [0.8, 0.2, 0.1, 2.0, 3.0, 4.0]):
            seed = case["seed"]
            decision = poll(7000, [True, True, True, False], inputs=(0.6 if seed == 6 else 0.5,))
            choices.append(dict(case, decision=decision, action=1, eligible=seed != 5,
                                gain=gain, audit_verified=seed != 5))
        report = census.headroom(cases, choices)
        self.assertAlmostEqual(report["per_case_ceiling"], (0.8 + 0.2 + 0.1 + 2.0 + 4.0) / 6)
        self.assertAlmostEqual(report["worst_seed_consistent_ceiling"], 0.05)
        self.assertEqual(report["positive_replicated_geometries"], 1)
        self.assertEqual(report["positive_geometries"], 2)

    def test_unsafe_repetition_invalidates_an_observation_group(self):
        cases = [{"geometry": "open", "seed": i} for i in (1, 2, 3)]
        decision = poll(7000, [True, True, True, False])
        choices = [dict(case, decision=decision, action=1, eligible=True,
                        gain=0.2, audit_verified=True) for case in cases]
        choices.append(dict(choices[-1], eligible=False, gain=-0.6))
        report = census.headroom(cases, choices)
        self.assertEqual(report["worst_seed_consistent_ceiling"], 0)

    def test_consumption_uses_the_matching_post_effect_report(self):
        mission = {"id": 7, "revision": 0}
        source = {"scope": {"mission": mission}, "observed_at": 6410, "sequence": 1}
        report = {"report": {"mission": mission}, "sequence": 1, "observed_at": 6410}
        delivery = {"outcome": "Arrived", "product": {"job": 9}, "binding": {"mission": mission}}
        decision = {"delivery": delivery, "report_source": source, "sequenced_report": report,
                    "report_rejected": False, "delivery_rejected": False}
        events = [{"tick": 6010, "kind": "admission", "fact": {"job": 9, "binding": delivery["binding"]}},
                  {"tick": 6011, "kind": "payment", "fact": {"job": 9}},
                  {"tick": 6405, "kind": "effect", "fact": {"job": 9}},
                  {"tick": 6409, "kind": "decision", "fact": {"platoon": 1, "decision": decision}},
                  {"tick": 6410, "kind": "report", "fact": {"platoon": 1, "report": report, "source": source}},
                  {"tick": 6420, "kind": "decision", "fact": {"platoon": 1, "decision": decision}}]
        self.assertEqual(census.paid_consumptions({"events": events}, [9])[0]["consumed_tick"], 6420)
        with self.assertRaises(ValueError):
            census.paid_consumptions({"events": events[:-1]}, [9])

    def test_schema_two_source_bound_is_additive(self):
        candidate = {"tick": 1, "kind": "candidate", "fact": {"front": "recon", "objective": "1",
                                                               "target": None, "evidence": "anonymous"}}
        trace = {"schema": "operations-delivery-v1", "evidence_class": "opening_host_source",
                 "last_tick": 17999, "overflow": False, "events": [candidate] * 1025}
        self.assertEqual(audit_source_trace(json.dumps(trace).encode())["reason"], "invalid source event bound")
        trace["schema"] = "operations-delivery-v2"
        self.assertEqual(audit_source_trace(json.dumps(trace).encode())["reason"], "missing two actor-visible mission fronts")
        short = dict(trace, last_tick=12000)
        self.assertEqual(audit_source_trace(json.dumps(short).encode())["reason"],
                         "source trace ended before the full schema 2 horizon")
        trace["events"] *= 4
        self.assertEqual(audit_source_trace(json.dumps(trace).encode())["reason"], "invalid source event bound")

    def test_strategy_probe_changes_only_demand(self):
        base = {"posture": "apply_pressure", "caps": {"metal": 40}, "defense_priority": 140,
                "raid_priority": 180, "revision": 4, "defense_demand_multiplier": 1.0,
                "raid_demand_multiplier": 1.5}
        before = {"intent": base, "tick": 7000}
        after = dict(before, action=3, multiwave_demand={"defense_multiplier": 1.0, "raid_multiplier": 0.25,
                                              "expires": 12000})
        self.assertTrue(census.strategy_effect(before, after))
        self.assertFalse(census.strategy_effect(before, {"intent": dict(after["intent"], raid_priority=60)}))
        self.assertFalse(census.strategy_effect(before, before))
        self.assertFalse(census.strategy_effect(before, dict(after, multiwave_demand=dict(
            after["multiwave_demand"], expires=12001))))
        self.assertFalse(census.strategy_effect(before, dict(after, action=0)))
        self.assertFalse(census.strategy_effect(before, dict(after, multiwave_demand=dict(
            after["multiwave_demand"], expires=7500))))

    def test_strategy_probe_request_retention_ignores_revisions_but_not_new_ids(self):
        before = dict(poll(7000, [True, True, True, True]), intent={
            "defense_demand_multiplier": 1.0, "raid_demand_multiplier": 0.5})
        after = dict(before, action=3, multiwave_demand={"defense_multiplier": 1.0,
                                                        "raid_multiplier": 0.25, "expires": 12000})
        supplied = {"binding": {"request": 7, "revision": 1}, "ready_for_request": True}

        def refusal(request, revision):
            return {"request": request, "revision": revision, "phase": "advice", "reasons": ["ProducerBusy"], "raw_ready_shortfall": 1.0}

        def arm(record, refusals, score):
            retention = census.unserved_work({"records": refusals, "observed_delivery": {"deliveries": [supplied]}})
            summary = dict(retention, audit={"disposition": "verified"}, result="unused", score=score,
                           casualties=0, successful_objectives=[], unserved_requests=retention["unserved_revisions"])
            return {"summary": summary, "polls": {"strategy": [record], "operations": [], "quartermaster": []},
                    "run_valid": True, "seed": 1, "geometry": "a", "split": "development", "case_id": "a1"}

        control = arm(before, [refusal(7, 1), refusal(8, 1)], 0.0)
        revised = [refusal(7, 2), refusal(7, 3), refusal(8, 1), refusal(8, 2)]
        request = {"layer": "strategy", "tick": 7000, "action": 3}
        with patch.object(census, "source_prefix", return_value=[]):
            clean = census.compare_probe(control, arm(after, revised, 0.2), request, before)
            worse = census.compare_probe(control, arm(after, revised + [refusal(9, 1)], 0.2), request, before)
        self.assertTrue(clean["eligible"])
        self.assertEqual(clean["unserved_request_ids_delta"], 0)
        self.assertEqual(clean["unserved_revisions_delta"], 3)
        self.assertTrue(worse["effective"])
        self.assertFalse(worse["eligible"])
        self.assertEqual(worse["unserved_request_ids_delta"], 1)

    def test_unserved_request_ids_require_positive_advice_and_no_ready_revision(self):
        rows = [{"request": 1, "revision": 1, "phase": "advice", "reasons": ["Busy"], "raw_ready_shortfall": 1.0},
                {"request": 2, "revision": 1, "phase": "advice", "reasons": ["Busy"], "raw_ready_shortfall": 0.0},
                {"request": 3, "revision": 1, "phase": "advice", "reasons": ["Busy"], "raw_ready_shortfall": 1.0}]
        deliveries = [{"binding": {"request": 3, "revision": 2}, "ready_for_request": True}]
        self.assertEqual(census.unserved_work({"records": rows, "observed_delivery": {"deliveries": deliveries}}),
                         {"unserved_request_ids": 1, "unserved_revisions": 3})

    def test_operations_probe_requires_a_new_paid_delivered_signature(self):
        paid = {"admitted_tick": 7500, "mission_objective": "12", "mission_kind": "raid",
                "mission_target": 34, "definition": "armrock", "job": 1}
        after = {"probe_applied": True, "overrides_script": True, "selected_objective": 12, "action": 3}
        self.assertTrue(census.operations_effect(7500, 7530, after, [], [paid]))
        self.assertFalse(census.operations_effect(7500, 7530, after, [paid], [dict(paid, job=2)]))
        self.assertFalse(census.operations_effect(7500, 7530, after, [], [dict(paid, mission_objective="1")]))
        self.assertFalse(census.operations_effect(7500, 7530, after, [], [dict(paid, admitted_tick=7530)]))
        defer = dict(after, action=0, selected_objective=None)
        self.assertTrue(census.operations_effect(7500, 7530, defer, [paid], []))
        self.assertFalse(census.operations_effect(7500, 7530, defer, [], [paid]))

    def test_operations_probe_counts_only_paid_deliveries_inside_verified_hold(self):
        before = poll(7500, [True, True, False, True, False], baseline=1)
        forced = dict(before, action=3, probe_action=3, probe_applied=True, overrides_script=True,
                      selected_objective=12)
        paid = {"admitted_tick": 7863, "mission_objective": "12", "mission_kind": "raid",
                "mission_target": 34, "definition": "armrock", "job": 1}
        summary = {"audit": {"disposition": "verified"}, "result": "unused", "score": 0.0,
                   "unserved_request_ids": 0, "unserved_revisions": 0, "casualties": 0, "successful_objectives": []}
        identity = {"summary": summary, "polls": {"strategy": [], "operations": [before], "quartermaster": []},
                    "run_valid": True, "seed": 1, "geometry": "a", "split": "development", "case_id": "a1",
                    "paid_consumptions": []}
        probe_rows = [forced, dict(forced, tick=7530), dict(before, tick=7890)]
        candidate = dict(identity, polls=dict(identity["polls"], operations=probe_rows),
                         operations_probe_hold_end=7864, paid_consumptions=[paid])
        request = {"layer": "operations", "tick": 7500, "action": 3, "hold_ticks": 600}
        with patch.object(census, "source_prefix", return_value=[]):
            valid = census.compare_probe(identity, candidate, request, before)
            cutoff = census.compare_probe(identity, dict(candidate, operations_probe_hold_end=7863), request, before)
            escaped = census.compare_probe(identity, dict(candidate, polls=dict(
                candidate["polls"], operations=probe_rows + [dict(forced, tick=7920)])), request, before)
        self.assertEqual(valid["hold_end"], 7864)
        self.assertTrue(valid["eligible"])
        self.assertFalse(cutoff["effective"])
        self.assertFalse(escaped["probe_scope_verified"])
        self.assertFalse(escaped["effective"])

    def test_probe_plan_prefers_exact_shared_observations(self):
        reports = []
        for index in range(3):
            early = poll(6100, [True, True, True, False], inputs=(0.2 + index,))
            shared = poll(7100, [True, True, True, False])
            reports.append({"case_id": f"s{index}", "geometry": "open-1", "seed": index,
                            "polls": {"quartermaster": [early, shared], "operations": [], "strategy": []}})
        plan = census.probe_schedule(reports)
        self.assertEqual(len(plan), 6)
        self.assertEqual({row["tick"] for row in plan}, {7100})
        self.assertTrue(all(row["common_observation"] for row in plan))

    def test_operations_plan_keeps_earliest_shared_and_producer_free_shared_anchors(self):
        mask = [True, True, False, True, False]
        baselines = []
        for index in range(3):
            earliest = dict(poll(6100, mask), producer_free=False)
            individual = dict(poll(6250, mask, inputs=(0.2 + index,)), producer_free=True)
            shared = dict(poll(6310, mask, inputs=(0.9,)), producer_free=True)
            baselines.append({"case_id": f"s{index}", "geometry": "open-1",
                              "polls": {"quartermaster": [], "operations": [earliest, individual, shared],
                                        "strategy": []}})
        plan = census.probe_schedule(baselines)
        self.assertEqual({(row["tick"], tuple(row["anchors"])) for row in plan},
                         {(6100, ("earliest",)), (6310, ("producer_free",))})
        self.assertTrue(all(row["hold_ticks"] == 600 and row["common_observation"] for row in plan))
        self.assertEqual(len(plan), 12)
        legacy = census.probe_schedule(baselines, bounded_operations=False)
        self.assertEqual({row["tick"] for row in legacy}, {6100})
        self.assertTrue(all("hold_ticks" not in row for row in legacy))

    def test_funded_operations_plan_excludes_budget_exhausted_polls(self):
        mask = [True, True, False, True, False]
        empty = dict(poll(6100, mask), producer_free=True, budget_available=False)
        funded = dict(poll(6130, mask), producer_free=True, budget_available=True)
        busy = dict(poll(6160, mask), producer_free=False, budget_available=True)
        rows = [{"case_id": "one", "geometry": "g", "polls": {
            "quartermaster": [], "strategy": [], "operations": [empty, funded, busy]}}]
        schedule = census.probe_schedule(rows, funded_operations=True)
        self.assertEqual({row["tick"] for row in schedule}, {6130})

    def test_unscored_baseline_audits_without_inventing_a_reward(self):
        economy = {f"{resource}_{key}": 0 for resource in ("metal", "energy")
                   for key in ("generated", "spent", "overflow", "stored")}
        result = {"name": "test", "seed": 53, "ticks": 18000,
                  "referee": {"native_combat_enabled": True, "casualties": [], "unattributed_casualties": []},
                  "sides": [{"side": side, "units": [], "jobs": [], "objectives": [], "temporal_score": None,
                             "economy": economy, "initial_resources": {"metal": 0, "energy": 0}}
                            for side in (0, 1)]}
        summary = census.unscored_summary(result, {"name": "test", "seed": 53, "max_ticks": 18000}, "test.json")
        self.assertIsNone(summary["score"])
        self.assertEqual(summary["audit"]["disposition"], "incomplete")
        self.assertEqual(summary["resource_violations"], [])

    def test_independent_failure_preserves_verified_wave_evidence(self):
        trace = {"schema": "operations-delivery-v2", "last_tick": 17999, "overflow": False}
        side = {"side": 0, "jobs": [], "capability_supply": {"observed_delivery": {"source_trace": trace}}}
        side["macro_strategy"] = {"multiwave_operations_polls": [poll(3000, [True, True, True, False, False])]}
        result = {"schema_version": 2, "ticks": 18000, "sides": [side]}
        summary = {"audit": {"disposition": "verified", "delivered_jobs": [12]}, "resource_violations": [],
                   "strategy_records_truncated": False, "unresolved_objective_targets": [["protect_until", 17]]}
        paid = [{"job": 12, "admitted_tick": 3572, "consumed_tick": 5119}]
        with patch.object(census, "paid_consumptions", return_value=paid):
            report = census.audit_run(result, summary, {})
        self.assertFalse(report["layout_valid"])
        self.assertEqual(report["waves"]["wave1"]["same_wave_jobs"], [12])
        self.assertIn("Operations has fewer than 10 multi-objective polls in Wave 2 and Wave 3", report["failures"])

    def test_schema_two_protect_until_retains_later_destroyed_paid_site(self):
        deadline, destroyed = 12841, 13334
        site = {"frame": 17, "definition": "armmex", "requested_position": {"x": 816, "z": 1760},
                "completed_tick": 9462, "activated": True, "state": "lost"}
        sides = [{"side": 0, "units": [], "jobs": [site]}, {"side": 1, "units": [], "jobs": []}]
        goal = {"kind": "protect_until", "target": 17, "tick": deadline}
        objectives = [{"physical_success": True, "mission": {"success": goal}}]
        casualty = {"side": 0, "unit": 17, "tick": destroyed, "definition": "armmex",
                    "role": "structure", "was_active": True}
        destruction = {"unit": 17, "tick": destroyed}

        def resolve(schema=2, killed=destruction, death=casualty):
            return census.physical_objective_evidence(
                sides, objectives, scenario={"schema_version": schema}, casualties=[death], destructions=[killed],
            )

        unresolved = ([], [("protect_until", 17)])
        self.assertEqual(resolve(), ([("protect_until", 0, "armmex", 816, 1760)], []))
        self.assertEqual(resolve(schema=1), unresolved)
        self.assertEqual(resolve(killed=dict(destruction, tick=deadline), death=dict(casualty, tick=deadline)), unresolved)
        self.assertEqual(resolve(killed=dict(destruction, tick=destroyed + 1)), unresolved)
        self.assertEqual(resolve(death=dict(casualty, definition="armllt")), unresolved)
        self.assertEqual(resolve(death=dict(casualty, side=1)), unresolved)
        site["activated"] = False
        self.assertEqual(resolve(), unresolved)


if __name__ == "__main__":
    unittest.main()
