"""Prospective accounting tests: temporary files only; no native execution."""
import copy
from concurrent.futures import ThreadPoolExecutor
import json
import tempfile
import unittest
from pathlib import Path

import opening_pilot_plan as pilot


def spec():
    return {
        "format": "opening-pilot-spec", "schema_version": 1,
        "contracts": {name: "sha256:" + name for name in
                      ("source", "catalog", "model", "layout", "scoring", "reward", "paired_reference_cache")},
        "splits": {"learning": ["a"], "selection": ["b"], "held_out": ["c"]},
        "rng": {"action_sampling": "independent_policy_rng", "simulator": "paired_environment_seed"},
        "budget": {"max_calls": 3, "max_learning_episodes": 2, "max_captures": 1,
                   "max_parallel": 2, "max_wall_seconds": 100, "episode_timeout_seconds": 90,
                   "max_bytes": 1000, "min_free_bytes": 10},
    }


class PilotTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.out = Path(self.tmp.name) / "fresh"
        self.spec = spec()
        self.plan = pilot.write_plan(self.spec, self.out, now=10)
        self.ledger = self.open()

    def open(self):
        return pilot.PilotLedger(self.out / "pilot-plan.json", self.spec,
                                 clock=lambda: 11, free_bytes=lambda: 10000)

    def reserve(self, invocation, purpose="reference", layout="b", **kwargs):
        return self.ledger.reserve_call(invocation, purpose, layout, 42, **kwargs)

    def test_fresh_immutable_plan_and_changed_contract_refused(self):
        with self.assertRaises(FileExistsError):
            pilot.write_plan(self.spec, self.out)
        changed = copy.deepcopy(self.spec)
        changed["contracts"]["reward"] = "changed"
        with self.assertRaises(pilot.PlanError):
            pilot.PilotLedger(self.out / "pilot-plan.json", changed)

    def test_global_cap_counts_failed_timeout_and_reference(self):
        for invocation, status in [("r", "failed"), ("t", "timeout"), ("e", "success")]:
            self.reserve(invocation)
            self.ledger.finish_call(invocation, status, 1)
        with self.assertRaisesRegex(pilot.PlanError, "call_cap"):
            self.reserve("fourth")
        self.assertEqual(self.open().snapshot()["calls"], 3)

    def test_interrupted_reservation_exact_resume_and_duplicate_refused(self):
        self.ledger.reserve_learning("episode", "a", 7, 42)
        self.reserve("native", "learning", "a", episode_id="episode")
        reopened = self.open()
        self.assertEqual(reopened.snapshot()["active_calls"], ["native"])
        self.assertEqual(reopened.snapshot()["learning_episodes"], 1)
        with self.assertRaisesRegex(pilot.PlanError, "duplicate"):
            reopened.reserve_call("native", "learning", "a", 42, episode_id="episode")
        reopened.finish_call("native", "failed", 5)
        self.assertEqual(self.open().snapshot()["active_calls"], [])

    def test_learning_budget_separate_from_external_calls(self):
        self.ledger.reserve_learning("a1", "a", 7, 42)
        self.ledger.reserve_learning("a2", "a", 8, 42)
        self.assertEqual(self.ledger.snapshot()["calls"], 0)
        with self.assertRaisesRegex(pilot.PlanError, "learning_cap"):
            self.ledger.reserve_learning("a3", "a", 9, 42)
        with self.assertRaises(pilot.PlanError):
            self.reserve("bad", "learning", "a", episode_id="missing")
        with self.assertRaises(pilot.PlanError):
            self.ledger.reserve_call("bad", "learning", "a", 99, episode_id="a1")

    def test_learning_episode_permits_only_one_native_attempt_even_after_failure(self):
        for status in (None, "failed", "timeout"):
            with self.subTest(status=status):
                fresh = Path(self.tmp.name) / str(status)
                pilot.write_plan(self.spec, fresh, now=10)
                ledger = pilot.PilotLedger(fresh / "pilot-plan.json", self.spec, clock=lambda: 11)
                ledger.reserve_learning("episode1", "a", 7, 42)
                ledger.reserve_call("attempt1", "learning", "a", 42, episode_id="episode1")
                if status:
                    ledger.finish_call("attempt1", status, 0)
                with self.assertRaisesRegex(pilot.PlanError, "episode_call_already_reserved"):
                    ledger.reserve_call("attempt2", "learning", "a", 42, episode_id="episode1")
                ledger.reserve_learning("episode2", "a", 8, 42)
                ledger.reserve_call("attempt2", "learning", "a", 42, episode_id="episode2")
                self.assertEqual(ledger.snapshot()["learning_episodes"], 2)
                self.assertEqual(ledger.snapshot()["calls"], 2)
                with self.assertRaisesRegex(pilot.PlanError, "learning_cap"):
                    ledger.reserve_learning("episode3", "a", 9, 42)

    def test_held_out_requires_irreversible_selection_lock(self):
        with self.assertRaisesRegex(pilot.PlanError, "held_out_locked"):
            self.reserve("h", "evaluation", "c")
        self.ledger.lock_held_out("frozen-selection-hash")
        self.reserve("h", "evaluation", "c")
        with self.assertRaises(pilot.PlanError):
            self.ledger.reserve_learning("late", "a", 7, 42)
        with self.assertRaises(pilot.PlanError):
            self.ledger.lock_held_out("different")
        with self.assertRaises(pilot.PlanError):
            self.reserve("leak", "learning", "c", episode_id="late")

    def test_parallel_capture_byte_space_and_absolute_deadline_caps(self):
        self.reserve("one", capture=True, estimated_bytes=700)
        with self.assertRaisesRegex(pilot.PlanError, "capture_cap"):
            self.reserve("capture2", capture=True)
        with self.assertRaisesRegex(pilot.PlanError, "byte_cap"):
            self.reserve("large", estimated_bytes=400)
        self.reserve("two")
        with self.assertRaisesRegex(pilot.PlanError, "parallel_cap"):
            self.reserve("three")
        self.ledger.finish_call("one", "success", 800)
        with self.assertRaisesRegex(pilot.PlanError, "byte_cap"):
            self.reserve("large", estimated_bytes=201)
        self.ledger.free_bytes = lambda: 9
        with self.assertRaisesRegex(pilot.PlanError, "free_space"):
            self.reserve("space")
        self.ledger.free_bytes = lambda: 10000
        self.ledger.clock = lambda: 110
        with self.assertRaisesRegex(pilot.PlanError, "deadline"):
            self.reserve("late")
        self.assertEqual(self.open().snapshot()["deadline"], 110)

    def test_torn_or_tampered_ledger_fails_closed(self):
        self.reserve("one")
        path = self.out / "calls.jsonl"
        with path.open("ab") as handle:
            handle.write(b'{"event":')
        with self.assertRaisesRegex(pilot.PlanError, "ledger_corrupt"):
            self.open().snapshot()

    def test_hash_tamper_and_missing_ledger_fail_closed(self):
        self.reserve("one")
        path = self.out / "calls.jsonl"
        original = path.read_bytes()
        path.write_bytes(original.replace(b'"id":"one"', b'"id":"two"'))
        with self.assertRaisesRegex(pilot.PlanError, "ledger_corrupt"):
            self.open()
        path.unlink()
        with self.assertRaises(FileNotFoundError):
            self.open()
        self.assertFalse(path.exists())

    def test_independent_writers_serialize_global_cap(self):
        other = Path(self.tmp.name) / "concurrent"
        frozen = spec()
        frozen["budget"].update(max_calls=1, max_parallel=1)
        pilot.write_plan(frozen, other, now=10)
        ledgers = [pilot.PilotLedger(other / "pilot-plan.json", frozen, clock=lambda: 11) for _ in range(2)]

        def reserve(index):
            try:
                ledgers[index].reserve_call(str(index), "reference", "b", 42)
                return "reserved"
            except pilot.PlanError as error:
                return str(error)

        with ThreadPoolExecutor(max_workers=2) as executor:
            results = list(executor.map(reserve, range(2)))
        self.assertEqual(sorted(results), ["call_cap", "reserved"])
        self.assertEqual(ledgers[0].snapshot()["calls"], 1)

    def test_reservation_is_on_disk_before_return_and_completed_ids_cannot_recur(self):
        event = self.reserve("persisted", estimated_bytes=25)
        records = [json.loads(line) for line in (self.out / "calls.jsonl").read_text().splitlines()]
        self.assertEqual(records[-1]["event"], event)
        self.assertEqual(event["deadline"], 101)
        self.assertEqual(event["max_output_bytes"], 25)
        self.ledger.clock = lambda: 111
        self.ledger.finish_call("persisted", "timeout", 1100)
        self.assertEqual(self.open().snapshot()["bytes_written"], 1100)
        self.ledger = self.open()
        with self.assertRaisesRegex(pilot.PlanError, "duplicate"):
            self.reserve("persisted")
        with self.assertRaisesRegex(pilot.PlanError, "byte_cap"):
            self.reserve("another")

    def test_selection_freezes_all_search_and_requires_no_active_calls(self):
        self.reserve("selection")
        with self.assertRaisesRegex(pilot.PlanError, "active"):
            self.ledger.lock_held_out("picked")
        self.ledger.finish_call("selection", "success", 0)
        self.ledger.lock_held_out("picked")
        with self.assertRaisesRegex(pilot.PlanError, "search frozen"):
            self.reserve("late-selection", "evaluation", "b")
        self.reserve("held-reference", "reference", "c")

    def test_invalid_splits_and_limits_refused(self):
        for change in [lambda s: s["splits"]["held_out"].append("a"),
                       lambda s: s["budget"].update(max_parallel=5),
                       lambda s: s["budget"].update(max_calls=True),
                       lambda s: s["contracts"].pop("reward")]:
            changed = copy.deepcopy(self.spec)
            change(changed)
            with self.assertRaises(pilot.PlanError):
                pilot.build_plan(changed)


if __name__ == "__main__":
    unittest.main()
