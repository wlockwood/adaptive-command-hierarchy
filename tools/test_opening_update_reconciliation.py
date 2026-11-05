"""Executor update transaction recovery; fake Python children and temporary files only."""
import json
import os

import opening_pilot_executor as ex
import test_opening_pilot_preparation as prep


class UpdateReconciliation(prep.BoundBase):
    def pair(self):
        executor = self.env.executor()
        ids = self.env.pair(executor)
        return executor, ids

    def interrupted(self, boundary="episodes_consumed"):
        executor, ids = self.pair()
        if boundary == "episodes_consumed":
            original = executor.journal.append

            def append(event):
                if event["kind"] == boundary:
                    raise KeyboardInterrupt
                return original(event)
            executor.journal.append = append
        else:
            original = executor._adopt_optimizer_output

            def adopt(op_id, op, *args):
                if op == "update":
                    raise KeyboardInterrupt
                return original(op_id, op, *args)
            executor._adopt_optimizer_output = adopt
        with self.assertRaises(KeyboardInterrupt):
            executor.update_batch(ids)
        executor.close()
        return self.env.executor(), ids

    def counts(self):
        return len(self.env.launches()), len(self.env.learn_calls())

    def test_published_update_is_settled_once_without_any_child(self):
        executor, ids = self.interrupted()
        before = self.counts()
        self.assertEqual(executor.reconcile_update(ids)["status"], "reconciled")
        self.assertTrue(all(executor.status()["episodes"][eid] == "consumed" for eid in ids))
        self.assertEqual(executor.reconcile_update(ids)["status"], "applied")
        self.assertEqual(sum(e["kind"] == "episodes_consumed" for e in executor.events()), 1)
        self.assertEqual(self.counts(), before)

    def test_pending_output_requires_explicit_orphan_adoption_then_settles(self):
        executor, ids = self.interrupted("before_checkpoint")
        before = self.counts()
        self.assertEqual(executor.reconcile_update(ids)["status"], "pending_orphan")
        executor.resolve_orphans()
        self.assertEqual(executor.reconcile_update(ids)["status"], "applied")
        self.assertEqual(self.counts(), before)
        self.assertTrue(all(executor.status()["episodes"][eid] == "consumed" for eid in ids))

    def test_no_matching_update_returns_none(self):
        executor, ids = self.pair()
        before = self.counts()
        self.assertEqual(executor.reconcile_update(ids)["status"], "none")
        self.assertEqual(self.counts(), before)

    def tamper(self, path, change):
        os.chmod(path, 0o666)
        value = json.loads(path.read_text(encoding="utf-8"))
        path.write_text(json.dumps(change(value)), encoding="utf-8")

    def test_same_ids_with_changed_episode_reward_are_refused(self):
        executor, ids = self.interrupted()
        path = next((self.env.plan_dir / "updates").glob("*/episodes.json"))
        self.tamper(path, lambda rows: [dict(rows[0], reward=99999), *rows[1:]])
        before = self.counts()
        with self.assertRaises(ex.ExecutorError):
            executor.reconcile_update(ids)
        self.assertEqual(self.counts(), before)
        self.assertFalse(any(e["kind"] == "episodes_consumed" for e in executor.events()))

    def test_changed_references_are_refused(self):
        executor, ids = self.interrupted()
        path = next((self.env.plan_dir / "updates").glob("*/references.json"))
        self.tamper(path, lambda rows: [])
        with self.assertRaises(ex.ExecutorError):
            executor.reconcile_update(ids)

    def test_orphan_adoption_refuses_changed_input_before_publishing(self):
        executor, ids = self.interrupted("before_checkpoint")
        path = next((self.env.plan_dir / "updates").glob("*/episodes.json"))
        self.tamper(path, lambda rows: [dict(rows[0], reward=99999), *rows[1:]])
        before = self.counts()
        with self.assertRaises(ex.ExecutorError):
            executor.resolve_orphans()
        self.assertEqual(self.counts(), before)
        self.assertFalse(any(e["kind"] == "episodes_consumed" for e in executor.events()))

    def test_legacy_intent_without_input_identity_is_explicitly_refused(self):
        executor, ids = self.interrupted()
        events = executor.events()
        for event in events:
            if event["kind"] == "optimizer_intent" and event["op"] == "update":
                event.pop("update_inputs")
        # Recreate an otherwise valid old-format journal in this fresh fake-only run.
        journal = executor.journal
        journal.path.write_bytes(b"")
        journal.previous, journal.count = journal.anchor, 0
        for event in events:
            journal.append(event)
        before = self.counts()
        with self.assertRaises(ex.ExecutorError) as caught:
            executor.reconcile_update(ids)
        self.assertEqual(caught.exception.code, "update_unverified")
        self.assertEqual(self.counts(), before)

    def test_changed_registered_evidence_is_refused(self):
        executor, ids = self.interrupted()
        path = self.env.plan_dir / "invocations" / f"learn-{ids[0]}" / "evidence.json"
        self.tamper(path, lambda value: dict(value, reward_identity="changed"))
        with self.assertRaises(ex.ExecutorError):
            executor.reconcile_update(ids)

    def test_changed_optimizer_receipt_is_refused(self):
        executor, ids = self.interrupted()
        intent = next(e for e in executor.events() if e["kind"] == "optimizer_intent" and e["op"] == "update")
        self.tamper(ex.Path(intent["out_dir"]) / "receipt.json", lambda value: dict(value, update_index=99))
        with self.assertRaises(ex.ExecutorError):
            executor.reconcile_update(ids)

    def reject_receipt_source(self, source_name, field=None):
        executor, ids = self.interrupted("before_checkpoint")
        intent = next(e for e in executor.events() if e["kind"] == "optimizer_intent" and e["op"] == "update")
        path = ex.Path(intent["out_dir"]) / "receipt.json"
        def corrupt(value):
            changed = {"path": str(self.env.root / "unrelated.json"), "bytes": 0,
                       "identity": "fnv1a64:0000000000000000"}
            if field:
                value["sources"][source_name][field] = changed[field]
            else:
                value["sources"][source_name] = changed
            return value
        self.tamper(path, corrupt)
        before = self.counts()
        with self.assertRaises(ex.ExecutorError):
            executor.resolve_orphans()
        self.assertEqual(self.counts(), before)
        self.assertFalse(any(e["kind"] == "episodes_consumed" for e in executor.events()))

    def test_orphan_receipt_checkpoint_source_must_match(self):
        self.reject_receipt_source("checkpoint")

    def test_orphan_receipt_episode_source_must_match(self):
        self.reject_receipt_source("episodes")

    def test_orphan_receipt_reference_source_must_match(self):
        self.reject_receipt_source("references")

    def test_receipt_source_bytes_must_match_even_with_correct_path_and_identity(self):
        self.reject_receipt_source("episodes", "bytes")

    def test_receipt_source_identity_must_match_even_with_correct_path_and_bytes(self):
        self.reject_receipt_source("episodes", "identity")

    def test_success_path_refuses_empty_receipt_sources_before_publication(self):
        executor, ids = self.pair()
        tool = executor._tool
        def empty_sources(which, args, *more):
            result = tool(which, args, *more)
            if which == "learn" and args[0] == "update":
                out = ex.Path(args[args.index("--out") + 1])
                self.tamper(out / "receipt.json", lambda value: dict(value, sources={}))
            return result
        executor._tool = empty_sources
        with self.assertRaises(ex.ExecutorError):
            executor.update_batch(ids)
        self.assertFalse(any(e["kind"] == "episodes_consumed" for e in executor.events()))

    def test_ordinary_success_is_already_settled(self):
        executor, ids = self.pair()
        executor.update_batch(ids)
        before = self.counts()
        self.assertEqual(executor.reconcile_update(ids)["status"], "applied")
        self.assertEqual(self.counts(), before)


if __name__ == "__main__":
    import unittest
    unittest.main()
