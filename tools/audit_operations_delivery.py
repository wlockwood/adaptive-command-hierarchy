"""Read-only audit of registered Operations capability delivery evidence."""

import argparse
import hashlib
import json
import math
from bisect import bisect_right
from pathlib import Path


SCHEMA = "operations-delivery-v1"
MULTIWAVE_SOURCE_SCHEMA = "operations-delivery-v2"
MAX_TRACE_BYTES = 16 * 1024 * 1024
MAX_EVENTS = 32_768
METRICS = ("first_effect_tick", "losses", "mission_churn")
RESOURCES = ("metal", "energy")
IDENTITIES = ("manifest_sha256", "source_sha256", "build_sha256", "policy_sha256")


class InvalidEvidence(ValueError):
    pass


class IncompleteEvidence(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise InvalidEvidence(message)


def complete(condition, message):
    if not condition:
        raise IncompleteEvidence(message)


def object_from(data):
    def unique(pairs):
        result = {}
        for name, value in pairs:
            require(name not in result, f"duplicate JSON property {name}")
            result[name] = value
        return result

    obj = json.loads(data, object_pairs_hook=unique, parse_constant=reject_constant)
    require(isinstance(obj, dict), "expected a JSON object")
    return obj


def reject_constant(value):
    raise InvalidEvidence(f"invalid JSON constant {value}")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def digest(value):
    return (isinstance(value, str) and len(value) == 64
            and all(char in "0123456789abcdef" for char in value))


def integer(value, minimum=0):
    return type(value) is int and value >= minimum


def nonnegative(value):
    return (type(value) in (int, float) and 0 <= value <= 1e100
            and math.isfinite(value))


def resources(values, allow_unknown=False):
    require(isinstance(values, dict) and set(values) == set(RESOURCES),
            "expected separate metal and energy observations")
    require(all(nonnegative(value) or allow_unknown and value is None
                for value in values.values()), "invalid resource amounts")
    return values


def identity(value):
    return isinstance(value, str) and bool(value)


def pair(value):
    return (isinstance(value, list) and len(value) == 2
            and all(integer(part) for part in value))


def same(event, other, *fields):
    for field in fields:
        require(event[field] == other[field],
                f"{event['id']} disagrees with {other['id']} on {field}")


def register(case):
    require(case["schema"] == SCHEMA, "unsupported case schema")
    for field in IDENTITIES:
        require(digest(case[field]), f"invalid registered {field}")
    require(case["arm"] in ("baseline", "candidate"), "invalid registered arm")
    require(case["requirement"] in ("delivery", "blocked_response", "radar_response", "comparison"),
            "invalid registered requirement")
    require((case["arm"] == "baseline") == (case["requirement"] == "comparison"),
            "requirement does not match registered arm")
    for field in ("case_id", "pair_id", "match", "operations_owner"):
        require(identity(case[field]), f"invalid registered {field}")
    require(digest(case["match"]), "invalid matched input fingerprint")
    require(pair(case["window"]), "invalid registered pressure window")
    start, end = case["window"]
    require(integer(case["max_tick"], end) and start < end <= 9_000,
            "invalid registered episode bounds")
    require(case["max_tick"] <= 9_000, "registered episode exceeds tick limit")
    require(integer(case["max_events"], 1) and case["max_events"] <= MAX_EVENTS,
            "invalid registered event bound")
    require(integer(case["max_trace_bytes"], 1) and case["max_trace_bytes"] <= MAX_TRACE_BYTES,
            "invalid registered byte bound")
    objectives = case["objectives"]
    require(isinstance(objectives, list) and len(objectives) == 2
            and all(identity(obj) for obj in objectives) and objectives[0] != objectives[1],
            "expected two distinct registered objectives")


class Chain:
    def __init__(self, case):
        self.case = case
        self.rows = {}
        self.current = {}
        self.mission_ids = {}
        self.current_requests = {}
        self.request_revisions = {}
        self.request_deadlines = {}
        self.joined = {}
        self.keys = set()
        self.spend = {resource: [] for resource in RESOURCES}
        self.deliveries = []
        self.responses = []
        self.participation = []
        self.effects = []
        self.paid_effects = {}
        self.report_sequences = {}
        self.latest_reports = {}
        self.last_tick = -1

    def unique(self, namespace, key):
        require((namespace, key) not in self.keys, f"duplicate {namespace} {key}")
        self.keys.add((namespace, key))

    def earlier(self, row, field, *kinds):
        previous = self.rows.get(row[field])
        require(previous is not None and previous["kind"] in kinds,
                f"{row['id']} has no earlier {field} of type {'/'.join(kinds)}")
        return previous

    def active(self, row, mission):
        require(pair(row["mission"]), "invalid mission key")
        same(row, mission, "mission")
        require(self.current.get(mission["objective"]) == mission,
                f"{row['id']} refers to a stale mission")

    def process(self, row):
        require(isinstance(row, dict), "invalid event")
        event_id, tick = row["id"], row["tick"]
        require(identity(event_id) and event_id not in self.rows, "duplicate or invalid event ID")
        require(integer(tick) and self.last_tick <= tick <= self.case["max_tick"],
                f"{event_id} has invalid lifecycle tick")
        handler = HANDLERS.get(row["kind"])
        require(handler is not None, f"{event_id} has unknown event type")
        handler(self, row)
        self.rows[event_id] = row
        self.last_tick = tick

    def candidate(self, row):
        require(row["objective"] in self.case["objectives"] and row["actor_visible"] is True
                and identity(row["snapshot"]), "candidate lacks registered actor-visible source")
        require(row["certainty"] in ("actionable", "radar_only"), "invalid candidate certainty")
        if row["certainty"] == "radar_only":
            require(row["target"] is None, "radar-only contact cannot carry identified target")

    def mission(self, row):
        source = self.earlier(row, "candidate", "candidate")
        same(row, source, "objective")
        require(source["certainty"] == "actionable", "mission derives from unidentified contact")
        mission = row["mission"]
        require(pair(mission) and row["owner"] == self.case["operations_owner"]
                and identity(row["capability"]) and identity(row["platoon"])
                and identity(row["region"]) and identity(row["reporter"])
                and integer(row["reporter_epoch"]),
                "invalid mission, owner or capability")
        current = self.current.get(row["objective"])
        previous = self.mission_ids.get(mission[0])
        require(previous is None or previous["objective"] == row["objective"],
                "mission identity reused across objectives")
        require(previous is None or mission[1] > previous["mission"][1],
                "mission revision did not advance")
        require(current is None or row.get("replaces") == current["id"],
                "replacement lacks explicit previous mission identity")
        self.mission_ids[mission[0]] = row
        self.current[row["objective"]] = row

    def request(self, row):
        mission = self.earlier(row, "binding", "mission")
        self.active(row, mission)
        same(row, mission, "capability")
        require(nonnegative(row["shortfall"]) and row["shortfall"] > 0
                and integer(row["deadline"], row["tick"]),
                "request lacks positive ready-force gap or deadline")
        require(pair(row["request_key"]), "invalid request identity or revision")
        request_id, revision = row["request_key"]
        require(revision > self.request_revisions.get(request_id, -1),
                "request revision did not advance")
        self.request_revisions[request_id] = revision
        self.current_requests[row["binding"]] = row
        self.request_deadlines[row["id"]] = row["deadline"]

    def request_expiry(self, row):
        request = self.earlier(row, "request", "request")
        self.active(request, self.rows[request["binding"]])
        require(self.current_requests.get(request["binding"]) == request,
                "expiry update refers to a superseded request")
        require(integer(row["deadline"]) and row["deadline"] < self.request_deadlines[request["id"]],
                "expiry update must shorten the paid binding's deadline")
        self.request_deadlines[request["id"]] = row["deadline"]

    def end_mission(self, row):
        mission = self.earlier(row, "binding", "mission")
        self.active(row, mission)
        same(row, mission, "owner")
        del self.current[mission["objective"]]

    def admission(self, row):
        request = self.earlier(row, "request", "request")
        self.active(request, self.rows[request["binding"]])
        require(self.current_requests.get(request["binding"]) == request,
                "admission refers to a superseded request")
        require(row["tick"] < self.request_deadlines[request["id"]],
                "admission at or after request deadline")
        require(pair(row["producer"]) and identity(row["job"]), "invalid admission identity")
        self.unique("job", (tuple(row["producer"]), row["job"]))
        self.unique("admission", request["id"])

    def payment(self, row):
        admission = self.earlier(row, "admission", "admission")
        same(row, admission, "producer", "job")
        amount = resources(row["amount"])
        require(identity(row["ledger"]) and any(amount.values()) and row["engine"] is True,
                "missing actual ledger spend")
        self.unique("charge", row["ledger"])
        self.unique("charged admission", admission["id"])
        for resource in RESOURCES:
            self.spend[resource].append(amount[resource])

    def production(self, row):
        payment = self.earlier(row, "payment", "payment")
        admission = self.rows[payment["admission"]]
        request = self.rows[admission["request"]]
        same(row, payment, "producer", "job")
        same(row, request, "capability")
        require(pair(row["product"]) and row["engine"] is True,
                "missing engine production with full product ID")
        self.unique("product", tuple(row["product"]))
        self.unique("produced payment", payment["id"])

    def release(self, row):
        production = self.earlier(row, "production", "production")
        same(row, production, "product")
        require(identity(row["release_id"]), "missing observed release identity")
        self.unique("release ID", row["release_id"])
        self.unique("released production", production["id"])

    def join(self, row):
        mission = self.earlier(row, "binding", "mission")
        self.active(row, mission)
        same(row, mission, "capability", "objective", "platoon", "region")
        acks = row["reset_acks"]
        require(pair(row["product"]) and identity(row["controller"]) and integer(row["epoch"])
                and row["controller"] == mission["reporter"]
                and row["epoch"] == mission["reporter_epoch"]
                and integer(row["assigned_tick"], mission["tick"])
                and integer(row["reset_tick"], row["assigned_tick"])
                and row["reset_tick"] <= row["tick"]
                and isinstance(acks, list) and len(acks) == 2
                and all(identity(ack) for ack in acks) and acks[0] != acks[1],
                "missing exact Join and accepted ownership reset")
        if row["release"] is not None:
            release = self.earlier(row, "release", "release")
            same(row, release, "product")
            require(row["assigned_tick"] >= release["tick"], "assignment precedes release")
        for ack in acks:
            self.unique("accepted reset ACK", ack)
        product = tuple(row["product"])
        previous = self.joined.get(product)
        require(previous is None or row["epoch"] > previous["epoch"],
                "product rejoined with stale ownership epoch")
        self.joined[product] = row

    def active_join(self, row, join):
        self.active(row, self.rows[join["binding"]])
        require(pair(row["product"]) and integer(row["epoch"]), "invalid ownership scope")
        same(row, join, "product", "controller", "epoch")
        require(self.joined[tuple(join["product"])] == join,
                "observation refers to a superseded Join")

    def arrival(self, row):
        join = self.earlier(row, "join", "join")
        self.active_join(row, join)
        require(row["engine"] is True and row["region"] == join["region"],
                "arrival lacks observed mission-region membership")
        require(join["reset_tick"] < row["tick"], "arrival must follow ownership reset")
        request = self.current_paid_request(join)
        require(row["request"] == (request["id"] if request else None),
                "arrival must cite the exact current paid request")
        expected = None
        if request is not None:
            deadline = self.request_deadlines[request["id"]]
            expected = "on_time" if row["tick"] < deadline else "late"
        require(row["timing"] == expected, "arrival timing conflicts with bound deadline")

    def pressure(self, row):
        require(row["engine"] is True and pair(row["hostile"])
                and row["objective"] in self.case["objectives"],
                "pressure lacks engine observation, objective or hostile generation")

    def effect(self, row):
        join = self.earlier(row, "join", "join")
        arrival = self.earlier(row, "arrival", "arrival")
        pressure = self.earlier(row, "pressure", "pressure")
        self.active_join(row, join)
        same(row, join, "objective")
        same(row, arrival, "join")
        same(row, pressure, "objective", "hostile")
        require(arrival["tick"] < row["tick"], "effect must follow assembly arrival")
        require(row["engine"] is True and row["native_action"] in ("launch", "damage")
                and row["tick"] == pressure["tick"] and row["tick"] > join["reset_tick"]
                and identity(row["native_id"]),
                "effect lacks attributed native action and live opposing pressure")
        self.unique("native effect", row["native_id"])
        self.effects.append(row)
        request = self.current_paid_request(join)
        if (request is not None and arrival["request"] == request["id"]
                and arrival["tick"] < self.request_deadlines[request["id"]]):
            self.paid_effects[row["id"]] = request

    def participation_event(self, row):
        effect = self.earlier(row, "effect", "effect")
        join = self.rows[effect["join"]]
        arrival = self.rows[effect["arrival"]]
        self.active_join(row, join)
        same(row, join, "objective")
        require(row["engine"] is True and integer(row["start"])
                and arrival["tick"] <= row["start"] <= effect["tick"] <= row["tick"],
                "invalid engine-certified interval of authorized capable participation")
        self.participation.append(row)

    def refusal(self, row):
        request = self.earlier(row, "request", "request")
        self.active(request, self.rows[request["binding"]])
        require(row["reason"] in ("unaffordable", "infeasible", "expired", "unavailable"),
                "refusal needs a typed reason")

    def delivery_request(self, join):
        release = self.rows[join["release"]]
        production = self.rows[release["production"]]
        payment = self.rows[production["payment"]]
        return self.rows[self.rows[payment["admission"]]["request"]]

    def current_paid_request(self, join):
        if join["release"] is not None:
            request = self.delivery_request(join)
            if self.current_requests.get(join["binding"]) == request:
                return request
        return None

    def report(self, row):
        cause = self.earlier(row, "cause", "effect", "refusal", "arrival")
        if cause["kind"] == "refusal":
            binding = self.rows[cause["request"]]["binding"]
        else:
            join = self.rows[cause["join"]]
            binding = join["binding"]
            require(self.joined[tuple(join["product"])] == join,
                    "report source has a superseded ownership epoch")
        mission = self.rows[binding]
        self.active(row, mission)
        same(row, mission, "reporter", "reporter_epoch")
        require(identity(row["reporter"]) and integer(row["reporter_epoch"])
                and integer(row["sequence"]),
                "report lacks exact source identity")
        self.unique("report", (tuple(row["mission"]), row["reporter"],
                               row["reporter_epoch"], row["sequence"]))
        scope = (tuple(row["mission"]), row["reporter"], row["reporter_epoch"])
        require(row["sequence"] > self.report_sequences.get(scope, -1),
                "report sequence did not advance monotonically for mission reporter scope")
        self.report_sequences[scope] = row["sequence"]
        self.latest_reports[scope] = row

    def decision(self, row):
        report = self.earlier(row, "report", "report")
        same(row, report, "mission")
        scope = (tuple(report["mission"]), report["reporter"], report["reporter_epoch"])
        require(self.latest_reports.get(scope) == report,
                "decision cites a stale report superseded by a newer report")
        cause = self.rows[report["cause"]]
        if cause["kind"] == "refusal":
            request = self.rows[cause["request"]]
            mission = self.rows[request["binding"]]
        else:
            join = self.rows[cause["join"]]
            mission = self.rows[join["binding"]]
        self.active(row, mission)
        same(row, mission, "owner")
        self.unique("response to report", report["id"])
        require(row["action"] in ("continue", "defer", "revise", "recon"),
                "invalid parent decision action")
        if row["applied"] is not True:
            return
        if cause["kind"] == "refusal" and row["action"] in ("defer", "revise", "recon"):
            if row["tick"] < self.request_deadlines[request["id"]] or cause["reason"] == "expired":
                self.responses.append(row)
        if cause["kind"] == "arrival" and cause["timing"] == "late":
            if row["action"] in ("defer", "revise", "recon"):
                self.responses.append(row)
        if cause["kind"] == "effect" and cause["id"] in self.paid_effects:
            self.deliveries.append((self.paid_effects[cause["id"]], cause, row))

    def radar_decision(self, row):
        candidate = self.earlier(row, "candidate", "candidate")
        require(candidate["certainty"] == "radar_only"
                and row["owner"] == self.case["operations_owner"],
                "radar response lacks scoped evidence or parent authority")
        self.unique("radar decision", candidate["id"])
        if row["action"] in ("defer", "recon") and row["applied"] is True:
            self.responses.append(row)

    def concurrent_effects(self):
        start, end = self.case["window"]
        objectives = self.case["objectives"]
        intervals = {objective: [] for objective in objectives}
        for row in self.participation:
            effect = self.rows[row["effect"]]
            if start <= effect["tick"] <= end:
                intervals[row["objective"]].append(
                    (max(start, row["start"]), min(end, row["tick"]), tuple(row["product"]),
                     row["effect"])
                )
        witnesses = {}
        for objective, opposite in (objectives, objectives[::-1]):
            right = sorted(intervals[opposite])
            starts = []
            best_prefix = []
            best = []
            for interval in right:
                starts.append(interval[0])
                product = interval[2]
                # Two distinct products suffice to find the greatest end for any other product.
                by_product = {old[2]: old for old in best}
                if interval[1] >= by_product.get(product, interval)[1]:
                    by_product[product] = interval
                best = sorted(by_product.values(), key=lambda old: old[1], reverse=True)[:2]
                best_prefix.append(best)
            for left_start, left_end, product, effect_id in intervals[objective]:
                index = bisect_right(starts, left_end) - 1
                if index < 0:
                    continue
                if any(other[2] != product and other[1] >= left_start
                       for other in best_prefix[index]):
                    witnesses[effect_id] = [objective, opposite]
        return witnesses


HANDLERS = {
    "candidate": Chain.candidate,
    "mission": Chain.mission,
    "end_mission": Chain.end_mission,
    "request": Chain.request,
    "request_expiry": Chain.request_expiry,
    "admission": Chain.admission,
    "payment": Chain.payment,
    "production": Chain.production,
    "release": Chain.release,
    "join": Chain.join,
    "arrival": Chain.arrival,
    "pressure": Chain.pressure,
    "effect": Chain.effect,
    "participation": Chain.participation_event,
    "refusal": Chain.refusal,
    "report": Chain.report,
    "decision": Chain.decision,
    "radar_decision": Chain.radar_decision,
}


def verified_metrics(case, trace, chain):
    evidence = trace["metrics"]
    metrics = {}
    for key in METRICS:
        value = evidence[key]
        require(value is None or integer(value), f"invalid metric {key}")
        metrics[key] = value
    outcomes = evidence["objective_outcomes"]
    require(isinstance(outcomes, dict) and set(outcomes) == set(case["objectives"]),
            "metric outcomes differ from registered objectives")
    require(all(value is None or integer(value) and value <= 1 for value in outcomes.values()),
            "objective outcomes must be met (1), unmet (0), or unknown (null)")
    metrics["objective_outcomes"] = outcomes
    metrics["spend"] = resources(evidence["spend"], allow_unknown=True)
    for resource, total in metrics["spend"].items():
        observed = math.fsum(chain.spend[resource])
        require(total is None or total >= observed or math.isclose(total, observed, rel_tol=1e-6),
                f"{resource} spend total omits observed payments")
    effect_tick = min((effect["tick"] for effect in chain.effects), default=None)
    require(metrics["first_effect_tick"] == effect_tick,
            "first useful effect timing lacks matching trace evidence")
    return metrics


def audit_case(case_bytes, trace_bytes, receipt_bytes):
    result = {"disposition": "invalid", "metrics": None, "delivery": None, "response": None}
    try:
        case = object_from(case_bytes)
        register(case)
        receipt = object_from(receipt_bytes)
        require(receipt["schema"] == SCHEMA and receipt["case_sha256"] == sha256(case_bytes),
                "receipt does not bind exact registered case bytes")
        status = receipt["status"]
        require(status in ("completed", "failed", "blocked", "unlaunched"),
                "invalid receipt run status")
        result.update({key: case[key] for key in
                       ("case_id", "pair_id", "match", "arm", "objectives", "window",
                        "max_tick", "manifest_sha256", "build_sha256", "source_sha256")})
        result["run_status"] = status
        require(receipt["trace_sha256"] == (sha256(trace_bytes) if trace_bytes is not None else None),
                "receipt does not bind exact trace bytes")
        if status != "completed":
            result["disposition"] = status
            result["reason"] = receipt.get("reason")
            return result
        complete(trace_bytes is not None, "completed receipt has no trace")
        complete(len(trace_bytes) <= case["max_trace_bytes"], "trace exceeds registered byte bound")
        trace = object_from(trace_bytes)
        require(trace["schema"] == SCHEMA and trace["case_id"] == case["case_id"],
                "trace identifies another schema or case")
        for field in IDENTITIES:
            require(trace[field] == case[field], f"trace differs from registered {field}")
        complete(trace["complete"] is True and trace["overflow"] is False,
                 "trace capture incomplete or overflowed")
        complete(integer(trace["last_tick"], case["window"][1])
                 and trace["last_tick"] == receipt["last_tick"] <= case["max_tick"],
                 "trace did not complete the registered pressure window")
        events = trace["events"]
        require(isinstance(events, list) and integer(receipt["event_count"]), "invalid event count")
        complete(len(events) == receipt["event_count"] <= case["max_events"],
                 "trace count disagrees with receipt or exceeds registered bound")
        chain = Chain(case)
        for row in events:
            chain.process(row)
        require(chain.last_tick <= trace["last_tick"], "event follows terminal capture tick")
        metrics = verified_metrics(case, trace, chain)
        if case["requirement"] == "delivery":
            witnesses = chain.concurrent_effects()
            for request, effect, decision in chain.deliveries:
                objectives = witnesses.get(effect["id"])
                if objectives:
                    result["delivery"] = {
                        "request": request["id"], "product": effect["product"],
                        "effect_tick": effect["tick"], "report": decision["report"],
                        "decision": decision["action"], "objectives": objectives,
                    }
                    break
            complete(result["delivery"] is not None,
                     "missing paid, on-time chain and concurrent objective participation")
        if case["requirement"] in ("blocked_response", "radar_response"):
            kind = "decision" if case["requirement"] == "blocked_response" else "radar_decision"
            response = next((row for row in chain.responses if row["kind"] == kind), None)
            complete(response is not None, "missing scoped adverse evidence and changed decision")
            source = "report" if kind == "decision" else "candidate"
            result["response"] = {source: response[source], "decision": response["action"]}
        result.update(disposition="verified", metrics=metrics)
    except IncompleteEvidence as exc:
        result.update(disposition="incomplete", reason=str(exc))
    except (ValueError, KeyError, TypeError, RecursionError) as exc:
        result.update(disposition="invalid", reason=str(exc))
    return result


def matched_deltas(baseline, candidate):
    for key in ("pair_id", "match", "objectives", "window", "max_tick",
                "manifest_sha256", "build_sha256", "source_sha256"):
        require(baseline[key] == candidate[key], f"arms disagree on registered {key}")
    require(baseline["arm"] == "baseline" and candidate["arm"] == "candidate",
            "expected baseline then candidate")
    require(baseline["case_id"] != candidate["case_id"], "case identity reused across arms")

    def delta(left, right):
        return right - left if left is not None and right is not None else None

    left = baseline["metrics"] or {}
    right = candidate["metrics"] or {}
    result = {key: delta(left.get(key), right.get(key)) for key in METRICS}
    result["spend"] = {
        resource: delta(left.get("spend", {}).get(resource), right.get("spend", {}).get(resource))
        for resource in RESOURCES
    }
    result["objective_outcomes"] = {
        objective: delta(left.get("objective_outcomes", {}).get(objective),
                         right.get("objective_outcomes", {}).get(objective))
        for objective in baseline["objectives"]
    }
    return result


def audit_source_trace(trace_bytes):
    """Check an OpeningHost source timeline against its recorded lifecycle facts."""
    result = {"disposition": "invalid", "evidence_class": "opening_host_source"}
    try:
        require(len(trace_bytes) <= MAX_TRACE_BYTES, "source trace exceeds byte bound")
        trace = object_from(trace_bytes)
        schema = trace["schema"]
        require(schema in (SCHEMA, MULTIWAVE_SOURCE_SCHEMA) and trace["evidence_class"] == "opening_host_source",
                "unsupported source trace schema or evidence class")
        complete(trace["overflow"] is False, "source trace overflowed")
        require(integer(trace["last_tick"]), "invalid terminal observation tick")
        if schema == MULTIWAVE_SOURCE_SCHEMA:
            complete(trace["last_tick"] in (17999, 18000), "source trace ended before the full schema 2 horizon")
        events = trace["events"]
        limit = 4096 if schema == MULTIWAVE_SOURCE_SCHEMA else 1024
        require(isinstance(events, list) and len(events) <= limit, "invalid source event bound")
        candidates, missions, requests, work, reports = {}, {}, {}, {}, {}
        fronts = {}
        witnessed = []
        last_tick = -1
        policy = None

        def mission_key(value):
            key = (value["id"], value["revision"])
            require(integer(key[0], 1) and integer(key[1]), "invalid source mission key")
            return key

        def request_key(value):
            key = (value["request"], value["revision"])
            require(integer(key[0], 1) and integer(key[1]), "invalid source request key")
            return key

        def same_binding(left, right):
            return all(left[key] == right[key] for key in (
                "request", "revision", "mission", "requester", "authorization", "epoch", "issued"))

        def inside(region, point):
            return math.hypot(point["x"] - region["center"]["x"],
                              point["z"] - region["center"]["z"]) <= region["radius"] + 0.01

        for event in events:
            tick, kind, fact = event["tick"], event["kind"], event["fact"]
            require(integer(tick) and last_tick <= tick <= trace["last_tick"], "invalid source event tick")
            last_tick = tick
            if kind == "candidate":
                front = fact["front"]
                require(front in ("defend", "raid", "recon") and identity(fact["objective"]), "invalid source candidate")
                require((integer(fact["target"], 1) and fact["evidence"] == "identified") if front != "recon"
                        else fact["target"] is None and fact["evidence"] in ("anonymous", "survey", "uncertain"),
                        "candidate lacks legal source")
                candidates[fact["objective"]] = fact
            elif kind == "mission":
                order = fact["order"]
                candidate = candidates[fact["objective"]]
                key = mission_key(order)
                require(key not in missions and candidate["front"] in ("defend", "raid"), "duplicate or ungrounded mission")
                require(candidate["target"] == order["target"] and candidate["front"] == order["kind"]
                        and order["issued"] <= tick < min(order["expires"], order["deadline"]), "mission source or authority differs")
                missions[key] = fact
                fronts.setdefault(order["kind"], set()).add(key)
            elif kind == "request":
                binding = fact["binding"]
                mission = missions[mission_key(binding["mission"])]
                key = request_key(binding)
                require(key not in requests and mission["platoon"] == fact["platoon"]
                        and nonnegative(fact["shortfall"]) and fact["shortfall"] > 0
                        and binding["issued"] <= tick < binding["expires"] <= min(mission["order"]["expires"], mission["order"]["deadline"]),
                        "request lacks live mission, binding or force gap")
                requests[key] = binding
            elif kind == "admission":
                binding = fact["binding"]
                require(requests[request_key(binding)] == binding and tick < binding["expires"]
                        and integer(fact["producer"], 1) and integer(fact["job"], 1) and fact["job"] not in work,
                        "admission differs from its request")
                require(any(resources(fact["cost"]).values()), "admission lacks price")
                if policy is not None:
                    require(str(policy["selected_objective"]) == missions[mission_key(binding["mission"])]["objective"],
                            "admission differs from selected Operations objective")
                work[fact["job"]] = {kind: event}
            elif kind in ("payment", "production", "release", "join", "arrival", "effect"):
                chain = work[fact["job"]]
                admission = chain["admission"]["fact"]
                require(kind not in chain or kind == "effect", f"duplicate source {kind}")
                if kind == "payment":
                    require(fact["producer"] == admission["producer"], "payment producer differs")
                    require(resources(fact["spent"]) == resources(admission["cost"]), "payment differs from admitted cost")
                elif kind == "production":
                    require("payment" in chain and integer(fact["product"], 1), "production lacks payment or product")
                    require(all(fact[key] == admission[key] for key in ("producer", "definition")),
                            "production differs from its admission")
                elif kind == "release":
                    require(all(fact[key] == chain["production"]["fact"][key] for key in ("producer", "product")),
                            "release differs from its production")
                    require(chain["admission"]["tick"] <= fact["tick"] <= tick, "release precedes admission")
                elif kind == "join":
                    release = chain["release"]["fact"]
                    membership = fact["membership"]
                    scope = membership["scope"]
                    require(fact["binding"] == admission["binding"] and scope["mission"] == fact["binding"]["mission"]
                            and scope["unit"] == release["product"] and scope["platoon"] == admission["platoon"]
                            and scope["platoon"] == fact["owner_platoon"] and integer(scope["owner"], 1)
                            and membership["state"] == "assigned" and membership["reset_complete"] is True
                            and release["tick"] <= membership["assigned_at"] < fact["handoff"] <= tick, "invalid joined scope or reset ordering")
                    acks = fact["acks"]
                    require(len(acks) == 2 and len(set(membership["reset_proposals"])) == 2, "join lacks distinct reset ACKs")
                    for ack, proposal, command in zip(acks, membership["reset_proposals"], ("cancel_orders", "set_fire_target")):
                        issued = ack["proposal"]
                        require(issued["id"] == ack["result"]["proposal"] == proposal and ack["result"]["accepted"] is True
                                and issued["command"]["kind"] == command and issued["command"]["unit"] == scope["unit"]
                                and (command == "cancel_orders" or issued["command"]["target"] is None)
                                and issued["owner"] == scope["owner"] and issued["epoch"] == scope["epoch"] and issued["mission"] is None
                                and membership["assigned_at"] <= ack["issued_at"] < ack["observed_at"] <= fact["handoff"], "invalid source reset ACK")
                    require(max(ack["observed_at"] for ack in acks) == fact["handoff"], "handoff differs from reset ACKs")
                elif kind == "arrival":
                    join = chain["join"]["fact"]
                    assembly = fact["assembly"]
                    require(fact["binding"] == join["binding"] and assembly["scope"] == join["membership"]["scope"]
                            and join["handoff"] < assembly["tick"] <= tick and inside(assembly["region"], assembly["position"]), "arrival lacks a physical post-reset observation")
                    mission = missions[mission_key(assembly["scope"]["mission"])]["order"]
                    release_tick = chain["release"]["fact"]["tick"]
                    require(integer(fact["deadline"]) and fact["deadline"] <= min(
                        fact["binding"]["expires"], mission["deadline"], mission["expires"]),
                        "arrival deadline exceeds its request or mission")
                    live = fact.get("live_request")
                    if live is not None:
                        require(schema == MULTIWAVE_SOURCE_SCHEMA, "live request requires schema 2")
                        current, admitted = live["binding"], admission["binding"]
                        identity_keys = ("request", "mission", "requester", "epoch", "issued", "authorization")
                        fulfilled_proved = live["fulfilled"] is True and any(
                            "arrival" in prior and prior["arrival"]["fact"]["ready_for_request"] is True
                            and tick < prior["arrival"]["fact"]["deadline"]
                            and all(prior["arrival"]["fact"]["binding"][key] == admitted[key]
                                    for key in identity_keys)
                            for prior in work.values())
                        require(all(current[key] == admitted[key] for key in
                                    identity_keys)
                                and integer(current["revision"], 1)
                                and current["revision"] >= admitted["revision"]
                                and live["canceled"] is False
                                and (nonnegative(live["shortfall"]) and live["shortfall"] > 0
                                     or fulfilled_proved)
                                and fact["deadline"] == min(admitted["expires"], current["expires"]),
                                "arrival live request or tightened deadline differs")
                    timely = release_tick <= assembly["tick"] < fact["deadline"]
                    require((fact["timing"] == "on_time") == timely and fact["ready_for_request"] is timely, "arrival timing and credit differ")
                else:
                    arrival = chain["arrival"]["fact"]
                    contribution = fact["contribution"]
                    effect, pressure = contribution["native"], contribution["pressure"]
                    mission = missions[mission_key(arrival["binding"]["mission"])]["order"]
                    require(arrival["ready_for_request"] is True and arrival["assembly"]["tick"] < effect["tick"] <= tick
                            and effect["tick"] < min(mission["expires"], mission["deadline"])
                            and ("live_request" not in arrival or effect["tick"] < arrival["deadline"])
                            and arrival["assembly"]["scope"]["unit"] == effect["source"]
                            and effect["target"] == pressure["id"] and pressure["identity"] is not None
                            and pressure["visibility"] in ("line_of_sight", "radar", "sonar") and pressure["age_seconds"] == 0
                            and inside(contribution["objective"], pressure["position"])
                            and effect["kind"] in ("launch", "attributed_damage"), "effect lacks on-time arrival or scoped pressure")
                chain.setdefault(kind, event)
            elif kind == "report":
                report = fact["report"]
                mission = mission_key(report["report"]["mission"])
                require(mission_key(fact["scope"]["mission"]) == mission and report["observed_at"] <= tick,
                        "invalid report mission or observation tick")
                source = fact["source"]
                if (source and source["sequence"] == report["sequence"]
                        and source["observed_at"] == report["observed_at"]):
                    # Opening reconnaissance workers can report Hold without a
                    # registered delivery mission or authority over paid work.
                    if mission not in missions and fact["scope"].get("kind") == "hold":
                        continue
                    require(mission in missions, "delivery report lacks a registered mission")
                    recorded = missions[mission]
                    require(fact["platoon"] == recorded["platoon"]
                            and mission_key(source["scope"]["mission"]) == mission
                            and source["scope"]["owner"] == recorded["order"]["recipient"]
                            and integer(source["scope"]["owner_epoch"], 1), "report source authority differs")
                    reports[(fact["platoon"], mission, report["sequence"])] = (report, source)
            elif kind == "decision":
                decision = fact["decision"]
                delivery, source = decision["delivery"], decision["report_source"]
                if delivery and delivery["outcome"] == "Arrived" and source and not decision["report_rejected"]:
                    product = delivery["product"]
                    scope = source["scope"]
                    mission = mission_key(scope["mission"])
                    recorded_report = reports.get((fact["platoon"], mission, source["sequence"]))
                    chain = work.get(product["job"], {})
                    effect = chain.get("effect")
                    if recorded_report and effect and effect["tick"] < source["observed_at"] <= tick:
                        report, registered_source = recorded_report
                        arrival, release = chain["arrival"]["fact"], chain["release"]["fact"]
                        require(source == registered_source and report == decision["sequenced_report"]
                                and not decision["delivery_rejected"], "decision did not consume the matching report and delivery")
                        require(mission_key(decision["current"]["mission"]) == mission == mission_key(delivery["binding"]["mission"]),
                                "decision consumed another mission's report")
                        require(same_binding(delivery["binding"], arrival["binding"])
                                and (("live_request" not in arrival and delivery["binding"]["expires"] == arrival["deadline"])
                                     or (schema == MULTIWAVE_SOURCE_SCHEMA and "live_request" in arrival
                                         and delivery["binding"] == arrival["binding"]))
                                and ("live_request" not in arrival or source["observed_at"] < arrival["deadline"])
                                and product["unit"] == release["product"]
                                and product["producer"] == release["producer"]
                                and product["native_sequence"] == release["sequence"]
                                and product["released_at"] == release["tick"]
                                and product["arrived_at"] == arrival["assembly"]["tick"], "decision credits another product or request")
                        witnessed.append(product["job"])
            elif kind == "policy":
                action, mask = fact["action"], fact["mask"]
                require(integer(action) and len(mask) == 5 and action < len(mask)
                        and mask[action] is True and fact["tick"] == tick, "invalid learned policy decision")
                objective = fact["selected_objective"]
                require(objective is None if action == 0 else
                        candidates.get(str(objective), {}).get("front") == ("defend", "defend", "raid", "recon")[action - 1],
                        "learned decision lacks its actor-visible candidate")
                # Earlier captures bound admissions to every selector poll.
                applies_override = fact.get("applies_override", True)
                if "applies_override" in fact:
                    teacher = fact["teacher_action"]
                    require(integer(teacher) and teacher < len(mask) and mask[teacher] is True
                            and applies_override is (action != teacher),
                            "Operations override does not match the teacher comparison")
                policy = fact if applies_override else None
            else:
                raise InvalidEvidence(f"unknown source event kind {kind}")
        complete({"defend", "raid"} <= fronts.keys(), "missing two actor-visible mission fronts")
        if schema == MULTIWAVE_SOURCE_SCHEMA and not witnessed:
            for stage, reason in (
                ("payment", "no verified military payment"),
                ("production", "no native production matched a military payment"),
                ("release", "no paid military product reached factory release"),
                ("join", "no released military product completed an authorized handoff"),
                ("arrival", "no paid military product assembled after handoff"),
            ):
                complete(any(stage in chain for chain in work.values()), reason)
            complete(any("arrival" in chain and chain["arrival"]["fact"]["ready_for_request"]
                         for chain in work.values()), "no paid military product assembled on time")
            complete(any("effect" in chain for chain in work.values()),
                     "no scoped combat effect followed on-time paid assembly")
        complete(bool(witnessed), "missing post-effect report and decision on a paid delivery")
        result.update(disposition="verified", events=len(events), delivered_jobs=sorted(set(witnessed)))
    except IncompleteEvidence as exc:
        result.update(disposition="incomplete", reason=str(exc))
    except (ValueError, KeyError, TypeError, AttributeError, RecursionError) as exc:
        result.update(reason=str(exc))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", type=Path, nargs="?")
    parser.add_argument("receipt", type=Path, nargs="?")
    parser.add_argument("--trace", type=Path)
    parser.add_argument("--source-trace", type=Path)
    args = parser.parse_args()
    if args.source_trace:
        if args.case or args.receipt or args.trace:
            parser.error("source verification accepts only --source-trace")
        if args.source_trace.stat().st_size > MAX_TRACE_BYTES:
            parser.error("trace exceeds portable byte ceiling")
        report = audit_source_trace(args.source_trace.read_bytes())
        print(json.dumps(report, indent=2, sort_keys=True))
        return int(report["disposition"] != "verified")
    if not args.case or not args.receipt:
        parser.error("registered verification requires case and receipt")
    if args.trace and args.trace.stat().st_size > MAX_TRACE_BYTES:
        parser.error("trace exceeds portable byte ceiling")
    report = audit_case(args.case.read_bytes(), args.trace.read_bytes() if args.trace else None,
                        args.receipt.read_bytes())
    print(json.dumps(report, indent=2, sort_keys=True))
    return 1 if report["disposition"] in ("invalid", "incomplete") else 0


if __name__ == "__main__":
    raise SystemExit(main())
