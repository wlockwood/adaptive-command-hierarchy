"use strict";
// Run only this file:  node --test crates/ach-runner/viewer/explanations.test.js
// Synthetic JSON fixtures only (fixtures/explanations/); no replay, run, network or native process is read or started.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const X = require("./explanations.js");

const FIX = path.join(__dirname, "fixtures", "explanations");
// Fixtures keep event `detail` as readable objects; the wire format carries JSON strings, so convert exactly once here.
function wire(data) {
  const fix = events => { for (const e of events || []) if (e.detail !== null && typeof e.detail === "object") e.detail = JSON.stringify(e.detail); };
  for (const d of data.decisions) {
    fix(d.events);
    if (d.team) { fix(d.team.operations); for (const p of d.team.platoons) fix(p.decision.events); }
  }
  return data;
}
const load = name => wire(JSON.parse(fs.readFileSync(path.join(FIX, name), "utf8")));
const deepFreeze = v => { if (v && typeof v === "object") { Object.values(v).forEach(deepFreeze); Object.freeze(v); } return v; };
const FORBIDDEN = /took cover|taking cover|take cover|did not fire|didn't fire|failed to fire|held fire|hold fire|ceased fire|chose not to/i;
const explain = (P, tick, unit, extra = {}, evidence) => X.explainUnit(P, { side: 0, tick, unit, ...extra }, evidence);
const cause = (e, code) => e.causes.filter(c => c.cause === code);

test("fixtures parse and carry no historical-run dependency", () => {
  for (const name of ["legacy-lifecycle.json", "reordered-acks.json", "multi-platoon.json", "sparse-missing.json"]) {
    const data = load(name);
    assert.ok(Array.isArray(data.decisions) && data.decisions.length, name);
    assert.ok(!/runs[\\/]|\.7z|E:\\|D:\\/.test(JSON.stringify(data)), `${name} must not reference runs or drives`);
  }
});

test("off-cadence view shows the latest earlier decision, native ticks, and no future ACK", () => {
  const P = X.prepare(deepFreeze(load("legacy-lifecycle.json")));
  const e = explain(P, 9, "u1");
  assert.equal(e.available, true);
  assert.deepEqual([e.view.requestedTick, e.view.decisionTick, e.view.offCadence, e.view.ticksSinceDecision], [9, 6, true, 3]);
  assert.match(e.view.text, /No decision record at tick 9; showing the latest at tick 6/);
  assert.equal(e.commands.length, 1);
  assert.deepEqual([e.commands[0].id, e.commands[0].status, e.commands[0].tickLabel], ["100", "pending", "tick 6"]);
  assert.equal(e.executing.status, "unconfirmed");
  // The tick-12 ACK for proposal 100 must not be visible at tick 11.
  assert.equal(explain(P, 11, "u1").commands[0].ack, null);
  assert.equal(explain(P, 12, "u1").commands[0].ack.tick, 12);
  assert.equal(explain(P, 6, "u1").view.offCadence, false);
});

test("mission, owner, plan and squad are connected, with plan age and a recorded unknown-contact cause", () => {
  const P = X.prepare(load("legacy-lifecycle.json"));
  const e = explain(P, 9, "u1");
  assert.deepEqual([e.ownership.owner, e.ownership.epoch, e.ownership.basis], ["11", "1", "recorded"]);
  assert.deepEqual([e.mission.key, e.mission.kind, e.mission.status], ["m1:1", "raid", "recorded"]);
  assert.deepEqual([e.plan.plan, e.plan.stage, e.plan.recordedAt, e.plan.ageTicks], ["direct", "approach", 0, 9]);
  assert.equal(e.plan.squadBinding.squad, "1");
  assert.match(e.plan.squadBinding.via, /legacy controller numbering/);
  assert.equal(e.plan.targetState, "hidden");
  assert.match(e.plan.text, /only when their text changes/);
  const unknown = cause(e, "unknown_contact");
  assert.equal(unknown.length, 1);
  assert.equal(unknown[0].basis, "recorded");
  assert.equal(unknown[0].source, "platoon_plan.squads[].target_state");
  assert.equal(e.squad.executing, "line");
});

test("a replaced command is marked, and the latest executing order stays honest while its successor is unanswered", () => {
  const P = X.prepare(load("legacy-lifecycle.json"));
  const e12 = explain(P, 12, "u1");
  assert.deepEqual(e12.commands.map(c => [c.id, c.status]), [["100", "accepted"], ["101", "pending"]]);
  assert.deepEqual(e12.commands[0].replacedBy && [e12.commands[0].replacedBy.id, e12.commands[0].replacedBy.tick], ["101", 12]);
  assert.equal(e12.commands[0].replacedBeforeAck, false, "ACK stamped at the replacement tick was processed first");
  assert.equal(e12.executing.id, "100");
  assert.equal(e12.executing.basis, "inferred");
  assert.deepEqual(e12.executing.newerPending, ["101"]);
  assert.match(e12.executing.text, /presumed still current; the engine state itself is not recorded/);
  const e30 = explain(P, 30, "u1");
  assert.equal(e30.executing.id, "101");
  assert.equal(e30.executing.basis, "recorded");
  assert.equal(e30.executing.ackTick, 30);
  assert.equal(e30.latestCommand.summary, "move to (70, 80)");
});

test("aggregate scheduler suppression is never attributed to a unit; an inferred association says so", () => {
  const P = X.prepare(load("legacy-lifecycle.json"));
  const e = explain(P, 24, "u1");
  assert.deepEqual([e.suppression.aggregate.proposed, e.suppression.aggregate.issued, e.suppression.aggregate.suppressed], [1, 0, 1]);
  assert.equal(e.suppression.aggregate.unitAttribution, "unavailable");
  assert.deepEqual(e.suppression.recorded, []);
  assert.equal(e.suppression.inferred.length, 1);
  assert.equal(e.suppression.inferred[0].basis, "inferred");
  assert.match(e.suppression.inferred[0].text, /does not attribute it/);
  assert.equal(explain(P, 12, "u1").suppression.inferred.length, 0, "no suppression, no association");
});

test("an unanswered proposal past its dispatch window is flagged without claiming it failed", () => {
  const data = load("legacy-lifecycle.json");
  data.decisions.at(-1).feedback.commands = [];
  const e = explain(X.prepare(data), 60, "u1");
  const c = e.commands.find(x => x.id === "101");
  assert.equal(c.status, "unacknowledged_window_elapsed");
  const gate = cause(e, "delivery_gate");
  assert.equal(gate.length, 1);
  assert.equal(gate[0].basis, "inferred");
  assert.match(gate[0].text, /may simply be missing/);
  assert.equal(e.executing.id, "100");
  assert.deepEqual(e.executing.newerPending, ["101"]);
});

test("reordered ACKs resolve in issue order; premature, duplicate and conflicting ACKs are flagged", () => {
  const P = X.prepare(load("reordered-acks.json"));
  const e16 = explain(P, 16, "u2");
  const c200 = e16.commands.find(c => c.id === "200"), c201 = e16.commands.find(c => c.id === "201");
  assert.equal(c200.status, "pending", "an ACK stamped at its own issue tick is not an answer");
  assert.deepEqual(c200.anomalies.map(a => a.code), ["ack_not_after_issue"]);
  assert.equal(c201.status, "accepted");
  assert.deepEqual([c200.replacedBy.id, c200.replacedBeforeAck], ["201", true]);
  assert.equal(e16.executing.id, "201");
  assert.equal(e16.executing.basis, "recorded");
  assert.equal(explain(P, 15, "u2").commands.find(c => c.id === "201").ack, null, "ACK from tick 16 is not visible at 15");

  const e20 = explain(P, 20, "u2");
  assert.deepEqual(e20.commands.map(c => [c.id, c.status]), [["200", "accepted"], ["201", "accepted"], ["202", "pending"]]);
  assert.equal(e20.commands[0].ack.tick, 20);
  assert.equal(e20.commands[0].replacedBeforeAck, true, "200 was replaced at tick 14, before its ACK at 20");
  assert.equal(e20.executing.id, "201", "a late ACK for the older order does not make it the newest accepted order");
  assert.deepEqual(e20.executing.newerPending, ["202"]);
  assert.equal(e20.executing.basis, "inferred");

  const e22 = explain(P, 22, "u2");
  assert.equal(e22.executing.status, "stop_accepted");
  assert.equal(e22.executing.id, "202");
  const stopped = cause(e22, "stopped_movement");
  assert.equal(stopped.length, 1);
  assert.match(stopped[0].text, /physical stop is not observed/);

  assert.ok(explain(P, 24, "u2").commands.find(c => c.id === "202").anomalies.some(a => a.code === "duplicate_ack"));
  const e26 = explain(P, 26, "u2"), c201b = e26.commands.find(c => c.id === "201");
  assert.ok(c201b.anomalies.some(a => a.code === "conflicting_later_ack"));
  assert.equal(c201b.ack.accepted, true, "the first answer after issue is kept");
  assert.equal(c201b.ack.tick, 16);
});

test("rejections carry recorded reasons, classified by error code or keyword, and channels do not replace each other", () => {
  const P = X.prepare(load("reordered-acks.json"));
  const e = explain(P, 34, "u2");
  const range = cause(e, "range_refusal"), stale = cause(e, "stale_revision");
  assert.equal(range.length, 1);
  assert.deepEqual([range[0].basis, range[0].classifiedBy, range[0].proposal, range[0].tick], ["recorded", "keyword", "203", 34]);
  assert.deepEqual([stale[0].basis, stale[0].classifiedBy, stale[0].proposal], ["recorded", "error_code", "204"]);
  const c203 = e.commands.find(c => c.id === "203"), c204 = e.commands.find(c => c.id === "204");
  assert.equal(c203.channel, "fire_target");
  assert.equal(c203.replacedBy, null, "a later move does not replace a fire-target preference");
  assert.equal(c204.replacedBy, null);
  assert.equal(e.fireTarget.status, "unconfirmed");
  assert.equal(e.executing.id, "202");
  assert.deepEqual(e.executing.newerRejected.map(r => r.id), ["204"]);
  assert.equal(e.executing.basis, "inferred");
});

test("reason classification is explicit about exact codes, keywords and unknown text", () => {
  assert.deepEqual(X.classifyReason("StaleRevision"), [{ cause: "stale_revision", classifiedBy: "error_code" }]);
  assert.deepEqual(X.classifyReason("NotOwner"), [{ cause: "ownership_changed", classifiedBy: "error_code" }]);
  assert.deepEqual(X.classifyReason("target outside weapon range"), [{ cause: "range_refusal", classifiedBy: "keyword" }]);
  assert.deepEqual(X.classifyReason("weapon arc blocked"), [{ cause: "arc_refusal", classifiedBy: "keyword" }]);
  assert.deepEqual(X.classifyReason("something novel"), []);
  assert.deepEqual(X.classifyReason(null), []);
  assert.deepEqual(X.classifyReason("   "), []);
});

test("an unclassified or empty rejection reason is reported as such, never guessed", () => {
  const data = load("reordered-acks.json");
  data.decisions.find(d => d.tick === 34).feedback.commands = [{ proposal: "203", accepted: false, reason: "novel adapter text" }, { proposal: "204", accepted: false }];
  const e = explain(X.prepare(data), 34, "u2");
  assert.deepEqual(cause(e, "rejected_unclassified").map(c => c.proposal), ["203"]);
  assert.deepEqual(cause(e, "rejected_no_reason").map(c => c.proposal), ["204"]);
  assert.match(cause(e, "rejected_no_reason")[0].text, /no reason recorded/);
});

test("multiple platoons keep their own mission, plan, squad row and counts even with the same local squad id", () => {
  const P = X.prepare(load("multi-platoon.json"));
  const ua = explain(P, 0, "ua"), ub = explain(P, 0, "ub");
  assert.deepEqual([ua.platoon, ua.assignment.state, ua.ownership.owner, ua.mission.key], ["p-raid", "assigned", "501", "m-r:1"]);
  assert.deepEqual([ub.platoon, ub.ownership.owner, ub.mission.key], ["p-def", "731", "m-d:1"]);
  assert.deepEqual([ua.plan.plan, ua.plan.squadRow.role, ua.plan.squadRow.target], ["pincer", "main", "e5"]);
  assert.deepEqual([ub.plan.plan, ub.plan.squadRow.role, ub.plan.squadRow.target], ["screen", "screen", null]);
  assert.equal(ua.plan.squadBinding.via, "squad_owners");
  assert.equal(cause(ua, "unknown_contact")[0].basis, "recorded");
  assert.equal(cause(ub, "unknown_contact").length, 0);
  const fw = cause(ua, "formation_wait");
  assert.ok(fw.length >= 1 && fw.every(c => c.basis === "recorded"), "rationale/squad-report formation waits are recorded, not inferred");
  assert.ok(fw.some(c => c.source === "platoon_plan.rationale"));
  const redirect = cause(ua, "destination_redirected");
  assert.equal(redirect.length, 1);
  assert.match(redirect[0].text, /\(100, 100\) to \(90, 120\).*enemy unit e5/);
  assert.equal(ua.commands.length, 1, "the aggregate root repeats the child command; it is counted once");
  assert.equal(ua.commands[0].platoon, "p-raid");
  const uc = explain(P, 0, "uc");
  assert.equal(uc.assignment.state, "reserve");
  assert.equal(cause(uc, "no_platoon_mission").length, 1);
  assert.equal(uc.mission.status, "unavailable");
  assert.equal(uc.commands.length, 0);
});

test("shared-fire, terrain-refusal and per-platoon suppression records are recorded; range numbers are only an association", () => {
  const P = X.prepare(load("multi-platoon.json"));
  const ua = explain(P, 10, "ua"), ud = explain(P, 10, "ud"), ub = explain(P, 10, "ub");
  assert.equal(ua.commands[0].ack.tick, 10, "ACK duplicated in root and child is one answer");
  assert.deepEqual(ua.commands[0].anomalies, []);
  assert.equal(ua.executing.basis, "recorded");
  const held = cause(ua, "shared_target");
  assert.equal(held[0].reason, "approach_held");
  assert.ok(cause(ua, "formation_wait").some(c => c.source === "shared_fire_selection.units[]" && c.basis === "recorded"));
  assert.equal(ud.suppression.recorded.length, 1);
  assert.deepEqual([ud.suppression.recorded[0].source, ud.suppression.recorded[0].basis], ["shared_fire_target", "recorded"]);
  assert.ok(cause(ud, "delivery_gate").some(c => c.basis === "recorded" && c.source === "shared_fire_target.delivery"));
  const range = cause(ud, "range_refusal");
  assert.equal(range.length, 1);
  assert.equal(range[0].basis, "inferred");
  assert.match(range[0].text, /150 away against range 70.*not/);
  assert.deepEqual(ud.commands.map(c => [c.id, c.channel, c.status]), [["301", "fire_target", "pending"]]);
  assert.equal(ud.suppression.aggregate.suppressed, 1);
  assert.equal(ub.suppression.aggregate.suppressed, 0, "each platoon reports its own counts");
  assert.equal(cause(ub, "stopped_movement")[0].basis, "recorded");
  assert.ok(ub.suppression.recorded.some(r => r.source === "terrain_refusal"));
  assert.ok(cause(ub, "delivery_gate").some(c => c.source === "terrain_refusal.gated"));
});

test("transfers, replaced missions and stale revisions are separated into recorded and inferred", () => {
  const P = X.prepare(load("multi-platoon.json"));
  const ud = explain(P, 20, "ud"), ua = explain(P, 20, "ua"), ub = explain(P, 20, "ub");
  assert.deepEqual([ud.platoon, ud.ownership.owner, ud.ownership.epoch, ud.mission.key], ["p-def", "731", "8", "m-d:1"]);
  const c301 = ud.commands.find(c => c.id === "301");
  assert.deepEqual([c301.ownerRelation, c301.status, c301.platoon], ["previous_owner", "accepted", "p-raid"]);
  const moved = cause(ud, "ownership_changed");
  assert.equal(moved.length, 1);
  assert.equal(moved[0].basis, "recorded");
  assert.match(moved[0].text, /controller 501 epoch 7.*controller 731 epoch 8/);

  assert.equal(ua.mission.key, "m-r:2");
  assert.equal(ua.commands[0].missionRelation, "earlier_revision");
  assert.equal(ua.plan.status, "unavailable");
  assert.match(ua.plan.reason, /No platoon_plan event is recorded for mission m-r:2/);
  const staleInferred = cause(ua, "stale_revision").filter(c => c.basis === "inferred");
  assert.ok(staleInferred.some(c => c.source === "issued[].mission vs mission"));
  assert.ok(staleInferred.some(c => c.source === "platoon_plan.mission"), "the older plan is not applied to the new revision");
  const acks = ua.missionAcks;
  assert.deepEqual(acks.map(a => [a.proposed, a.result, a.relation]), [["m-r:2", "accepted", "current_revision"], ["m-r:1", "rejected", "earlier_revision"]]);
  assert.ok(cause(ua, "stale_revision").some(c => c.basis === "recorded" && c.classifiedBy === "error_code" && c.source === "order_acks[]"));

  const reject = cause(ub, "unknown_contact");
  assert.equal(reject.length, 1);
  assert.deepEqual([reject[0].basis, reject[0].classifiedBy, reject[0].proposal, reject[0].tick], ["recorded", "error_code", "310", 20]);
});

test("explainPlatoons gives one consistent view of simultaneous platoons and the reserve", () => {
  const P = X.prepare(load("multi-platoon.json"));
  const at10 = X.explainPlatoons(P, { side: 0, tick: 10 });
  assert.deepEqual(at10.platoons.map(p => [p.id, p.units.map(u => u.unit)]), [["p-raid", ["ua", "ud"]], ["p-def", ["ub"]]]);
  assert.deepEqual(at10.reserve.map(r => r.unit), ["uc"]);
  assert.deepEqual(at10.platoons.map(p => p.mission.key), ["m-r:1", "m-d:1"]);
  assert.deepEqual(at10.platoons.map(p => p.suppression.suppressed), [1, 0]);
  const at20 = X.explainPlatoons(P, { side: 0, tick: 20 });
  assert.deepEqual(at20.platoons.map(p => [p.id, p.units.map(u => u.unit)]), [["p-raid", ["ua"]], ["p-def", ["ub", "ud"]]]);
  // The platoon summary and the unit explanation agree.
  const ud = explain(P, 20, "ud"), listed = at20.platoons[1].units.find(u => u.unit === "ud");
  assert.equal(listed.latestCommand.id, ud.latestCommand.id);
  assert.equal(listed.executing, ud.executing.status);
  assert.equal(X.explainPlatoons(P, { side: 0, tick: 5 }).decisionTick, 0);
  assert.equal(X.explainPlatoons(P, { side: 1, tick: 5 }).available, false);
});

test("missing records stay explicitly unavailable and never throw", () => {
  const P = X.prepare(load("sparse-missing.json"));
  assert.ok(P.sides[0].diagnostics.length === 0);
  assert.deepEqual(P.diagnostics, [{ code: "skipped_invalid_decision_records", count: 1 }]);
  const early = explain(P, 10, "u9");
  assert.equal(early.available, false);
  assert.equal(early.view.status, "unavailable");
  assert.match(early.view.reason, /No decision record exists at or before tick 10/);
  assert.equal(early.observed.launch.status, "unavailable");
  const e = explain(P, 50, "u9");
  assert.equal(e.available, true);
  for (const section of ["mission", "ownership", "plan"]) assert.equal(e[section].status, "unavailable", section);
  assert.equal(e.suppression.aggregate.status, "unavailable");
  assert.equal(e.commands[0].status, "pending");
  assert.equal(e.commands[0].validUntil, null);
  assert.equal(e.commands[0].ack, null);
  assert.equal(e.executing.status, "unconfirmed");
  assert.ok(e.missing.some(m => m.section === "ownership") && e.missing.some(m => m.section === "launch"));
  // An ACK for a never-issued proposal does not become anyone's answer.
  assert.equal(explain(P, 60, "u9").commands[0].ack, null);
  const nobody = explain(P, 60, "nobody");
  assert.deepEqual([nobody.commands, nobody.latestCommand, nobody.executing.status], [[], null, "none_recorded"]);
  for (const bad of [{ side: 0, tick: -1, unit: "u9" }, { side: 0, tick: 1.5, unit: "u9" }, { side: 0, tick: 5 }, null, undefined]) {
    const r = X.explainUnit(P, bad);
    assert.equal(r.available, false);
    assert.equal(r.view.status, "unavailable");
  }
  assert.equal(X.prepare(null).diagnostics[0].code, "no_decision_records");
  assert.equal(X.explainUnit(X.prepare({}), { side: 0, tick: 3, unit: "x" }).available, false);
});

test("orders, launches, observed damage and aim are separate; nothing infers cover or silence", () => {
  const P = X.prepare(load("legacy-lifecycle.json"));
  const none = explain(P, 30, "u1");
  assert.equal(none.observed.launch.status, "unavailable");
  assert.equal(none.observed.damage.status, "unavailable");
  assert.equal(none.observed.aim.status, "unavailable");
  assert.equal(none.observed.cover.status, "unavailable");
  assert.match(none.cautions[0], /not evidence of movement, cover or silence/);

  const idle = explain(P, 30, "u1", {}, { launch: { counts: [0], total: 0, lastTick: null }, damage: { lastTick: null, amount: null } });
  assert.equal(idle.observed.launch.status, "recorded");
  assert.equal(idle.observed.launch.lastIncreaseTick, null);
  assert.match(idle.observed.launch.text, /no increase was seen between sampled frames.*not a statement about intent/);
  assert.match(idle.observed.damage.text, /No HP loss was seen between sampled frames/);

  const fired = explain(P, 30, "u1", {}, { launch: { counts: [2, 1], total: 3, lastTick: 26 }, damage: { lastTick: 27, amount: 120.04 } });
  assert.equal(fired.observed.launch.lastIncreaseTickLabel, "tick 26");
  assert.match(fired.observed.damage.text, /Net observed HP loss of 120 at tick 27.*not an attributed hit/);
  // The order block is unchanged by the evidence supplied.
  assert.deepEqual(fired.commands, none.commands);
  assert.deepEqual(fired.executing, none.executing);
  // A stop order with sampled launches is still not described as anything about firing or cover.
  const stop = explain(X.prepare(load("reordered-acks.json")), 22, "u2", {}, { launch: { counts: [4], total: 4, lastTick: 21 } });
  assert.equal(stop.executing.status, "stop_accepted");
  assert.equal(stop.observed.launch.lastIncreaseTick, 21);
});

test("no explanation, row or fixture text asserts cover-taking or not firing", () => {
  const evidences = [undefined, { launch: { counts: [0], total: 0, lastTick: null }, damage: { lastTick: null } },
    { launch: { counts: [1], total: 1, lastTick: 3 }, damage: { lastTick: 3, amount: 5 } }];
  let scanned = 0;
  for (const name of ["legacy-lifecycle.json", "reordered-acks.json", "multi-platoon.json", "sparse-missing.json"]) {
    const data = load(name), P = X.prepare(data);
    const units = new Set(["u1", "u2", "u9", "ua", "ub", "uc", "ud", "ghost"]);
    for (const tick of [0, 3, 6, 9, 10, 12, 16, 20, 22, 24, 26, 30, 34, 50, 60, 70, 500]) for (const unit of units) for (const evidence of evidences) {
      const e = explain(P, tick, unit, {}, evidence), json = JSON.stringify([e, X.rows(e)]);
      assert.ok(!FORBIDDEN.test(json), `${name} ${unit}@${tick}: ${json.match(FORBIDDEN)}`);
      scanned++;
    }
    for (const tick of [0, 10, 20]) assert.ok(!FORBIDDEN.test(JSON.stringify(X.explainPlatoons(P, { side: 0, tick }))));
  }
  assert.ok(scanned > 1000);
});

test("display rows always show a basis and a native tick, and separate recorded, inferred and unavailable", () => {
  const P = X.prepare(load("multi-platoon.json"));
  const ex = explain(P, 10, "ud", {}, { launch: { counts: [1], total: 1, lastTick: 8 } });
  const rows = X.rows(ex);
  assert.ok(rows.length > 8);
  for (const r of rows) {
    assert.ok(["recorded", "inferred", "unavailable"].includes(r.basis), `${r.section}: ${r.basis}`);
    assert.match(r.tickLabel, /^tick \d+$|^tick unavailable$/);
    assert.equal(typeof r.text, "string");
    assert.ok(r.text.length > 0);
  }
  const bases = new Set(rows.map(r => r.basis));
  assert.deepEqual([...bases].sort(), ["inferred", "recorded", "unavailable"]);
  assert.ok(rows.some(r => r.section === "command" && /Proposal 301/.test(r.text) && r.tickLabel === "tick 10"));
  assert.ok(rows.some(r => r.section === "aim" && r.basis === "unavailable"));
  assert.ok(rows.some(r => r.section === "cause:range_refusal" && r.basis === "inferred"));
  assert.deepEqual(X.rows(null).map(r => r.basis), ["unavailable"]);
  const empty = X.rows(explain(P, 0, "ud"));
  assert.ok(empty.length > 0);
});

test("explanations are deterministic, input-order independent and never mutate the recording", () => {
  const frozen = deepFreeze(load("multi-platoon.json"));
  const before = JSON.stringify(frozen);
  const forward = X.prepare(frozen);
  const shuffled = load("multi-platoon.json");
  shuffled.decisions.reverse();
  const backward = X.prepare(shuffled);
  for (const tick of [0, 4, 10, 15, 20]) for (const unit of ["ua", "ub", "uc", "ud"]) {
    assert.deepEqual(explain(forward, tick, unit), explain(backward, tick, unit), `${unit}@${tick}`);
    assert.deepEqual(explain(forward, tick, unit), explain(forward, tick, unit));
  }
  assert.deepEqual(X.explainPlatoons(forward, { side: 0, tick: 10 }), X.explainPlatoons(backward, { side: 0, tick: 10 }));
  assert.equal(JSON.stringify(frozen), before);
});

test("u64 proposal ids order exactly, beyond double precision", () => {
  const issue = (id, x) => ({ id, owner: "11", epoch: 1, command: { kind: "combat_intent", unit: "big", destination: { x, z: 0 } } });
  const data = { decisions: [
    { schema_version: 1, tick: 4, side: 0, issued: [issue("18446744073709551611", 2), issue("18446744073709551610", 1), issue("9007199254740993", 3), issue("9007199254740992", 4)] },
    { schema_version: 1, tick: 8, side: 0, feedback: { commands: [{ proposal: "18446744073709551611", accepted: true }] } }] };
  const e = explain(X.prepare(data), 8, "big");
  assert.deepEqual(e.commands.map(c => c.id), ["9007199254740992", "9007199254740993", "18446744073709551610", "18446744073709551611"]);
  assert.equal(e.executing.id, "18446744073709551611");
  assert.deepEqual(e.commands.slice(0, 3).map(c => c.replacedBy.id), ["9007199254740993", "18446744073709551610", "18446744073709551611"]);
});

test("sides are isolated: the other brain's commands are never explained", () => {
  const data = load("legacy-lifecycle.json");
  const P = X.prepare(data);
  assert.equal(X.explainUnit(P, { side: 1, tick: 30, unit: "u1" }).available, false);
  const mixed = load("legacy-lifecycle.json");
  mixed.decisions.push({ schema_version: 1, tick: 7, side: 1, issued: [{ id: "555", owner: "11", epoch: 1, command: { kind: "cancel_orders", unit: "u1" } }] });
  const e = explain(X.prepare(mixed), 30, "u1");
  assert.deepEqual(e.commands.map(c => c.id), ["100", "101"]);
  // An event stamped for the other side inside this side's record is ignored, not explained.
  const stamped = load("legacy-lifecycle.json");
  stamped.decisions.find(d => d.tick === 12).events.push({ tier: "unit", event: "shared_fire_target", unit: "u1", side: 1,
    detail: JSON.stringify({ focus: "e1", request: "set", delivery: "suppressed" }) });
  const s = explain(X.prepare(stamped), 30, "u1");
  assert.deepEqual(s.suppression.recorded, []);
  assert.equal(cause(s, "delivery_gate").length, 0);
});
