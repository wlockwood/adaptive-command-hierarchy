"""Fake-child tests: no executable or native episode is launched."""
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("campaign", Path(__file__).with_name("run-safe-campaign.py"))
campaign = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(campaign)


class Clock:
    def __init__(self): self.value = 1000.0
    def __call__(self): return self.value
    def sleep(self, seconds): self.value += seconds


class FakeChild:
    def __init__(self, clock, exit_code=0, delay=1, improve=False, reference_guarded=None, keys=None):
        self.clock, self.exit_code, self.delay, self.improve = clock, exit_code, delay, improve
        self.reference_guarded = reference_guarded
        self.keys = keys
        self.calls = []

    def __call__(self, job, folder):
        folder.mkdir(parents=True)
        campaign.atomic_json(folder / "job.json", job)
        campaign.atomic_json(folder / "prelaunch.json", {"command": job["command"], "expected_image": job["expected_image"], "executable_sha256": job["expected_image_sha256"]})
        args = job["command"]
        count = int(args[-1])
        first = "--safe-tempo-config" in args
        run = Path(args[args.index("--out") + 1]) if first else Path(args[2])
        old = campaign.read_json(run / campaign.CHECKPOINT) if run.exists() else None
        before = old["search_state"]["generation"] if old else 0
        run.mkdir(parents=True, exist_ok=True)
        generation = before + count
        key = {"case_violations": 1, "excess_loss_units": 0, "casualty_violating_cases": 0, "timing_ticks": 2**64-1}
        if self.keys is not None:
            key = dict(zip(campaign.KEY_FIELDS, self.keys[generation]))
        row = {"mode": "safe_tempo_v1", "search_state": {"generation": generation}, "config": {"population": 2, "safe_search": {"bootstrap_reward_tiebreak": True}}, "safe_key": key, "safe_generation": generation if self.improve else 0, "completed_episodes": generation * 8 + 4, "candidate_evaluations": generation * 2, "native_ticks": generation * 80, "safe_rows": [{"raw_score": generation if self.improve else 0}]}
        if self.keys is not None:
            row["safe_generation"] = generation if old is None or old["safe_key"] != key else old["safe_generation"]
        if self.reference_guarded is not None:
            row["last_reference_guarded_proposals"] = self.reference_guarded
        campaign.atomic_json(run / campaign.CHECKPOINT, row)
        campaign.atomic_json(run / campaign.PROGRESS, {**row, "generation": generation, "has_feasible_incumbent": False, "search_progress_generation": row["safe_generation"], "bootstrap_reward_sum": row["safe_rows"][0]["raw_score"]})
        self.calls.append((job, folder))
        self.clock.value += self.delay
        campaign.atomic_json(folder / "final-process.json", {"actual_exit_code": self.exit_code, "status": "exited", "exit_observation": "owned Popen.wait() return value"})


class CampaignTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        trainer = self.root / "trainer.exe"
        trainer.write_bytes(b"not executable")
        model = self.root / "model.json"
        model.write_text("{}", encoding="utf-8")
        scenario = self.root / "scenario.json"
        scenario.write_text("{}", encoding="utf-8")
        development = self.root / "development.json"
        development.write_text("{}", encoding="utf-8")
        configs = []
        for seed in [83, 89]:
            path = self.root / f"config{seed}.json"
            campaign.atomic_json(path, {"schema_version": 1, "train": [str(scenario)], "development": [str(development)], "seeds": [7], "development_seeds": [19], "initial_policy": str(model), "seed": seed, "safe_search": {"mode": "adaptive", "bootstrap_reward_tiebreak": True}})
            configs.append({"id": f"seed{seed}", "config": str(path)})
        self.plan = self.root / "plan.json"
        campaign.atomic_json(self.plan, {"schema_version": 1, "trainer": str(trainer), "trainer_sha256": campaign.sha_file(trainer), "configs": configs, "chunk_generations": 2, "max_generations": 5, "max_hours": 1, "patience_generations": 99, "minimum_free_bytes": 100})
        self.clock = Clock()

    def controller(self, fake=None, resume=False, disk=lambda _: 10000):
        fake = fake or FakeChild(self.clock)
        value = campaign.Campaign(self.root / "out", plan_path=None if resume else self.plan, research_only=not resume, clock=self.clock, sleep=self.clock.sleep, disk_free=disk, launch=fake, poll_seconds=0.1, console=lambda _: None)
        return value, fake

    def test_new_campaign_requires_research_opt_in_before_creating_output(self):
        output = self.root / "refused"
        with self.assertRaisesRegex(ValueError, "research-only"):
            campaign.Campaign(output, plan_path=self.plan)
        self.assertFalse(output.exists())

    def test_round_robin_exact_resume_and_counts(self):
        controller, fake = self.controller()
        self.assertEqual(controller.run(), 0)
        ids = [job["command"][job["command"].index("--out") + 1] if "--out" in job["command"] else job["command"][2] for job, _ in fake.calls]
        self.assertEqual([Path(p).name for p in ids], ["seed83", "seed89"] * 3)
        self.assertEqual([int(job["command"][-1]) for job, _ in fake.calls], [2, 2, 2, 2, 1, 1])
        self.assertEqual(sum("--safe-tempo-config" in j["command"] for j, _ in fake.calls), 2)
        self.assertTrue(all("--research-only" in j["command"] for j, _ in fake.calls if "--safe-tempo-config" in j["command"]))
        state = campaign.read_json(self.root / "out/state.json")
        self.assertTrue(state["research_only"])
        status = campaign.read_json(self.root / "out/status.json")
        self.assertEqual(status["promotion_status"], "research_only_unqualified")
        self.assertEqual([s["generation"] for s in state["seeds"]], [5, 5])
        self.assertTrue(all("last_reference_guarded_proposals" not in s for s in state["seeds"]))
        self.assertNotIn("reference_guard_semantics", campaign.read_json(self.root / "out/status.json"))
        self.assertEqual(sum(s["completed_episodes"] for s in state["seeds"]), 88)
        self.assertEqual(state["stop_reason"], "generation_limit")
        resumed, fake2 = self.controller(resume=True)
        self.assertEqual(resumed.run(), 0)
        self.assertFalse(fake2.calls)

    def test_reference_guard_count_reaches_campaign_status_and_console_cautiously(self):
        lines = []
        fake = FakeChild(self.clock, reference_guarded=1)
        controller = campaign.Campaign(self.root / "guarded-out", plan_path=self.plan, research_only=True, clock=self.clock,
                                       sleep=self.clock.sleep, disk_free=lambda _: 10000, launch=fake,
                                       poll_seconds=0.1, console=lines.append)
        self.assertEqual(controller.run(), 0)
        status = campaign.read_json(self.root / "guarded-out/status.json")
        self.assertTrue(all(seed["last_reference_guarded_proposals"] == 1 for seed in status["seeds"]))
        self.assertTrue(all(seed["reference_guard_population"] == 2 for seed in status["seeds"]))
        self.assertIn("Counts reference-preserving proposals: existing per-case casualty caps and already-qualified reference cases are retained; unresolved goals may remain",
                      status["reference_guard_semantics"])
        self.assertTrue(any("reference-preserving proposals 1/2" in line for line in lines))

    def test_wall_disk_and_patience_stops(self):
        original = campaign.read_json(self.plan)
        for name, update, delay, disk, expected in [
            ("wall", {"max_hours": 0.001}, 5, lambda _: 10000, "wall_time_limit"),
            ("disk", {}, 1, lambda _: 1, "low_disk"),
            ("patience", {"patience_generations": 2}, 1, lambda _: 10000, "patience"),
        ]:
            with self.subTest(name=name):
                plan = dict(original); plan.update(update); campaign.atomic_json(self.plan, plan)
                fake = FakeChild(self.clock, delay=delay)
                controller = campaign.Campaign(self.root / name, plan_path=self.plan, research_only=True, clock=self.clock, sleep=self.clock.sleep, disk_free=disk, launch=fake, console=lambda _: None)
                self.assertEqual(controller.run(), 0)
                self.assertEqual(controller.state["stop_reason"], expected)

    def test_dense_equal_key_adoptions_do_not_extend_key_patience(self):
        plan = campaign.read_json(self.plan); plan["patience_generations"] = 2; campaign.atomic_json(self.plan, plan)
        lines = []
        controller, fake = self.controller(FakeChild(self.clock, improve=True))
        controller.console = lines.append
        self.assertEqual(controller.run(), 0)
        self.assertEqual(controller.state["stop_reason"], "patience")
        self.assertEqual(len(fake.calls), 4)
        for seed in controller.state["seeds"]:
            self.assertEqual(seed["generation"], 4)
            self.assertEqual(seed["last_progress_generation"], 4)
            self.assertEqual(seed["last_key_progress_generation"], 2)
        self.assertTrue(any("adopt+g4 key+g2" in line for line in lines))
        status = campaign.read_json(self.root / "out/status.json")
        self.assertIn("completed chunk boundaries", status["patience_semantics"])
        resumed, second = self.controller(resume=True)
        self.assertEqual(resumed.run(), 0)
        self.assertFalse(second.calls)
        self.assertEqual(resumed.state["seeds"][0]["last_key_progress_generation"], 2)

    def test_strict_key_improvements_and_faster_feasible_clocks_reset_patience(self):
        plan = campaign.read_json(self.plan)
        plan.update(patience_generations=2, max_generations=10)
        campaign.atomic_json(self.plan, plan)
        keys = {2: (1, 0, 0, 2**64-1), 4: (0, 0, 0, 100),
                6: (0, 0, 0, 90), 8: (0, 0, 0, 90)}
        controller, _ = self.controller(FakeChild(self.clock, keys=keys))
        self.assertEqual(controller.run(), 0)
        self.assertEqual(controller.state["stop_reason"], "patience")
        for seed in controller.state["seeds"]:
            self.assertEqual(seed["generation"], 8)
            self.assertEqual(seed["last_key_progress_generation"], 6)
            self.assertEqual(seed["last_progress_generation"], 6)

    def test_legacy_resume_grants_one_bounded_key_patience_window(self):
        plan = campaign.read_json(self.plan)
        plan.update(patience_generations=2, max_generations=9)
        campaign.atomic_json(self.plan, plan)
        controller, _ = self.controller(FakeChild(self.clock, improve=True))
        self.assertEqual(controller.run(), 0)
        state_path = self.root / "out/state.json"
        state = campaign.read_json(state_path)
        for seed in state["seeds"]:
            self.assertEqual(seed["generation"], 4)
            del seed["last_key_progress_generation"]
        campaign.atomic_json(state_path, state)
        checkpoints = {seed["id"]: (self.root / "out/runs" / seed["id"] / campaign.CHECKPOINT).read_bytes()
                       for seed in state["seeds"]}
        resumed, fake = self.controller(FakeChild(self.clock, improve=True), resume=True)
        for seed in resumed.state["seeds"]:
            self.assertEqual(seed["last_key_progress_generation"], 4)
            self.assertEqual((self.root / "out/runs" / seed["id"] / campaign.CHECKPOINT).read_bytes(),
                             checkpoints[seed["id"]])
        self.assertEqual(resumed.run(), 0)
        self.assertEqual(len(fake.calls), 2)
        self.assertEqual(resumed.state["stop_reason"], "patience")
        self.assertTrue(all(s["generation"] == 6 and s["last_key_progress_generation"] == 4
                            for s in resumed.state["seeds"]))
        again, second = self.controller(resume=True)
        self.assertEqual(again.run(), 0)
        self.assertFalse(second.calls)

    def test_pending_strict_key_improvement_is_reconciled_once_on_resume(self):
        plan = campaign.read_json(self.plan)
        plan.update(patience_generations=2, max_generations=10)
        campaign.atomic_json(self.plan, plan)
        keys = {2: (1, 0, 0, 2**64-1), 4: (0, 0, 0, 100),
                6: (0, 0, 0, 90), 8: (0, 0, 0, 90)}
        first = FakeChild(self.clock, keys=keys)
        def interrupted(job, folder):
            first(job, folder)
            if len(first.calls) == 3:
                raise KeyboardInterrupt
        controller, _ = self.controller(interrupted)
        self.assertEqual(controller.run(), 130)
        self.assertEqual(controller.state["seeds"][0]["last_key_progress_generation"], 2)
        resumed, second = self.controller(FakeChild(self.clock, keys=keys), resume=True)
        receipt = resumed.receipt(resumed.state["pending"])
        self.assertIsNone(resumed.finish_pending(receipt))
        self.assertEqual(resumed.state["seeds"][0]["last_key_progress_generation"], 4)
        self.assertEqual(resumed.run(), 0)
        self.assertEqual(resumed.state["stop_reason"], "patience")
        self.assertEqual(len(first.calls) + len(second.calls), 8)
        self.assertTrue(all(s["last_key_progress_generation"] == 6 for s in resumed.state["seeds"]))

    def test_nonzero_actual_exit_is_durable_and_stops(self):
        controller, fake = self.controller(FakeChild(self.clock, exit_code=7))
        self.assertEqual(controller.run(), 7)
        self.assertEqual(len(fake.calls), 1)
        self.assertEqual(controller.state["last_child_exit"]["actual_exit_code"], 7)
        self.assertEqual(controller.state["seeds"][0]["generation"], 2)
        resumed, second = self.controller(resume=True)
        self.assertEqual(resumed.run(), 7)
        self.assertFalse(second.calls)

    def test_input_mutation_stops_before_next_launch(self):
        fake = FakeChild(self.clock)
        def mutate(job, folder):
            fake(job, folder)
            (self.root / "model.json").write_text('{"changed":true}', encoding="utf-8")
        controller, _ = self.controller(mutate)
        self.assertEqual(controller.run(), 1)
        self.assertEqual(len(fake.calls), 1)
        self.assertIn("input", controller.state["stop_reason"])

    def test_relative_scenario_resources_are_bound_without_rewriting_source(self):
        resource = self.root / "map.bin"
        resource.write_bytes(b"frozen map")
        scenario = self.root / "scenario.json"
        campaign.atomic_json(scenario, {"map_path": "map.bin", "catalog_path": "map.bin"})
        original = scenario.read_bytes()
        fake = FakeChild(self.clock)
        def mutate(job, folder):
            fake(job, folder)
            resource.write_bytes(b"changed map")
        controller, _ = self.controller(mutate)
        self.assertEqual(controller.run(), 1)
        self.assertEqual(len(fake.calls), 1)
        self.assertEqual(scenario.read_bytes(), original)
        self.assertIn("input", controller.state["stop_reason"])

    def test_interrupt_pending_reconciles_receipt_without_duplicate_launch(self):
        fake = FakeChild(self.clock)
        def interrupted(job, folder):
            fake(job, folder)
            raise KeyboardInterrupt
        controller, _ = self.controller(interrupted)
        self.assertEqual(controller.run(), 130)
        self.assertIsNotNone(controller.state["pending"])
        resumed, second = self.controller(resume=True)
        self.assertEqual(resumed.run(), 0)
        self.assertEqual(len(fake.calls) + len(second.calls), 6)

    def test_legacy_pending_resume_preserves_original_command_identity(self):
        fake = FakeChild(self.clock)
        def interrupted(job, folder):
            fake(job, folder)
            raise KeyboardInterrupt
        controller, _ = self.controller(interrupted)
        # Model a pre-change state before the first persisted job was launched.
        controller.state.pop("research_only")
        controller.save()
        self.assertEqual(controller.run(), 130)
        pending = controller.state["pending"]
        original_job = pending["job"].copy()
        self.assertNotIn("--research-only", original_job["command"])
        state_path = self.root / "out/state.json"
        self.assertNotIn("research_only", campaign.read_json(state_path))
        resumed, second = self.controller(resume=True)
        self.assertEqual(resumed.state["pending"]["job"], original_job)
        self.assertNotIn("research_only", resumed.state)
        self.assertEqual(resumed.run(), 0)
        self.assertEqual(len(fake.calls) + len(second.calls), 6)
        self.assertTrue(all("--research-only" not in job["command"] for job, _ in second.calls))

    def test_ambiguous_pending_directory_is_never_relaunched(self):
        def ambiguous(job, folder):
            folder.mkdir(parents=True)
            raise KeyboardInterrupt
        controller, _ = self.controller(ambiguous)
        self.assertEqual(controller.run(), 130)
        def interrupt_sleep(_): raise KeyboardInterrupt
        resumed, fake = self.controller(resume=True)
        resumed.sleep = interrupt_sleep
        self.assertEqual(resumed.run(), 130)
        self.assertFalse(fake.calls)

    def orphaned_controller(self, supervisor_launch=True):
        def orphan(job, folder):
            folder.mkdir(parents=True)
            if supervisor_launch:
                campaign.atomic_json(folder / "supervisor-launch.json", {"pid": 4242, "status": "supervisor started"})
            raise KeyboardInterrupt
        controller, _ = self.controller(orphan)
        self.assertEqual(controller.run(), 130)
        return controller

    def test_orphaned_launch_fails_closed_past_deadline_without_relaunch(self):
        self.orphaned_controller()
        # Within the wall limit plus grace the controller keeps waiting (sleep raises to escape).
        def interrupt_sleep(_): raise KeyboardInterrupt
        early, fake = self.controller(resume=True)
        early.sleep = interrupt_sleep
        self.assertEqual(early.run(), 130)
        self.clock.value += 3600 + campaign.ORPHAN_GRACE_SECONDS
        resumed, fake = self.controller(resume=True)
        resumed.sleep = interrupt_sleep
        self.assertEqual(resumed.run(), 1)
        self.assertEqual(resumed.state["stage"], "failed")
        self.assertEqual(resumed.state["stop_reason"], "unreconciled_launch_past_deadline")
        self.assertFalse(fake.calls)
        self.assertIsNotNone(resumed.state["pending"])
        status = campaign.read_json(self.root / "out/status.json")
        evidence = status["unreconciled_launch"]
        self.assertEqual(evidence["supervisor_launch"]["pid"], 4242)
        self.assertTrue(evidence["files"]["supervisor-launch.json"])
        self.assertFalse(evidence["files"]["final-process.json"])
        self.assertIn("No process was killed or relaunched", evidence["action"])

    def test_unreconciled_launch_without_helper_evidence_still_fails_closed(self):
        self.orphaned_controller(supervisor_launch=False)
        self.clock.value += 3600 + campaign.ORPHAN_GRACE_SECONDS
        resumed, fake = self.controller(resume=True)
        self.assertEqual(resumed.run(), 1)
        self.assertEqual(resumed.state["stop_reason"], "unreconciled_launch_past_deadline")
        self.assertIsNone(campaign.read_json(self.root / "out/status.json")["unreconciled_launch"]["supervisor_launch"])
        self.assertFalse(fake.calls)

    def test_late_receipt_after_unreconciled_stop_is_still_reconciled(self):
        # Reuse the fake child to write a genuine, in-contract checkpoint and receipt.
        fake = FakeChild(self.clock)
        def late(job, folder):
            fake(job, folder)
            (folder / "final-process.json").rename(folder / "held-final-process.json")
            raise KeyboardInterrupt
        controller, _ = self.controller(late)
        self.assertEqual(controller.run(), 130)
        self.clock.value += 3600 + campaign.ORPHAN_GRACE_SECONDS
        stopped, relaunch = self.controller(resume=True)
        self.assertEqual(stopped.run(), 1)
        self.assertEqual(stopped.state["stop_reason"], "unreconciled_launch_past_deadline")
        folder = Path(stopped.state["pending"]["folder"])
        (folder / "held-final-process.json").rename(folder / "final-process.json")
        resumed, relaunch = self.controller(resume=True)
        resumed.run()
        self.assertIsNone(resumed.state["unreconciled_launch"])
        self.assertIsNone(resumed.state["pending"])
        self.assertNotEqual(resumed.state["stop_reason"], "unreconciled_launch_past_deadline")
        self.assertEqual(resumed.state["seeds"][0]["generation"], 2)

    # ---- ACH-1196: a launched chunk with no receipt must stop promptly on low disk, never wait for the deadline
    @staticmethod
    def forbidden_sleep(seconds):
        raise AssertionError(f"the controller kept waiting ({seconds}s) with the disk already below the floor")

    def test_unresolved_launch_on_low_disk_fails_immediately_before_the_deadline(self):
        self.orphaned_controller()
        before = self.clock.value
        resumed, fake = self.controller(resume=True, disk=lambda _: 1)  # below minimum_free_bytes (100)
        resumed.sleep = self.forbidden_sleep
        self.assertEqual(resumed.run(), 1)
        self.assertEqual(resumed.state["stage"], "failed")
        self.assertEqual(resumed.state["stop_reason"], "unreconciled_launch_low_disk")
        self.assertEqual(self.clock.value, before, "the controller slept while the disk was already below the floor")
        self.assertFalse(fake.calls, "a low-disk stop must never launch")
        self.assertIsNotNone(resumed.state["pending"], "the unresolved launch reservation must be preserved")
        evidence = campaign.read_json(self.root / "out/status.json")["unreconciled_launch"]
        self.assertEqual(evidence["supervisor_launch"]["pid"], 4242)
        self.assertEqual(evidence["reason"], "low_disk")
        self.assertEqual((evidence["available_bytes"], evidence["minimum_free_bytes"]), (1, 100))
        self.assertTrue(evidence["files"]["supervisor-launch.json"])
        self.assertIn("No process was killed or relaunched", evidence["action"])

    def test_low_disk_without_helper_evidence_still_fails_closed_and_keeps_the_pending_folder(self):
        self.orphaned_controller(supervisor_launch=False)
        resumed, fake = self.controller(resume=True, disk=lambda _: 1)
        resumed.sleep = self.forbidden_sleep
        self.assertEqual(resumed.run(), 1)
        self.assertEqual(resumed.state["stop_reason"], "unreconciled_launch_low_disk")
        self.assertIsNone(campaign.read_json(self.root / "out/status.json")["unreconciled_launch"]["supervisor_launch"])
        self.assertTrue(Path(resumed.state["pending"]["folder"]).exists(), "the launch folder was removed")
        self.assertFalse(fake.calls)

    def test_a_receipt_that_is_present_is_reconciled_before_the_disk_check(self):
        fake = FakeChild(self.clock)

        def launched(job, folder):
            fake(job, folder)  # a complete, in-contract child with its receipt
            raise KeyboardInterrupt
        controller, _ = self.controller(launched)
        self.assertEqual(controller.run(), 130)
        resumed, relaunch = self.controller(resume=True, disk=lambda _: 1)
        resumed.run()
        self.assertNotEqual(resumed.state["stop_reason"], "unreconciled_launch_low_disk")
        self.assertEqual(resumed.state["seeds"][0]["generation"], 2, "the valid receipt was not reconciled first")
        self.assertEqual(resumed.state["stop_reason"], "low_disk")  # then the ordinary low-disk stop applies

    def test_a_late_receipt_after_a_low_disk_stop_is_still_reconciled(self):
        fake = FakeChild(self.clock)

        def late(job, folder):
            fake(job, folder)
            (folder / "final-process.json").rename(folder / "held-final-process.json")
            raise KeyboardInterrupt
        controller, _ = self.controller(late)
        self.assertEqual(controller.run(), 130)
        stopped, _ = self.controller(resume=True, disk=lambda _: 1)
        self.assertEqual(stopped.run(), 1)
        self.assertEqual(stopped.state["stop_reason"], "unreconciled_launch_low_disk")
        folder = Path(stopped.state["pending"]["folder"])
        (folder / "held-final-process.json").rename(folder / "final-process.json")
        resumed, relaunch = self.controller(resume=True, disk=lambda _: 10000)
        resumed.run()
        self.assertIsNone(resumed.state["unreconciled_launch"])
        self.assertIsNone(resumed.state["pending"])
        # The held chunk was reconciled from its receipt and its folder was never launched a second time.
        self.assertGreaterEqual(resumed.state["seeds"][0]["generation"], 2)
        self.assertNotIn(folder, [launched_folder for _, launched_folder in relaunch.calls])

    def test_normal_disk_before_the_deadline_still_waits_without_failing(self):
        self.orphaned_controller()
        waits = []

        def interrupt_sleep(seconds):
            waits.append(seconds)
            raise KeyboardInterrupt
        resumed, fake = self.controller(resume=True, disk=lambda _: 10000)
        resumed.sleep = interrupt_sleep
        self.assertEqual(resumed.run(), 130)
        self.assertEqual(len(waits), 1)
        self.assertNotIn(resumed.state["stop_reason"], ("unreconciled_launch_low_disk", "unreconciled_launch_past_deadline"))
        self.assertFalse(fake.calls)

    def test_the_wall_plus_grace_deadline_keeps_its_own_reason_on_a_healthy_disk(self):
        self.orphaned_controller()
        self.clock.value += 3600 + campaign.ORPHAN_GRACE_SECONDS
        resumed, fake = self.controller(resume=True, disk=lambda _: 10000)
        self.assertEqual(resumed.run(), 1)
        self.assertEqual(resumed.state["stop_reason"], "unreconciled_launch_past_deadline")

    def test_unlaunched_pending_checks_deadline_and_job_identity(self):
        def interrupted(job, folder): raise KeyboardInterrupt
        controller, _ = self.controller(interrupted)
        self.assertEqual(controller.run(), 130)
        self.clock.value += 3601
        resumed, fake = self.controller(resume=True)
        self.assertEqual(resumed.run(), 0)
        self.assertEqual(resumed.state["stop_reason"], "wall_time_limit")
        self.assertFalse(fake.calls)
        self.assertIsNone(resumed.state["pending"])

    def test_pending_command_cannot_escape_frozen_job(self):
        def interrupted(job, folder): raise KeyboardInterrupt
        controller, _ = self.controller(interrupted)
        self.assertEqual(controller.run(), 130)
        state_path = self.root / "out/state.json"
        state = campaign.read_json(state_path)
        state["pending"]["job"]["command"][0] = str(self.root / "model.json")
        campaign.atomic_json(state_path, state)
        resumed, fake = self.controller(resume=True)
        self.assertEqual(resumed.run(), 1)
        self.assertFalse(fake.calls)

    def test_invalid_ids_paths_duplicate_and_incompatible_configs(self):
        original = campaign.read_json(self.plan)
        for ident in ["../escape", "a/b", "CON", "a.b"]:
            value = json.loads(json.dumps(original)); value["configs"][0]["id"] = ident
            campaign.atomic_json(self.plan, value)
            with self.assertRaises(ValueError): self.controller()
        value = json.loads(json.dumps(original)); value["configs"][1]["id"] = value["configs"][0]["id"].upper()
        campaign.atomic_json(self.plan, value)
        with self.assertRaises(ValueError): self.controller()
        campaign.atomic_json(self.plan, original)
        config = Path(original["configs"][1]["config"])
        data = campaign.read_json(config); data["workers"] = 3; campaign.atomic_json(config, data)
        with self.assertRaises(ValueError): self.controller()
        data.pop("workers")
        data["train"] = ["relative.json"]
        campaign.atomic_json(config, data)
        with self.assertRaises(ValueError): self.controller()

    def test_exclusive_controller_lock_and_release_after_abrupt_fake_process_exit(self):
        controller, _ = self.controller()
        with self.assertRaises(ValueError): self.controller(resume=True)
        self.assertEqual(controller.run(), 0)
        script = "import importlib.util,os,sys;from pathlib import Path;s=importlib.util.spec_from_file_location('campaign',sys.argv[1]);m=importlib.util.module_from_spec(s);s.loader.exec_module(m);lock=m.acquire_output_lock(Path(sys.argv[2]));print('locked',flush=True);os._exit(0)"
        result = subprocess.run([sys.executable, "-c", script, str(Path(campaign.__file__).resolve()), str(self.root / "out")], capture_output=True, text=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), "locked")
        resumed, _ = self.controller(resume=True)
        self.assertEqual(resumed.run(), 0)


if __name__ == "__main__": unittest.main()
