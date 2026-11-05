"""Pure synthetic capture tests. No native simulation or existing run writes."""
import copy
import gzip
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import compact_opening_capture as compact


def decision(tick, side=0, **changes):
    value = dict(tick=tick, side=side, reports=[], events=[], issued=[], deferred=[],
                 feedback=dict(commands=[], production=[], destructions=[]), order_acks=[],
                 closures=[], ownership=[dict(unit="1", owner="3", epoch=0)])
    value.update(changes)
    return value


def report(status="active", reason=None, revision=1):
    return dict(mission=dict(id="9", revision=revision), status=status, terminal_reason=reason,
                kind="status", blocker=None)


class CompactionTests(unittest.TestCase):
    def test_mission_issued_timestamp_is_not_an_issued_command_array(self):
        records=[decision(t,team=dict(platoons=[dict(decision=decision(t,mission=dict(id="9",revision=1,issued=1)))])) for t in range(1,5)]
        self.assertEqual([r["tick"] for r in compact.compact_decisions(records)],[1])

    def test_multiple_report_kinds_and_parent_child_copies_do_not_fake_transitions(self):
        records = []
        for tick in range(1, 5):
            status = report()
            request = dict(report(), kind="reinforcement", blocker="insufficient_force")
            child = decision(tick, reports=[status, request])
            records.append(decision(tick, reports=[status, request], team=dict(platoons=[dict(decision=child)])))
        self.assertEqual([r["tick"] for r in compact.compact_decisions(records)], [1])

    def test_quiet_periods_reduce_but_preserve_commands_feedback_and_closures(self):
        records = [decision(t) for t in range(61)]
        for tick, field in [(5, "issued"), (6, "deferred"), (7, "order_acks"), (8, "closures")]:
            records[tick][field] = [dict(evidence=tick)]
        for tick, field in [(9, "commands"), (10, "production"), (11, "destructions")]:
            records[tick]["feedback"][field] = [dict(evidence=tick)]
        records[12]["events"] = [dict(event="transfer_reset", detail="must retain")]
        records[13]["team"] = dict(transfers=[dict(unit="2")], platoons=[])
        records[14]["team"] = dict(platoons=[dict(decision=decision(14, issued=[dict(unit="2")]))])
        kept = compact.compact_decisions(records)
        self.assertEqual([d["tick"] for d in kept], [0, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 30, 60])
        self.assertEqual(records[14], kept[-3])

    def test_side_scoped_ownership_and_report_status_reason_revision_changes(self):
        records = []
        for side in (0, 1):
            for tick in range(1, 7):
                record = decision(tick, side, reports=[report()])
                record["events"] = [dict(event="mission_report", mission=dict(id="9", revision=1), detail="Active")]
                if tick >= 3:
                    record["ownership"] = [dict(unit="1", owner="7", epoch=1)]
                if tick >= 4:
                    record["reports"] = [report("blocked", "evidence_unavailable")]
                if tick == 5:
                    record["reports"] = [report("blocked", "expired")]
                if tick == 6:
                    record["reports"] = [report(revision=2)]
                records.append(record)
        kept = compact.compact_decisions(records)
        self.assertEqual([(d["side"], d["tick"]) for d in kept],
                         [(s, t) for s in (0, 1) for t in (1, 3, 4, 5, 6)])
        self.assertEqual(records, [decision for decision in records], "source ordering remains unchanged")

    def test_only_exact_routine_event_allowlist_is_quiet_and_nested_evidence_survives(self):
        records = [decision(0), decision(1, events=[dict(event="formation_execution"), dict(event="command_proposals")]),
                   decision(2, events=[dict(event="mission_report", mission=dict(id=1, revision=1), detail="Blocked")]),
                   decision(3, events=[dict(event="mission_report", mission=dict(id=1, revision=1), detail="Blocked")]),
                   decision(4, team=dict(platoons=[dict(decision=decision(4, closures=[dict(reason="lost_force")]))])),
                   decision(5, events=[dict(event="unknown_future_event")])]
        original = copy.deepcopy(records)
        kept = compact.compact_decisions(records)
        self.assertEqual([d["tick"] for d in kept], [0, 2, 4, 5])
        self.assertEqual(records, original)

    def fixture(self, directory):
        run = directory / "source"
        run.mkdir()
        trace = [decision(t) for t in range(65)]
        replay = dict(schema_version=1, capture_mode="live_native_pass", decisions=trace,
                      frames=[dict(tick=0, units=[dict(health=100)])],
                      opening=dict(samples=[dict(tick=0, sides=[])], events=[dict(side=0, event="truth")]),
                      summary=dict(outcomes=[dict(success=False)]), referee=dict(losses=["preserve"]))
        result = dict(decisions=copy.deepcopy(trace), sides=[dict(success=False)], events=["native failure retained"], samples=[dict(tick=60)])
        for name, value in [("replay.json", replay), ("result.json", result),
                            ("manifest.json", dict(native_calls=1)), ("scenario.json", dict(seed=123))]:
            (run / name).write_bytes((json.dumps(value, indent=2) + "\r\n").encode())
        (run / "replay.html").write_bytes(b"<!doctype html>\r\nRAW <script>evidence</script>\x00")
        return run, replay, result

    def test_derived_export_preserves_nontrace_values_archives_exact_bytes_and_source(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            run, replay, result = self.fixture(root)
            before = {p.name: p.read_bytes() for p in run.iterdir()}
            out = root / "derived"
            compact.compact_run(run, out)
            new_replay = json.loads((out / "replay.json").read_text())
            for key in replay.keys() - {"decisions"}:
                self.assertEqual(new_replay[key], replay[key])
            new_result = json.loads((out / "result.json").read_text())
            self.assertNotIn("decisions", new_result)
            self.assertEqual(new_result, {k: v for k, v in result.items() if k != "decisions"})
            receipt = json.loads((out / "derived-provenance.json").read_text())
            self.assertEqual(receipt["native_calls"], 0)
            self.assertLess(len(new_replay["decisions"]), len(replay["decisions"]))
            for name in ("replay.json", "replay.html", "result.json"):
                restored = gzip.decompress((out / "archive" / (name + ".gz")).read_bytes())
                self.assertEqual(restored, before[name])
                self.assertEqual(receipt["archives"][name]["sha256"], hashlib.sha256(restored).hexdigest())
                self.assertTrue(receipt["archives"][name]["verified"])
            for name in ("manifest.json", "scenario.json"):
                self.assertEqual((out / name).read_bytes(), before[name])
            self.assertEqual({p.name: p.read_bytes() for p in run.iterdir()}, before)

    def test_refuse_existing_output_incomplete_inputs_and_output_inside_source(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            run, _, _ = self.fixture(root)
            out = root / "existing"
            out.mkdir()
            with self.assertRaises((ValueError, FileExistsError)):
                compact.compact_run(run, out)
            with self.assertRaises(ValueError):
                compact.compact_run(run, run / "nested")
            (run / "replay.html").unlink()
            absent = root / "absent"
            with self.assertRaises((ValueError, FileNotFoundError)):
                compact.compact_run(run, absent)
            self.assertFalse(absent.exists())

    def test_nonfinite_values_refused_before_output_creation(self):
        for literal in ("NaN", "Infinity", "-Infinity", "1e999"):
            with self.subTest(literal=literal), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                run, _, _ = self.fixture(root)
                (run / "result.json").write_text('{"decisions":[],"invalid":' + literal + '}')
                with self.assertRaises(ValueError):
                    compact.compact_run(run, root / "out")
                self.assertFalse((root / "out").exists())

    def test_divergent_duplicate_trace_refused_but_native_id_string_conversion_is_allowed(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            run, replay, result = self.fixture(root)
            result["decisions"][0]["issued"] = [dict(unit=9007199254740993, command=dict(builder=10))]
            replay["decisions"][0]["issued"] = [dict(unit="9007199254740993", command=dict(builder="10"))]
            (run / "result.json").write_text(json.dumps(result))
            (run / "replay.json").write_text(json.dumps(replay))
            compact.compact_run(run, root / "accepted")
            result["decisions"][0]["issued"][0]["command"]["builder"] = 11
            (run / "result.json").write_text(json.dumps(result))
            with self.assertRaises(ValueError):
                compact.compact_run(run, root / "refused")
            self.assertFalse((root / "refused").exists())

    def test_failed_archive_verification_never_publishes_partial_export(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            run, _, _ = self.fixture(root)
            before = {p.name: p.read_bytes() for p in run.iterdir()}
            original_open = compact.gzip.open

            def corrupt_read(path, mode="rb", *args, **kwargs):
                stream = original_open(path, mode, *args, **kwargs)
                if mode == "rb":
                    stream.close()
                    import io
                    return io.BytesIO(b"different decompressed bytes")
                return stream

            with mock.patch.object(compact.gzip, "open", side_effect=corrupt_read):
                with self.assertRaisesRegex(ValueError, "round-trip verification failed"):
                    compact.compact_run(run, root / "out")
            self.assertFalse((root / "out").exists())
            self.assertEqual({p.name: p.read_bytes() for p in run.iterdir()}, before)
            self.assertEqual({p.name for p in root.iterdir()}, {"source"})

    def test_schema_f32_widening_is_equivalent_without_rewriting_retained_records(self):
        direct = decision(0, reports=[dict(report(), feasibility="unknown", basis="heuristic", progress=0.00011339154)])
        direct["mission"] = dict(region=dict(center=dict(x=1009.32245, z=768.0), radius=5792.6187),
                                 rally=dict(x=1009.32245, z=768.0), max_expected_loss_metal=12.5)
        direct["squads"] = [dict(squad="1", assignment=dict(id="9", revision=1), quality=0.100000001)]
        widened = copy.deepcopy(direct)
        widened["reports"][0]["progress"] = 0.0001133915429818444
        widened["mission"]["region"]["radius"] = 5792.61865234375
        widened["mission"]["region"]["center"]["x"] = 1009.3224487304688
        widened["mission"]["rally"]["x"] = 1009.3224487304688
        widened["squads"][0]["quality"] = 0.10000000149011612
        original = copy.deepcopy(widened)
        self.assertEqual(compact.trace_identity([direct]), compact.trace_identity([widened]))
        self.assertEqual(compact.compact_decisions([widened]), [original])
        self.assertEqual(widened, original)

    def test_f64_money_production_progress_and_untyped_values_remain_exact(self):
        low, high = 0.00011339154, 0.0001133915429818444
        for field in ("money", "production_progress", "untyped_progress", "untyped_radius", "untyped_coordinates"):
            with self.subTest(field=field):
                left, right = decision(0), decision(0)
                if field == "money":
                    left["issued"] = [dict(cost=dict(metal=low, energy=1.0))]
                    right["issued"] = [dict(cost=dict(metal=high, energy=1.0))]
                elif field == "production_progress":
                    left["feedback"]["production"] = [dict(kind="progress", job=1, progress=low)]
                    right["feedback"]["production"] = [dict(kind="progress", job="1", progress=high)]
                elif field == "untyped_progress":
                    left["other"] = dict(progress=low)
                    right["other"] = dict(progress=high)
                elif field == "untyped_radius":
                    left["other"] = dict(radius=low)
                    right["other"] = dict(radius=high)
                else:
                    left["other"] = dict(x=low, z=1.0)
                    right["other"] = dict(x=high, z=1.0)
                self.assertNotEqual(compact.trace_identity([left]), compact.trace_identity([right]))

    def test_parsed_report_detail_progress_only_changes_are_quiet_but_reasons_survive(self):
        records = []
        for tick in range(1, 8):
            payload = dict(report(), feasibility="unknown", basis="heuristic", progress=tick / 100)
            if tick >= 4:
                payload["status"] = "blocked"
                payload["terminal_reason"] = "evidence_unavailable"
            if tick >= 6:
                payload["terminal_reason"] = "expired"
            records.append(decision(tick, events=[dict(event="mission_report", mission=payload["mission"],
                                                       detail=json.dumps(payload))]))
        original = copy.deepcopy(records)
        self.assertEqual([d["tick"] for d in compact.compact_decisions(records)], [1, 4, 6])
        self.assertEqual(records, original)
        records = [decision(1, events=[dict(event="mission_report", mission=dict(id="9", revision=1), detail="unparsed A")]),
                   decision(2, events=[dict(event="mission_report", mission=dict(id="9", revision=1), detail="unparsed B")])]
        self.assertEqual(len(compact.compact_decisions(records)), 2)


if __name__ == "__main__":
    unittest.main()
