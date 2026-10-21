"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const M = require("./model.js");

test("witnessed kills appear only after this side receives the legal observation", () => {
  const data = fixture();
  data.decisions.find(d => d.side === 0 && d.tick === 12).feedback = {
    destructions: [{ victim: "9007199254740993", tick: 5, role: "combat", position: { x: 30, z: 40 } }]
  };
  const prepared = M.prepare(data);
  const observed = tick => M.snapshot(prepared, tick, "side0").events.filter(e => e.event === "witnessed_destruction");
  assert.equal(observed(11).length, 0, "a delayed report must not backdate knowledge");
  assert.equal(observed(12).length, 1);
  assert.equal(observed(12)[0].unit, "9007199254740993");
  assert.match(observed(12)[0].detail, /event tick 5/);
  assert.equal(M.snapshot(prepared, 20, "side1").events.filter(e => e.event === "witnessed_destruction").length, 0);
});

test("a reached rally does not imply the withdrawal survival gate passed", () => {
  const reached = { mission: "withdraw", success: true, surviving_units: 1 };
  const failedSurvival = M.withdrawalSurvival(reached, 6);
  assert.equal(failedSurvival.passed, false);
  assert.equal(failedSurvival.surviving, 1);
  assert.equal(failedSurvival.initial, 6);
  assert.equal(M.withdrawalSurvival({ ...reached, surviving_units: 5 }, 6).passed, true);
  assert.equal(M.withdrawalSurvival(reached, 0), null, "missing initial force cannot establish survival");
  assert.equal(M.withdrawalSurvival({ mission: "raid", surviving_units: 1 }, 6), null);
});

test("arrival wording uses the requested Reach area rather than travel authority", () => {
  const mission = { deadline: 900, region: { center: { x: 1000, z: 1000 }, radius: 2100 }, success: { kind: "reach", region: { center: { x: 390, z: 650 }, radius: 64 } } };
  const text = M.objectiveText(mission);
  assert.match(text, /radius 64/);
  assert.doesNotMatch(text, /2100/);
  assert.match(text, /tick 900/);
});

test("mission objective wording distinguishes asset survival, destruction and area control", () => {
  assert.equal(M.objectiveText({ kind: "defend", deadline: 20, success: { kind: "protect_until", target: "9007199254740993", tick: 20 } }), "Protect unit 9007199254740993 through tick 20");
  assert.equal(M.objectiveText({ kind: "raid", deadline: 20, success: { kind: "destroy", target: "9007199254740993" } }), "Destroy unit 9007199254740993 by tick 20");
  assert.equal(M.objectiveText({ success: { kind: "occupy_until", tick: 20 } }), "Maintain uncontested control through tick 20");
});

const big = "18446744073709551614";
function unit(id, side) { return { id, side, definition: "ranger", position: { x: 10, z: 20 }, health: 50, max_health: 100, active: true, heading: 0, weapon_heading: null, role: "combat", range: 100 }; }
function fixture() {
  const own = unit(big, 0), enemy = unit("enemy", 1);
  const frame = tick => ({ tick, actors: [{ side: 0, units: [own], contacts: [{ id: "enemy", position: { x: 30, z: 40 }, identity: null, health_fraction: null, visibility: tick ? "remembered" : "radar", age_seconds: tick / 30, position_error: 12 }], resources: { metal: 10, energy: 20 } }, { side: 1, units: [enemy], contacts: [], resources: { metal: 90, energy: 100 } }], referee: { units: [own, enemy] } });
  const mission = { id: "1", revision: 1, kind: "hold", region: { center: { x: 10, z: 20 }, radius: 50 }, rally: { x: 4, z: 5 } };
  return { schema_version: 1, name: "<script>recorded</script>", ticks_per_second: 30, map_size: { x: 100, z: 100 }, final_tick: 20, sample_stride: 10, verified_ticks: 21, frames: [frame(0), frame(10), frame(20)], summary: { outcomes: [{ side: 0, success: true }] }, decisions: [
    { tick: 0, side: 0, mission, ownership: [{ unit: big, owner: "3", epoch: 1 }], events: [{ tier: "strategy", event: "directive", detail: "<img onerror=alert(1)>" }], issued: [{ id: "9007199254740993", owner: "3", epoch: 1, command: { kind: "combat_intent", unit: big, destination: { x: 50, z: 60 } } }], squads: [], reports: [] },
    { tick: 0, side: 1, mission: { ...mission, kind: "raid" }, ownership: [{ unit: "enemy", owner: "11", epoch: 1 }], events: [{ tier: "operations", event: "secret", detail: "opponent only" }], issued: [] },
    { tick: 12, side: 0, mission, ownership: [{ unit: big, owner: "11", epoch: 2 }], events: [{ tier: "quartermaster", event: "handoff", unit: big, detail: "delivery" }], squads: [{ squad: "1", requested: "line", accepted: "hold", executing: "hold", quality: 0.75 }], reports: [{ mission: { id: "1", revision: 1 }, status: "active", terminal_reason: null }], issued: [] },
    { tick: 20, side: 0, mission: { ...mission, revision: 2 }, ownership: [{ unit: big, owner: "11", epoch: 2 }], reports: [{ mission: { id: "1", revision: 2 }, status: "failed", terminal_reason: "deadline_exceeded" }], events: [{ tier: "platoon", event: "mission_report", detail: "failed" }], issued: [] }
  ] };
}

function launchFixture() {
  const data = fixture();
  data.final_tick = 30;
  data.frames = [0, 10, 20, 30].map(tick => {
    const own = { ...unit(big, 0), shots_fired: tick < 10 ? [0, 0] : tick < 20 ? [0, 2] : [1, 2] };
    const enemy = { ...unit("enemy", 1), shots_fired: tick < 10 ? [0] : [9] };
    return { tick, actors: [{ side: 0, units: [own], contacts: [{ id: "enemy", position: enemy.position, visibility: "line_of_sight", shots_fired: [999], launches: { total: 999, recent: true } }] },
      { side: 1, units: [enemy], contacts: [] }], referee: { units: [own, enemy] } };
  });
  return data;
}

test("weapon launches use recorded counters without anticipating the next sampled frame", () => {
  const p = M.prepare(launchFixture());
  const evidence = tick => M.select(M.snapshot(p, tick, "side0"), { kind: "unit", id: big }).launches;
  assert.deepEqual(evidence(0), { counts: [0, 0], total: 0, lastTick: null, recent: false });
  assert.deepEqual(evidence(9), { counts: [0, 0], total: 0, lastTick: null, recent: false });
  assert.deepEqual(evidence(10), { counts: [0, 2], total: 2, lastTick: 10, recent: true });
  assert.equal(evidence(16).recent, true);
  assert.equal(evidence(17).recent, false, "a sparse world frame must not keep flashing until the next frame");
  assert.deepEqual(evidence(20), { counts: [1, 2], total: 3, lastTick: 20, recent: true });
  assert.equal(evidence(30).recent, false, "unchanged counters must not flash");
  assert.deepEqual(evidence(9), { counts: [0, 0], total: 0, lastTick: null, recent: false }, "backward seeks restore preceding evidence");
  assert.deepEqual(evidence(10), { counts: [0, 2], total: 2, lastTick: 10, recent: true }, "forward seeks give the same flash without playback state");
});

test("legacy recordings and newly available counters do not infer launch events", () => {
  const data = launchFixture();
  delete data.frames[0].actors[0].units[0].shots_fired;
  const p = M.prepare(data);
  const first = M.select(M.snapshot(p, 0, "side0"), { kind: "unit", id: big }).launches;
  assert.deepEqual(first, { counts: null, total: null, lastTick: null, recent: false });
  const later = M.select(M.snapshot(p, 10, "side0"), { kind: "unit", id: big }).launches;
  assert.deepEqual(later, { counts: [0, 2], total: 2, lastTick: null, recent: false }, "a first positive sample is not a recorded increase");
  data.frames[0].actors[0].units[0].shots_fired = [];
  assert.deepEqual(M.select(M.snapshot(M.prepare(data), 0, "side0"), { kind: "unit", id: big }).launches,
    { counts: [], total: 0, lastTick: null, recent: false }, "a unit with no weapons has a recorded zero");
});

test("actor launch evidence never borrows referee or opponent counters and contacts remain redacted", () => {
  const data = launchFixture();
  data.frames[1].referee.units = data.frames[1].referee.units.map(value => ({ ...value, shots_fired: value.side === 0 ? [500, 500] : [99] }));
  const p = M.prepare(data), actor = M.snapshot(p, 10, "side0");
  assert.equal(M.select(actor, { kind: "unit", id: big }).launches.total, 2);
  assert.equal(M.select(actor, { kind: "unit", id: "enemy" }), null);
  assert.equal("enemy" in actor.launches, false);
  const contact = M.select(actor, { kind: "contact", id: "enemy" });
  assert.equal(contact.launches, null);
  assert.equal("shots_fired" in contact.item, false);
  assert.equal("launches" in contact.item, false);
  assert.equal(M.select(M.snapshot(p, 10, "side1"), { kind: "unit", id: "enemy" }).launches.total, 9);
  const referee = M.snapshot(p, 10, "referee", 0);
  assert.equal(M.select(referee, { kind: "unit", id: big }).launches.total, 1000);
  assert.equal(M.select(referee, { kind: "unit", id: "enemy" }).launches.total, 99);
  assert.equal(M.select(referee, { kind: "unit", id: "enemy" }).launches.recent, true);
});

test("initial positive counters, counter resets, and changed weapon slots do not invent launch flashes", () => {
  const data = launchFixture();
  for (const [index, counts] of [[0, [4]], [1, [2]], [2, [3, 1]], [3, [3, 1]]]) {
    data.frames[index].actors[0].units[0].shots_fired = counts;
  }
  const p = M.prepare(data);
  for (const tick of [0, 10, 20, 30]) {
    const selected = M.select(M.snapshot(p, tick, "side0"), { kind: "unit", id: big });
    assert.equal(selected.launches.recent, false, `no comparable recorded increase at tick ${tick}`);
    assert.equal(selected.launches.lastTick, null);
  }
});

test("binary time lookup uses preceding sampled frame and exact decision tick", () => {
  const p = M.prepare(fixture());
  assert.equal(M.snapshot(p, 12, "side0", 0).frame.tick, 10);
  assert.equal(M.snapshot(p, -10, "side0", 0).tick, 0);
  assert.equal(M.snapshot(p, 200, "side0", 0).tick, 20);
  assert.equal(M.snapshot(p, 12, "side0", 0).hierarchy.squads[0].units[0].id, big);
});
test("actor view has own units and redacted contacts, never referee summaries or opponent decisions", () => {
  const s = M.snapshot(M.prepare(fixture()), 20, "side0", 1);
  assert.equal(s.side, 0);
  assert.equal(s.units.length, 1);
  assert.equal(s.contacts[0].identity, null);
  assert.equal(s.contacts[0].health_fraction, null);
  assert.equal(s.contacts[0].visibility, "remembered");
  assert.equal("definition" in s.contacts[0], false);
  assert.equal(s.summary, null);
  assert.ok(s.events.every(e => e.side === 0));
  assert.equal(s.events.some(e => e.event === "secret"), false);
});
test("referee shows both units and explicit selected brain, summaries only at final tick", () => {
  const p = M.prepare(fixture());
  assert.equal(M.snapshot(p, 10, "referee", 1).units.length, 2);
  assert.equal(M.snapshot(p, 10, "referee", 1).mission.kind, "raid");
  assert.equal(M.snapshot(p, 10, "referee", 1).summary, null);
  assert.equal(M.snapshot(p, 20, "referee", 1).summary.outcomes[0].success, true);
});
test("backward scrub restores membership, mission revision, terminal reason and event boundary", () => {
  const p = M.prepare(fixture());
  const end = M.snapshot(p, 20, "side0", 0);
  assert.equal(end.report.terminal_reason, "deadline_exceeded");
  assert.equal(end.mission.revision, 2);
  const start = M.snapshot(p, 0, "side0", 0);
  assert.equal(start.hierarchy.quartermaster.units[0].id, big);
  assert.equal(start.hierarchy.squads.length, 0);
  assert.equal(start.report, null);
  assert.equal(start.mission.revision, 1);
  assert.ok(start.events.every(e => e.tick === 0));
});
test("selection cannot leak units hidden by side switch; contact remains unknown", () => {
  const p = M.prepare(fixture());
  const actor = M.snapshot(p, 10, "side0", 0);
  assert.equal(M.select(actor, { kind: "unit", id: "enemy" }), null);
  assert.equal(M.select(actor, { kind: "contact", id: "enemy" }).item.identity, null);
  assert.equal(M.select(actor, { kind: "contact", id: "enemy" }).command, null);
  assert.equal(M.reconcileSelection({ kind: "unit", id: big }, "side0:0", "side1:1", actor), null);
  assert.equal(M.select(M.snapshot(p, 0, "side1", 1), { kind: "unit", id: big }), null);
});
test("large identifiers remain exact and latest command never comes from the future", () => {
  const data = fixture();
  data.decisions[2].issued = [{ id: "9007199254740995", owner: "11", epoch: 2, command: { kind: "cancel_orders", unit: big } }];
  const p = M.prepare(data);
  const a = M.select(M.snapshot(p, 0, "side0", 0), { kind: "unit", id: big });
  assert.equal(a.item.id, big);
  assert.equal(a.command.id, "9007199254740993");
  assert.equal(a.command.tick, 0);
  assert.equal(M.select(M.snapshot(p, 12, "side0", 0), { kind: "unit", id: big }).command.command.kind, "cancel_orders");
});
test("event filtering is side/time bounded and retains recorded text as plain data", () => {
  const s = M.snapshot(M.prepare(fixture()), 12, "side0", 0);
  assert.equal(M.filterEvents(s.events, "quartermaster", "delivery").length, 1);
  assert.equal(M.filterEvents(s.events, "all", "OPPONENT").length, 0);
  assert.equal(s.events[0].detail, "<img onerror=alert(1)>");
});
test("sparse records preserve reports for current mission but never inherit previous revision's terminal state", () => {
  const data = fixture();
  data.decisions.push({ tick: 15, side: 0, mission: { ...data.decisions[0].mission, revision: 3 }, reports: [], ownership: [{ unit: big, owner: "11", epoch: 2 }], issued: [], events: [] });
  assert.equal(M.snapshot(M.prepare(data), 16, "side0", 0).report, null);
});
test("presentation snapshots contain no hidden world or future decision references", () => {
  const data = fixture();
  data.frames[0].referee.units[1].definition = "HIDDEN-DEFINITION";
  data.decisions[3].mission.kind = "FUTURE-MISSION";
  const serialized = JSON.stringify(M.snapshot(M.prepare(data), 0, "side0", 0));
  assert.equal(serialized.includes("HIDDEN-DEFINITION"), false);
  assert.equal(serialized.includes("FUTURE-MISSION"), false);
});
test("generic accepted commands are not mislabeled as production queue acceptance", () => {
  const data = fixture();
  data.decisions[2].feedback = { commands: [{ proposal: "9007199254740993", accepted: true, reason: null }] };
  const p = M.prepare(data), s = M.snapshot(p, 12, "side0", 0);
  assert.equal(s.events.at(-1).event, "command_accepted");
  assert.equal(M.select(s, { kind: "unit", id: big }).result.accepted, true);
  assert.equal(M.select(M.snapshot(p, 0, "side0", 0), { kind: "unit", id: big }).result, null);
});

const platoonPlan = (mission, squadId = "18446744073709551614") => ({
  mission: { id: mission.id, revision: mission.revision }, plan: "pincer", stage: "approach",
  started: 4, stage_started: 8, requested: "screen", pending: "regroup",
  squads: [{ squad: squadId, role: "left_wing", anchor: { x: 12, z: 34 }, target: "18446744073709551613", target_state: "visible", mode: "aggressive", units: 2 }],
  rationale: "Keep pressure on the disclosed target."
});
function addPlanEvent(record, detail, event = "platoon_plan") {
  record.events ||= [];
  record.events.push({ tier: "platoon", event, detail: typeof detail === "string" ? detail : JSON.stringify(detail) });
}

test("platoon plan history follows scrub time and active mission revision", () => {
  const data = fixture();
  const active = data.decisions[0].mission;
  addPlanEvent(data.decisions[0], platoonPlan(active));
  addPlanEvent(data.decisions[2], { ...platoonPlan(active), stage: "engage" });
  data.decisions.push({ tick: 15, side: 0, mission: { ...active, revision: 2 }, reports: [], ownership: [], issued: [], events: [] });
  addPlanEvent(data.decisions.at(-1), platoonPlan({ ...active, revision: 2 }));
  const prepared = M.prepare(data);
  assert.equal(M.snapshot(prepared, 0, "side0", 0).platoonPlan.stage, "approach");
  assert.equal(M.snapshot(prepared, 12, "side0", 0).platoonPlan.stage, "engage");
  assert.equal(M.snapshot(prepared, 14, "side0", 0).platoonPlan.mission.revision, 1);
  assert.equal(M.snapshot(prepared, 15, "side0", 0).platoonPlan.mission.revision, 2);
  assert.equal(M.snapshot(prepared, 12, "side0", 0).platoonPlan.stage, "engage");
});

test("platoon plan is selected only from the active side and same mission revision", () => {
  const data = fixture();
  const mission = data.decisions[0].mission;
  addPlanEvent(data.decisions[1], platoonPlan(mission)); // Opponent side, matching mission key.
  addPlanEvent(data.decisions[0], platoonPlan({ ...mission, revision: 99 })); // Own side, stale/future revision.
  const state = M.snapshot(M.prepare(data), 12, "side0", 0);
  assert.equal(state.platoonPlan, null);
  const side1 = M.snapshot(M.prepare(data), 0, "side1", 1);
  assert.equal(side1.platoonPlan.plan, "pincer");
});

test("malformed and legacy platoon-plan details are ignored", () => {
  const data = fixture();
  const mission = data.decisions[0].mission;
  addPlanEvent(data.decisions[0], "not json");
  addPlanEvent(data.decisions[0], { ...platoonPlan(mission), squads: [{ squad: 1, role: "left_wing" }] });
  addPlanEvent(data.decisions[0], { ...platoonPlan(mission), mission: { id: 1, revision: 1 } });
  const state = M.snapshot(M.prepare(data), 0, "side0", 0);
  assert.equal(state.platoonPlan, null);
});

test("platoon report preserves large squad, target, and unit ID strings exactly", () => {
  const data = fixture();
  const mission = data.decisions[0].mission;
  addPlanEvent(data.decisions[0], platoonPlan(mission));
  const plan = M.snapshot(M.prepare(data), 0, "side0", 0).platoonPlan;
  assert.equal(plan.squads[0].squad, "18446744073709551614");
  assert.equal(plan.squads[0].target, "18446744073709551613");
  assert.equal(plan.squads[0].units, 2);
});

test("actual native platoon-plan event excerpt parses numeric squad unit counts", () => {
  const data = fixture();
  addPlanEvent(data.decisions[0], `{"mission":{"id":"1","revision":1},"pending":null,"plan":"pincer","rationale":"requested: fixed plan; stage Staging","requested":"pincer","squads":[{"anchor":{"x":588.0140380859375,"z":261.5142822265625},"mode":"hold","role":"fix","squad":"1","target":"4294967306","target_state":"live","units":2},{"anchor":{"x":717.745849609375,"z":462.9929504394531},"mode":"hold","role":"flank_left","squad":"2","target":"4294967306","target_state":"live","units":2},{"anchor":{"x":722.265380859375,"z":63.018470764160156},"mode":"hold","role":"flank_right","squad":"3","target":"4294967306","target_state":"live","units":2}],"stage":"staging","stage_started":0,"started":0}`);
  const plan = M.snapshot(M.prepare(data), 0, "side0", 0).platoonPlan;
  assert.equal(plan.squads[0].squad, "1");
  assert.equal(plan.squads[0].target, "4294967306");
  assert.equal(plan.squads[0].units, 2);
});

const coverId = "4294967296", wreckId = "18446744073709551613";
function features() {
  return [
    { id: coverId, kind: "map_feature", definition: "synthetic-cover", native_feature_id: 1, position: { x: 392, z: 232 },
      footprint: { min_x: 376, min_z: 208, max_x: 408, max_z: 256 }, fire_height: 60, blocks_movement: true, blocks_fire: true,
      health_basis: "simulator_proxy", max_health: 1, first_tick: 0, health: [{ tick: 0, health: 1 }], removal: { tick: 14, cause: "destroyed" } },
    { id: wreckId, kind: "wreck", definition: "armpw_dead", source_entity: big, position: { x: 50, z: 60 }, heading: 1.5, radius: 9, blocks_movement: true,
      blocks_fire: true, health_basis: "native_definition", max_health: 70, first_tick: 8, health: [{ tick: 8, health: 70 }, { tick: 16, health: 40 }] }
  ];
}
function featureFixture() { return { ...fixture(), neutral_features: features() }; }

test("old recordings without neutral features disclose 'not recorded' instead of an empty map", () => {
  const prepared = M.prepare(fixture());
  const referee = M.snapshot(prepared, 10, "referee");
  assert.deepEqual(referee.features, { recorded: false, tick: 10, present: [], removed: [], rejected: 0 });
  assert.equal(M.snapshot(prepared, 10, "side0").features, null);
  const empty = M.snapshot(M.prepare({ ...fixture(), neutral_features: [] }), 10, "referee").features;
  assert.equal(empty.recorded, true, "an explicitly empty record is a recorded empty set");
  assert.equal(empty.present.length, 0);
  assert.equal(M.snapshot(M.prepare({ ...fixture(), neutral_features: null }), 10, "referee").features.recorded, false);
});

test("referee features appear and disappear from native captured lifetimes, including backward scrub", () => {
  const prepared = M.prepare(featureFixture());
  const at = tick => M.snapshot(prepared, tick, "referee").features;
  assert.deepEqual(at(0).present.map(f => f.id), [coverId]);
  // Frames are sampled at 0, 10, 20; the world is drawn from the preceding frame,
  // so the exact removal tick 14 shows only from the sampled frame at tick 20.
  assert.deepEqual(at(14).present.map(f => f.id), [coverId, wreckId]);
  assert.equal(at(14).tick, 10);
  const after = at(20);
  assert.deepEqual(after.present.map(f => f.id), [wreckId]);
  assert.deepEqual(after.removed, [{ id: coverId, kind: "map_feature", definition: "synthetic-cover", tick: 14, cause: "destroyed" }]);
  assert.deepEqual(at(0).removed, [], "a later destruction is not known earlier");
  assert.deepEqual(at(5).present.map(f => f.id), [coverId], "a wreck is absent before its native creation tick (frame 0)");
  assert.deepEqual(at(10).present.map(f => f.id), [coverId, wreckId]);
  assert.equal(at(10).present.find(f => f.id === wreckId).current_health, 70);
  assert.equal(at(20).present.find(f => f.id === wreckId).current_health, 40);
  assert.deepEqual(at(10).present.map(f => f.id), [coverId, wreckId], "scrubbing backward restores the feature");
});

test("native geometry values are preserved and ids stay exact strings", () => {
  const prepared = M.prepare(featureFixture());
  const state = M.snapshot(prepared, 10, "referee");
  const cover = state.features.present.find(f => f.id === coverId);
  assert.deepEqual(cover.footprint, { min_x: 376, min_z: 208, max_x: 408, max_z: 256 });
  assert.equal(cover.fire_height, 60);
  assert.equal(cover.heading, undefined, "map features carry no native heading");
  const wreck = state.features.present.find(f => f.id === wreckId);
  assert.equal(wreck.id, "18446744073709551613");
  assert.equal(wreck.radius, 9);
  assert.equal(wreck.heading, 1.5);
  assert.equal(wreck.source_entity, big);
});

test("features never enter actor modes and feature selection is distinct from player units", () => {
  const prepared = M.prepare(featureFixture());
  for (const mode of ["side0", "side1"]) {
    const state = M.snapshot(prepared, 20, mode);
    assert.equal(state.features, null);
    assert.equal(M.select(state, { kind: "feature", id: wreckId }), null);
    const text = JSON.stringify(state);
    assert.ok(!text.includes(coverId) && !text.includes(wreckId) && !text.includes("synthetic-cover") && !text.includes("armpw_dead"));
    assert.ok(!state.events.some(e => /destroy|feature/i.test(`${e.event} ${e.detail}`) && /synthetic-cover|armpw_dead/.test(e.detail)));
  }
  const referee = M.snapshot(prepared, 10, "referee");
  const selected = M.select(referee, { kind: "feature", id: coverId });
  assert.equal(selected.kind, "feature");
  assert.equal(selected.item.definition, "synthetic-cover");
  assert.equal(M.select(referee, { kind: "unit", id: coverId }), null, "a feature id is not a unit");
  assert.equal(M.select(referee, { kind: "contact", id: coverId }), null);
  assert.equal(M.select(referee, { kind: "feature", id: big }), null, "a unit id is not a feature");
  assert.equal(M.select(referee, { kind: "unit", id: big }).kind, "unit");
  // The destroyed feature cannot remain selected after its recorded removal.
  assert.equal(M.select(M.snapshot(prepared, 20, "referee"), { kind: "feature", id: coverId }), null);
  // Switching to an actor view cannot retain a feature selection.
  assert.equal(M.reconcileSelection({ kind: "feature", id: coverId }, "referee", "side0", M.snapshot(prepared, 10, "side0")), null);
});

test("referee view destruction is not presented as an actor witnessed event", () => {
  const prepared = M.prepare(featureFixture());
  const referee = M.snapshot(prepared, 20, "referee");
  assert.equal(referee.events.filter(e => e.event === "witnessed_destruction").length, 0);
  assert.ok(!referee.events.some(e => String(e.unit) === coverId));
});

test("malformed, numeric-id or geometry-less feature records are rejected and counted", () => {
  const bad = [
    { ...features()[0], id: 4294967296 },
    { ...features()[0], id: "0x10" },
    { ...features()[0], kind: "tree" },
    { ...features()[0], position: { x: NaN, z: 1 } },
    { ...features()[0], footprint: { min_x: 5, min_z: 0, max_x: 1, max_z: 1 } },
    { ...features()[0], footprint: undefined, radius: undefined },
    { ...features()[0], removal: { tick: 0, cause: "destroyed" } },
    { ...features()[0], health: [] },
    null, 7
  ];
  const prepared = M.prepare({ ...fixture(), neutral_features: [...bad, features()[1]] });
  const state = M.snapshot(prepared, 20, "referee").features;
  assert.equal(state.recorded, true);
  assert.equal(state.rejected, bad.length);
  assert.deepEqual(state.present.map(f => f.id), [wreckId]);
});

test("feature health histories cover creation and strictly increase within the native lifetime", () => {
  const bad = [
    [{ tick: 1, health: 1 }],
    [{ tick: 0, health: 1 }, { tick: 5, health: 0.5 }, { tick: 4, health: 0.8 }],
    [{ tick: 0, health: 1 }, { tick: 0, health: 0.5 }],
    [{ tick: 0, health: 1 }, { tick: 14, health: 0 }]
  ].map(health => ({ ...features()[0], health }));
  const prepared = M.prepare({ ...fixture(), neutral_features: [...bad, features()[1]] });
  for (const tick of [0, 10, 20]) {
    const state = M.snapshot(prepared, tick, "referee").features;
    assert.equal(state.rejected, bad.length);
    assert.deepEqual(state.present.map(f => f.id), tick < 10 ? [] : [wreckId]);
  }
});
