"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const O = require("./opening.js");

function side(n, definition = "armmex") {
  return { side: n, economy: { metal_stored: 123, energy_stored: 456, metal_generated: 40,
    energy_generated: 80, metal_spent: 50, energy_spent: 500, metal_overflow: 0,
    energy_overflow: 3, idle_builder_seconds: 2, stalled_build_power_seconds: 4 },
  income: { metal: 2, energy: 30 }, capacity: { metal: 1000, energy: 1000 },
  jobs: [{ job: n + 1, definition, state: "progressing", progress: 0.5,
    builder: n + 100, project: n + 200, frame: n + 300,
    spent: { metal: 25, energy: 250 }, activated: false, productive: false,
    first_income_tick: null, completed_tick: null, productive_ticks: 0 }] };
}
function fixture() {
  return { opening: { samples: [{ tick: 10, sides: [side(0), side(1, "enemy secret")] },
    { tick: 30, sides: [side(0, "future secret"), side(1)] }],
  events: [{ side: 0, event: { job: 1, tick: 12, kind: "accepted" } },
    { side: 1, event: { job: 2, tick: 11, kind: "dispatched" } },
    { side: 0, event: { job: 1, tick: 25, kind: "completed" } }] } };
}

function finalFixture() {
  const data = fixture();
  data.final_tick = 100;
  data.opening.final_sides = [0, 1].map(side => ({
    side, plan_completed: false, jobs: [{ ...data.opening.samples[0].sides[side].jobs[0],
      state: "lost", progress: 1, completed_tick: 40, first_income_tick: 50, activated: true }],
    objectives: [{ platoon: side + 1,
      mission: { id: side + 10, revision: 2, kind: "defend", target: side + 90 },
      actor_status: "failed", actor_reason: side === 0 ? "target_lost" : "enemy final secret",
      physical_success: side === 1 }]
  }));
  data.opening.referee = { native_combat_enabled: true, damage_events: 17,
    damage_received: [12, 34], destroyed_units: [90, 91] };
  return data;
}

test("selector uses latest historical sample and hides future events", () => {
  const view = O.select(fixture(), 20, 0, false);
  assert.equal(view.tick, 10);
  assert.deepEqual(view.sides.map(s => s.side), [0]);
  assert.equal(view.sides[0].jobs[0].definition, "armmex");
  assert.deepEqual(view.events.map(e => e.event.tick), [12]);
  assert.ok(!JSON.stringify(view).includes("future secret"));
});
test("actor filters enemy sides and events; referee explicitly sees both", () => {
  assert.ok(!JSON.stringify(O.select(fixture(), 20, 0, false)).includes("enemy secret"));
  assert.deepEqual(O.select(fixture(), 20, 1, false).sides.map(s => s.side), [1]);
  const referee = O.select(fixture(), 20, 0, true);
  assert.deepEqual(referee.sides.map(s => s.side), [0, 1]);
  assert.deepEqual(referee.events.map(e => e.side), [0, 1]);
  assert.equal(O.select(fixture(), 20, 9, false).sides.length, 0);
  assert.equal(O.select(fixture(), 20, 0, "false").sides.length, 1);
});
test("missing or future-only history never falls back to terminal results", () => {
  for (const data of [{}, { opening: {} }, fixture()]) {
    const view = O.select(data, 0, 0, false);
    assert.equal(view.tick, null);
    assert.deepEqual(view.sides, []);
    assert.deepEqual(view.events, []);
  }
  assert.equal(O.select(fixture(), NaN, 0, false).tick, null);
});
test("unsorted samples select by time; future job milestone fields are suppressed", () => {
  const data = fixture();
  data.opening.samples.reverse();
  const job = data.opening.samples[1].sides[0].jobs[0];
  job.first_income_tick = 25;
  job.completed_tick = 27;
  const before = JSON.stringify(data);
  const view = O.select(data, 20, 0, false);
  assert.equal(view.sides[0].jobs[0].first_income_tick, null);
  assert.equal(view.sides[0].jobs[0].completed_tick, null);
  assert.equal(JSON.stringify(data), before, "selector must not mutate the replay");
});

class Element {
  constructor(tag) { this.tagName = tag; this.children = []; this.parentNode = null; this._text = ""; }
  set textContent(value) { this._text = String(value); this.children = []; }
  get textContent() { return this._text + this.children.map(c => c.textContent).join(""); }
  set innerHTML(_) { throw new Error("Replay strings must use textContent"); }
  appendChild(node) { node.parentNode = this; this.children.push(node); return node; }
  prepend(node) { node.parentNode = this; this.children.unshift(node); }
  replaceChildren(...nodes) { this.children = []; this._text = ""; nodes.forEach(n => this.appendChild(n)); }
  remove() { if (this.parentNode) this.parentNode.children = this.parentNode.children.filter(n => n !== this); }
  setAttribute(name, value) { this[name] = String(value); }
}
function withDocument(run) {
  const saved = global.document;
  const main = new Element("main");
  global.document = { createElement: tag => new Element(tag),
    querySelector: selector => selector === "main" ? main : find(main, selector),
    getElementById: id => find(main, `#${id}`) };
  try { run(main); } finally { if (saved === undefined) delete global.document; else global.document = saved; }
}
function find(node, selector) {
  if (selector.startsWith("#") && node.id === selector.slice(1)) return node;
  for (const child of node.children) { const found = find(child, selector); if (found) return found; }
  return null;
}
test("render is optional, safe DOM text and replaces rather than duplicates the panel", () => withDocument(main => {
  const old = new Element("section"); old.textContent = "existing viewer"; main.appendChild(old);
  O.render({}, 20, 0, false);
  assert.equal(main.children.length, 1);
  const data = fixture();
  data.opening.samples[0].sides[0].jobs[0].definition = '<img src=x onerror="steal()">';
  O.render(data, 20, 0, false);
  assert.equal(main.children.length, 2);
  assert.equal(main.children[0],old,"tactical viewer stays ahead of detailed economy tables");
  const panel=main.children[1];
  assert.ok(panel.textContent.includes("Opening economy"));
  assert.ok(panel.textContent.includes('<img src=x onerror="steal()">'));
  assert.ok(!panel.textContent.includes("enemy secret"));
  assert.ok(!panel.textContent.includes("future secret"));
  assert.ok(panel.textContent.includes("excludes starting stock"));
  O.render(data, 0, 0, false);
  assert.equal(main.children.length, 2);
  assert.ok(panel.textContent.includes("No opening sample"));
  assert.ok(!panel.textContent.includes("123"));
  O.render({}, 20, 0, false);
  assert.deepEqual(main.children, [old]);
}));
test("render labels missing progress and first income without fabricated success", () => withDocument(main => {
  const data = fixture();
  const job = data.opening.samples[0].sides[0].jobs[0];
  delete job.progress; delete job.spent;
  job.state = "queued";
  O.render(data, 20, 0, false);
  const text = main.textContent;
  assert.ok(text.includes("queued"));
  assert.ok(text.includes("Not recorded"));
  assert.ok(text.includes("Not yet recorded"));
  assert.ok(!text.includes("NaN"));
}));

test("construction identity stays historical and own-side filtered", () => withDocument(main => {
  const data = fixture();
  data.opening.samples[1].sides[0].jobs[0].builder = "future-producer";
  data.opening.samples[1].sides[0].jobs[0].frame = "future-frame";
  data.opening.samples[0].sides[1].jobs[0].project = "enemy-project";
  O.render(data, 20, 0, false);
  const text = main.textContent;
  for (const label of ["Job", "Builder / producer", "Project", "Frame"]) assert.ok(text.includes(label));
  for (const value of ["100", "200", "300"]) assert.ok(text.includes(value));
  for (const secret of ["future-producer", "future-frame", "enemy-project"]) assert.ok(!text.includes(secret));
  const job = data.opening.samples[0].sides[0].jobs[0];
  job.project = null; job.frame = null;
  O.render(data, 20, 0, false);
  assert.ok(main.textContent.includes("Not recorded"));
  assert.ok(!main.textContent.includes("null"));
}));

test("final objectives and referee totals never enter a pre-horizon selector", () => {
  for (const referee of [false, true]) {
    const view = O.select(finalFixture(), 99, 0, referee);
    assert.deepEqual(view.final_sides, []);
    assert.equal(view.referee, null);
    assert.ok(!JSON.stringify(view).includes("target_lost"));
    assert.ok(!JSON.stringify(view).includes("physical_success"));
  }
  for (const finalTick of [undefined, NaN, -1, "100"]) {
    const data = finalFixture(); data.final_tick = finalTick;
    assert.deepEqual(O.select(data, 100, 0, true).final_sides, []);
  }
});

test("final actor selector preserves own boundary and strips physical-success evidence", () => {
  const data = finalFixture();
  const before = JSON.stringify(data);
  const view = O.select(data, 100, 0, false);
  assert.deepEqual(view.final_sides.map(s => s.side), [0]);
  assert.equal(view.final_sides[0].objectives[0].actor_reason, "target_lost");
  assert.equal(view.referee, null);
  assert.ok(!JSON.stringify(view).includes("physical_success"));
  assert.ok(!JSON.stringify(view).includes("enemy final secret"));
  assert.equal(JSON.stringify(data), before);
  assert.deepEqual(O.select(data, 100, 8, false).final_sides, []);
  assert.deepEqual(O.select(data, 100, 0, "true").final_sides.map(s => s.side), [0]);
});

test("referee physical objective results and combat totals require final tick and explicit mode", () => {
  const view = O.select(finalFixture(), 100, 0, true);
  assert.deepEqual(view.final_sides.map(s => s.side), [0, 1]);
  assert.deepEqual(view.final_sides.map(s => s.objectives[0].physical_success), [false, true]);
  assert.equal(view.referee.damage_events, 17);
  assert.deepEqual(view.referee.damage_received, [12, 34]);
});

test("final objectives can be shown without inventing missing historical samples", () => withDocument(main => {
  const data = finalFixture(); data.opening.samples = [];
  O.render(data, 99, 0, false);
  assert.ok(!main.textContent.includes("Final opening objectives"));
  O.render(data, 100, 0, false);
  assert.ok(main.textContent.includes("No opening sample"));
  assert.ok(main.textContent.includes("Final opening objectives"));
  assert.ok(main.textContent.includes("target lost"));
}));

test("final rendering separates actor reasons, physical results and construction history safely", () => withDocument(main => {
  const data = finalFixture();
  data.opening.final_sides[0].objectives[0].actor_reason = '<img src=x onerror="steal()">';
  O.render(data, 99, 0, true);
  assert.ok(!main.textContent.includes("Final opening objectives"));
  assert.ok(!main.textContent.includes("Referee combat totals"));
  O.render(data, 100, 0, false);
  assert.ok(main.textContent.includes("Final opening objectives"));
  assert.ok(main.textContent.includes("Actor status"));
  assert.ok(main.textContent.includes('<img src=x onerror="steal()">'));
  assert.ok(main.textContent.includes("lost"));
  assert.ok(main.textContent.includes("Completion recorded"));
  assert.ok(main.textContent.includes("Activation recorded"));
  assert.ok(!main.textContent.includes("Physical objective"));
  assert.ok(!main.textContent.includes("enemy final secret"));
  O.render(data, 100, 0, true);
  assert.ok(main.textContent.includes("Physical objective"));
  assert.ok(main.textContent.includes("Referee combat totals"));
  assert.ok(main.textContent.includes("enemy final secret"));
  O.render(data, 20, 0, false);
  assert.ok(!main.textContent.includes("Final opening objectives"));
  assert.ok(!main.textContent.includes("Physical objective"));
  assert.ok(!main.textContent.includes("Referee combat totals"));
  assert.ok(!main.textContent.includes("enemy final secret"));
}));

function workFixture() {
  const data=finalFixture();
  data.opening.final_sides[0].builder_assignments=[
    {tick:80,builder:"101",work:{kind:"reclaim",target:"future-target"},destination:null,reason:"future work secret"},
    {tick:10,builder:"101",work:{kind:"assist",target:"201"},destination:null,reason:"first assigned frame"},
    {tick:15,builder:"101",work:{kind:"repair",target:"301"},destination:null,reason:"damaged owned unit"},
    {tick:12,builder:"102",work:{kind:"reclaim",target:"401"},destination:{x:140,z:160},reason:"approach disclosed wreck"},
    {tick:25,builder:"101",work:null,destination:null,reason:"primary construction preempts utility work"}
  ];
  data.opening.final_sides[1].builder_assignments=[{tick:11,builder:"enemy-builder",work:{kind:"repair",target:"enemy-target"},destination:null,reason:"enemy work secret"}];
  for (const side of data.opening.final_sides) {
    side.commander_travel=987.25;
    side.temporal={schema_version:1,observed_through_tick:100,elapsed_seconds:100/30,metal_generated_time:1234,energy_generated_time:2345,metal_usable_time:1000,energy_usable_time:2000,metal_overflow_time:234,energy_overflow_time:345,combat_dps_seconds:333,combat_hp_seconds:444};
    side.builder_utilization={productive_builder_seconds:15,travel_builder_seconds:8,unassigned_builder_seconds:2,assigned_nonproductive_builder_seconds:3,productive_build_power_seconds:150,available_build_power_seconds:200,health_repaired:22,metal_reclaimed:5,energy_reclaimed:7};
  }
  return data;
}

test("builder assignments select latest per builder at selected tick without future or enemy work",()=>{
  const data=workFixture(),before=JSON.stringify(data),view=O.select(data,20,0,false);
  assert.deepEqual(view.builder_sides.map(s=>s.side),[0]);
  assert.deepEqual(view.builder_sides[0].assignments.map(a=>[a.builder,a.tick]),[["101",15],["102",12]]);
  assert.equal(view.builder_sides[0].assignments[0].work.kind,"repair");
  assert.equal(view.builder_sides[0].assignments[1].destination.x,140);
  for(const secret of ["future-target","future work secret","enemy-target","enemy work secret","987.25","metal_usable_time"])assert.ok(!JSON.stringify(view).includes(secret));
  assert.equal(JSON.stringify(data),before);
  assert.deepEqual(O.select(data,20,0,true).builder_sides.map(s=>s.side),[0,1]);
  assert.deepEqual(O.select(data,20,9,false).builder_sides,[]);
  assert.equal(O.select(data,26,0,false).builder_sides[0].assignments[0].work,null);
});

test("assignment history works independently of sparse or missing economy samples",()=>{
  const data=workFixture();data.opening.samples=[];
  const view=O.select(data,20,0,false);assert.equal(view.tick,null);assert.equal(view.builder_sides[0].assignments.length,2);assert.deepEqual(view.final_sides,[]);
  assert.deepEqual(O.select(data,5,0,false).builder_sides,[]);
  data.opening.final_sides[0].builder_assignments.push({tick:15,builder:"101",work:null,destination:null,reason:"same tick release"});
  assert.equal(O.select(data,20,0,false).builder_sides[0].assignments[0].reason,"same tick release");
});

test("utility rendering distinguishes travel, work and release with safe text and no future totals",()=>withDocument(main=>{
  const data=workFixture();data.opening.final_sides[0].builder_assignments[2].reason='<img src=x onerror="steal()">';
  O.render(data,20,0,false);
  for(const label of ["Builder utility assignments","Travel assigned","Work assigned","repair","reclaim","301","401",'<img src=x onerror="steal()">'])assert.ok(main.textContent.includes(label),label);
  for(const secret of ["future work secret","enemy work secret","Measured commander travel","Final temporal totals"])assert.ok(!main.textContent.includes(secret));
  O.render(data,26,0,false);assert.ok(main.textContent.includes("No utility assignment"));assert.ok(main.textContent.includes("primary construction preempts utility work"));
}));

test("actual travel and temporal availability integrals appear only in final own-side evidence",()=>withDocument(main=>{
  const data=workFixture();
  const early=O.select(data,99,0,true);assert.deepEqual(early.final_sides,[]);assert.ok(!JSON.stringify(early).includes("commander_travel"));
  const final=O.select(data,100,0,false);assert.equal(final.final_sides[0].commander_travel,987.25);assert.equal(final.final_sides[0].temporal.metal_usable_time,1000);
  assert.deepEqual(final.final_sides.map(s=>s.side),[0]);
  O.render(data,100,0,false);
  for(const label of ["Final temporal totals","Measured commander travel","987.25","world units","Usable metal integral","metal-seconds","Nominal combat DPS integral","DPS-seconds","HP-seconds","Health repaired"])assert.ok(main.textContent.includes(label),label);
  O.render(data,20,0,false);assert.ok(!main.textContent.includes("Measured commander travel"));assert.ok(!main.textContent.includes("Final temporal totals"));
}));

function priorityFixture() {
  const data = finalFixture();
  data.opening.samples[0].sides[0].jobs[0].project = "current-project";
  data.opening.final_sides[0].build_priority_events = [
    {tick:50,change:{builder:"100",project:"future-project",high:true,expires:90,reason:"future priority secret"}},
    {tick:15,change:{builder:"100",project:"current-project",high:true,expires:40,reason:"Promoted"}},
    {tick:5,change:{builder:"100",project:"old-project",high:true,expires:12,reason:"Promoted"}},
    {tick:12,change:{builder:"100",project:"old-project",high:false,expires:12,reason:"Unsafe"}}
  ];
  data.opening.final_sides[1].build_priority_events = [{tick:10,change:{builder:"enemy-builder",project:"enemy-project",high:true,expires:90,reason:"enemy priority secret"}}];
  data.opening.final_sides[0].economic_decisions = Array.from({length:30},(_,index)=>({tick:index+1,job:index+1,builder:"100",definition:"armmex",position:{x:index,z:128},decision:`economic decision ${index+1}`}));
  data.opening.final_sides[0].economic_decisions.push({tick:80,job:800,builder:"future-economic-builder",definition:"future-economic-definition",position:{x:800,z:800},decision:"future economic secret"});
  data.opening.final_sides[1].economic_decisions = [{tick:10,job:2,builder:"enemy-economic-builder",definition:"enemy-economic-definition",position:{x:500,z:600},decision:"enemy economic secret"}];
  return data;
}

test("priority selection shows latest builder lease and last clear, never historical promotions as current",()=>{
  const data=priorityFixture(), before=JSON.stringify(data), view=O.select(data,20,0,false);
  assert.deepEqual(view.priority_sides.map(s=>s.side),[0]);
  const [priority]=view.priority_sides[0].priorities;
  assert.equal(priority.builder,"100"); assert.equal(priority.project,"current-project"); assert.equal(priority.job,"1");
  assert.equal(priority.high,true); assert.equal(priority.expires,40); assert.equal(priority.last_clear_reason,"Unsafe");
  assert.equal(view.priority_sides[0].priorities.length,1);
  for(const secret of ["future-project","future priority secret","enemy priority secret","old-project"])assert.ok(!JSON.stringify(view.priority_sides).includes(secret),secret);
  assert.equal(JSON.stringify(data),before);
  assert.deepEqual(O.select(data,20,0,true).priority_sides.map(s=>s.side),[0,1]);
  assert.deepEqual(O.select(data,20,9,false).priority_sides,[]);
});

test("priority expiry is enforced at selected tick without a clear and after the replay horizon",()=>{
  const data=priorityFixture();
  const expires=O.select(data,40,0,false).priority_sides[0].priorities[0];
  assert.equal(expires.high,false); assert.match(expires.state,/Normal.*expired/);
  data.opening.final_sides[0].build_priority_events=[{tick:90,change:{builder:"100",project:"last-project",high:true,expires:110,reason:"Promoted"}},
    {tick:105,change:{builder:"100",project:"post-horizon-secret",high:true,expires:300,reason:"future secret"}}];
  assert.equal(O.select(data,109,0,false).priority_sides[0].priorities[0].high,true);
  const after=O.select(data,110,0,false).priority_sides[0].priorities[0];
  assert.equal(after.high,false); assert.match(after.state,/expired/);
  assert.ok(!JSON.stringify(after).includes("post-horizon-secret"));
});

test("economic history selects twenty most recent past decisions for the permitted perspective",()=>{
  const data=priorityFixture(), view=O.select(data,25,0,false);
  assert.deepEqual(view.economic_sides.map(s=>s.side),[0]);
  assert.deepEqual(view.economic_sides[0].decisions.map(d=>d.tick),Array.from({length:20},(_,i)=>25-i));
  assert.ok(!JSON.stringify(view.economic_sides).includes("future economic secret"));
  assert.ok(!JSON.stringify(view.economic_sides).includes("enemy economic secret"));
  assert.deepEqual(O.select(data,25,1,false).economic_sides.map(s=>s.side),[1]);
  assert.deepEqual(O.select(data,25,0,true).economic_sides.map(s=>s.side),[0,1]);
  data.opening.samples=[];
  assert.equal(O.select(data,25,0,false).economic_sides[0].decisions.length,20);
  assert.equal(O.select(data,25,0,false).priority_sides[0].priorities[0].job,null,"a terminal job map must not leak into pre-horizon histories");
});

test("priority malformed records fail closed and same-tick clear wins by recorded order",()=>{
  const data=priorityFixture();
  data.opening.final_sides[0].build_priority_events=[
    {tick:10,change:{builder:"100",project:"project",high:true,reason:"missing expiry"}},
    {tick:"15",change:{builder:"bad-builder",project:"bad-project",high:true,expires:90}},
    {tick:NaN,change:{builder:"bad-builder",project:"bad-project",high:true,expires:90}}
  ];
  let priorities=O.select(data,20,0,false).priority_sides[0].priorities;
  assert.equal(priorities.length,1); assert.equal(priorities[0].high,false);
  assert.match(priorities[0].state,/Normal/);
  data.opening.final_sides[0].build_priority_events.push({tick:10,change:{builder:"100",project:"project",high:false,expires:10,reason:"Canceled"}});
  priorities=O.select(data,20,0,false).priority_sides[0].priorities;
  assert.equal(priorities[0].high,false); assert.equal(priorities[0].last_clear_reason,"Canceled");
});

test("priority and economic panels use safe DOM text and replace stale future or enemy state",()=>withDocument(main=>{
  const data=priorityFixture(), injection='<img src=x onerror="steal()">';
  data.opening.final_sides[0].build_priority_events[3].change.reason=injection;
  data.opening.final_sides[0].economic_decisions[19].decision=injection;
  O.render(data,20,0,false);
  for(const label of ["Construction priority","High","Expires", "Last clear reason", "Recent economic decisions",injection])assert.ok(main.textContent.includes(label),label);
  for(const secret of ["future priority secret","enemy priority secret","future economic secret","enemy economic secret"])assert.ok(!main.textContent.includes(secret),secret);
  O.render(data,40,0,false);
  assert.ok(main.textContent.includes("Normal / expired"));
  O.render(data,0,0,false);
  assert.ok(!main.textContent.includes("Construction priority")); assert.ok(!main.textContent.includes("Recent economic decisions"));
}));
