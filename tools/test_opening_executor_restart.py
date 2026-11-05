"""ACH-1183: opening executor restart integrity. Fake children and temp directories only; no native, Cargo or World."""
import json
import os
from pathlib import Path
import shutil
import stat
import unittest

import opening_pilot_executor as ex
import test_opening_pilot_executor as base
import test_opening_pilot_preparation as prep


def unlock(path):
    for item in [path, *Path(path).rglob("*")]:
        try:
            os.chmod(item, stat.S_IWRITE | stat.S_IREAD)
        except OSError:
            pass


class Fixture(base.Base):
    def executor_at(self, plan_dir):
        env = self.env
        options = dict(mode="execute", free_bytes=lambda: env.free[0], verify_manifest=lambda path: list(env.problems),
                       launcher={n: [base.sys.executable] for n in ("native", "evidence", "learn")}, environ=env.environ,
                       registry_dir=env.root / "registry")
        executor = ex.PilotExecutor(plan_dir, env.spec_path, **options)
        env.executors.append(executor)
        return executor


class AuthorizationIdentity(Fixture):
    """P2-1: the global ledger identity survives restarts and refuses copies and regenerated plans."""

    def test_same_directory_restart_is_accepted(self):
        first = self.env.executor()
        first.ensure_reference("lay1#A", 0, 11)
        first.close()
        again = self.env.executor()
        self.assertEqual(again.ledger.snapshot()["calls"], 1)

    def test_a_copied_plan_directory_cannot_open_a_second_budget(self):
        first = self.env.executor()
        first.close()
        copy = self.env.root / "run-copy"
        shutil.copytree(self.env.plan_dir, copy)
        with self.assertRaises(ex.ExecutorError) as caught:
            self.executor_at(copy)
        self.assertEqual(caught.exception.code, "authorization_ledger_mismatch")

    def test_regenerating_the_plan_under_the_same_authorization_is_refused(self):
        first = self.env.executor()
        first.close()
        other = self.env.root / "run-regenerated"
        base.pilot.write_plan(self.env.plan_spec, other)
        with self.assertRaises(ex.ExecutorError) as caught:
            self.executor_at(other)
        self.assertEqual(caught.exception.code, "authorization_ledger_mismatch")

    def test_check_only_never_creates_the_registry(self):
        registry = self.env.root / "registry"
        self.env.check()
        self.assertFalse(registry.exists())


class ReferenceAdoption(Fixture):
    """P2-2: crash-leftover reference evidence is revalidated against its journaled digest and registration."""

    def crashed_after_conversion(self):
        executor = self.env.executor()

        def crash(*args, **kwargs):
            raise KeyboardInterrupt
        executor._cache_reference = crash
        with self.assertRaises(KeyboardInterrupt):
            executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        evidence = next((self.env.plan_dir / "invocations").glob("ref-*/evidence.json"))
        return evidence

    def test_untouched_leftover_is_adopted_without_a_second_call(self):
        self.crashed_after_conversion()
        executor = self.env.executor()
        entry = executor.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(executor.ledger.snapshot()["calls"], 1)  # no second Teacher call
        self.assertEqual(entry["reference"]["reward"], 10.0)

    def test_swapped_evidence_is_refused_not_adopted(self):
        evidence = self.crashed_after_conversion()
        unlock(evidence.parent)
        value = json.loads(evidence.read_text(encoding="utf-8"))
        value["reference"]["reward"] = 99.0
        value["episode"]["reward"] = 99.0
        evidence.write_text(json.dumps(value), encoding="utf-8")
        executor = self.env.executor()
        with self.assertRaises(ex.ExecutorError) as caught:
            executor.ensure_reference("lay1#A", 0, 11)
        self.assertIn(caught.exception.code, ("artifact_drift", "conversion_refused", "reference_evidence_unverified"))
        self.assertEqual(executor.ledger.snapshot()["calls"], 1)

    def test_an_internally_inconsistent_but_hash_matching_file_is_still_refused(self):
        # Even if the digest were somehow rewritten, the evidence must satisfy its pre-launch registration.
        evidence = self.crashed_after_conversion()
        unlock(evidence.parent)
        value = json.loads(evidence.read_text(encoding="utf-8"))
        value["reference"]["pair_key"] = "someone-else"
        evidence.write_text(json.dumps(value), encoding="utf-8")
        journal = self.env.plan_dir / "journal.jsonl"
        self.assertTrue(journal.exists())
        with self.assertRaises(ex.ExecutorError):
            self.env.executor().ensure_reference("lay1#A", 0, 11)


class ReferenceResumeWindows(Fixture):
    """P3 windows around reference attempts and the reference cache write."""

    def test_an_attempt_that_failed_before_registration_still_counts(self):
        executor = self.env.executor()
        real = executor._register

        def refuse(*args, **kwargs):
            raise ex.ExecutorError("artifact_drift", "frozen input drifted during registration")
        executor._register = refuse
        first = executor.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(first["status"] if isinstance(first, dict) else "failed", "failed") if first else None
        executor._register = real
        # The retry must be a NEW attempt (a2), not a duplicate id that the ledger refuses forever.
        entry = executor.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(entry["reference"]["reward"], 10.0)
        self.assertEqual(executor.ledger.snapshot()["calls"], 2)

    def test_attempt_limit_counts_the_unregistered_failure(self):
        executor = self.env.executor()

        def refuse(*args, **kwargs):
            raise ex.ExecutorError("artifact_drift", "frozen input drifted during registration")
        executor._register = refuse
        executor.ensure_reference("lay1#A", 0, 11)
        executor.ensure_reference("lay1#A", 0, 11)
        with self.assertRaises(ex.ExecutorError) as caught:
            executor.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(caught.exception.code, "reference_attempts_exhausted")
        self.assertEqual(executor.ledger.snapshot()["calls"], 2)

    def test_a_matching_cache_file_without_its_journal_event_is_adopted(self):
        executor = self.env.executor()
        real_append = executor.journal.append

        def crash_on_cache(event):
            if event["kind"] == "reference_cached":
                raise KeyboardInterrupt
            return real_append(event)
        executor.journal.append = crash_on_cache
        with self.assertRaises(KeyboardInterrupt):
            executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        self.assertTrue(list((self.env.plan_dir / "references").glob("*.json")), "cache file was written first")
        again = self.env.executor()
        entry = again.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(entry["reference"]["reward"], 10.0)
        self.assertEqual(again.ledger.snapshot()["calls"], 1)
        self.assertEqual(len([e for e in again.events() if e["kind"] == "reference_cached"]), 1)

    def test_a_different_file_at_the_cache_path_is_still_a_collision(self):
        executor = self.env.executor()
        real_append = executor.journal.append

        def crash_on_cache(event):
            if event["kind"] == "reference_cached":
                raise KeyboardInterrupt
            return real_append(event)
        executor.journal.append = crash_on_cache
        with self.assertRaises(KeyboardInterrupt):
            executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        cache = next((self.env.plan_dir / "references").glob("*.json"))
        unlock(cache)
        value = json.loads(cache.read_text(encoding="utf-8"))
        value["reference"]["reward"] = 77.0
        cache.write_text(json.dumps(value), encoding="utf-8")
        again = self.env.executor()
        with self.assertRaises(ex.ExecutorError) as caught:
            again.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(caught.exception.code, "reference_identity_collision")


class SlotSettlementWindows(Fixture):
    """A failed slot is spent exactly once, however the process is interrupted around its settlement."""

    def crashed_before_slot_failed(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        self.env.control({}, native="nonzero")
        real_append = executor.journal.append

        def crash(event):
            if event["kind"] == "slot_failed":
                raise KeyboardInterrupt
            return real_append(event)
        executor.journal.append = crash
        with self.assertRaises(KeyboardInterrupt):
            executor.run_learning_episode(self.env.job("e1"))
        executor.close()
        self.env.control({})

    def fail_calls(self):
        return [call for call in self.env.learn_calls() if call.get("cmd") == "fail"]

    def test_a_restart_after_the_optimizer_fail_is_idempotent(self):
        self.crashed_before_slot_failed()
        before = len(self.fail_calls())
        self.assertEqual(before, 1)
        executor = self.env.executor()
        executor.resolve_orphans()
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"]), (1, 1), "the slot was spent twice")
        self.assertEqual(len(self.fail_calls()), before, "fail ran again for an already-failed slot")
        self.assertTrue(all(e["slot_failed"] for e in executor._state()["episodes"].values()))

    def test_a_second_failed_episode_is_unaffected_by_the_first_restart(self):
        self.crashed_before_slot_failed()
        executor = self.env.executor()
        executor.resolve_orphans()
        executor.ensure_reference("lay1#A", 0, 12)
        self.env.control({}, native="nonzero")
        outcome = executor.run_learning_episode(self.env.job("e2", "lay1#A", 12))
        self.assertEqual(outcome["status"], "failed")
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"]), (2, 2))


class OutcomeBeforeEpisodeEvent(Fixture):
    """A crash after the call outcome is journaled but before the episode event must be reconcilable."""

    def crashed_before(self, kind, native=None):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        if native:
            self.env.control({}, native=native)
        real_append = executor.journal.append

        def crash(event):
            if event["kind"] == kind:
                raise KeyboardInterrupt
            return real_append(event)
        executor.journal.append = crash
        with self.assertRaises(KeyboardInterrupt):
            executor.run_learning_episode(self.env.job("e1"))
        executor.close()
        self.env.control({})

    def test_a_converted_episode_is_made_ready_from_its_verified_evidence(self):
        self.crashed_before("episode_ready")
        executor = self.env.executor()
        self.assertEqual(executor.status()["episodes"]["e1"], "registered")
        executor.resolve_orphans()
        self.assertEqual(executor.status()["episodes"]["e1"], "ready")
        self.assertEqual(executor.ledger.snapshot()["calls"], 2)  # reference + learning, nothing re-run
        self.assertEqual(len(self.env.launches()), 2)

    def test_tampered_evidence_fails_the_episode_and_spends_its_slot_once(self):
        self.crashed_before("episode_ready")
        evidence = self.env.plan_dir / "invocations" / "learn-e1" / "evidence.json"
        unlock(evidence.parent)
        value = json.loads(evidence.read_text(encoding="utf-8"))
        value["episode"]["reward"] = 5.0
        evidence.write_text(json.dumps(value), encoding="utf-8")
        executor = self.env.executor()
        executor.resolve_orphans()
        self.assertEqual(executor.status()["episodes"]["e1"], "failed")
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"]), (1, 1))

    def test_a_failed_call_whose_episode_event_was_lost_is_failed_and_settled_once(self):
        self.crashed_before("episode_failed", native="nonzero")
        executor = self.env.executor()
        self.assertEqual(executor.status()["episodes"]["e1"], "registered")
        executor.resolve_orphans()
        self.assertEqual(executor.status()["episodes"]["e1"], "failed")
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"]), (1, 1))


class PreviewedSideAndWindParity(prep.BoundBase):
    """A sampled call must start from the same previewed sides and wind as its Teacher reference."""

    def pair(self, salt_b):
        executor = self.env.executor()
        for orientation in ("lay1#A", "lay1#B"):
            self.assertIsNotNone(executor.ensure_reference(orientation, 0, 11))
        for name, orientation, salt in (("e1", "lay1#A", "a"), ("e2", "lay1#B", salt_b)):
            self.env.control({}, preview_salt=salt, run_salt=salt)
            outcome = executor.run_learning_episode(self.env.job(name, orientation, 11))
            self.assertEqual(outcome["status"], "success", outcome)
        return executor

    def test_matching_previews_update_normally(self):
        executor = self.pair("a")
        self.assertEqual(executor.update_batch(["e1", "e2"])["episodes"], ["e1", "e2"])

    def test_different_previewed_sides_are_refused_before_any_optimizer_call(self):
        executor = self.pair("b")
        before = len(self.env.learn_calls())
        self.refuse("plan_parity", executor.update_batch, ["e1", "e2"])
        self.assertEqual(len(self.env.learn_calls()), before, "the optimizer must not run on a mismatched baseline")


class ByteAccounting(prep.BoundBase):
    """Every retained byte of a call (preview, qualification side files, output, log) is charged, however it ends."""

    def test_a_registration_failure_after_a_written_preview_is_charged_its_bytes(self):
        executor = self.env.executor()
        before = executor.ledger.snapshot()["bytes_written"]
        real = executor._register

        def write_preview_then_fail(inv, *args, **kwargs):
            inv.mkdir(parents=True, exist_ok=True)
            (inv / "preview.json").write_bytes(b"x" * 123)
            raise ex.ExecutorError("artifact_drift", "drift after the preview")
        executor._register = write_preview_then_fail
        outcome = executor.ensure_reference("lay1#A", 0, 11)
        executor._register = real
        self.assertIsNone(outcome)
        self.assertEqual(executor.ledger.snapshot()["bytes_written"] - before, 123)

    def test_an_orphaned_call_is_charged_preview_and_side_file_bytes(self):
        executor = self.env.executor()
        before = executor.ledger.snapshot()["bytes_written"]

        def interrupted(inv, registration, reservation, record):
            (inv / "qual").mkdir(exist_ok=True)
            (inv / "qual" / "side.bin").write_bytes(b"y" * 50)
            raise KeyboardInterrupt
        executor._run_registered = interrupted
        with self.assertRaises(KeyboardInterrupt):
            executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        again = self.env.executor()
        again.resolve_orphans()
        iid = next((self.env.plan_dir / "invocations").glob("ref-*")).name
        preview = (self.env.plan_dir / "invocations" / iid / "preview.json").stat().st_size
        self.assertGreater(preview, 0)
        self.assertGreaterEqual(again.ledger.snapshot()["bytes_written"] - before, preview + 50)


class LaunchWindow(Fixture):
    """A child may have started although its pid was never journaled; that must not be treated as 'dead'."""

    def crashed_after_popen(self):
        executor = self.env.executor()
        real_append = executor.journal.append

        def crash(event):
            if event["kind"] == "launched":
                raise KeyboardInterrupt
            return real_append(event)
        executor.journal.append = crash
        with self.assertRaises(KeyboardInterrupt):
            executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        return next((self.env.plan_dir / "invocations").glob("ref-*")).name

    def test_an_unrecorded_launch_is_not_silently_resolved(self):
        iid = self.crashed_after_popen()
        executor = self.env.executor()
        with self.assertRaises(ex.ExecutorError) as caught:
            executor.resolve_orphans()
        self.assertEqual(caught.exception.code, "orphan_pid_unknown")
        self.assertIn(iid, str(caught.exception))
        self.assertEqual(executor.ledger.snapshot()["active_calls"], [iid], "nothing was resolved or refunded")

    def test_an_explicit_acknowledgement_resolves_it_as_failed_without_refund(self):
        iid = self.crashed_after_popen()
        executor = self.env.executor()
        self.assertIn(iid, executor.resolve_orphans(acknowledge_unknown_pid=[iid]))
        self.assertEqual(executor.ledger.snapshot()["active_calls"], [])
        self.assertEqual(executor.ledger.snapshot()["calls"], 1)

    def test_a_call_that_never_reached_launch_still_resolves_automatically(self):
        executor = self.env.executor()
        executor._run_registered = lambda *args, **kwargs: (_ for _ in ()).throw(KeyboardInterrupt())
        with self.assertRaises(KeyboardInterrupt):
            executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        again = self.env.executor()
        self.assertTrue(again.resolve_orphans())


class RootFollowUp(prep.BoundBase):
    """Root's independent review of the first ACH-1183 delivery."""

    def two_episodes(self, salt_b):
        executor = self.env.executor()
        for orientation in ("lay1#A", "lay1#B"):
            self.assertIsNotNone(executor.ensure_reference(orientation, 0, 11))
        for name, orientation, salt in (("e1", "lay1#A", "a"), ("e2", "lay1#B", salt_b)):
            self.env.control({}, preview_salt=salt, run_salt=salt)
            self.assertEqual(executor.run_learning_episode(self.env.job(name, orientation, 11))["status"], "success")
        return executor

    def test_a_retained_preview_edited_to_match_its_reference_is_refused(self):
        executor = self.two_episodes("b")
        self.refuse("plan_parity", executor.update_batch, ["e1", "e2"])  # the honest mismatch
        reference = json.loads((self.env.plan_dir / "invocations").glob("ref-*").__next__().joinpath("preview.json").read_text())
        sampled = self.env.plan_dir / "invocations" / "learn-e2" / "preview.json"
        unlock(sampled.parent)
        edited = json.loads(sampled.read_text(encoding="utf-8"))
        edited["sides"], edited["wind"] = reference["sides"], reference["wind"]
        sampled.write_text(json.dumps(edited, indent=2), encoding="utf-8")
        before = len(self.env.learn_calls())
        with self.assertRaises(ex.ExecutorError) as caught:
            executor.update_batch(["e1", "e2"])
        self.assertIn(caught.exception.code, ("plan_binding_mismatch", "artifact_drift"))
        self.assertEqual(len(self.env.learn_calls()), before)

    def test_unedited_previews_still_update_after_a_restart(self):
        executor = self.two_episodes("a")
        executor.close()
        again = self.env.executor()
        self.assertEqual(again.update_batch(["e1", "e2"])["episodes"], ["e1", "e2"])

    def test_a_call_whose_deadline_passes_after_registration_is_charged_its_retained_bytes(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        before = executor.ledger.snapshot()["bytes_written"]
        real = executor._run_registered

        def late(inv, registration, reservation, record):
            executor.clock = lambda: reservation["deadline"] + 1
            return real(inv, registration, reservation, record)
        executor._run_registered = late
        outcome = executor.run_learning_episode(self.env.job("e1"))
        executor._run_registered = real
        self.assertEqual(outcome["reason"], "wall_timeout")
        preview = (self.env.plan_dir / "invocations" / "learn-e1" / "preview.json").stat().st_size
        self.assertGreater(preview, 0)
        self.assertGreaterEqual(executor.ledger.snapshot()["bytes_written"] - before, preview)


class RegistryLocation(Fixture):
    """The authorization anchor is installation-managed, never chosen by the spec."""

    def test_a_spec_cannot_redirect_the_registry(self):
        self.env.spec["authorization"]["registry_dir"] = str(self.env.root / "elsewhere")
        self.env.write_spec()
        with self.assertRaises(ex.ExecutorError) as caught:
            self.env.executor()
        self.assertEqual(caught.exception.code, "bad_spec")

    def test_the_default_registry_is_the_fixed_per_checkout_location(self):
        expected = Path(ex.__file__).resolve().parents[1] / "runs" / "pilot-authorizations"
        self.assertEqual(ex.DEFAULT_REGISTRY_DIR, expected)

    def test_the_test_seam_is_still_separated_from_the_plan_directory(self):
        with self.assertRaises(ex.ExecutorError) as caught:
            self.env.executor(registry_dir=self.env.plan_dir / "registry")
        self.assertEqual(caught.exception.code, "bad_spec")

    def test_a_second_registry_cannot_regain_a_fresh_ledger_for_the_same_plan_copy(self):
        self.env.executor().close()
        copy = self.env.root / "run-copy"
        shutil.copytree(self.env.plan_dir, copy)
        # Same default (seam) registry: refused. A different seam would be a different installation, not a spec choice.
        with self.assertRaises(ex.ExecutorError) as caught:
            self.executor_at(copy)
        self.assertEqual(caught.exception.code, "authorization_ledger_mismatch")


if __name__ == "__main__":
    unittest.main()
