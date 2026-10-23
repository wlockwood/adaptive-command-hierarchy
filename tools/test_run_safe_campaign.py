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
    def __init__(self, clock, exit_code=0, delay=1, improve=False):
        self.clock, self.exit_code, self.delay, self.improve = clock, exit_code, delay, improve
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
        row = {"mode": "safe_tempo_v1", "search_state": {"generation": generation}, "config": {"safe_search": {"bootstrap_reward_tiebreak": True}}, "safe_key": key, "safe_generation": generation if self.improve else 0, "completed_episodes": generation * 8 + 4, "candidate_evaluations": generation * 2, "native_ticks": generation * 80, "safe_rows": [{"raw_score": generation if self.improve else 0}]}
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
        value = campaign.Campaign(self.root / "out", plan_path=None if resume else self.plan, clock=self.clock, sleep=self.clock.sleep, disk_free=disk, launch=fake, poll_seconds=0.1, console=lambda _: None)
        return value, fake

    def test_round_robin_exact_resume_and_counts(self):
        controller, fake = self.controller()
        self.assertEqual(controller.run(), 0)
        ids = [job["command"][job["command"].index("--out") + 1] if "--out" in job["command"] else job["command"][2] for job, _ in fake.calls]
        self.assertEqual([Path(p).name for p in ids], ["seed83", "seed89"] * 3)
        self.assertEqual([int(job["command"][-1]) for job, _ in fake.calls], [2, 2, 2, 2, 1, 1])
        self.assertEqual(sum("--safe-tempo-config" in j["command"] for j, _ in fake.calls), 2)
        state = campaign.read_json(self.root / "out/state.json")
        self.assertEqual([s["generation"] for s in state["seeds"]], [5, 5])
        self.assertEqual(sum(s["completed_episodes"] for s in state["seeds"]), 88)
        self.assertEqual(state["stop_reason"], "generation_limit")
        resumed, fake2 = self.controller(resume=True)
        self.assertEqual(resumed.run(), 0)
        self.assertFalse(fake2.calls)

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
                controller = campaign.Campaign(self.root / name, plan_path=self.plan, clock=self.clock, sleep=self.clock.sleep, disk_free=disk, launch=fake, console=lambda _: None)
                self.assertEqual(controller.run(), 0)
                self.assertEqual(controller.state["stop_reason"], expected)

    def test_dense_equal_key_progress_prevents_false_patience(self):
        plan = campaign.read_json(self.plan); plan["patience_generations"] = 2; campaign.atomic_json(self.plan, plan)
        controller, _ = self.controller(FakeChild(self.clock, improve=True))
        self.assertEqual(controller.run(), 0)
        self.assertEqual(controller.state["stop_reason"], "generation_limit")
        self.assertEqual(controller.state["seeds"][0]["last_progress_generation"], 5)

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
