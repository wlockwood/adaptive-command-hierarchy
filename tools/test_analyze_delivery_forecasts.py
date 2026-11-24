#!/usr/bin/env python3
"""Synthetic-fixture tests for the offline delivery-forecast joiner (ACH-1292).

Every capture is authored in code or in a temporary folder. No real, historical
or running log is read, and nothing here starts a build, native run or training.
"""
from __future__ import annotations

import contextlib
import hashlib
import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import analyze_delivery_forecasts as adf

HEADER = {"event": "header", "schema": adf.EVENT_SCHEMA}


def request(rid="R1", rev=1, tick=0, deadline=1000, **extra):
    return {"event": "request", "tick": tick, "request": rid, "revision": rev,
            "deadline": deadline, "product": "armpw", **extra}


def offer(rid="R1", rev=1, tick=0, **extra):
    base = {"event": "offer", "tick": tick, "request": rid, "revision": rev,
            "composition": [{"definition": "armpw", "count": 1}],
            "cost": {"metal": 54, "energy": 900},
            "build_eta": 300, "release_eta": 310, "assembled_eta": 400,
            "combat_ready_eta": 450, "delivered_eta": 500, "expires": 1000}
    base.update(extra)
    return {"event": "offer", **{k: v for k, v in base.items() if k != "event"}}


def job(jid="J1", rid="R1", rev=1, tick=5, **extra):
    return {"event": "job_start", "tick": tick, "job": jid, "request": rid,
            "revision": rev, **extra}


def build(jid="J1", tick=300):
    return {"event": "build_complete", "tick": tick, "job": jid}


def release(jid="J1", unit=7, gen=1, tick=310, **extra):
    return {"event": "release", "tick": tick, "job": jid, "unit": unit,
            "generation": gen, **extra}


def assembled(unit=7, gen=1, tick=400, **extra):
    return {"event": "assembled", "tick": tick, "unit": unit, "generation": gen, **extra}


def ready(unit=7, gen=1, tick=450, **extra):
    return {"event": "combat_ready_ack", "tick": tick, "unit": unit, "generation": gen, **extra}


def delivery(unit=7, gen=1, tick=500, **extra):
    return {"event": "delivery_ack", "tick": tick, "unit": unit, "generation": gen, **extra}


def destroyed(unit=7, gen=1, tick=700):
    return {"event": "unit_destroyed", "tick": tick, "unit": unit, "generation": gen}


def job_end(jid="J1", stage="delivered", tick=500, **extra):
    return {"event": "job_end", "tick": tick, "job": jid, "stage": stage, **extra}


def end(tick):
    return {"event": "capture_end", "tick": tick}


def run(events, header=True):
    capture = adf.capture_from_events(([HEADER] if header else []) + list(events))
    return adf.analyze_capture(capture)[0]


def full_chain(jid="J1", unit=7, gen=1, shift=0):
    return [build(jid, 300 + shift), release(jid, unit, gen, 310 + shift),
            assembled(unit, gen, 400 + shift), ready(unit, gen, 450 + shift),
            delivery(unit, gen, 500 + shift), job_end(jid, "delivered", 500 + shift)]


def base():
    return [request(), offer(), job()]


class TemporaryTestCase(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.tmp = Path(holder.name)

    def write_jsonl(self, name, events):
        path = self.tmp / name
        path.write_text("".join(json.dumps(e) + "\n" for e in events), encoding="utf-8")
        return path


class OnTimeTimeline(unittest.TestCase):
    def test_stage_errors_are_separate_and_signed(self):
        events = base() + [
            build(tick=290), release(tick=330), assembled(tick=380), ready(tick=470),
            delivery(tick=500), job_end(tick=500), end(600)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["stages"]["build"]["error"], -10)
        self.assertEqual(record["stages"]["release"]["error"], 20)
        self.assertEqual(record["stages"]["assembled"]["error"], -20)
        self.assertEqual(record["stages"]["combat_ready"]["error"], 20)
        self.assertEqual(record["stages"]["delivered"]["error"], 0)
        summary = report["forecast_error"]["stages"]
        self.assertEqual(summary["release"]["error_ticks"]["late"], 1)
        self.assertEqual(summary["build"]["error_ticks"]["early"], 1)
        self.assertEqual(summary["delivered"]["error_ticks"]["exact"], 1)
        self.assertEqual(report["deadline"]["classes"], {"success": 1})
        self.assertEqual(report["outcomes"], {"delivered_on_time": 1})
        self.assertEqual(report["delivery_gaps"]["jobs_with_gap"], 0)
        self.assertEqual(report["casualties"], {})

    def test_offered_composition_cost_and_etas_stay_distinct(self):
        report = run(base() + full_chain() + [end(600)])
        record = report["jobs"][0]
        self.assertEqual(record["offered"]["composition"], [{"definition": "armpw", "count": 1}])
        self.assertEqual(record["offered"]["cost"], {"metal": 54.0, "energy": 900.0})
        self.assertEqual(
            record["forecast"],
            {"build": 300, "release": 310, "assembled": 400, "combat_ready": 450, "delivered": 500})
        self.assertEqual(
            record["realized"],
            {"build": 300, "release": 310, "assembled": 400, "combat_ready": 450, "delivered": 500})

    def test_relative_error_uses_forecast_lead_time(self):
        report = run(base() + [build(tick=330), release(tick=340), end(600)])
        info = report["jobs"][0]["stages"]["build"]
        self.assertEqual(info["error"], 30)
        self.assertAlmostEqual(info["relative_error"], 0.1)

    def test_cost_error_scored_only_when_spend_is_reported(self):
        spent = full_chain()
        spent[-1] = job_end(tick=500, spent={"metal": 60, "energy": 900})
        report = run(base() + spent + [end(600)])
        self.assertEqual(report["jobs"][0]["cost"]["error"], {"metal": 6.0, "energy": 0.0})
        silent = run(base() + full_chain() + [end(600)])
        self.assertEqual(silent["jobs"][0]["cost"]["status"], "unobserved")
        self.assertEqual(silent["forecast_error"]["cost"]["jobs_unobserved"], 1)
        self.assertEqual(silent["forecast_error"]["cost"]["metal_error"], {"n": 0})


class LateRelease(unittest.TestCase):
    def test_late_release_makes_downstream_stages_and_deadline_late(self):
        events = base() + [
            build(tick=300), release(tick=1100), ready(tick=1150), delivery(tick=1200),
            job_end(tick=1200), end(1300)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["stages"]["release"]["error"], 790)
        self.assertEqual(record["stages"]["build"]["error"], 0)
        self.assertEqual(record["stages"]["combat_ready"]["error"], 700)
        self.assertEqual(record["deadline"]["class"], "late")
        self.assertEqual(record["outcome"], "delivered_late")
        # The unobserved assembly stage is a missing observation, not an error of zero.
        self.assertEqual(record["stages"]["assembled"]["category"], "missing_observation")
        self.assertEqual(report["forecast_error"]["stages"]["assembled"]["error_ticks"], {"n": 0})
        self.assertEqual(report["deadline"]["known_miss"], 1)
        self.assertEqual(report["deadline"]["success_rate_known_only"], 0.0)

    def test_release_after_deadline_without_ack_is_overdue_not_zero(self):
        events = base() + [build(tick=300), release(tick=1100), end(1200)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["deadline"]["class"], "miss_unrealized_past_deadline")
        self.assertEqual(record["stages"]["combat_ready"]["category"], "overdue_censored")
        self.assertEqual(record["stages"]["combat_ready"]["lower_bound_error"], 1200 + 1 - 450)
        self.assertEqual(record["delivery"]["credited_units"], 0)
        self.assertEqual(record["outcome"], "no_realized_outcome")


class NoCreditForIntermediateEvidence(unittest.TestCase):
    def test_nanoframe_exit_and_intent_are_not_acknowledged_reinforcements(self):
        events = base() + [
            build(tick=300), release(tick=310),
            {"event": "allocation_intent", "tick": 320, "unit": 7, "generation": 1, "job": "J1"},
            end(330)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["delivery"]["credited_units"], 0)
        self.assertFalse(record["units"][0]["credited"])
        self.assertIn("factory_exit_without_ack", record["uncredited_evidence"])
        self.assertIn("allocation_intent_without_ack", record["uncredited_evidence"])
        self.assertEqual(record["outcome"], "censored_open")
        self.assertEqual(record["deadline"]["class"], "unknown_censored_open")
        self.assertEqual(report["delivery_gaps"]["jobs_pending"], 1)
        self.assertEqual(report["delivery_gaps"]["credited_units"], 0)

    def test_completed_nanoframe_alone_is_not_credit(self):
        report = run(base() + [build(tick=300), end(305)])
        self.assertIn("nanoframe_complete_without_release", report["jobs"][0]["uncredited_evidence"])
        self.assertEqual(report["delivery_gaps"]["credited_units"], 0)
        self.assertEqual(report["jobs"][0]["stages"]["build"]["category"], "scored")
        self.assertEqual(report["jobs"][0]["stages"]["release"]["category"], "not_due_censored")

    def test_allocation_intent_without_release_is_not_credit(self):
        events = base() + [
            {"event": "allocation_intent", "tick": 100, "unit": 7, "generation": 1, "job": "J1"},
            end(120)]
        report = run(events)
        self.assertEqual(report["delivery_gaps"]["credited_units"], 0)
        self.assertGreaterEqual(report["missing_observations"].get("unjoined:allocation_intent_unit_not_released_by_job", 0), 1)

    def test_job_claiming_delivered_without_ack_is_not_credited(self):
        events = base() + [build(), release(), job_end(tick=330), end(400)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["outcome"], "claimed_delivered_without_ack")
        self.assertEqual(record["deadline"]["class"], "miss_claimed_delivered_without_ack")
        self.assertIn("job_claims_delivered_without_ack", record["uncredited_evidence"])
        self.assertEqual(report["delivery_gaps"]["jobs_with_gap"], 1)

    def test_nearby_position_never_substitutes_for_an_ack(self):
        events = base() + [
            build(), release(tick=310, position={"x": 1, "z": 2}),
            {"event": "assembled", "tick": 320, "unit": 7, "generation": 1,
             "near_rally": True, "position": {"x": 0, "z": 0}},
            end(2000)]
        report = run(events)
        self.assertEqual(report["delivery_gaps"]["credited_units"], 0)
        self.assertEqual(report["jobs"][0]["outcome"], "no_realized_outcome")


class UnitIdentityReuse(unittest.TestCase):
    def test_reused_unit_id_with_new_generation_is_a_different_unit(self):
        events = [
            request("RA", 1, 0, 1000), offer("RA", 1), job("JA", "RA", 1, 5),
            request("RB", 1, 600, 2000), offer("RB", 1, 600, build_eta=900, release_eta=910,
                                              assembled_eta=950, combat_ready_eta=1000,
                                              delivered_eta=1050, expires=2000),
            job("JB", "RB", 1, 605),
            *full_chain("JA", 7, 1),
            destroyed(7, 1, 600),
            build("JB", 900), release("JB", 7, 2, 910), assembled(7, 2, 950),
            ready(7, 2, 1000), delivery(7, 2, 1050), job_end("JB", "delivered", 1050),
            end(1200),
        ]
        report = run(events)
        by_job = {r["job"]: r for r in report["jobs"]}
        self.assertEqual(len(by_job["JA"]["casualties"]), 1)
        self.assertEqual(by_job["JA"]["casualties"][0]["when"], "after_ack")
        self.assertEqual(by_job["JB"]["casualties"], [])
        self.assertEqual(by_job["JA"]["delivery"]["credited_units"], 1)
        self.assertEqual(by_job["JB"]["delivery"]["credited_units"], 1)
        self.assertEqual(report["capture"]["notes"]["unit_ids_reused_with_distinct_generations"], 1)
        self.assertEqual(report["casualties"], {"lost_after_ack": 1})

    def test_ack_naming_another_jobs_unit_identity_is_not_credited(self):
        events = [
            request("RA", 1, 0, 1000), offer("RA", 1), job("JA", "RA", 1, 5),
            request("RB", 1, 0, 1000), offer("RB", 1), job("JB", "RB", 1, 5),
            build("JA"), release("JA", 7, 1, 310),
            build("JB"), release("JB", 8, 1, 311),
            # JB tries to claim JA's unit.
            ready(7, 1, 450, job="JB"),
            end(600)]
        report = run(events)
        by_job = {r["job"]: r for r in report["jobs"]}
        self.assertEqual(by_job["JB"]["delivery"]["credited_units"], 0)
        self.assertEqual(by_job["JA"]["delivery"]["credited_units"], 0)
        self.assertEqual(report["missing_observations"]["unjoined:combat_ready_ack_unit_not_released_by_job"], 1)

    def test_reused_id_without_generation_makes_losses_and_unattributed_acks_ambiguous(self):
        events = [
            request("RA", 1, 0, 1000), offer("RA", 1), job("JA", "RA", 1, 5),
            request("RB", 1, 0, 1000), offer("RB", 1), job("JB", "RB", 1, 5),
            {"event": "release", "tick": 310, "job": "JA", "unit": 7},
            {"event": "release", "tick": 320, "job": "JB", "unit": 7},
            {"event": "combat_ready_ack", "tick": 450, "unit": 7},
            destroyed_no_generation(7, 500),
            end(600)]
        report = run(events)
        self.assertEqual(report["capture"]["notes"]["unit_identity_collisions"], 1)
        self.assertEqual(report["missing_observations"]["unjoined:combat_ready_ack_ambiguous_unit_identity"], 1)
        self.assertEqual(report["casualties"]["unattributed_ambiguous_identity"], 1)
        self.assertEqual(sum(r["delivery"]["credited_units"] for r in report["jobs"]), 0)

    def test_loss_without_generation_is_not_attributed_to_a_generational_unit(self):
        events = base() + full_chain()[:-1] + [destroyed_no_generation(7, 460), end(600)]
        report = run(events)
        self.assertEqual(report["casualties"]["unattributed_identity_incomplete"], 1)
        self.assertEqual(report["jobs"][0]["casualties"], [])

    def test_unit_unique_identity_joins_an_ack_that_omits_the_job(self):
        events = base() + [build(), release(), {"event": "combat_ready_ack", "tick": 450,
                                               "unit": 7, "generation": 1}, end(600)]
        report = run(events)
        self.assertEqual(report["jobs"][0]["delivery"]["credited_units"], 1)
        self.assertEqual(report["capture"]["notes"]["combat_ready_ack_joined_by_unit_identity_only"], 1)

    def test_same_ids_in_two_captures_are_never_joined(self):
        first = adf.analyze_capture(adf.capture_from_events([HEADER] + base() + full_chain() + [end(600)], "a"))
        second = adf.analyze_capture(adf.capture_from_events([HEADER] + base() + [end(600)], "b"))
        pooled = adf.combine([first, second])
        self.assertEqual(pooled["captures"], 2)
        self.assertEqual(pooled["deadline"]["classes"].get("success"), 1)
        self.assertEqual(second[0]["jobs"][0]["delivery"]["credited_units"], 0)


def destroyed_no_generation(unit, tick):
    return {"event": "unit_destroyed", "tick": tick, "unit": unit}


class SupersededRequests(unittest.TestCase):
    def events(self):
        return [
            request("R1", 1, 0, 1000), offer("R1", 1), job("J1", "R1", 1, 5),
            request("R1", 2, 100, 1200),
            offer("R1", 2, 100, build_eta=400, release_eta=410, assembled_eta=500,
                  combat_ready_eta=550, delivered_eta=600, expires=1200),
            {"event": "job_end", "tick": 110, "job": "J1", "stage": "canceled", "reason": "superseded"},
            job("J2", "R1", 2, 110),
            build("J1", 120),
            release("J1", 7, 1, 110),  # orphan release at the cancel tick
            ready(7, 1, 130, job="J1"),
            build("J2", 400), release("J2", 8, 1, 410), assembled(8, 1, 500),
            ready(8, 1, 550), delivery(8, 1, 600), job_end("J2", "delivered", 600),
            end(800),
        ]

    def test_superseded_job_is_excluded_from_deadline_and_not_credited(self):
        report = run(self.events())
        by_job = {r["job"]: r for r in report["jobs"]}
        self.assertEqual(by_job["J1"]["deadline"]["class"], "excluded_superseded")
        self.assertTrue(by_job["J1"]["superseded_by_later_revision"])
        self.assertEqual(by_job["J1"]["cancellation"]["reason"], "superseded")
        self.assertEqual(by_job["J1"]["delivery"]["credited_units"], 0)
        self.assertIn("orphan_release", by_job["J1"]["uncredited_evidence"])
        self.assertEqual(by_job["J2"]["deadline"]["class"], "success")
        self.assertEqual(report["deadline"]["excluded_superseded_or_withdrawn"], 1)
        self.assertEqual(report["deadline"]["success_rate_known_only"], 1.0)
        self.assertEqual(report["cancellations"]["by_reason"], {"superseded": 1})

    def test_revision_two_never_inherits_revision_one_unit_or_forecast(self):
        report = run(self.events())
        by_job = {r["job"]: r for r in report["jobs"]}
        self.assertEqual(by_job["J2"]["delivery"]["released_units"], 1)
        self.assertEqual(by_job["J2"]["units"][0]["unit"], 8)
        self.assertEqual(by_job["J2"]["forecast"]["combat_ready"], 550)
        self.assertEqual(by_job["J1"]["forecast"]["combat_ready"], 450)
        # The post-cancel ack named J1's orphan, so it is dropped rather than moved to revision 2.
        self.assertEqual(by_job["J2"]["stages"]["combat_ready"]["error"], 0)

    def test_stale_lower_revision_arrival_and_stale_commit_are_flagged(self):
        events = [
            request("R1", 2, 0, 1000), request("R1", 1, 50, 1000),
            offer("R1", 1, 50), job("J1", "R1", 1, 60), end(100)]
        report = run(events)
        self.assertEqual(report["requests"]["stats"]["stale_revision_arrivals"], 1)
        self.assertIn("committed_to_stale_revision", report["jobs"][0]["impossible_commitment"])
        self.assertFalse(report["jobs"][0]["forecast_scored"])

    def test_event_with_conflicting_revision_claim_is_dropped(self):
        events = base() + [build(), {**release(), "revision": 2}, end(500)]
        report = run(events)
        self.assertEqual(report["jobs"][0]["delivery"]["released_units"], 0)
        self.assertEqual(report["missing_observations"]["unjoined:release_request_revision_conflict"], 1)

    def test_job_not_canceled_after_newer_revision_is_flagged(self):
        events = [request("R1", 1), offer("R1", 1), job("J1", "R1", 1, 5),
                  request("R1", 2, 100, 1200), end(200)]
        report = run(events)
        self.assertIn("later_revision_seen_job_not_canceled", report["jobs"][0]["flags"])

    def test_canceled_without_reason_before_deadline_is_unknown_not_miss(self):
        events = base() + [{"event": "job_end", "tick": 100, "job": "J1", "stage": "canceled"}, end(200)]
        report = run(events)
        self.assertEqual(report["jobs"][0]["deadline"]["class"], "unknown_canceled_reason_unspecified")
        self.assertEqual(report["deadline"]["known_miss"], 0)
        self.assertEqual(report["deadline"]["unknown_censored"], 1)


class InterruptedCaptures(unittest.TestCase):
    def test_interrupted_capture_cannot_prove_a_deadline_miss_at_its_last_tick(self):
        # No capture_end: the final tick may be incomplete, so nothing is known through tick 1000.
        events = base() + [build(tick=300), {"event": "assembled", "tick": 1000, "unit": 99,
                                             "generation": 1}]
        report = run(events)
        self.assertEqual(report["capture"]["status"], "interrupted")
        self.assertEqual(report["capture"]["observed_complete_through_tick"], 999)
        self.assertEqual(report["jobs"][0]["deadline"]["class"], "unknown_censored_open")

    def test_clean_end_at_deadline_is_a_known_miss_but_interrupted_is_not(self):
        events = base() + [build(tick=300)]
        clean = run(events + [end(1000)])
        interrupted = run(events + [{"event": "assembled", "tick": 1000, "unit": 99}])
        self.assertEqual(clean["jobs"][0]["deadline"]["class"], "miss_unrealized_past_deadline")
        self.assertEqual(interrupted["jobs"][0]["deadline"]["class"], "unknown_censored_open")

    def test_truncated_capture_is_censored_at_the_truncation(self):
        events = base() + [build(tick=300),
                           {"event": "truncated", "tick": 400, "reason": "trace record bound"}]
        report = run(events)
        self.assertEqual(report["capture"]["status"], "truncated")
        record = report["jobs"][0]
        self.assertEqual(record["stages"]["release"]["category"], "overdue_censored")
        self.assertEqual(record["stages"]["release"]["lower_bound_error"], 399 + 1 - 310)
        self.assertEqual(record["stages"]["combat_ready"]["category"], "not_due_censored")
        self.assertEqual(record["deadline"]["class"], "unknown_censored_open")
        self.assertEqual(report["forecast_error"]["stages"]["release"]["error_ticks"], {"n": 0})

    def test_stage_not_yet_due_is_censored_without_a_bound(self):
        report = run(base() + [end(200)])
        info = report["jobs"][0]["stages"]["build"]
        self.assertEqual(info["category"], "not_due_censored")
        self.assertNotIn("lower_bound_error", info)

    def test_events_after_capture_end_are_rejected(self):
        report = run(base() + [end(100), build(tick=300)])
        self.assertEqual(report["capture"]["invalid_events"], {"after_capture_end": 1})
        self.assertEqual(report["jobs"][0]["stages"]["build"]["category"], "not_due_censored")

    def test_declared_gap_makes_missing_stage_unobserved_not_overdue(self):
        events = base() + [{"event": "gap", "from": 200, "to": 800}, end(900)]
        report = run(events)
        self.assertEqual(report["jobs"][0]["stages"]["build"]["category"], "unobserved_gap")
        self.assertEqual(report["jobs"][0]["deadline"]["class"], "unknown_observation_gap")
        self.assertEqual(report["missing_observations"]["stage_unobserved_gap:build"], 1)

    def test_ack_remains_valid_evidence_inside_a_gap(self):
        events = base() + [build(), release(), ready(tick=450), delivery(tick=500),
                           {"event": "gap", "from": 320, "to": 440}, end(900)]
        report = run(events)
        self.assertEqual(report["jobs"][0]["deadline"]["class"], "success")
        self.assertEqual(report["jobs"][0]["stages"]["assembled"]["category"], "missing_observation")


class ImpossibleCommitments(unittest.TestCase):
    def reasons(self, **offer_fields):
        events = [request(), offer(**offer_fields), job(), build(), release(), end(600)]
        report = run(events)
        return report, report["jobs"][0]

    def test_non_monotone_etas_are_not_scored(self):
        report, record = self.reasons(release_eta=250)
        self.assertIn("eta_not_monotone:build>release", record["impossible_commitment"])
        self.assertFalse(record["forecast_scored"])
        self.assertEqual(record["stages"]["release"]["category"], "invalid_excluded")
        self.assertEqual(report["forecast_error"]["stages"]["release"]["error_ticks"], {"n": 0})
        self.assertEqual(report["forecast_error"]["jobs_forecast_scored"], 0)
        self.assertEqual(report["impossible_commitments"][0]["job"], "J1")

    def test_forecast_beyond_request_deadline_is_a_contradictory_commitment(self):
        _, record = self.reasons(delivered_eta=1500, expires=2000)
        self.assertIn("forecast_exceeds_request_deadline", record["impossible_commitment"])

    def test_eta_before_the_offer_was_made_is_impossible(self):
        events = [request(tick=100), offer(tick=100, build_eta=50), job(tick=110), end(200)]
        record = run(events)["jobs"][0]
        self.assertIn("eta_before_offer_time", record["impossible_commitment"])

    def test_committing_to_an_expired_offer_is_impossible(self):
        _, record = self.reasons(expires=5)
        self.assertIn("offer_expired_at_commit", record["impossible_commitment"])

    def test_job_before_its_request_is_impossible(self):
        events = [request(tick=100), offer(tick=100), job(tick=50), end(200)]
        record = run(events)["jobs"][0]
        self.assertIn("job_before_request", record["impossible_commitment"])

    def test_impossible_observation_orders_are_excluded_not_scored(self):
        # Build completes after the last factory exit.
        events = base() + [build(tick=400), release(tick=310), end(600)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["stages"]["build"]["category"], "invalid_excluded")
        self.assertIn("build_complete_after_last_release", record["flags"])
        # An ack before the factory exit is not credited.
        early = run(base() + [release(tick=310), ready(tick=300), end(600)])
        self.assertEqual(early["jobs"][0]["delivery"]["credited_units"], 0)
        self.assertEqual(early["observation_anomalies"]["combat_ready_ack_before_release"], 1)

    def test_ack_after_loss_is_not_credited(self):
        events = base() + [build(), release(), destroyed(7, 1, 440), ready(tick=450), end(600)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["delivery"]["credited_units"], 0)
        self.assertEqual(record["casualties"][0]["when"], "before_ack")
        self.assertEqual(report["casualties"], {"lost_before_ack": 1})
        self.assertIn("combat_ready_ack_not_after_loss", record["units"][0]["flags"])

    def test_release_after_job_end_is_an_orphan_not_a_delivery(self):
        events = base() + [job_end(stage="canceled", tick=200, reason="withdrawn"),
                           release(tick=310), ready(tick=320), end(600)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["delivery"]["released_units"], 0)
        self.assertEqual(record["delivery"]["credited_units"], 0)
        self.assertIn("orphan_release", record["uncredited_evidence"])
        self.assertEqual(report["cancellations"]["orphan_releases"], 1)
        # The job ended at tick 200, before the release was due: nothing is learned about it.
        self.assertEqual(record["stages"]["release"]["category"], "terminated_before_due")


class NoRealizedOutcome(unittest.TestCase):
    def test_nothing_happens_is_censored_or_missed_never_zero_error(self):
        report = run(base() + [end(2000)])
        record = report["jobs"][0]
        self.assertEqual(record["outcome"], "no_realized_outcome")
        for stage in adf.STAGES:
            self.assertEqual(record["stages"][stage]["category"], "overdue_censored")
            self.assertNotIn("error", record["stages"][stage])
            self.assertEqual(report["forecast_error"]["stages"][stage]["error_ticks"], {"n": 0})
        self.assertEqual(report["deadline"]["known_success"], 0)
        self.assertEqual(report["deadline"]["known_miss"], 1)
        self.assertEqual(report["delivery_gaps"]["gap_units"], 1)
        self.assertEqual(report["delivery_gaps"]["credited_units"], 0)

    def test_deadline_bounds_report_unknowns_without_scoring_them(self):
        events = [request("RA", 1, 0, 1000), offer("RA", 1), job("JA", "RA", 1, 5),
                  *full_chain("JA", 7, 1),
                  request("RB", 1, 0, 5000), offer("RB", 1, expires=5000), job("JB", "RB", 1, 5),
                  end(900)]
        report = run(events)
        d = report["deadline"]
        self.assertEqual((d["known_success"], d["known_miss"], d["unknown_censored"]), (1, 0, 1))
        self.assertEqual(d["success_rate_known_only"], 1.0)
        self.assertEqual(d["success_rate_lower_bound_unknown_as_miss"], 0.5)
        self.assertEqual(d["success_rate_upper_bound_unknown_as_success"], 1.0)

    def test_failed_and_refused_jobs_before_release_are_known_misses_with_terminal_bounds(self):
        events = [request("RA"), offer("RA"), job("JA", "RA"),
                  job_end("JA", "failed", 50, reason="factory_lost"),
                  request("RB"), offer("RB"), job("JB", "RB"),
                  job_end("JB", "refused", 20, reason="queue_rejected"), end(700)]
        report = run(events)
        classes = report["deadline"]["classes"]
        self.assertEqual(classes, {"miss_failed_factory_lost": 1, "miss_refused_queue_rejected": 1})
        self.assertEqual(report["jobs"][0]["stages"]["build"]["category"], "terminated_before_due")

    def test_offer_without_job_is_not_scored(self):
        report = run([request(), offer(), end(100)])
        self.assertEqual(report["requests"]["by_status"], {"offered_not_committed": 1})
        self.assertEqual(report["missing_observations"]["offers_not_committed"], 1)
        self.assertEqual(report["forecast_error"]["jobs_committed"], 0)


class RefusalsAndDecisions(unittest.TestCase):
    def test_refusals_decisions_and_unanswered_requests_are_counted_separately(self):
        events = [
            request("RA"), {"event": "refusal", "tick": 1, "request": "RA", "revision": 1,
                            "blocker": "delivery_too_late", "detail": "eta_after_deadline"},
            request("RB"), {"event": "decision", "tick": 1, "request": "RB", "revision": 1,
                            "outcome": "defer", "reasons": ["completion_too_late", "lifetime_metal"]},
            request("RC"),
            request("RD"), {"event": "refusal", "tick": 2, "request": "RD", "revision": 1,
                            "error": "stale_revision"},
            end(100)]
        report = run(events)
        self.assertEqual(report["refusals"]["count"], 2)
        self.assertEqual(report["refusals"]["by_reason"], {"delivery_too_late": 1, "stale_revision": 1})
        self.assertEqual(report["refusals"]["decisions_by_outcome"], {"defer": 1})
        self.assertEqual(report["refusals"]["decision_reasons"],
                         {"completion_too_late": 1, "lifetime_metal": 1})
        self.assertEqual(report["requests"]["by_status"],
                         {"refused": 2, "decision_without_offer": 1, "no_response_observed": 1})
        self.assertEqual(report["requests"]["unanswered"], [{"request": "RC", "revision": 1}])
        self.assertEqual(report["missing_observations"]["requests_without_response"], 1)


class CancellationsAndDeliveryGaps(unittest.TestCase):
    def test_cancel_reason_and_stage_are_reported(self):
        events = [request("RA"), offer("RA"), job("JA", "RA"),
                  job_end("JA", "canceled", 1000, reason="deadline_passed"),
                  request("RB"), offer("RB"), job("JB", "RB"), build("JB"),
                  release("JB", 9, 1, 400),
                  job_end("JB", "canceled", 410, reason="withdrawn"), end(1100)]
        report = run(events)
        self.assertEqual(report["cancellations"]["by_reason"], {"deadline_passed": 1, "withdrawn": 1})
        self.assertEqual(report["cancellations"]["by_stage_at_cancel"],
                         {"before_release": 1, "released_unit_in_transit": 1})
        self.assertEqual(report["deadline"]["classes"],
                         {"excluded_withdrawn": 1, "miss_canceled_deadline_passed": 1})

    def test_partial_composition_delivery_gap_and_definition_check_after_identity_join(self):
        composition = [{"definition": "armpw", "count": 2}, {"definition": "armrock", "count": 1}]
        events = [request(), offer(composition=composition), job("J1"),
                  release("J1", 1, 1, 310, definition="armpw"),
                  release("J1", 2, 1, 320, definition="armpw"),
                  release("J1", 3, 1, 330, definition="armham"),
                  ready(1, 1, 450), ready(2, 1, 460),
                  job_end("J1", "failed", 900, reason="unit_lost"), end(1000)]
        report = run(events)
        delivery_info = report["jobs"][0]["delivery"]
        self.assertEqual(report["jobs"][0]["offered"]["expected_units"], 3)
        self.assertEqual(report["jobs"][0]["offered"]["expected_units_source"], "offer_composition")
        self.assertEqual((delivery_info["released_units"], delivery_info["credited_units"],
                          delivery_info["gap_units"]), (3, 2, 1))
        self.assertEqual(delivery_info["composition_mismatch_units"], 1)
        self.assertEqual(report["delivery_gaps"]["jobs_with_gap"], 1)
        # Release and combat-ready stages need the whole composition; neither is scored here.
        self.assertEqual(report["jobs"][0]["stages"]["release"]["actual_tick"], 330)
        self.assertEqual(report["jobs"][0]["stages"]["combat_ready"]["actual_tick"], None)
        self.assertEqual(report["jobs"][0]["stages"]["combat_ready"]["category"], "terminated_overdue")

    def test_composition_multiplicity_excess_is_reported_after_identity_join(self):
        composition = [{"definition": "armpw", "count": 1}, {"definition": "armrock", "count": 1}]
        events = [request(), offer(composition=composition), job(),
                  release(unit=7, definition="armpw"), release(unit=8, definition="armpw"),
                  ready(unit=7), ready(unit=8), end(1000)]
        report = run(events)
        self.assertEqual(report["jobs"][0]["delivery"]["composition_mismatch_units"], 1)
        self.assertEqual(report["delivery_gaps"]["composition_mismatch_units"], 1)

    def test_definition_string_alone_never_joins_an_event(self):
        events = base() + [
            {"event": "release", "tick": 310, "job": "NO-SUCH-JOB", "unit": 7, "generation": 1,
             "definition": "armpw"},
            {"event": "combat_ready_ack", "tick": 450, "unit": 7, "generation": 1,
             "definition": "armpw"},
            end(600)]
        report = run(events)
        self.assertEqual(report["jobs"][0]["delivery"]["released_units"], 0)
        self.assertEqual(report["jobs"][0]["delivery"]["credited_units"], 0)
        self.assertEqual(report["missing_observations"]["unjoined:release_unknown_job"], 1)
        self.assertEqual(report["missing_observations"]["unjoined:combat_ready_ack_no_matching_release"], 1)

    def test_two_units_released_for_a_batch_use_the_last_one_for_stage_error(self):
        composition = [{"definition": "armpw", "count": 2}]
        events = [request(), offer(composition=composition), job("J1"), build(tick=340),
                  release("J1", 1, 1, 310), release("J1", 2, 1, 340),
                  ready(1, 1, 440), ready(2, 1, 470),
                  job_end("J1", "delivered", 470), end(900)]
        record = run(events)["jobs"][0]
        self.assertEqual(record["stages"]["release"]["error"], 30)
        self.assertEqual(record["stages"]["combat_ready"]["error"], 20)
        self.assertEqual(record["deadline"]["class"], "success")


class MissingObservations(unittest.TestCase):
    def test_job_without_request_or_offer_has_unknown_deadline_and_unscored_forecast(self):
        events = [job("J9", "R9", 1, 5), build("J9", 20), end(100)]
        report = run(events)
        record = report["jobs"][0]
        self.assertEqual(record["request_status"], "missing")
        self.assertEqual(record["offer_status"], "no_offer")
        self.assertEqual(record["deadline"]["class"], "unknown_missing_request")
        self.assertEqual(record["stages"]["build"]["category"], "no_forecast")
        self.assertEqual(report["missing_observations"]["jobs_without_request_record"], 1)
        self.assertEqual(report["missing_observations"]["jobs_without_resolved_offer"], 1)
        self.assertEqual(report["requests"]["by_status"], {"job_without_request_record": 1})

    def test_ambiguous_offers_are_not_guessed(self):
        events = [request(), offer(), offer(build_eta=999), job(), end(100)]
        record = run(events)["jobs"][0]
        self.assertEqual(record["offer_status"], "ambiguous_offer")
        self.assertFalse(record["forecast_scored"])

    def test_job_offer_id_selects_among_several_offers(self):
        events = [request(), offer(offer="A", build_eta=290), offer(offer="B", build_eta=299),
                  job(offer="B"), build(tick=300), end(400)]
        record = run(events)["jobs"][0]
        self.assertEqual(record["offer_status"], "resolved")
        self.assertEqual(record["stages"]["build"]["forecast_tick"], 299)
        self.assertEqual(record["stages"]["build"]["error"], 1)

    def test_conflicting_job_identity_and_request_content_are_dropped(self):
        events = [request(), request(deadline=50), offer(), job("J1", "R1", 1),
                  job("J1", "R1", 2), end(100)]
        report = run(events)
        self.assertEqual(report["requests"]["stats"]["conflicting_content_dropped"], 1)
        self.assertEqual(report["capture"]["notes"]["job_identity_conflicts_dropped"], 1)
        self.assertEqual(len(report["jobs"]), 1)
        self.assertEqual(report["jobs"][0]["deadline"]["deadline_tick"], 1000)

    def test_invalid_events_are_counted_by_reason_and_never_used(self):
        capture = adf.capture_from_events([
            HEADER, request(), offer(), job(),
            {"event": "release", "tick": 310, "job": "J1"},                    # no unit
            {"event": "combat_ready_ack", "tick": -4, "unit": 7},               # bad tick
            {"event": "combat_ready_ack", "tick": 450.5, "unit": 7},            # float tick
            {"event": "delivery_ack", "tick": 450, "unit": True},               # bool id
            {"event": "mystery", "tick": 1},
            {"event": "offer", "tick": 1, "request": "R1", "revision": 1, "build_eta": "soon"},
            end(600)])
        report, _ = adf.analyze_capture(capture)
        self.assertEqual(report["capture"]["invalid_events"], {
            "bad_build_eta": 1, "bad_or_missing_tick": 2, "missing_or_bad_unit": 2,
            "unknown_event_type": 1})
        self.assertEqual(report["jobs"][0]["delivery"]["credited_units"], 0)
        self.assertEqual(report["jobs"][0]["delivery"]["released_units"], 0)

    def test_unsupported_schema_fails_closed(self):
        capture = adf.capture_from_events([{"event": "header", "schema": "something-else"}])
        with self.assertRaises(adf.InputError):
            adf.analyze_capture(capture)

    def test_missing_header_is_noted_but_not_fatal(self):
        report = run(base() + [end(10)], header=False)
        self.assertEqual(report["capture"]["notes"]["no_header"], 1)


class FilesAndCommandLine(TemporaryTestCase):
    def events(self):
        return [HEADER] + base() + full_chain() + [end(600)]

    def test_malformed_lines_are_counted_and_input_is_not_modified(self):
        path = self.tmp / "capture.jsonl"
        lines = [json.dumps(e) for e in self.events()]
        lines.insert(2, "{not json")
        lines.insert(3, "[1, 2]")
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        before = hashlib.sha256(path.read_bytes()).hexdigest()
        stat_before = path.stat()
        report = adf.analyze_files([path])
        self.assertEqual(report["captures"][0]["capture"]["invalid_events"],
                         {"malformed_json": 1, "not_an_object": 1})
        self.assertEqual(report["inputs"][0]["sha256"], before)
        self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), before)
        self.assertEqual(path.stat().st_mtime_ns, stat_before.st_mtime_ns)
        self.assertEqual(report["totals"]["deadline"]["known_success"], 1)

    def test_analysis_is_deterministic(self):
        path = self.write_jsonl("capture.jsonl", self.events())
        first = json.dumps(adf.analyze_files([path]), sort_keys=True)
        second = json.dumps(adf.analyze_files([path]), sort_keys=True)
        self.assertEqual(first, second)

    def test_one_oversized_line_cannot_bypass_total_input_bound(self):
        path = self.tmp / "huge.jsonl"
        path.write_bytes(b"x" * (3 * adf.MAX_LINE_BYTES))
        with self.assertRaises(adf.InputError):
            adf.read_capture(path, max_bytes=2 * adf.MAX_LINE_BYTES)

    def test_malformed_record_censors_absence_instead_of_proving_a_miss(self):
        path = self.write_jsonl("broken.jsonl", [HEADER] + base())
        with path.open("ab") as stream:
            stream.write(b'{"event":"combat_ready_ack",BROKEN\n')
            stream.write((json.dumps(end(1100)) + "\n").encode())
        report = adf.analyze_files([path])["captures"][0]
        self.assertTrue(report["jobs"][0]["deadline"]["class"].startswith("unknown"))
        self.assertEqual(report["jobs"][0]["stages"]["release"]["category"], "unobserved_gap")

    def test_input_size_bound(self):
        path = self.write_jsonl("capture.jsonl", self.events())
        with self.assertRaises(adf.InputError):
            adf.analyze_files([path], max_bytes=10)

    def run_main(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = adf.main([str(a) for a in args])
        return code, out.getvalue(), err.getvalue()

    def test_text_summary_without_output_file(self):
        path = self.write_jsonl("capture.jsonl", self.events())
        code, out, _ = self.run_main(path)
        self.assertEqual(code, 0)
        self.assertIn("deadline: success=1", out)
        self.assertEqual(sorted(p.name for p in self.tmp.iterdir()), ["capture.jsonl"])

    def test_report_destination_equal_to_input_is_refused_and_input_survives(self):
        path = self.write_jsonl("capture.jsonl", self.events())
        before = path.read_bytes()
        for flags in ([], ["--replace-existing"]):
            code, _, err = self.run_main(path, "--json-out", path, *flags)
            self.assertEqual(code, 3)
            self.assertIn("report not written", err)
            self.assertEqual(path.read_bytes(), before)

    def test_report_destination_aliasing_second_input_is_refused(self):
        a = self.write_jsonl("a.jsonl", self.events())
        b = self.write_jsonl("b.jsonl", self.events())
        before = b.read_bytes()
        code, _, _ = self.run_main(a, b, "--json-out", b, "--replace-existing")
        self.assertEqual(code, 3)
        self.assertEqual(b.read_bytes(), before)

    @unittest.skipUnless(os.name == "nt", "safe publication helper requires Windows handles")
    def test_report_is_created_once_and_never_silently_replaced(self):
        path = self.write_jsonl("capture.jsonl", self.events())
        target = self.tmp / "out" / "report.json"
        code, _, _ = self.run_main(path, "--json-out", target)
        self.assertEqual(code, 0)
        report = json.loads(target.read_text(encoding="utf-8"))
        self.assertEqual(report["schema"], adf.REPORT_SCHEMA)
        self.assertEqual(report["totals"]["deadline"]["known_success"], 1)
        first = target.read_bytes()
        code, _, err = self.run_main(path, "--json-out", target)
        self.assertEqual(code, 3)
        self.assertEqual(target.read_bytes(), first)
        code, _, _ = self.run_main(path, "--no-jobs", "--json-out", target, "--replace-existing")
        self.assertEqual(code, 0)
        self.assertNotIn("jobs", json.loads(target.read_text(encoding="utf-8"))["captures"][0])

    def test_missing_input_reports_an_error(self):
        code, _, err = self.run_main(self.tmp / "absent.jsonl")
        self.assertEqual(code, 2)
        self.assertIn("error", err)

    def test_unsupported_schema_file_exits_nonzero(self):
        path = self.write_jsonl("bad.jsonl", [{"event": "header", "schema": "v0"}])
        code, _, err = self.run_main(path)
        self.assertEqual(code, 2)
        self.assertIn("unsupported event schema", err)


if __name__ == "__main__":
    unittest.main()
