"""Scenario acceptance for ACH-1228; synthetic actor facts, no engine or scheduler."""
import unittest
from dataclasses import replace

from regional_force_portfolio import (
    Asset, Contact, ForceGroup, Objective, Portfolio, Retirement,
    Witness, evaluate, retire,
)


NOW = 100


def asset(unit, x=0, sector="home", state="alive"):
    return Asset(unit, (unit, 1), (x, 0), 10, sector, state, NOW, 200)


def defense(name, ids, priority=100, guard=False):
    return Objective(name, 1, "defend", tuple(ids), priority, 1, 200, 2000, 200, guard)


def raid():
    return Objective("raid", 1, "raid", (), 180, 1, 200, 2000, 200,
                     target=Contact(99, (100, 0), "los", True, 100, 150))


def group(name, assignment=None, phase=None, metal=100, members=None):
    return ForceGroup(name, members or ((len(name) + sum(map(ord, name)), 10, 1),),
                      metal, metal * 10, (0, 0), 10, 300, True, True, 1,
                      phase or ("assigned" if assignment else "reserve"), assignment)


def witness(g, unit, **kw):
    return Witness(g, unit, (0, 0), 0, True, True, 100, 150, group(g).members, **kw)


def portfolio(assets, objectives):
    return Portfolio(1, 2, 1, 90, 200, 400, 4000, tuple(assets), tuple(objectives))


class RegionalForceTests(unittest.TestCase):
    def test_exact_obligations_explicitly_defer_an_unaffordable_raid(self):
        p = portfolio([asset(1), asset(2, 30)],
                      [defense("mex", [1]), defense("factory", [2]), raid()])
        forces = [group("alpha", "mex"), group("bravo", "factory")]
        plan = evaluate(p, forces, [witness("alpha", 1), witness("bravo", 2)], NOW)
        self.assertEqual(plan.objectives["raid"].state, "deferred")
        self.assertEqual(plan.objectives["raid"].reason, "insufficient_free_force")
        self.assertEqual(plan.commitments, {"alpha": "mex", "bravo": "factory"})
        self.assertEqual(plan.asset_truth, {1: "alive", 2: "alive"})

    def test_regional_cluster_and_raid_are_feasible_without_double_allocation(self):
        p = portfolio([asset(1), asset(2, 30)], [defense("home", [1, 2]), raid()])
        forces = [group("alpha"), group("bravo")]
        facts = [witness(g.id, a) for g in forces for a in [1, 2, 99]]
        plan = evaluate(p, forces, facts, NOW)
        self.assertEqual(plan.objectives["home"].state, "proposed_reset_delivery")
        self.assertEqual(plan.objectives["raid"].state, "proposed_reset_delivery")
        self.assertEqual(len(plan.commitments), 2)
        self.assertEqual(plan.actual_participants, ())
        self.assertEqual(plan.idle_reserve, ())
        # External executor acknowledges delivery: a proposal itself did not join anyone.
        delivered = [replace(g, phase="assigned", assignment=plan.commitments[g.id],
                             participating=True) for g in forces]
        joined = evaluate(p, delivered, facts, NOW)
        self.assertEqual(joined.objectives["home"].state, "committed")
        self.assertEqual(len(joined.actual_participants), 2)

    def test_nominal_range_is_insufficient_without_route_fire_and_readiness(self):
        p = portfolio([asset(1)], [defense("home", [1]), raid()])
        for fact, ready in [(replace(witness("alpha", 1), path_clear=None), True),
                            (replace(witness("alpha", 1), fire_legal=False), True),
                            (witness("alpha", 1), False)]:
            plan = evaluate(p, [replace(group("alpha"), ready=ready)], [fact], NOW)
            self.assertEqual(plan.objectives["home"].state, "deferred")
            self.assertEqual(plan.objectives["raid"].reason, "defense_unresolved")
            self.assertEqual(plan.actual_participants, ())

    def test_concurrent_distinct_fronts_cannot_share_one_front_capacity(self):
        p = portfolio([asset(1, sector="west"), asset(2, 30, "east")],
                      [defense("region", [1, 2])])
        plan = evaluate(p, [group("alpha")], [witness("alpha", 1), witness("alpha", 2)], NOW)
        self.assertEqual(plan.objectives["region"].state, "deferred")
        self.assertEqual(plan.commitments, {})

    def test_matching_rejects_coverage_that_double_counts_one_mobile_front(self):
        p = portfolio([asset(1, sector="a"), asset(2, sector="b"), asset(3, sector="c")],
                      [replace(defense("region", [1, 2, 3]), min_groups=3,
                               metal_limit=400, energy_limit=4000)])
        facts = [witness("alpha", 1), witness("alpha", 2),
                 witness("bravo", 3), witness("charlie", 3)]
        self.assertEqual(evaluate(p, [group(g) for g in ["alpha", "bravo", "charlie"]],
                                  facts, NOW).objectives["region"].state, "deferred")

    def test_oversized_indivisible_garrison_is_not_fractionally_committed(self):
        p = portfolio([asset(1)], [replace(defense("home", [1]), metal_limit=100)])
        g = group("alpha", metal=150, members=((11, 10, 1), (12, 10, 1)))
        plan = evaluate(p, [g], [witness("alpha", 1)], NOW)
        self.assertEqual(plan.commitments, {})
        self.assertEqual(plan.idle_reserve, ("alpha",))
        self.assertEqual(g.members, ((11, 10, 1), (12, 10, 1)))

    def test_pending_reset_and_delivery_never_count_as_available_or_participating(self):
        p = portfolio([asset(1)], [defense("home", [1]), raid()])
        for phase in ["reset_pending", "delivery_pending"]:
            plan = evaluate(p, [group("alpha", "home", phase)], [witness("alpha", 1)], NOW)
            self.assertEqual(plan.pending, ("alpha",))
            self.assertEqual(plan.idle_reserve, ())
            self.assertEqual(plan.actual_participants, ())
            self.assertEqual(plan.objectives["raid"].state, "deferred")

    def test_stale_anonymous_and_remembered_contacts_cannot_admit_raid(self):
        for target in [replace(raid().target, expires=100),
                       replace(raid().target, observed_at=99),
                       replace(raid().target, identified=False),
                       replace(raid().target, source="remembered")]:
            p = portfolio([], [replace(raid(), target=target)])
            result = evaluate(p, [group("alpha")], [witness("alpha", 99)], NOW)
            self.assertEqual(result.objectives["raid"].reason, "target_unknown_or_stale")

    def test_lost_asset_remains_lost_inside_an_overlapping_regional_objective(self):
        p = portfolio([asset(1, state="lost"), asset(2)], [defense("home", [1, 2])])
        plan = evaluate(p, [group("alpha", "home")], [witness("alpha", 2)], NOW)
        self.assertEqual(plan.asset_truth, {1: "lost", 2: "alive"})
        self.assertEqual(plan.objectives["home"].state, "asset_loss")
        self.assertNotIn("success", plan.objectives["home"].state)

    def test_priority_changes_preserve_existing_members_and_owner_epochs(self):
        p = portfolio([asset(1)], [defense("home", [1]), raid()])
        g = group("alpha", "home")
        before = evaluate(p, [g], [witness("alpha", 1)], NOW)
        after = evaluate(replace(p, revision=2, objectives=(replace(p.objectives[0], priority=1),
                                                          replace(raid(), priority=250))),
                         [g], [witness("alpha", 1)], NOW)
        self.assertEqual(before.commitments, after.commitments)
        self.assertEqual(g.assignment, "home")
        self.assertEqual(g.members, group("alpha", "home").members)

    def test_retirement_requires_exact_parent_revision_assets_and_guard_handoff(self):
        p = portfolio([asset(1)], [defense("guard", [1], guard=True), raid()])
        approval = Retirement("guard", 1, 2, (1,), 100, 120, "parent accepts lost protection")
        for wrong in [replace(approval, parent=3), replace(approval, revision=2),
                      replace(approval, assets=()), replace(approval, expires=100)]:
            with self.assertRaises(ValueError):
                retire(p, wrong, NOW, guard_handoff_acked=True)
        with self.assertRaises(ValueError):
            retire(p, approval, NOW, guard_handoff_acked=False)
        retired = retire(p, approval, NOW, guard_handoff_acked=True)
        self.assertEqual(retired.retirements, (approval,))
        plan = evaluate(retired, [group("alpha", "guard")], [], NOW)
        self.assertEqual(plan.commitments, {"alpha": "guard"})
        self.assertEqual(plan.objectives["raid"].state, "deferred")
        self.assertEqual(plan.asset_truth, {1: "alive"})
        self.assertEqual(plan.objectives["guard"].state, "retired_by_parent")

    def test_duplicate_force_members_or_asset_obligations_are_not_silently_merged(self):
        p = portfolio([asset(1)], [defense("home", [1])])
        with self.assertRaises(ValueError):
            evaluate(p, [group("alpha"), replace(group("bravo"), members=group("alpha").members)], [], NOW)
        with self.assertRaises(ValueError):
            evaluate(replace(p, assets=(asset(1), asset(1))), [], [], NOW)

    def test_each_asset_retains_its_own_expiry_and_stale_observation_truth(self):
        p = portfolio([replace(asset(1), expires=100), asset(2)], [defense("home", [1, 2])])
        result = evaluate(p, [group("alpha", "home")],
                          [witness("alpha", 1), witness("alpha", 2)], NOW)
        self.assertEqual(result.objectives["home"].reason, "asset_obligation_expired_unresolved")
        self.assertEqual(result.commitments, {"alpha": "home"})
        p = replace(p, assets=(replace(asset(1), observed_at=99), asset(2)))
        result = evaluate(p, [], [], NOW)
        self.assertEqual(result.asset_truth, {1: "unknown", 2: "alive"})

    def test_energy_cap_is_independent_of_metal_and_existing_excess_stays_charged(self):
        p = portfolio([asset(1)], [replace(defense("home", [1]), energy_limit=500)])
        result = evaluate(p, [group("alpha")], [witness("alpha", 1)], NOW)
        self.assertEqual(result.objectives["home"].reason, "force_budget_exceeded")
        result = evaluate(p, [group("alpha", "home")], [witness("alpha", 1)], NOW)
        self.assertEqual(result.objectives["home"].reason, "existing_commitment_over_cap")
        self.assertEqual(result.objectives["home"].committed_energy, 1000)
        self.assertEqual(result.commitments, {"alpha": "home"})

    def test_stale_conflicting_route_or_impossible_response_is_not_physical_coverage(self):
        p = portfolio([asset(1)], [defense("home", [1])])
        for facts in [[replace(witness("alpha", 1), observed_at=99)],
                      [witness("alpha", 1), witness("alpha", 1)],
                      [replace(witness("alpha", 1), path_length=500, max_response_ticks=1)]]:
            result = evaluate(p, [group("alpha")], facts, NOW)
            self.assertEqual(result.objectives["home"].reason, "physical_coverage_unproven")

    def test_live_construction_guard_blocks_raid_even_with_spare_force(self):
        p = portfolio([asset(1)], [defense("guard", [1], guard=True), raid()])
        result = evaluate(p, [group("alpha", "guard"), group("bravo")],
                          [witness("alpha", 1), witness("bravo", 99)], NOW)
        self.assertEqual(result.objectives["raid"].reason, "construction_guard_active")
        self.assertEqual(result.idle_reserve, ("bravo",))

    def test_retirement_does_not_erase_an_already_lost_asset_or_mint_free_force(self):
        p = portfolio([asset(1, state="lost")], [defense("home", [1]), raid()])
        approval = Retirement("home", 1, 2, (1,), 100, 120, "acknowledged original loss")
        revised = retire(p, approval, NOW)
        result = evaluate(revised, [group("alpha", "home")], [], NOW)
        self.assertEqual(result.asset_truth[1], "lost")
        self.assertEqual(result.objectives["raid"].state, "deferred")
        self.assertEqual(revised.assets[0].original_mission, (1, 1))

    def test_shared_parent_force_budget_is_charged_once_across_both_objectives(self):
        p = replace(portfolio([asset(1)], [defense("home", [1]), raid()]), metal_limit=100)
        groups = [group("alpha"), group("bravo")]
        result = evaluate(p, groups, [witness(g.id, a) for g in groups for a in [1, 99]], NOW)
        self.assertEqual(result.objectives["home"].state, "proposed_reset_delivery")
        self.assertEqual(result.objectives["raid"].reason, "force_budget_exceeded")
        self.assertEqual(result.total_committed_metal, 100)
        self.assertEqual(result.total_committed_energy, 1000)

    def test_inactive_objective_without_a_matching_parent_retirement_is_rejected(self):
        p = portfolio([asset(1)], [replace(defense("home", [1]), active=False)])
        with self.assertRaises(ValueError):
            evaluate(p, [], [], NOW)

    def test_nondamaging_scout_cannot_satisfy_minimum_combat_groups(self):
        p = portfolio([asset(1)], [replace(defense("home", [1]), min_groups=2)])
        groups = [group("alpha"), replace(group("bravo"), damaging=False)]
        result = evaluate(p, groups, [witness(g.id, 1) for g in groups], NOW)
        self.assertEqual(result.objectives["home"].state, "deferred")

    def test_changed_owner_epoch_invalidates_captured_physical_witness(self):
        p = portfolio([asset(1)], [defense("home", [1])])
        g = group("alpha")
        changed = replace(g, members=((g.members[0][0], 11, 2),))
        result = evaluate(p, [changed], [witness("alpha", 1)], NOW)
        self.assertEqual(result.objectives["home"].reason, "physical_coverage_unproven")


if __name__ == "__main__":
    unittest.main()
