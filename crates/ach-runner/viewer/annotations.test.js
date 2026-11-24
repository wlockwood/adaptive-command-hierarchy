"use strict";
// Run only this file:  node --test crates/ach-runner/viewer/annotations.test.js
// Synthetic fixtures only; no replay, run, network or native process is read or started.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const A = require("./annotations.js");
const D = require("./fixtures/annotations/demo-data.js");

const FIX = path.join(__dirname, "fixtures", "annotations");
const read = name => fs.readFileSync(path.join(FIX, name), "utf8");
const schema = JSON.parse(fs.readFileSync(path.join(__dirname, "annotation-schema-v1.json"), "utf8"));

// ---- a small JSON-Schema subset checker (this file only; NOT a general validator) -----------------
// Supports: $ref (#/$defs/...), type, enum, const, properties, required, additionalProperties:false, items,
// maxItems, minLength, maxLength, minimum, maximum, exclusiveMinimum, pattern, anyOf, allOf, if/then.
function schemaErrors(node, value, at = "$") {
  const resolve = n => n.$ref ? n.$ref.slice(2).split("/").reduce((o, k) => o[k], schema) : n;
  node = resolve(node);
  const out = [], err = m => out.push(`${at}: ${m}`);
  const kind = v => v === null ? "null" : Array.isArray(v) ? "array" : Number.isInteger(v) ? "integer" : typeof v;
  const is = (t, v) => t === "number" ? typeof v === "number" : t === "integer" ? Number.isInteger(v) : kind(v) === t;
  if (node.const !== undefined && value !== node.const) err(`expected const ${JSON.stringify(node.const)}`);
  if (node.enum && !node.enum.includes(value)) err(`not in enum ${JSON.stringify(node.enum)}`);
  if (node.type && !(Array.isArray(node.type) ? node.type : [node.type]).some(t => is(t, value))) { err(`expected type ${node.type}`); return out; }
  if (typeof value === "string") {
    if (node.minLength !== undefined && value.length < node.minLength) err("too short");
    if (node.maxLength !== undefined && value.length > node.maxLength) err("too long");
    if (node.pattern && !new RegExp(node.pattern).test(value)) err(`pattern ${node.pattern}`);
  }
  if (typeof value === "number") {
    if (node.minimum !== undefined && value < node.minimum) err("below minimum");
    if (node.maximum !== undefined && value > node.maximum) err("above maximum");
    if (node.exclusiveMinimum !== undefined && value <= node.exclusiveMinimum) err("not above exclusiveMinimum");
  }
  if (Array.isArray(value)) {
    if (node.maxItems !== undefined && value.length > node.maxItems) err("too many items");
    if (node.items) value.forEach((item, i) => out.push(...schemaErrors(node.items, item, `${at}[${i}]`)));
  }
  if (value !== null && typeof value === "object" && !Array.isArray(value)) {
    for (const k of node.required || []) if (!(k in value)) err(`missing ${k}`);
    for (const [k, sub] of Object.entries(node.properties || {})) if (k in value) out.push(...schemaErrors(sub, value[k], `${at}.${k}`));
    if (node.additionalProperties === false) for (const k of Object.keys(value)) if (!(k in (node.properties || {}))) err(`unknown property ${k}`);
  }
  if (node.anyOf && !node.anyOf.some(sub => schemaErrors(sub, value, at).length === 0)) err("matches no anyOf branch");
  for (const sub of node.allOf || []) out.push(...schemaErrors(sub, value, at));
  if (node.if && schemaErrors(node.if, value, at).length === 0 && node.then) out.push(...schemaErrors(node.then, value, at));
  return out;
}
const schemaValid = value => schemaErrors(schema, value);
const deepFreeze = v => { if (v && typeof v === "object") { Object.values(v).forEach(deepFreeze); Object.freeze(v); } return v; };
const demo = () => D.buildDemoSidecar();
const draft = (over = {}) => ({
  annotation_id: "t-1", identity: D.identity(), tick: 100, view: "actor", actor_side: 0, responsible_tier: "platoon",
  reason: "because", confidence: "low", ...over
});

test("schema and module agree on enums, required fields and the checked-in fixtures", () => {
  const def = schema.$defs.annotation.properties;
  assert.deepEqual(def.responsible_tier.enum, A.ENUMS.tier);
  assert.deepEqual(def.judgment.enum, A.ENUMS.judgment);
  assert.deepEqual(def.confidence.enum, A.ENUMS.confidence);
  assert.deepEqual(def.finding.enum, [...A.ENUMS.finding, null]);
  assert.deepEqual(def.subject.properties.unit_kind.enum, [...A.ENUMS.unitKind, null]);
  assert.deepEqual(def.preferred_alternative.anyOf[1].properties.legality.enum, A.ENUMS.legality);
  assert.deepEqual([...schema.$defs.annotation.required].sort(), [...A.KEYS.annotation].sort());
  assert.deepEqual([...schema.required].sort(), [...A.KEYS.sidecar].sort());
  assert.deepEqual(schema.properties.evidence_policy.properties, Object.fromEntries(Object.entries(A.EVIDENCE_POLICY).map(([k, v]) => [k, { const: v }])));
  assert.equal(schema.properties.schema.const, A.SCHEMA);
  assert.equal(schema.properties.schema_version.const, A.VERSION);
});

test("the checked-in demo sidecar is valid, current, schema-conformant and covers every judgment", () => {
  const text = read("sidecar-v1-demo.json"), value = JSON.parse(text);
  assert.deepEqual(schemaValid(value), []);
  const { errors, warnings } = A.validateSidecar(value);
  assert.deepEqual([errors, warnings], [[], []]);
  assert.equal(text, A.serializeSidecar(demo(), { exported_at: D.exportedAt }), "fixture is stale: run fixtures/annotations/write-demo-sidecar.js");
  assert.deepEqual(new Set(value.annotations.map(a => a.judgment)), new Set(A.ENUMS.judgment));
  assert.deepEqual(new Set(value.annotations.map(a => a.view)), new Set(["actor", "referee"]));
  assert.ok(JSON.stringify(value).indexOf("synthetic") > 0);
});

test("roundtrip preserves replay, bundle and policy identity and is byte-stable", () => {
  const text = read("sidecar-v1-demo.json"), parsed = A.parseSidecar(text);
  assert.equal(parsed.migrated_from, null);
  assert.deepEqual(parsed.sidecar, JSON.parse(text));
  const again = A.serializeSidecar(parsed.sidecar);
  assert.equal(again, text);
  assert.equal(A.serializeSidecar(A.parseSidecar(again).sidecar), again);
  for (const a of parsed.sidecar.annotations) {
    assert.equal(a.identity.replay.id, "synthetic-replay-0001");
    assert.equal(a.identity.bundle.id, "synthetic-bundle-A");
    assert.equal(a.identity.policy.id, "synthetic-policy-v3");
    assert.equal(a.identity.replay.sha256, "0123456789abcdef".repeat(4));
  }
  assert.deepEqual(parsed.sidecar.annotations.map(a => [a.tick, a.decision?.tick ?? null]), [[1250, 1200], [1850, 1800], [1850, 1200], [2450, 2400], [1250, 1200]]);
  assert.deepEqual(parsed.sidecar.annotations[1].subject.mission, { id: "m-synthetic-7", revision: 3 });
  assert.deepEqual(parsed.sidecar.annotations[3].subject.mission, { id: "m-synthetic-9", revision: "r1" });
  assert.equal(A.exportFilename(parsed.sidecar), "synthetic-replay-0001.review-annotations.v1.json");
});

test("identifiers survive verbatim, including ones that are not safe JSON numbers", () => {
  const huge = "18446744073709551615", odd = "unit/with spaces & <tags>";
  const sidecar = A.createSidecar(D.identity(), [A.createAnnotation(draft({ subject: { unit: huge, unit_kind: "contact", platoon: odd, mission: { id: "m#1", revision: "00" } } }))]);
  const back = A.parseSidecar(A.serializeSidecar(sidecar)).sidecar.annotations[0].subject;
  assert.deepEqual(back, { unit: huge, unit_kind: "contact", platoon: odd, squad: null, mission: { id: "m#1", revision: "00" } });
  assert.equal(A.createAnnotation(draft({ subject: { unit: 4411 } })).subject.unit, "4411");
  assert.equal(A.createAnnotation(draft({ subject: { unit: 4411 } })).subject.unit_kind, "unspecified");
});

test("version 0 draft migrates preserving identities, discarding label flags and demoting hidden facts", () => {
  const raw = read("legacy-v0-draft.json"), migrated = A.parseSidecar(raw);
  assert.equal(migrated.migrated_from, 0);
  const [a, b, c] = migrated.sidecar.annotations;
  for (const x of migrated.sidecar.annotations) {
    assert.deepEqual([x.identity.replay.id, x.identity.bundle.id, x.identity.policy.id], ["synthetic-replay-0001", "synthetic-bundle-A", "synthetic-policy-v3"]);
    assert.equal(x.training_use, "none");
  }
  assert.deepEqual(migrated.sidecar.session_identity, a.identity);
  assert.deepEqual(migrated.sidecar.annotations.map(x => x.annotation_id), ["legacy-a", "legacy-b", "legacy-3"]);
  assert.deepEqual(a.subject, { unit: "4411", unit_kind: "unspecified", platoon: "2", squad: null, mission: { id: "m-synthetic-7", revision: 3 } });
  assert.deepEqual([a.ratings.effectiveness.score, a.ratings.efficiency.score, a.ratings.sanity.score], [2, 3, 4]);
  assert.equal(a.judgment, "preference");
  assert.equal(a.preferred_alternative.label, "advance");
  assert.equal(a.preferred_alternative.uses_referee_facts, false);
  assert.equal(a.decision.tick, 1200);
  assert.equal(b.view, "referee");
  assert.equal(b.responsible_tier, "unclear");
  assert.equal(b.judgment, "unusual_but_effective");
  assert.deepEqual(b.notes, [{ origin: "referee_view", actor_knowledge: "unknown", text: "Synthetic hidden battery at (1800, 900) was never disclosed to side 0." }]);
  assert.deepEqual(A.observationFacts(b), []);
  assert.equal(c.actor_side, 1);
  assert.match(c.reason, /without a recorded reason/);
  assert.deepEqual(migrated.warnings.length, 3);
  assert.ok(migrated.warnings.some(w => /training flag discarded/.test(w)));
  assert.deepEqual(schemaValid(migrated.sidecar), []);
  const text = A.serializeSidecar(migrated.sidecar);
  assert.equal(A.serializeSidecar(A.parseSidecar(text).sidecar), text, "migrated output is a stable v1 fixed point");
  assert.equal(A.actorViewCandidates(migrated.sidecar).candidates.length, 2);
});

test("unsupported, newer and malformed files are refused rather than guessed", () => {
  const good = JSON.parse(read("sidecar-v1-demo.json"));
  assert.throws(() => A.parseSidecar({ ...good, schema_version: 2 }), /newer than this viewer/);
  assert.throws(() => A.parseSidecar({ ...good, schema_version: 0 }), A.AnnotationError);
  assert.throws(() => A.parseSidecar({ version: 7, replay: "x", items: [] }), /unknown schema/);
  assert.throws(() => A.parseSidecar("{not json"), /not valid JSON/);
  assert.throws(() => A.parseSidecar([]), A.AnnotationError);
  assert.throws(() => A.parseSidecar({ version: 0, replay: "r", items: [{ tick: -1, tier: "unit", why: "x" }] }), A.AnnotationError);
  const noReplay = JSON.parse(read("sidecar-v1-demo.json")); noReplay.annotations[0].identity.replay.id = "";
  assert.throws(() => A.parseSidecar(noReplay), /replay identity is required/);
});

test("unknown actor facts cannot become observations", () => {
  const hidden = "Synthetic hidden battery";
  // 1. A referee-view fact can never be recorded as known to the actor.
  const forged = demo(); forged.annotations[4].notes[0].actor_knowledge = "known";
  assert.throws(() => A.parseSidecar(forged), /cannot be recorded as known to the actor/);
  // 2. A referee-view annotation cannot carry actor_view notes either.
  const mixed = A.createAnnotation(draft({ view: "referee", actor_side: null, notes: [{ origin: "referee_view", actor_knowledge: "unknown", text: hidden }] }));
  assert.throws(() => A.createAnnotation(draft({ view: "referee", actor_side: null, notes: [{ origin: "actor_view", actor_knowledge: "known", text: "x" }] })), /only hold referee_view notes/);
  assert.deepEqual(A.observationFacts(mixed), []);
  // 3. Actor-view annotation: only known actor_view facts are observations; unknown/unverified/referee text is withheld.
  const actor = A.createAnnotation(draft({ notes: [
    { origin: "actor_view", actor_knowledge: "known", text: "visible contact" },
    { origin: "actor_view", actor_knowledge: "unknown", text: "the view did not disclose the bridge" },
    { origin: "actor_view", actor_knowledge: "unverified", text: "maybe a second contact" },
    { origin: "referee_view", actor_knowledge: "unknown", text: hidden },
    { origin: "referee_view", actor_knowledge: "unverified", text: "debug guess" }] }));
  assert.deepEqual(A.observationFacts(actor), ["visible contact"]);
  const candidate = A.actorViewCandidate(actor);
  assert.deepEqual(candidate.observation_facts, ["visible contact"]);
  assert.equal(candidate.withheld_note_count, 4);
  const serialized = JSON.stringify(candidate);
  for (const secret of [hidden, "bridge", "second contact", "debug guess"]) assert.ok(!serialized.includes(secret), secret);
  // 4. An actor-view alternative cannot rely on referee-only facts.
  assert.throws(() => A.createAnnotation(draft({ judgment: "preference", preferred_alternative: { label: "go around the battery", uses_referee_facts: true } })), /may not rely on referee-only facts/);
  assert.equal(A.createAnnotation(draft({ view: "referee", actor_side: null, judgment: "preference", preferred_alternative: { label: "go around the battery", uses_referee_facts: true } })).preferred_alternative.uses_referee_facts, true);
  // 5. The schema agrees on the forged cases.
  assert.ok(schemaValid(forged).length > 0);
});

test("referee notes and referee-view annotations stay out of policy-label candidates", () => {
  const sidecar = demo(), out = A.actorViewCandidates(sidecar);
  assert.equal(out.schema, A.CANDIDATE_SCHEMA);
  assert.deepEqual(out.excluded, { referee_view: 1 });
  assert.equal(out.candidates.length, 4);
  assert.deepEqual(out.candidates.map(c => c.annotation_id), ["demo-1", "demo-2", "demo-3", "demo-4"]);
  const serialized = JSON.stringify(out);
  assert.ok(!serialized.includes("hidden artillery") && !serialized.includes("Debug view"));
  for (const c of out.candidates) {
    assert.equal(c.training_use, "none");
    assert.equal(c.requires_explicit_promotion, true);
    for (const forbidden of ["reason", "notes", "created_at"]) assert.ok(!(forbidden in c), forbidden);
    assert.equal(c.preferred_alternative === null || c.preferred_alternative.uses_referee_facts === false, true);
    assert.equal(c.preferred_alternative?.label, undefined);
    assert.equal(c.comparison?.other.label, undefined);
  }
  assert.equal(out.candidates[0].observation_facts.length, 1);
  assert.equal(A.actorViewCandidate(sidecar.annotations[4]), null);
  assert.equal(read("actor-view-candidates-demo.json"), `${JSON.stringify(out, null, 2)}\n`, "candidate fixture is stale");
  assert.equal(out.training_use, "none");
});

test("an annotation never becomes a training label", () => {
  const good = demo();
  for (const mutate of [a => { a.training_use = "label"; }, a => { a.training_use = true; }, a => { delete a.training_use; },
    a => { a.training_label = true; }, a => { a.label = "good"; }]) {
    const bad = JSON.parse(JSON.stringify(good)); mutate(bad.annotations[0]);
    assert.throws(() => A.parseSidecar(bad), A.AnnotationError);
    assert.ok(schemaValid(bad).length > 0);
  }
  for (const key of Object.keys(A.EVIDENCE_POLICY)) {
    const bad = JSON.parse(JSON.stringify(good)); bad.evidence_policy[key] = !bad.evidence_policy[key];
    assert.throws(() => A.parseSidecar(bad), /evidence_policy/);
  }
  assert.throws(() => A.createAnnotation(draft({ training_use: "label" })), /unknown annotation input field/);
  assert.throws(() => A.createAnnotation(draft({ label: true })), /unknown annotation input field/);
  assert.equal(A.createAnnotation(draft()).training_use, "none");
});

test("ties, cannot-judge and unusual-but-effective are first-class; ratings stay honest", () => {
  const rating = (name, v) => A.createAnnotation(draft({ ratings: { [name]: v } })).ratings[name];
  assert.deepEqual(rating("sanity", 5), { status: "rated", score: 5 });
  assert.deepEqual(rating("sanity", "cannot_judge"), { status: "cannot_judge", score: null });
  assert.deepEqual(rating("sanity", null), { status: "not_rated", score: null });
  for (const bad of [0, 6, 2.5, "x"]) assert.throws(() => rating("efficiency", bad), A.AnnotationError);
  assert.throws(() => A.createAnnotation(draft({ ratings: { speed: 3 } })), /unknown rating/);
  assert.throws(() => A.createAnnotation(draft({ judgment: "tie" })), /must say what it ties with/);
  const tie = A.createAnnotation(draft({ judgment: "tie", comparison: { relation: "tie", other: { label: "branch B", tick: 90 } } }));
  assert.equal(tie.comparison.other.tick, 90);
  assert.throws(() => A.createAnnotation(draft({ judgment: "cannot_judge", ratings: { sanity: 3 } })), /cannot carry rated scores/);
  assert.throws(() => A.createAnnotation(draft({ judgment: "cannot_judge", preferred_alternative: { label: "x" } })), /cannot prefer/);
  assert.equal(A.createAnnotation(draft({ judgment: "cannot_judge", ratings: { sanity: "cannot_judge" } })).judgment, "cannot_judge");
  assert.equal(A.createAnnotation(draft({ judgment: "unusual_but_effective", ratings: { effectiveness: 5, sanity: 2 } })).judgment, "unusual_but_effective");
  assert.throws(() => A.createAnnotation(draft({ judgment: "preference" })), /must name the alternative/);
  assert.throws(() => A.createAnnotation(draft({ preferred_alternative: { label: "x", legality: "recorded_candidate" } })), /candidate_ref/);
  assert.equal(A.createAnnotation(draft({ preferred_alternative: { label: "x", legality: "recorded_candidate", candidate_ref: "mode:hold" } })).preferred_alternative.candidate_ref, "mode:hold");
  assert.equal(A.createAnnotation(draft({ authorized_sacrifice: true, ratings: { efficiency: 4 } })).authorized_sacrifice, true);
});

test("required fields, views and locators are enforced", () => {
  assert.throws(() => A.createAnnotation(draft({ reason: "" })), /reason/);
  assert.throws(() => A.createAnnotation(draft({ reason: undefined })), /reason/);
  assert.throws(() => A.createAnnotation(draft({ confidence: "certain" })), /confidence/);
  assert.throws(() => A.createAnnotation(draft({ responsible_tier: "brigade" })), /responsible_tier/);
  assert.throws(() => A.createAnnotation(draft({ actor_side: null })), /actor-view annotation must name side/);
  assert.throws(() => A.createAnnotation(draft({ view: "referee", actor_side: 0 })), /no actor side/);
  assert.throws(() => A.createAnnotation(draft({ tick: -1 })), /tick/);
  assert.throws(() => A.createAnnotation(draft({ tick: 1.5 })), /tick/);
  assert.throws(() => A.createAnnotation(draft({ decision: { tick: 101 } })), /after the annotated tick/);
  assert.throws(() => A.createAnnotation(draft({ annotation_id: "has space" })), /annotation_id/);
  assert.throws(() => A.createAnnotation(draft({ identity: undefined })), A.AnnotationError);
  assert.throws(() => A.createAnnotation(draft({ created_at: "yesterday" })), /created_at/);
  const id = D.identity(); id.replay.sha256 = "ABC";
  assert.throws(() => A.createAnnotation(draft({ identity: id })), /sha256/);
  assert.throws(() => A.createAnnotation(draft({ notes: Array.from({ length: 21 }, () => ({ origin: "actor_view", actor_knowledge: "known", text: "x" })) })), /notes/);
  assert.throws(() => A.createAnnotation(null), A.AnnotationError);
  const result = A.validateSidecar({ ...demo(), annotations: [demo().annotations[0], demo().annotations[0]] });
  assert.ok(result.errors.some(e => /duplicate/.test(e)));
});

test("undeclared bundle/policy identity and mixed replay identities produce warnings, not silent acceptance", () => {
  const bare = A.identityFromReplay(D.replay);
  assert.equal(bare.replay.id, "synthetic-demo-replay#seed-7");
  assert.equal(bare.replay.id_source, "derived_name_seed");
  assert.deepEqual(bare.bundle, { id: null, version: null, sha256: null });
  const sidecar = A.createSidecar(bare, [A.createAnnotation(draft({ identity: bare }))]);
  assert.deepEqual(A.validateSidecar(sidecar).warnings.length, 2);
  const mixed = A.createSidecar(D.identity(), [A.createAnnotation(draft({ identity: { ...D.identity(), replay: { ...D.identity().replay, id: "other-replay" } } }))]);
  assert.ok(A.validateSidecar(mixed).warnings.some(w => /not the session replay/.test(w)));
  assert.equal(A.identityFromReplay({}, { replay: { sha256: "NOTHEX" } }).replay.sha256, null);
  assert.equal(A.identityFromReplay({ name: "n", seed: "s" }).replay.id, "n#seed-s");
});

test("replay evidence passed to the model is never modified", () => {
  const replay = deepFreeze(JSON.parse(JSON.stringify(D.replay)));
  const view = deepFreeze(JSON.parse(JSON.stringify(D.viewerContext(1850, "referee", "4412", "2"))));
  const before = JSON.stringify([replay, view]);
  const identity = A.identityFromReplay(replay, deepFreeze({ replay: { id: "r" }, bundle: { id: "b" }, policy: { id: "p" } }));
  const context = A.contextFromViewer(view);
  A.createAnnotation({ tick: context.tick, view: context.view, actor_side: context.actor_side, subject: context.subject, annotation_id: "frozen-1",
    identity, decision: context.decisions[0], reason: "r", confidence: "low", responsible_tier: "unit" });
  assert.equal(JSON.stringify([replay, view]), before);
  // The annotation holds copies, not references into the evidence.
  assert.notEqual(context.subject.mission, view.state.mission);
  assert.notEqual(identity.replay, replay);
});

test("viewer context: view and side, subject kinds, decision references", () => {
  const actor = A.contextFromViewer(D.viewerContext(1850, "side1", "4412", "2"));
  assert.deepEqual([actor.view, actor.actor_side], ["actor", 1]);
  assert.deepEqual(actor.subject, { unit: "4412", unit_kind: "own_unit", platoon: "2", squad: null, mission: { id: "m-synthetic-7", revision: 3 } });
  assert.deepEqual(actor.decisions.map(d => d.tick), [1800, 1200, 600]);
  assert.deepEqual(actor.decisions[1], { tick: 1200, side: 0, tier: "squad", event: "mode_change", platoon: "2", detail_hash: A.fnv1a32("synthetic: advance -> hold") });
  const referee = A.contextFromViewer(D.viewerContext(500, "referee", null, null));
  assert.deepEqual([referee.view, referee.actor_side, referee.decisions, referee.subject.unit, referee.subject.mission], ["referee", null, [], null, null]);
  const contact = A.contextFromViewer({ ...D.viewerContext(700, "side0"), selection: { kind: "contact", id: 77 } });
  assert.deepEqual([contact.subject.unit, contact.subject.unit_kind], ["77", "contact"]);
  const routine = A.contextFromViewer(D.viewerContext(1850, "side0"), { isRoutine: e => e.event === "mode_change", limit: 2 });
  assert.deepEqual(routine.decisions.map(d => d.event), ["mission_report", "platoon_plan"]);
  assert.equal(A.fnv1a32("abc"), "1a47e90b");
  assert.equal(A.contextFromViewer({ tick: 5, mode: "side0", state: null, selection: { kind: "weird", id: 1 } }).subject.unit, null);
});

test("merge adds only new ids for the same replay and refuses another replay", () => {
  const base = demo(), extra = A.createAnnotation(draft({ annotation_id: "extra-1" }));
  const incoming = A.createSidecar(base.session_identity, [base.annotations[0], extra]);
  const merged = A.mergeSidecars(base, incoming);
  assert.deepEqual([merged.added, merged.skipped], [["extra-1"], ["demo-1"]]);
  assert.equal(merged.sidecar.annotations.length, 6);
  const other = A.createSidecar(A.identityFromReplay({ name: "other", seed: 1 }), []);
  assert.throws(() => A.mergeSidecars(base, other), /not "synthetic-replay-0001"/);
  assert.throws(() => A.addAnnotation(base, base.annotations[0]), /duplicate annotation id/);
  assert.equal(A.removeAnnotation(base, "demo-2").annotations.length, 4);
  assert.equal(A.nextAnnotationId(base, 9), "ann-t9-1");
  assert.equal(A.nextAnnotationId(A.createSidecar(base.session_identity, [A.createAnnotation(draft({ annotation_id: "ann-t100-1" }))]), 100), "ann-t100-2");
});

test("serialization is canonical, refuses invalid data and builds safe file names", () => {
  const text = A.serializeSidecar(demo(), { exported_at: "2026-01-02T03:04:05Z" });
  assert.ok(text.endsWith("}\n"));
  assert.equal(JSON.parse(text).exported_at, "2026-01-02T03:04:05Z");
  const keys = Object.keys(JSON.parse(text)); assert.deepEqual(keys, [...keys].sort());
  assert.throws(() => A.serializeSidecar(demo(), { exported_at: "soon" }), /exported_at/);
  assert.throws(() => A.serializeSidecar({ ...demo(), annotations: "no" }), A.AnnotationError);
  const odd = A.createSidecar(A.identityFromReplay({ name: "../../Weird name?*", seed: 1 }), []);
  assert.equal(A.exportFilename(odd), "Weird-name-seed-1.review-annotations.v1.json");
});

// ---- review panel against a jsdom-free DOM stub. This exercises panel logic, NOT real browser rendering. ----
class StubElement {
  constructor(tag, doc) { Object.assign(this, { tag, doc, children: [], attrs: {}, listeners: {}, className: "", hidden: false, disabled: false, checked: false, open: false, _value: "", _text: "" }); this.classList = { add: c => { this.className = `${this.className} ${c}`.trim(); } }; }
  append(...kids) { for (const k of kids) this.children.push(typeof k === "string" ? { tag: "#text", children: [], textContent: k } : k); }
  replaceChildren(...kids) { this.children = []; this.append(...kids); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); }
  removeEventListener() {}
  get firstChild() { return this.children[0]; }
  get textContent() { return this._text + this.children.map(c => c.textContent).join(""); }
  set textContent(v) { this.children = []; this._text = String(v); }
  get value() {
    if (this.tag === "option") return this.attrs.value ?? this.textContent;
    if (this.tag !== "select") return this._value;
    const values = this.children.map(c => c.value);
    return values.includes(this._value) ? this._value : values[0] ?? "";
  }
  set value(v) { this._value = String(v); }
  fire(type, event = {}) { for (const fn of this.listeners[type] || []) fn({ target: this, ...event }); }
}
function stubDocument() {
  const doc = { head: null, body: null, ids: new Map(), createElement(tag) { const e = new StubElement(tag, doc); return e; }, getElementById(id) { return doc.ids.get(id) || null; } };
  doc.head = doc.createElement("head");
  const original = doc.head.append.bind(doc.head);
  doc.head.append = (...kids) => { for (const k of kids) if (k.attrs?.id) doc.ids.set(k.attrs.id, k); original(...kids); };
  return doc;
}
function walk(node, visit) { visit(node); for (const child of node.children) walk(child, visit); }
function findButton(host, label) { let found = null; walk(host, n => { if (n.tag === "button" && n.textContent === label) found = n; }); assert.ok(found, `button ${label}`); return found; }
function mount(over = {}) {
  const doc = stubDocument(), host = doc.createElement("section"), downloads = [], view = { ctx: D.viewerContext(1850, "side0", "4412", "2") }, calls = { pause: 0, seek: [], setView: [] };
  const store = new Map(), storage = { getItem: k => store.get(k) ?? null, setItem: (k, v) => store.set(k, v) };
  const win = { listeners: {}, addEventListener(t, fn) { (this.listeners[t] ||= []).push(fn); } };
  const panel = A.mountPanel(host, {
    document: doc, window: win, data: D.replay, declared: D.declared, storage, getContext: () => view.ctx, now: () => "2026-11-13T10:00:00Z",
    download: (text, name) => downloads.push({ text, name }), pause: () => { calls.pause++; }, seek: t => calls.seek.push(t), setView: v => calls.setView.push(v), ...over
  });
  return { doc, host, panel, downloads, view, calls, store, storage, win };
}

test("panel (DOM stub): add, export, and the exported file is a valid sidecar", () => {
  const t = mount(), f = t.panel.fields;
  assert.equal(t.host.hidden, false);
  assert.ok(t.doc.getElementById("ach-annotations-style"));
  assert.equal(f["replay-id"].value, "synthetic-replay-0001");
  assert.equal(findButton(t.host, "Export sidecar (.json)").disabled, true);
  findButton(t.host, "Add annotation").fire("click");
  assert.equal(t.panel.sidecar().annotations.length, 0, "a reason is required");
  assert.match(t.host.textContent, /reason/);
  f.reason.value = "  Held when it should advance.  "; f.tier.value = "squad"; f.judgment.value = "preference"; f.confidence.value = "high";
  f.effectiveness.value = "2"; f.efficiency.value = "cannot_judge"; f.sanity.value = "not_rated"; f.finding.value = "wrong_mode";
  f["alt-label"].value = "advance"; f["alt-kind"].value = "mode"; f["alt-legality"].value = "recorded_candidate"; f["alt-ref"].value = "mode:advance";
  f["note-actor"].value = "visible contact"; f["note-referee"].value = "hidden battery"; f.sacrifice.checked = true;
  findButton(t.host, "Add annotation").fire("click");
  const [a] = t.panel.sidecar().annotations;
  assert.deepEqual([a.annotation_id, a.created_at, a.tick, a.view, a.actor_side, a.responsible_tier, a.judgment, a.confidence], ["ann-t1850-1", "2026-11-13T10:00:00Z", 1850, "actor", 0, "squad", "preference", "high"]);
  assert.equal(a.reason, "Held when it should advance.");
  assert.deepEqual(a.ratings, { effectiveness: { status: "rated", score: 2 }, efficiency: { status: "cannot_judge", score: null }, sanity: { status: "not_rated", score: null } });
  assert.deepEqual(a.subject, { unit: "4412", unit_kind: "own_unit", platoon: "2", squad: null, mission: { id: "m-synthetic-7", revision: 3 } });
  assert.deepEqual([a.decision.tick, a.decision.event], [1800, "mission_report"]);
  assert.deepEqual(A.observationFacts(a), ["visible contact"]);
  assert.equal(a.notes.length, 2);
  assert.equal(a.training_use, "none");
  assert.equal(a.identity.bundle.sha256, "fedcba9876543210".repeat(4));
  assert.equal(f.reason.value, "", "form is cleared after adding");
  assert.equal(t.panel.isDirty(), true);
  assert.ok(t.store.size === 1, "draft persisted to injected storage");
  findButton(t.host, "Export sidecar (.json)").fire("click");
  assert.equal(t.downloads.length, 1);
  assert.equal(t.downloads[0].name, "synthetic-replay-0001.review-annotations.v1.json");
  const exported = A.parseSidecar(t.downloads[0].text);
  assert.equal(exported.sidecar.exported_at, "2026-11-13T10:00:00Z");
  assert.deepEqual(exported.sidecar.annotations, t.panel.sidecar().annotations);
  assert.deepEqual(schemaValid(JSON.parse(t.downloads[0].text)), []);
  assert.equal(t.panel.isDirty(), false);
  assert.ok(t.calls.pause === 0, "pause is only requested by focus events");
});

test("panel (DOM stub): referee view keeps unknown facts out of actor notes; bad hashes block saving", () => {
  const t = mount(), f = t.panel.fields;
  t.view.ctx = D.viewerContext(1250, "referee", "4411", "2"); t.panel.refresh();
  assert.equal(f["note-actor"].disabled, true);
  assert.equal(f["alt-referee"].disabled, false);
  f.reason.value = "debug"; f["note-actor"].value = "should be ignored"; f["note-referee"].value = "hidden battery";
  f["alt-label"].value = "flank"; f["alt-referee"].checked = true;
  findButton(t.host, "Add annotation").fire("click");
  assert.equal(t.panel.sidecar().annotations.length, 1, t.host.textContent.slice(-300));
  const [a] = t.panel.sidecar().annotations;
  assert.deepEqual([a.view, a.actor_side], ["referee", null]);
  assert.deepEqual(a.notes, [{ origin: "referee_view", actor_knowledge: "unknown", text: "hidden battery" }]);
  assert.equal(a.preferred_alternative.uses_referee_facts, true);
  assert.deepEqual(A.observationFacts(a), []);
  assert.equal(A.actorViewCandidates(t.panel.sidecar()).candidates.length, 0);
  f["bundle-sha"].value = "not-a-hash"; f["bundle-sha"].fire("input"); f.reason.value = "again";
  findButton(t.host, "Add annotation").fire("click");
  assert.equal(t.panel.sidecar().annotations.length, 1);
  assert.match(t.host.textContent, /Fix the bundle SHA-256/);
  findButton(t.host, "Export sidecar (.json)").fire("click");
  assert.equal(t.downloads.length, 0, "export is blocked by the malformed hash");
});

test("panel fills late evidence declarations in drafts and refuses to overwrite a conflicting identity", () => {
  const t = mount({ declared: {} }), f = t.panel.fields;
  f.reason.value = "review before looking up bundle and policy";
  findButton(t.host, "Add annotation").fire("click");
  assert.equal(t.panel.sidecar().annotations.length, 1);
  const exportButton = findButton(t.host, "Export sidecar (.json)");
  exportButton.fire("click");
  assert.equal(t.downloads.length, 0);
  assert.match(t.host.textContent, /bundle identity.*policy identity/i);
  f["bundle-id"].value = "campaign";
  f["bundle-version"].value = "build-1";
  f["policy-id"].value = "main";
  f["policy-sha"].value = "a".repeat(64);
  exportButton.fire("click");
  assert.equal(t.downloads.length, 1, t.host.textContent);
  const sidecar = A.parseSidecar(t.downloads[0].text).sidecar;
  assert.deepEqual(sidecar.annotations[0].identity, sidecar.session_identity);
  f["bundle-version"].value = "different-build";
  exportButton.fire("click");
  assert.equal(t.downloads.length, 1);
  assert.match(t.host.textContent, /bundle version conflicts/);
});

test("rejects annotations after the recording and decisions attributed to another actor", () => {
  assert.throws(() => A.createAnnotation(draft({ tick: 3001 })), /after the replay's final tick/);
  const decision = A.decisionRef({ tick: 5, side: 1, event: "command", tier: "unit" });
  assert.throws(() => A.createAnnotation(draft({ decision, actor_side: 0 })), /decision.*same side/);
});

test("panel (DOM stub): tie field, focus pause, jump, remove, restore and import", async () => {
  const t = mount(), f = t.panel.fields;
  assert.equal(f.tie.disabled, true);
  f.judgment.value = "tie"; f.judgment.fire("change");
  assert.equal(f.tie.disabled, false);
  f.reason.value = "equal"; findButton(t.host, "Add annotation").fire("click");
  assert.equal(t.panel.sidecar().annotations.length, 0, "a tie needs its comparison");
  f.tie.value = "other branch"; findButton(t.host, "Add annotation").fire("click");
  assert.equal(t.panel.sidecar().annotations[0].comparison.other.label, "other branch");
  t.host.fire("focusin"); assert.equal(t.calls.pause, 1);
  findButton(t.host, "Go to").fire("click");
  assert.deepEqual([t.calls.setView, t.calls.seek], [["side0"], [1850]]);
  const again = mount({ storage: t.storage });
  assert.equal(again.panel.sidecar().annotations.length, 1, "draft restored for the same replay");
  assert.equal(again.panel.isDirty(), true);
  findButton(t.host, "Remove").fire("click");
  assert.equal(t.panel.sidecar().annotations.length, 0);
  // Import: same replay merges (and migrates v0); another replay is refused.
  const file = text => ({ target: { files: [{ text: async () => text }], value: "x" } });
  let input = null; walk(t.host, n => { if (n.tag === "input" && n.attrs.type === "file") input = n; });
  await Promise.all(input.listeners.change.map(fn => fn(file(read("sidecar-v1-demo.json")))));
  assert.equal(t.panel.sidecar().annotations.length, 5);
  await Promise.all(input.listeners.change.map(fn => fn(file(read("legacy-v0-draft.json")))));
  assert.equal(t.panel.sidecar().annotations.length, 8);
  assert.match(t.host.textContent, /migrated from version 0/);
  const foreign = A.serializeSidecar(A.createSidecar(A.identityFromReplay({ name: "elsewhere", seed: 2 }), []));
  await Promise.all(input.listeners.change.map(fn => fn(file(foreign))));
  assert.match(t.host.textContent, /Import refused/);
  assert.equal(t.panel.sidecar().annotations.length, 8);
  assert.deepEqual(A.validateSidecar(t.panel.sidecar()).errors, []);
});

test("panel survives unusable storage", () => {
  const t = mount({ storage: { getItem() { throw new Error("blocked"); }, setItem() { throw new Error("blocked"); } } });
  t.panel.fields.reason.value = "still works"; findButton(t.host, "Add annotation").fire("click");
  assert.equal(t.panel.sidecar().annotations.length, 1);
});
