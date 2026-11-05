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

test("damage pulses bracket observed net HP drops and share the launch simulation clock", () => {
  const data = launchFixture();
  [50, 38, 45, 40].forEach((health, i) => { data.frames[i].actors[0].units[0].health = health; });
  const prepared = M.prepare(data);
  const evidence = tick => M.select(M.snapshot(prepared, tick, "side0"), { kind: "unit", id: big }).damage;
  assert.equal(evidence(9).recent, false, "no future damage before sampled endpoint");
  assert.deepEqual(evidence(10), { lastTick: 10, fromTick: 0, amount: 12, recent: true });
  assert.equal(evidence(16).recent, true);
  assert.equal(evidence(17).recent, false, "pulse expires even while world sample remains unchanged");
  assert.equal(evidence(20).lastTick, 10, "healing is not damage");
  assert.equal(evidence(30).amount, 5);
  assert.equal(evidence(9).lastTick, null, "backward seek cannot retain a later pulse");
  const state = M.snapshot(prepared, 10, "side0");
  assert.equal(state.launches[big].recent, true);
  assert.equal(state.damage[big].recent, true, "launch and damage can coexist");
});

test("HP comparison resets on missing samples, absence, max HP changes and identity changes", () => {
  for (const mutation of [
    data => { delete data.frames[1].actors[0].units[0].health; },
    data => { data.frames[1].actors[0].units = []; },
    data => { data.frames[1].actors[0].units[0].max_health = 80; },
    data => { data.frames[1].actors[0].units[0].definition = "replacement"; },
    data => { data.frames[1].actors[0].units[0].health = null; },
    data => { data.frames[1].actors[0].units[0].active = false; }
  ]) {
    const data = launchFixture();
    [50, 40, 30, 30].forEach((health, i) => { data.frames[i].actors[0].units[0].health = health; });
    mutation(data);
    const prepared = M.prepare(data);
    assert.equal(M.snapshot(prepared, 20, "side0").damage[big].recent, false);
    assert.equal(M.snapshot(prepared, 20, "side0").damage[big].lastTick, null);
  }
});

test("actor damage never borrows referee HP or flashes enemy rediscovery and fog contacts", () => {
  const data = launchFixture();
  data.frames[1].referee.units = data.frames[1].referee.units.map(u => ({ ...u, health: 1 }));
  data.frames[1].actors[0].contacts[0].health_fraction = 0.1;
  data.frames[1].actors[0].contacts[0].damage = { recent: true };
  data.frames[1].actors[1].units[0].health = 25;
  const prepared = M.prepare(data), actor = M.snapshot(prepared, 10, "side0");
  assert.equal(actor.damage[big].recent, false);
  assert.equal("enemy" in actor.damage, false);
  const contact = M.select(actor, { kind: "contact", id: "enemy" });
  assert.equal(contact.damage.recent, false);
  assert.equal("damage" in contact.item, false);
  assert.equal(M.snapshot(prepared, 10, "side1").damage.enemy.amount, 25);
  const referee = M.snapshot(prepared, 10, "referee");
  assert.equal(referee.damage[big].amount, 49);
  assert.equal(referee.damage.enemy.amount, 49);
});

test("rediscovery cannot replay a still-recent HP pulse from before an observation gap", () => {
  const data = launchFixture();
  data.frames.forEach((f, i) => { f.tick = i; f.actors[0].units[0].health = i ? 40 : 50; });
  data.frames[2].actors[0].units = [];
  const prepared = M.prepare(data);
  assert.equal(M.snapshot(prepared, 1, "side0").damage[big].recent, true);
  assert.equal(M.snapshot(prepared, 3, "side0").damage[big].lastTick, null);
});

test("continuous identified LOS contacts pulse only on legally disclosed net health-fraction loss", () => {
  const data = launchFixture();
  data.frames.forEach((f, i) => Object.assign(f.actors[0].contacts[0], { identity: "flash", visibility: "line_of_sight", health_fraction: [0.8, 0.6, 0.7, 0.5][i] }));
  const p = M.prepare(data), selected = t => M.select(M.snapshot(p, t, "side0"), { kind: "contact", id: "enemy" }).damage;
  assert.equal(selected(9).recent, false);
  assert.equal(selected(10).recent, true);
  assert.ok(Math.abs(selected(10).amount - 0.2) < 1e-12);
  assert.equal(selected(10).fromTick, 0);
  assert.equal(selected(17).recent, false);
  assert.equal(selected(20).lastTick, 10, "healing is not new damage");
  assert.equal(selected(9).lastTick, null, "backward seek does not see future HP");
  assert.equal("enemy" in M.snapshot(p, 10, "side0").damage, false);
});

test("contact fog, missing health, identity changes and rediscovery reset comparisons without referee borrowing", () => {
  for (const mutation of [
    c => { c.visibility = "radar"; }, c => { c.visibility = "ghost"; }, c => { c.visibility = "remembered"; },
    c => { delete c.health_fraction; }, c => { c.health_fraction = null; }, c => { c.health_fraction = NaN; },
    c => { c.health_fraction = 1.1; }, c => { c.identity = "replacement"; }, c => { c.identity = null; },
    (_, f) => { f.actors[0].contacts = []; }
  ]) {
    const data = launchFixture();
    data.frames.forEach((f, i) => { f.tick = i; Object.assign(f.actors[0].contacts[0], { identity: "flash", visibility: "line_of_sight", health_fraction: [0.8, 0.7, 0.6, 0.5][i] }); });
    mutation(data.frames[2].actors[0].contacts[0], data.frames[2]);
    const p = M.prepare(data);
    assert.equal(M.snapshot(p, 1, "side0").contactDamage.enemy.recent, true);
    assert.equal(M.snapshot(p, 3, "side0").contactDamage.enemy.lastTick, null);
  }
});

function battlefieldFixture() {
  return { schema_version: 1, map_name: "asymmetric", content_hash: "test", width: 100, depth: 100, water_level: 0,
    heights: { cols: 3, rows: 2, origin_x: 0, origin_z: 0, step_x: 50, step_z: 100, offset: 10, scale: 2, samples: [0, 1, 2, 10, 11, 12] },
    passability: [{ movement_class: "BOT", cols: 2, rows: 2, cell_size_x: 50, cell_size_z: 50, passable: [true, false, false, true] },
      { movement_class: "HOVER", cols: 2, rows: 2, cell_size_x: 50, cell_size_z: 50, passable: [false, true, true, false] }],
    metal_nodes: [{ x: 20, y: 30, z: 80, yield_value: 2.75 }], continuous_metal_present: false };
}

test("public battlefield preserves asymmetric X-fast row orientation and per-class cell geometry", () => {
  const data = fixture(); data.battlefield = battlefieldFixture(); const p = M.prepare(data);
  const t = M.snapshot(p, 0, "side0").battlefield;
  assert.equal(t.valid, true);
  assert.equal(M.terrainHeight(t, 100, 0), 14);
  assert.equal(M.terrainHeight(t, 0, 100), 30);
  assert.equal(M.terrainHeight(t, 25, 50), 21);
  assert.equal(M.terrainPassable(t, "BOT", 75, 25), false);
  assert.equal(M.terrainPassable(t, "HOVER", 75, 25), true);
  assert.equal(M.terrainPassable(t, "UNKNOWN", 75, 25), null);
  assert.equal(M.terrainPassable(t, "BOT", 100, 25), null, "outside native cell extent is not a sampled cell");
  assert.equal(t.metal_nodes[0].yield_value, 2.75);
});

test("public terrain is shared by actor/referee views without exposing neutral feature state", () => {
  const data = fixture(); data.battlefield = battlefieldFixture(); data.neutral_features = [];
  data.battlefield.units = [{ id: "hidden-enemy", health: 1 }];
  data.battlefield.static_blockers = [{ id: "hidden-wreck" }];
  const p = M.prepare(data), a = M.snapshot(p, 0, "side0"), b = M.snapshot(p, 20, "side1"), ref = M.snapshot(p, 0, "referee");
  assert.equal(a.battlefield, ref.battlefield);
  assert.equal(a.battlefield, b.battlefield, "static data prepared once, not copied per frame");
  assert.equal(a.features, null);
  assert.equal(b.features, null);
  assert.equal("units" in a.battlefield, false);
  assert.equal("static_blockers" in a.battlefield, false);
  assert.equal(M.prepare(fixture()).battlefield.recorded, false);
});

test("invalid public grids and geometry are explicitly rejected rather than transposed or guessed", () => {
  for (const mutate of [
    t => t.heights.samples.pop(), t => t.heights.step_x = 0, t => t.heights.samples[0] = -1,
    t => t.heights.offset = NaN, t => t.passability[0].passable[0] = 1,
    t => t.passability[0].cell_size_z = 20, t => t.passability.push(t.passability[0]),
    t => t.metal_nodes[0].yield_value = -1, t => t.width = 99
  ]) {
    const data = fixture(); data.battlefield = battlefieldFixture(); mutate(data.battlefield);
    assert.equal(M.prepare(data).battlefield.valid, false);
  }
});

const raidPlatoon = "18446744073709551612", defendPlatoon = "42";
function teamFixture() {
  const data = fixture();
  const base = data.decisions[0].mission;
  const raid = { ...base, id: "9007199254740995", kind: "raid", success: { kind: "destroy", target: "enemy" } };
  const defend = { ...base, id: "9007199254740996", kind: "defend", success: { kind: "protect_until", target: "asset", tick: 20 } };
  const ownership = [{ unit: big, owner: "501", epoch: 7 }, { unit: "guard", owner: "731", epoch: 4 },
    { unit: "reserve", owner: "499", epoch: 1 }, { unit: "moving", owner: "731", epoch: 2 }];
  const decision = (tick, mission, owner, event) => ({ tick, side: 0, mission,
    ownership, reports: [{ mission: { id: mission.id, revision: 1 }, status: tick === 20 && mission.kind === "raid" ? "completed" : "active" }],
    squads: [{ squad: "1", assignment: { id: mission.id, revision: 1 }, executing: "hold" }],
    issued: [], events: [{ tier: "platoon", event, detail: mission.kind }] });
  data.frames.forEach(f => {
    const members = [unit(big, 0), unit("guard", 0), unit("reserve", 0), unit("moving", 0), unit("asset", 0)];
    f.actors[0].units = members;
    f.actors[0].contacts.push({ id: "sibling-scout-contact", position: { x: 80, z: 90 }, identity: "target", visibility: "line_of_sight", health_fraction: 0.8 });
    f.referee.units = [...members, unit("enemy", 1)];
  });
  data.decisions = [0, 10, 20].map(tick => ({ tick, side: 0, mission: null, ownership, reports: [], squads: [],
    issued: [{ id: "18446744073709551610", owner: "501", epoch: 7, command: { kind: "combat_intent", unit: big } }],
    feedback: { commands: [{ proposal: "18446744073709551610", accepted: true }] }, events: [],
    team: { tick, side: 0, operations: [{ tier: "operations", event: "allocation_blocked", detail: "no qualified route" }],
      platoons: [{ platoon: raidPlatoon, squad_owners: [{ squad: "1", owner: "501" }], scout_owner: "502", decision: decision(tick, raid, "501", "raid_decision") },
        { platoon: defendPlatoon, squad_owners: [{ squad: "1", owner: "731" }], scout_owner: "732", decision: decision(tick, defend, "731", "defend_decision") }],
      assignments: [{ unit: big, platoon: raidPlatoon, state: "assigned" }, { unit: "guard", platoon: defendPlatoon, state: "assigned" },
        { unit: "reserve", platoon: null, state: "reserve" }, { unit: "moving", platoon: defendPlatoon, state: "transferring" },
        { unit: "casualty", platoon: raidPlatoon, state: "lost" }], transfers: [] } }));
  addPlanEvent(data.decisions[0].team.platoons[0].decision, platoonPlan(raid));
  data.decisions[0].team.platoons[0].decision.issued = data.decisions[0].issued;
  return data;
}

test("team replay exposes simultaneous Raid and Defend without choosing an implicit platoon", () => {
  const state = M.snapshot(M.prepare(teamFixture()), 0, "side0");
  assert.deepEqual(state.team?.platoons.map(p => [p.id, p.mission.kind]), [[raidPlatoon, "raid"], [defendPlatoon, "defend"]]);
  assert.deepEqual(state.objectives.map(m => [m.platoon, m.kind]), [[raidPlatoon, "raid"], [defendPlatoon, "defend"]]);
  assert.equal(state.selectedPlatoon, null);
  assert.equal(state.mission, null);
  assert.equal(state.report, null);
  assert.equal(state.platoonPlan, null);
  assert.equal(state.hierarchy.platoons.length, 2);
});

test("team local squad IDs do not merge dynamic controller ownership or enroll siblings", () => {
  const state = M.snapshot(M.prepare(teamFixture()), 0, "side0");
  const platoons = state.team?.platoons || [];
  assert.equal(platoons.length, 2);
  assert.deepEqual(platoons[0].hierarchy.squads.map(s => [s.id, s.owner, s.units.map(u => u.id)]), [["1", "501", [big]]]);
  assert.deepEqual(platoons[1].hierarchy.squads.map(s => [s.id, s.owner, s.units.map(u => u.id)]), [["1", "731", ["guard"]]]);
  assert.deepEqual(platoons[0].units.map(u => u.id), [big]);
  assert.deepEqual(state.team.reserve.map(u => u.id), ["reserve"]);
  assert.deepEqual(state.team.transferring.map(u => u.id), ["moving"]);
  assert.deepEqual(state.team.lost, [{ unit: "casualty", platoon: raidPlatoon, state: "lost" }]);
});

test("platoon context preserves team contacts and selects globally aggregated commands once", () => {
  const prepared = M.prepare(teamFixture());
  const root = M.snapshot(prepared, 10, "side0");
  const selected = M.snapshot(prepared, 10, "side0", 0, raidPlatoon);
  assert.equal(selected.selectedPlatoon, raidPlatoon);
  assert.equal(selected.mission.kind, "raid");
  assert.equal(selected.report.status, "active");
  assert.equal(selected.platoonPlan.plan, "pincer");
  assert.deepEqual(selected.ownUnits, root.ownUnits);
  assert.deepEqual(selected.contacts, root.contacts);
  assert.ok(selected.contacts.some(c => c.id === "sibling-scout-contact"));
  assert.ok(selected.ownUnits.some(u => u.id === "asset"));
  assert.ok(selected.events.some(e => e.event === "raid_decision" && e.platoon === raidPlatoon));
  assert.ok(!selected.events.some(e => e.event === "defend_decision"));
  assert.ok(selected.events.some(e => e.event === "allocation_blocked"));
  assert.equal(selected.events.filter(e => e.event === "command_accepted").length, 2);
  const unitSelection = M.select(selected, { kind: "unit", id: big });
  assert.equal(unitSelection.command.id, "18446744073709551610");
  assert.equal(unitSelection.result.accepted, true);
  assert.equal(unitSelection.ownership.owner, "501");
  assert.equal(M.snapshot(prepared, 0, "side0", 0, "missing").selectedPlatoon, null);
});

test("assignment transfers and independent mission completion scrub backward without future membership", () => {
  const data = teamFixture(), mid = data.decisions[1].team, end = data.decisions[2].team;
  mid.assignments[0] = { unit: big, platoon: defendPlatoon, state: "transferring" };
  const transfer = { unit: big, from: raidPlatoon, to: defendPlatoon, old_owner: "501", new_owner: "731", old_epoch: 7, new_epoch: 8, tick: 10 };
  mid.transfers = [transfer];
  end.assignments[0] = { unit: big, platoon: defendPlatoon, state: "assigned" };
  end.platoons.forEach(p => { p.decision.ownership = p.decision.ownership.map(o => o.unit === big ? { ...o, owner: "731", epoch: 8 } : o); });
  data.decisions[2].ownership = end.platoons[0].decision.ownership;
  const prepared = M.prepare(data), at = tick => M.snapshot(prepared, tick, "side0");
  assert.deepEqual(at(9).team?.platoons[0].units.map(u => u.id), [big]);
  assert.deepEqual(at(10).team.platoons[0].units, []);
  assert.deepEqual(at(10).team.transfers, [transfer]);
  assert.ok(at(10).team.transferring.some(u => u.id === big));
  assert.deepEqual(at(20).team.platoons[1].units.map(u => u.id), [big, "guard"]);
  assert.equal(at(20).team.platoons[0].report.status, "completed");
  assert.equal(at(20).team.platoons[1].report.status, "active");
  assert.deepEqual(at(0).team.platoons[0].units.map(u => u.id), [big]);
  assert.deepEqual(at(0).team.transfers, []);
});

test("team malformed nested side tick duplicate and recursive records cannot pollute context", () => {
  const data = teamFixture(), team = data.decisions[0].team;
  const child = team.platoons[0];
  team.platoons.push({ platoon: "wrong-side", decision: { ...child.decision, side: 1 } },
    { platoon: "wrong-tick", decision: { ...child.decision, tick: 3 } },
    { platoon: "recursive", decision: { ...child.decision, team: {} } },
    { platoon: "duplicate", decision: child.decision }, { platoon: "duplicate", decision: child.decision },
    { platoon: 999, decision: child.decision }, null);
  const state = M.snapshot(M.prepare(data), 0, "side0");
  assert.deepEqual(state.team?.platoons.map(p => p.id), [raidPlatoon, defendPlatoon]);
  assert.deepEqual(state.events.filter(e => e.platoon).map(e => e.platoon), [raidPlatoon, raidPlatoon, defendPlatoon]);
  for (const invalid of [{ ...team, side: 1 }, { ...team, tick: 4 }, { ...team, platoons: null }]) {
    const copy = teamFixture(); copy.decisions[0].team = invalid;
    assert.equal(M.snapshot(M.prepare(copy), 0, "side0").team, null);
  }
});

test("team grouping with no explicit squad binding never guesses owner arithmetic", () => {
  const data = teamFixture();
  delete data.decisions[0].team.platoons[0].squad_owners;
  const state = M.snapshot(M.prepare(data), 0, "side0", 0, raidPlatoon);
  assert.equal(state.selectedPlatoon, raidPlatoon);
  const owned = state.hierarchy.squads.find(s => s.owner === "501");
  assert.equal(owned.id, null);
  assert.deepEqual(owned.units.map(u => u.id), [big]);
  assert.equal(state.hierarchy.squads.some(s => s.id === "491"), false);
});

test("team explicit bindings separate two local squads and scout without controller arithmetic", () => {
  const data = teamFixture(), team = data.decisions[0].team, child = team.platoons[0];
  child.squad_owners.push({ squad: "2", owner: "901" });
  child.decision.squads.push({ squad: "2", assignment: { id: child.decision.mission.id, revision: 1 }, executing: "line" });
  for (const [unitId, owner] of [["wing", "901"], ["scout", "502"]]) {
    team.assignments.push({ unit: unitId, platoon: raidPlatoon, state: "assigned" });
    child.decision.ownership.push({ unit: unitId, owner, epoch: 1 });
    data.frames[0].actors[0].units.push(unit(unitId, 0));
  }
  const hierarchy = M.snapshot(M.prepare(data), 0, "side0", 0, raidPlatoon).hierarchy;
  assert.deepEqual(hierarchy.squads.map(s => [s.id, s.owner, s.units.map(u => u.id)]), [["1", "501", [big]], ["2", "901", ["wing"]]]);
  assert.deepEqual(hierarchy.scout.units.map(u => u.id), ["scout"]);
  assert.equal(hierarchy.scout.owner, "502");
});

test("malformed optional nested decision arrays and mission payloads are ignored safely", () => {
  for (const invalid of [{ order_acks: 7 }, { closures: {} }, { mission: "raid" }]) {
    const data = teamFixture(), child = data.decisions[0].team.platoons[0];
    Object.assign(child.decision, invalid);
    const state = M.snapshot(M.prepare(data), 0, "side0");
    assert.deepEqual(state.team.platoons.map(p => p.id), [defendPlatoon]);
  }
});

test("team contexts keep sparse report and plan histories bounded by mission revision", () => {
  const data = teamFixture();
  const next = data.decisions[1].team.platoons[0].decision;
  next.reports = [];
  const end = data.decisions[2].team.platoons[0].decision;
  end.mission = { ...end.mission, revision: 2 }; end.reports = [];
  data.decisions[2].team.assignments = data.decisions[2].team.assignments.filter(a => a.state !== "reserve");
  const prepared = M.prepare(data), at = t => M.snapshot(prepared, t, "side0", 0, raidPlatoon);
  assert.equal(at(10).report.status, "active");
  assert.equal(at(10).platoonPlan.plan, "pincer");
  assert.equal(at(20).report, null);
  assert.equal(at(20).platoonPlan, null);
  assert.deepEqual(at(20).team.reserve, []);
  assert.equal(at(0).mission.revision, 1);
  assert.equal(at(0).platoonPlan.plan, "pincer");
});
