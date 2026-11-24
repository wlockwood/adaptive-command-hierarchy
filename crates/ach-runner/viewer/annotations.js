/* Replay-review annotation sidecar: pure model, portable JSON, optional review panel.
 *
 * Annotations are SIDECAR records about a recorded replay. They never edit replay
 * evidence, they are never training labels (`training_use` is always "none"), and
 * facts the acting brain could not see (referee-view or "unknown to actor" notes)
 * can never be exposed as observations. No network, no storage requirement, no
 * controller re-run. The same file loads in a browser page and under node.
 */
(function (root) {
  "use strict";
  const SCHEMA = "ach.replay-review-annotations";
  const CANDIDATE_SCHEMA = "ach.replay-review-actor-view-candidates";
  const VERSION = 1;
  const ENUMS = Object.freeze({
    view: ["actor", "referee"],
    tier: ["strategy", "operations", "quartermaster", "platoon", "squad", "unit", "unclear"],
    // Training Workflow V2 section 10.2 routing categories; a diagnostic tag, not a corrective action.
    finding: ["wrong_mode", "executor_fault", "missing_candidate", "missing_information", "unsupported_pursuit",
      "global_objective_conflict", "reward_or_evaluator_exploit", "unclear_cause"],
    judgment: ["rating", "unusual_but_effective", "tie", "preference", "cannot_judge"],
    ratingStatus: ["not_rated", "rated", "cannot_judge"],
    confidence: ["low", "medium", "high"],
    unitKind: ["own_unit", "contact", "feature", "unspecified"],
    noteOrigin: ["actor_view", "referee_view"],
    actorKnowledge: ["known", "unknown", "unverified"],
    alternativeKind: ["mode", "candidate", "order", "other"],
    legality: ["recorded_candidate", "reviewer_asserted_legal"],
    comparison: ["tie"],
    idSource: ["supplied", "derived_name_seed"]
  });
  const RATING_NAMES = ["effectiveness", "efficiency", "sanity"];
  const EVIDENCE_POLICY = Object.freeze({
    sidecar_only: true,
    evidence_edited: false,
    automatic_training_label: false,
    referee_notes_in_policy_labels: false,
    unknown_actor_facts_as_observations: false
  });
  const KEYS = Object.freeze({
    sidecar: ["schema", "schema_version", "exported_at", "evidence_policy", "session_identity", "annotations"],
    identity: ["replay", "bundle", "policy"],
    replay: ["id", "id_source", "name", "seed", "sha256", "final_tick", "ticks_per_second"],
    component: ["id", "version", "sha256"],
    annotation: ["annotation_id", "created_at", "identity", "tick", "decision", "subject", "view", "actor_side",
      "responsible_tier", "finding", "judgment", "ratings", "authorized_sacrifice", "reason", "confidence",
      "comparison", "preferred_alternative", "notes", "training_use"],
    decision: ["tick", "side", "tier", "event", "platoon", "detail_hash"],
    subject: ["unit", "unit_kind", "platoon", "squad", "mission"],
    mission: ["id", "revision"],
    rating: ["status", "score"],
    alternative: ["kind", "label", "candidate_ref", "legality", "uses_referee_facts"],
    comparisonBody: ["relation", "other"],
    other: ["label", "tick"],
    note: ["origin", "actor_knowledge", "text"]
  });
  const SHA = /^[0-9a-f]{64}$/, HASH8 = /^[0-9a-f]{8}$/;
  const ANNOTATION_ID = /^[A-Za-z0-9][A-Za-z0-9._:#-]{0,119}$/;
  const TIMESTAMP = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?Z$/;
  const LIMITS = Object.freeze({ id: 200, label: 300, reason: 4000, note: 2000, notes: 20 });

  class AnnotationError extends Error {
    constructor(message, errors) { super(message); this.name = "AnnotationError"; this.errors = errors || []; }
  }
  const rec = v => v !== null && typeof v === "object" && !Array.isArray(v);
  const whole = v => Number.isSafeInteger(v) && v >= 0;
  const str = (v, max = LIMITS.id) => typeof v === "string" && v.length > 0 && v.length <= max;
  const clone = v => v === undefined ? v : JSON.parse(JSON.stringify(v));
  function canonical(v) {
    if (Array.isArray(v)) return v.map(canonical);
    if (rec(v)) { const out = {}; for (const k of Object.keys(v).sort()) out[k] = canonical(v[k]); return out; }
    return v;
  }
  function fnv1a32(value) {
    let h = 0x811c9dc5;
    for (let i = 0; i < value.length; i++) { h ^= value.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
    return h.toString(16).padStart(8, "0");
  }
  const isoOrNull = v => typeof v === "string" && TIMESTAMP.test(v) ? v : null;

  // ---- validation ---------------------------------------------------------------------------
  function shape(value, keys, path, errors) {
    if (!rec(value)) { errors.push(`${path}: expected an object`); return false; }
    for (const k of keys) if (!(k in value)) errors.push(`${path}.${k}: missing`);
    for (const k of Object.keys(value)) if (!keys.includes(k)) errors.push(`${path}.${k}: unknown field`);
    return keys.every(k => k in value);
  }
  function oneOf(value, list, path, errors) {
    if (!list.includes(value)) errors.push(`${path}: must be one of ${list.join(", ")}`);
  }
  const maybe = (value, test) => value === null || test(value);

  function validateComponent(c, path, errors) {
    if (!shape(c, KEYS.component, path, errors)) return;
    if (!maybe(c.id, str)) errors.push(`${path}.id: expected a non-empty string or null`);
    if (!maybe(c.version, str)) errors.push(`${path}.version: expected a non-empty string or null`);
    if (!maybe(c.sha256, v => typeof v === "string" && SHA.test(v))) errors.push(`${path}.sha256: expected 64 lowercase hex characters or null`);
  }
  function validateIdentity(identity, path, errors) {
    if (!shape(identity, KEYS.identity, path, errors)) return;
    const r = identity.replay;
    if (shape(r, KEYS.replay, `${path}.replay`, errors)) {
      if (!str(r.id)) errors.push(`${path}.replay.id: a replay identity is required`);
      oneOf(r.id_source, ENUMS.idSource, `${path}.replay.id_source`, errors);
      if (!maybe(r.name, str)) errors.push(`${path}.replay.name: expected a non-empty string or null`);
      if (!maybe(r.seed, v => Number.isSafeInteger(v) || str(v))) errors.push(`${path}.replay.seed: expected an integer, string or null`);
      if (!maybe(r.sha256, v => typeof v === "string" && SHA.test(v))) errors.push(`${path}.replay.sha256: expected 64 lowercase hex characters or null`);
      if (!maybe(r.final_tick, whole)) errors.push(`${path}.replay.final_tick: expected a non-negative integer or null`);
      if (!maybe(r.ticks_per_second, v => Number.isFinite(v) && v > 0)) errors.push(`${path}.replay.ticks_per_second: expected a positive number or null`);
    }
    validateComponent(identity.bundle, `${path}.bundle`, errors);
    validateComponent(identity.policy, `${path}.policy`, errors);
  }
  function validateRating(r, path, errors) {
    if (!shape(r, KEYS.rating, path, errors)) return;
    oneOf(r.status, ENUMS.ratingStatus, `${path}.status`, errors);
    if (r.status === "rated") {
      if (!Number.isInteger(r.score) || r.score < 1 || r.score > 5) errors.push(`${path}.score: a rated value must be an integer from 1 to 5`);
    } else if (r.score !== null) errors.push(`${path}.score: must be null unless status is rated`);
  }
  function validateAnnotation(a, path = "annotation") {
    const errors = [];
    if (!shape(a, KEYS.annotation, path, errors)) return errors;
    if (typeof a.annotation_id !== "string" || !ANNOTATION_ID.test(a.annotation_id)) errors.push(`${path}.annotation_id: expected 1-120 characters of letters, digits and . _ : # -`);
    if (!maybe(a.created_at, v => typeof v === "string" && TIMESTAMP.test(v))) errors.push(`${path}.created_at: expected a UTC ISO-8601 timestamp (...Z) or null`);
    validateIdentity(a.identity, `${path}.identity`, errors);
    if (!whole(a.tick)) errors.push(`${path}.tick: expected a non-negative native tick`);
    else if (whole(a.identity?.replay?.final_tick) && a.tick > a.identity.replay.final_tick) errors.push(`${path}.tick: occurs after the replay's final tick`);
    if (a.decision !== null && shape(a.decision, KEYS.decision, `${path}.decision`, errors)) {
      const d = a.decision;
      if (!whole(d.tick)) errors.push(`${path}.decision.tick: expected a non-negative native tick`);
      else if (whole(a.tick) && d.tick > a.tick) errors.push(`${path}.decision.tick: a decision recorded after the annotated tick cannot be attached`);
      if (!maybe(d.side, v => v === 0 || v === 1)) errors.push(`${path}.decision.side: expected 0, 1 or null`);
      else if (a.view === "actor" && d.side !== null && d.side !== a.actor_side) errors.push(`${path}.decision.side: must name the same side as the actor view`);
      for (const k of ["tier", "event", "platoon"]) if (!maybe(d[k], v => str(v))) errors.push(`${path}.decision.${k}: expected a non-empty string or null`);
      if (!maybe(d.detail_hash, v => typeof v === "string" && HASH8.test(v))) errors.push(`${path}.decision.detail_hash: expected 8 lowercase hex characters or null`);
    }
    const s = a.subject;
    if (shape(s, KEYS.subject, `${path}.subject`, errors)) {
      if (!maybe(s.unit, str)) errors.push(`${path}.subject.unit: expected a non-empty string or null`);
      if (!maybe(s.unit_kind, v => ENUMS.unitKind.includes(v))) errors.push(`${path}.subject.unit_kind: must be one of ${ENUMS.unitKind.join(", ")} or null`);
      if ((s.unit === null) !== (s.unit_kind === null)) errors.push(`${path}.subject.unit_kind: must be set exactly when unit is set`);
      for (const k of ["platoon", "squad"]) if (!maybe(s[k], str)) errors.push(`${path}.subject.${k}: expected a non-empty string or null`);
      if (s.mission !== null && shape(s.mission, KEYS.mission, `${path}.subject.mission`, errors)) {
        if (!str(s.mission.id)) errors.push(`${path}.subject.mission.id: expected a non-empty string`);
        if (!maybe(s.mission.revision, v => whole(v) || str(v))) errors.push(`${path}.subject.mission.revision: expected an integer, string or null`);
      }
    }
    oneOf(a.view, ENUMS.view, `${path}.view`, errors);
    if (a.view === "actor" && a.actor_side !== 0 && a.actor_side !== 1) errors.push(`${path}.actor_side: an actor-view annotation must name side 0 or 1`);
    if (a.view === "referee" && a.actor_side !== null) errors.push(`${path}.actor_side: a referee-view annotation has no actor side`);
    oneOf(a.responsible_tier, ENUMS.tier, `${path}.responsible_tier`, errors);
    if (a.finding !== null) oneOf(a.finding, ENUMS.finding, `${path}.finding`, errors);
    oneOf(a.judgment, ENUMS.judgment, `${path}.judgment`, errors);
    let ratedAny = false;
    if (shape(a.ratings, RATING_NAMES, `${path}.ratings`, errors)) {
      for (const name of RATING_NAMES) {
        validateRating(a.ratings[name], `${path}.ratings.${name}`, errors);
        if (rec(a.ratings[name]) && a.ratings[name].status === "rated") ratedAny = true;
      }
    }
    if (typeof a.authorized_sacrifice !== "boolean") errors.push(`${path}.authorized_sacrifice: expected a boolean`);
    if (!str(a.reason, LIMITS.reason)) errors.push(`${path}.reason: a reason (1-${LIMITS.reason} characters) is required`);
    oneOf(a.confidence, ENUMS.confidence, `${path}.confidence`, errors);
    if (a.comparison !== null && shape(a.comparison, KEYS.comparisonBody, `${path}.comparison`, errors)) {
      oneOf(a.comparison.relation, ENUMS.comparison, `${path}.comparison.relation`, errors);
      if (shape(a.comparison.other, KEYS.other, `${path}.comparison.other`, errors)) {
        if (!str(a.comparison.other.label, LIMITS.label)) errors.push(`${path}.comparison.other.label: describe what this ties with`);
        if (!maybe(a.comparison.other.tick, whole)) errors.push(`${path}.comparison.other.tick: expected a non-negative integer or null`);
      }
    }
    const alt = a.preferred_alternative;
    if (alt !== null && shape(alt, KEYS.alternative, `${path}.preferred_alternative`, errors)) {
      oneOf(alt.kind, ENUMS.alternativeKind, `${path}.preferred_alternative.kind`, errors);
      if (!str(alt.label, LIMITS.label)) errors.push(`${path}.preferred_alternative.label: describe the preferred alternative`);
      if (!maybe(alt.candidate_ref, str)) errors.push(`${path}.preferred_alternative.candidate_ref: expected a non-empty string or null`);
      oneOf(alt.legality, ENUMS.legality, `${path}.preferred_alternative.legality`, errors);
      if (alt.legality === "recorded_candidate" && alt.candidate_ref === null) errors.push(`${path}.preferred_alternative.candidate_ref: required when legality is recorded_candidate`);
      if (typeof alt.uses_referee_facts !== "boolean") errors.push(`${path}.preferred_alternative.uses_referee_facts: expected a boolean`);
      else if (alt.uses_referee_facts && a.view === "actor") errors.push(`${path}.preferred_alternative: an actor-view alternative may not rely on referee-only facts`);
    }
    if (!Array.isArray(a.notes) || a.notes.length > LIMITS.notes) errors.push(`${path}.notes: expected an array of at most ${LIMITS.notes} notes`);
    else a.notes.forEach((n, i) => {
      const p = `${path}.notes[${i}]`;
      if (!shape(n, KEYS.note, p, errors)) return;
      oneOf(n.origin, ENUMS.noteOrigin, `${p}.origin`, errors);
      oneOf(n.actor_knowledge, ENUMS.actorKnowledge, `${p}.actor_knowledge`, errors);
      if (!str(n.text, LIMITS.note)) errors.push(`${p}.text: expected 1-${LIMITS.note} characters`);
      if (n.origin === "referee_view" && n.actor_knowledge === "known") errors.push(`${p}.actor_knowledge: a referee-view fact cannot be recorded as known to the actor`);
      if (a.view === "referee" && n.origin !== "referee_view") errors.push(`${p}.origin: a referee-view annotation can only hold referee_view notes`);
    });
    if (a.judgment === "tie" && a.comparison === null) errors.push(`${path}.comparison: a tie judgment must say what it ties with`);
    if (a.judgment === "preference" && alt === null) errors.push(`${path}.preferred_alternative: a preference judgment must name the alternative`);
    if (a.judgment === "cannot_judge") {
      if (ratedAny) errors.push(`${path}.ratings: a cannot_judge annotation cannot carry rated scores`);
      if (alt !== null) errors.push(`${path}.preferred_alternative: a cannot_judge annotation cannot prefer an alternative`);
    }
    if (a.training_use !== "none") errors.push(`${path}.training_use: must be "none"; an annotation never becomes a training label automatically`);
    return errors;
  }
  function validateSidecar(sidecar) {
    const errors = [], warnings = [];
    if (!shape(sidecar, KEYS.sidecar, "sidecar", errors)) return { errors, warnings };
    if (sidecar.schema !== SCHEMA) errors.push(`sidecar.schema: expected "${SCHEMA}"`);
    if (sidecar.schema_version !== VERSION) errors.push(`sidecar.schema_version: expected ${VERSION}`);
    if (!maybe(sidecar.exported_at, v => typeof v === "string" && TIMESTAMP.test(v))) errors.push("sidecar.exported_at: expected a UTC ISO-8601 timestamp (...Z) or null");
    if (!rec(sidecar.evidence_policy) || Object.keys(EVIDENCE_POLICY).some(k => sidecar.evidence_policy[k] !== EVIDENCE_POLICY[k]) ||
        Object.keys(sidecar.evidence_policy).length !== Object.keys(EVIDENCE_POLICY).length) errors.push("sidecar.evidence_policy: must state exactly the sidecar-only, no-label, no-referee-leak policy");
    validateIdentity(sidecar.session_identity, "sidecar.session_identity", errors);
    if (!Array.isArray(sidecar.annotations)) errors.push("sidecar.annotations: expected an array");
    else {
      const seen = new Set(), gaps = new Set();
      sidecar.annotations.forEach((a, i) => {
        errors.push(...validateAnnotation(a, `sidecar.annotations[${i}]`));
        if (rec(a) && typeof a.annotation_id === "string") {
          if (seen.has(a.annotation_id)) errors.push(`sidecar.annotations[${i}].annotation_id: duplicate "${a.annotation_id}"`);
          seen.add(a.annotation_id);
        }
        if (rec(a) && rec(a.identity) && rec(a.identity.replay) && rec(sidecar.session_identity) && rec(sidecar.session_identity.replay) &&
            a.identity.replay.id !== sidecar.session_identity.replay.id) warnings.push(`annotation "${a.annotation_id}" names replay "${a.identity.replay.id}", not the session replay`);
        if (rec(a) && rec(a.identity)) for (const part of ["bundle", "policy"]) if (rec(a.identity[part]) && a.identity[part].id === null) gaps.add(part);
      });
      for (const part of [...gaps].sort()) warnings.push(`${part} identity is not declared on some annotations; add its id before sharing`);
    }
    return { errors, warnings };
  }
  function assertValid(result, message) {
    if (result.errors.length) throw new AnnotationError(`${message}: ${result.errors[0]}${result.errors.length > 1 ? ` (+${result.errors.length - 1} more)` : ""}`, result.errors);
  }

  // ---- construction -------------------------------------------------------------------------
  function normalizeRating(value) {
    if (value === undefined || value === null) return { status: "not_rated", score: null };
    if (value === "cannot_judge") return { status: "cannot_judge", score: null };
    if (typeof value === "number") return { status: "rated", score: value };
    if (rec(value)) return { status: value.status, score: value.score === undefined ? null : value.score };
    return { status: String(value), score: null };
  }
  /** Replay identity from the already loaded recording, plus reviewer-declared extras. Never reads outcomes. */
  function identityFromReplay(data, declared = {}) {
    const d = rec(data) ? data : {};
    const supplied = declared.replay?.id;
    const name = str(d.name) ? d.name : null;
    const seed = Number.isSafeInteger(d.seed) || str(d.seed) ? d.seed : null;
    const derived = name !== null ? `${name}#seed-${seed === null ? "unknown" : seed}` : "unidentified-replay";
    const component = (c = {}) => ({
      id: str(c.id) ? c.id : null, version: str(c.version) ? c.version : null,
      sha256: typeof c.sha256 === "string" && SHA.test(c.sha256.toLowerCase()) ? c.sha256.toLowerCase() : null
    });
    return {
      replay: {
        id: str(supplied) ? supplied : derived, id_source: str(supplied) ? "supplied" : "derived_name_seed",
        name, seed, sha256: typeof declared.replay?.sha256 === "string" && SHA.test(declared.replay.sha256.toLowerCase()) ? declared.replay.sha256.toLowerCase() : null,
        final_tick: whole(d.final_tick) ? d.final_tick : null,
        ticks_per_second: Number.isFinite(d.ticks_per_second) && d.ticks_per_second > 0 ? d.ticks_per_second : null
      },
      bundle: component(declared.bundle), policy: component(declared.policy)
    };
  }
  const INPUT_KEYS = ["annotation_id", "created_at", "identity", "tick", "decision", "subject", "view", "actor_side", "responsible_tier",
    "finding", "judgment", "ratings", "authorized_sacrifice", "reason", "confidence", "comparison", "preferred_alternative", "notes"];
  /** Build a canonical, validated annotation from a loose draft. Throws AnnotationError. */
  function createAnnotation(input) {
    if (!rec(input)) throw new AnnotationError("annotation input must be an object", ["annotation: expected an object"]);
    const unknown = Object.keys(input).filter(k => !INPUT_KEYS.includes(k));
    if (unknown.length) throw new AnnotationError(`unknown annotation input field: ${unknown[0]}`, unknown.map(k => `annotation.${k}: unknown field`));
    const view = input.view;
    const extraRatings = Object.keys(input.ratings || {}).filter(k => !RATING_NAMES.includes(k));
    if (extraRatings.length) throw new AnnotationError(`unknown rating: ${extraRatings[0]}`, extraRatings.map(k => `annotation.ratings.${k}: unknown field`));
    const subject = { unit: null, unit_kind: null, platoon: null, squad: null, mission: null, ...clone(input.subject || {}) };
    if (subject.unit !== null && subject.unit !== undefined) subject.unit = String(subject.unit);
    if (subject.unit !== null && subject.unit_kind === null) subject.unit_kind = "unspecified";
    for (const k of ["platoon", "squad"]) if (subject[k] !== null && subject[k] !== undefined) subject[k] = String(subject[k]);
    const decision = input.decision == null ? null : { tier: null, event: null, platoon: null, detail_hash: null, side: null, ...clone(input.decision) };
    const alternative = input.preferred_alternative == null ? null : {
      kind: "other", candidate_ref: null, legality: "reviewer_asserted_legal", uses_referee_facts: false, ...clone(input.preferred_alternative)
    };
    const annotation = {
      annotation_id: input.annotation_id, created_at: input.created_at ?? null, identity: clone(input.identity), tick: input.tick,
      decision, subject, view, actor_side: input.actor_side ?? null, responsible_tier: input.responsible_tier,
      finding: input.finding ?? null, judgment: input.judgment ?? "rating",
      ratings: Object.fromEntries(RATING_NAMES.map(name => [name, normalizeRating(input.ratings?.[name])])),
      authorized_sacrifice: input.authorized_sacrifice ?? false, reason: input.reason, confidence: input.confidence,
      comparison: input.comparison == null ? null : clone(input.comparison), preferred_alternative: alternative,
      notes: clone(input.notes ?? []), training_use: "none"
    };
    assertValid({ errors: validateAnnotation(annotation) }, "invalid annotation");
    return canonical(annotation);
  }
  function createSidecar(identity, annotations = []) {
    const sidecar = canonical({ schema: SCHEMA, schema_version: VERSION, exported_at: null, evidence_policy: { ...EVIDENCE_POLICY },
      session_identity: clone(identity), annotations: clone(annotations) });
    assertValid(validateSidecar(sidecar), "invalid sidecar");
    return sidecar;
  }
  function addAnnotation(sidecar, annotation) {
    if (sidecar.annotations.some(a => a.annotation_id === annotation?.annotation_id)) throw new AnnotationError(`duplicate annotation id ${annotation.annotation_id}`, ["annotation_id: duplicate"]);
    return createSidecar(sidecar.session_identity, [...sidecar.annotations, annotation]);
  }
  function removeAnnotation(sidecar, id) {
    return createSidecar(sidecar.session_identity, sidecar.annotations.filter(a => a.annotation_id !== id));
  }
  function nextAnnotationId(sidecar, tick) {
    const used = new Set(sidecar.annotations.map(a => a.annotation_id));
    for (let n = 1; ; n++) { const id = `ann-t${tick}-${n}`; if (!used.has(id)) return id; }
  }
  const sameReplay = (a, b) => a.replay.id === b.replay.id && (a.replay.sha256 === null || b.replay.sha256 === null || a.replay.sha256 === b.replay.sha256);
  /** Merge another sidecar's annotations for the SAME replay; existing ids win and are reported, never overwritten. */
  function mergeSidecars(base, incoming) {
    if (!sameReplay(base.session_identity, incoming.session_identity)) {
      throw new AnnotationError(`sidecar is for replay "${incoming.session_identity.replay.id}", not "${base.session_identity.replay.id}"`, ["session_identity.replay: mismatch"]);
    }
    const have = new Set(base.annotations.map(a => a.annotation_id)), added = [], skipped = [];
    for (const a of incoming.annotations) (have.has(a.annotation_id) ? skipped : added).push(a.annotation_id);
    const take = new Set(added);
    return { sidecar: createSidecar(base.session_identity, [...base.annotations, ...incoming.annotations.filter(a => take.has(a.annotation_id))]), added, skipped };
  }

  // ---- serialization and migration ----------------------------------------------------------
  function serializeSidecar(sidecar, options = {}) {
    const value = options.exported_at === undefined ? sidecar : { ...sidecar, exported_at: options.exported_at };
    assertValid(validateSidecar(value), "refusing to export an invalid sidecar");
    return `${JSON.stringify(canonical(value), null, 2)}\n`;
  }
  function exportFilename(sidecar) {
    const slug = String(sidecar.session_identity.replay.id).replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[-.]+|[-.]+$/g, "").slice(0, 80) || "replay";
    return `${slug}.review-annotations.v1.json`;
  }
  // Version 0 is the pre-release draft shape (flat items with ad-hoc keys); see fixtures/annotations/legacy-v0-draft.json.
  function migrateV0(raw, warnings) {
    if (!rec(raw) || !str(raw.replay) || !Array.isArray(raw.items)) throw new AnnotationError("unrecognized version 0 annotation file", ["version 0 requires string `replay` and array `items`"]);
    const optional = v => (v === undefined || v === null || v === "" ? null : String(v));
    const identity = {
      replay: { id: raw.replay, id_source: "supplied", name: null, seed: null, sha256: null, final_tick: null, ticks_per_second: null },
      bundle: { id: optional(raw.bundle), version: null, sha256: null }, policy: { id: optional(raw.policy), version: null, sha256: null }
    };
    const ratingOf = v => v === undefined || v === null ? null : v;
    const annotations = raw.items.map((item, index) => {
      if (!rec(item)) throw new AnnotationError(`version 0 item ${index} is not an object`, [`items[${index}]: expected an object`]);
      const id = optional(item.id) ?? `legacy-${index + 1}`;
      const referee = item.referee === true;
      const side = item.side === 1 ? 1 : item.side === 0 ? 0 : null;
      if (!referee && side === null) warnings.push(`item ${id}: no side recorded; assuming side 0`);
      if (item.label !== undefined || item.training_label !== undefined) warnings.push(`item ${id}: version 0 training flag discarded; annotations are never labels`);
      const tier = ENUMS.tier.includes(item.tier) ? item.tier : "unclear";
      if (tier !== item.tier) warnings.push(`item ${id}: unknown responsible tier mapped to unclear`);
      const hasReason = typeof item.why === "string" && item.why.length > 0;
      if (!hasReason) warnings.push(`item ${id}: no reason recorded in version 0`);
      const notes = [];
      if (optional(item.hidden) !== null) notes.push({ origin: "referee_view", actor_knowledge: "unknown", text: String(item.hidden) });
      return createAnnotation({
        annotation_id: id, created_at: isoOrNull(item.note_at), identity, tick: item.tick,
        decision: whole(item.decision_tick) ? { tick: item.decision_tick, side: referee ? null : side ?? 0 } : null,
        subject: { unit: optional(item.unit), platoon: optional(item.platoon), mission: optional(item.mission) === null ? null : { id: String(item.mission), revision: optional(item.mission_revision) === null ? null : whole(item.mission_revision) ? item.mission_revision : String(item.mission_revision) } },
        view: referee ? "referee" : "actor", actor_side: referee ? null : side ?? 0, responsible_tier: tier,
        judgment: item.unusual === true ? "unusual_but_effective" : optional(item.alt) !== null ? "preference" : "rating",
        ratings: { effectiveness: ratingOf(item.effectiveness), efficiency: ratingOf(item.efficiency), sanity: ratingOf(item.sanity) },
        reason: hasReason ? item.why : "[migrated from version 0 without a recorded reason]",
        confidence: ENUMS.confidence.includes(item.conf) ? item.conf : "low",
        preferred_alternative: optional(item.alt) === null ? null : { label: String(item.alt), uses_referee_facts: referee },
        notes
      });
    });
    return createSidecar(identity, annotations);
  }
  const MIGRATIONS = { 0: migrateV0 };
  /** Parse JSON text or an object, migrate older versions, validate. Returns {sidecar, warnings, migrated_from}. */
  function parseSidecar(input) {
    let raw = input;
    if (typeof input === "string") {
      try { raw = JSON.parse(input); } catch (error) { throw new AnnotationError(`not valid JSON: ${error.message}`, ["json: parse error"]); }
    }
    if (!rec(raw)) throw new AnnotationError("annotation file must be a JSON object", ["sidecar: expected an object"]);
    const warnings = [];
    if (raw.schema === SCHEMA) {
      if (raw.schema_version > VERSION) throw new AnnotationError(`annotation file version ${raw.schema_version} is newer than this viewer understands (${VERSION}); not guessing`, ["sidecar.schema_version: too new"]);
      if (raw.schema_version !== VERSION) throw new AnnotationError(`unsupported schema_version ${raw.schema_version}`, ["sidecar.schema_version: unsupported"]);
      const result = validateSidecar(raw);
      assertValid(result, "invalid annotation file");
      return { sidecar: canonical(clone(raw)), warnings: result.warnings, migrated_from: null };
    }
    if (raw.schema === undefined && Number.isInteger(raw.version) && MIGRATIONS[raw.version]) {
      const sidecar = MIGRATIONS[raw.version](raw, warnings);
      return { sidecar, warnings: [...warnings, ...validateSidecar(sidecar).warnings], migrated_from: raw.version };
    }
    throw new AnnotationError("not a replay-review annotation file (unknown schema)", ["sidecar.schema: unrecognized"]);
  }

  // ---- observation boundary -----------------------------------------------------------------
  /** Facts the actor legitimately knew. Referee-view annotations and unknown/unverified facts never appear here. */
  function observationFacts(annotation) {
    if (!rec(annotation) || annotation.view !== "actor") return [];
    return annotation.notes.filter(n => n.origin === "actor_view" && n.actor_knowledge === "known").map(n => n.text);
  }
  /** Reduced, explicitly non-label view of one actor-view annotation, or null when it must not reach a policy pipeline. */
  function actorViewCandidate(annotation) {
    if (!rec(annotation) || annotation.view !== "actor") return null;
    const { comparison, preferred_alternative: alternative } = annotation;
    const facts = observationFacts(annotation);
    return canonical({
      annotation_id: annotation.annotation_id, identity: clone(annotation.identity), tick: annotation.tick, decision: clone(annotation.decision),
      subject: clone(annotation.subject), actor_side: annotation.actor_side, responsible_tier: annotation.responsible_tier, finding: annotation.finding,
      judgment: annotation.judgment, ratings: clone(annotation.ratings), authorized_sacrifice: annotation.authorized_sacrifice,
      confidence: annotation.confidence,
      comparison: comparison ? { relation: comparison.relation, other: { tick: comparison.other.tick } } : null,
      preferred_alternative: alternative ? { kind: alternative.kind, legality: alternative.legality,
        candidate_ref: alternative.legality === "recorded_candidate" ? alternative.candidate_ref : null,
        uses_referee_facts: alternative.uses_referee_facts } : null,
      observation_facts: facts,
      withheld_note_count: annotation.notes.length - facts.length,
      training_use: "none", requires_explicit_promotion: true
    });
  }
  function actorViewCandidates(sidecar) {
    const candidates = sidecar.annotations.map(actorViewCandidate).filter(Boolean);
    return canonical({ schema: CANDIDATE_SCHEMA, schema_version: VERSION, training_use: "none", requires_explicit_promotion: true,
      session_identity: clone(sidecar.session_identity), candidates, excluded: { referee_view: sidecar.annotations.length - candidates.length } });
  }

  // ---- viewer integration (pure) ------------------------------------------------------------
  function decisionRef(event) {
    const detail = typeof event.detail === "string" ? event.detail : JSON.stringify(event.detail ?? "");
    return {
      tick: event.tick, side: event.side === 0 || event.side === 1 ? event.side : null,
      tier: event.tier == null ? null : String(event.tier).toLowerCase(), event: event.event == null ? null : String(event.event),
      platoon: event.platoon == null ? null : String(event.platoon), detail_hash: fnv1a32(detail)
    };
  }
  /** ctx = {tick, mode: "side0"|"side1"|"referee", state, selection, platoonId}. Reads only; never mutates replay data. */
  function contextFromViewer(ctx, options = {}) {
    const { tick, mode, state, selection, platoonId } = ctx;
    const view = mode === "referee" ? "referee" : "actor";
    const kinds = { unit: "own_unit", contact: "contact", feature: "feature" };
    const mission = state?.mission;
    const revision = mission?.revision;
    const events = Array.isArray(state?.events) ? state.events.filter(e => rec(e) && whole(e.tick) && e.tick <= tick) : [];
    const shown = options.isRoutine ? events.filter(e => !options.isRoutine(e)) : events;
    return {
      tick, view, actor_side: view === "actor" ? (mode === "side1" ? 1 : 0) : null,
      subject: {
        unit: selection && kinds[selection.kind] ? String(selection.id) : null, unit_kind: selection && kinds[selection.kind] ? kinds[selection.kind] : null,
        platoon: (platoonId ?? state?.selectedPlatoon) == null ? null : String(platoonId ?? state.selectedPlatoon), squad: null,
        mission: mission && mission.id != null ? { id: String(mission.id), revision: whole(revision) || str(revision) ? revision : null } : null
      },
      decisions: shown.slice(-(options.limit || 30)).reverse().map(decisionRef)
    };
  }

  // ---- review panel (browser only) ----------------------------------------------------------
  const CSS = `.ach-annotations{grid-column:1/-1}.ach-annotations .ann-body{padding:14px 16px;display:grid;gap:12px}.ach-annotations .ann-note{font-size:11px;color:#65758a;line-height:1.5}
.ach-annotations fieldset{border:1px solid #dce3ec;border-radius:6px;margin:0;padding:10px 12px;min-width:0}.ach-annotations legend{font-size:11px;font-weight:700;letter-spacing:.4px;color:#637389;padding:0 5px}
.ach-annotations .ann-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:9px 14px}.ach-annotations label{display:grid;gap:3px;font-size:11px;color:#3b4b61}
.ach-annotations label.inline{display:flex;gap:6px;align-items:center}.ach-annotations input[type=text],.ach-annotations textarea,.ach-annotations select{width:100%;min-height:32px;border:1px solid #cbd5e2;border-radius:5px;padding:5px 8px;background:#fff;color:#1d2a3c;font:inherit}
.ach-annotations textarea{resize:vertical;min-height:58px}.ach-annotations .ann-wide{grid-column:1/-1}.ach-annotations .ann-context{font-family:var(--mono,monospace);font-size:11px;background:#f4f7fb;border-radius:5px;padding:8px 10px}
.ach-annotations .ann-actions{display:flex;flex-wrap:wrap;gap:9px;align-items:center}.ach-annotations .ann-status{font-size:12px;min-height:18px}.ach-annotations .ann-status.error{color:#8d4027}
.ach-annotations ol{list-style:none;margin:0;padding:0;display:grid;gap:6px}.ach-annotations li{display:flex;flex-wrap:wrap;gap:8px;align-items:center;border:1px solid #e3e9f1;border-radius:5px;padding:6px 9px;font-size:12px}
.ach-annotations li .ann-text{flex:1 1 220px;min-width:0;overflow-wrap:anywhere}.ach-annotations li button{min-height:26px;padding:2px 8px;font-size:11px}.ach-annotations .tag{font-family:var(--mono,monospace);font-size:10px;background:#edf1f7;border-radius:8px;padding:2px 7px}
.ach-annotations .tag.referee{background:#f7e8d5}.ach-annotations pre{margin:0;max-height:260px;overflow:auto;background:#f4f7fb;border-radius:5px;padding:9px;font-size:11px}`;
  const human = v => String(v).replaceAll("_", " ");
  function mountPanel(host, options = {}) {
    const doc = options.document || host.ownerDocument;
    const win = options.window || (doc && doc.defaultView) || null;
    const data = options.data || {};
    const now = options.now || (() => new Date().toISOString().replace(/\.\d{3}Z$/, "Z"));
    const storage = options.storage === undefined ? (() => { try { return win && win.localStorage; } catch { return null; } })() : options.storage;
    const download = options.download || ((textContent, filename) => {
      const blob = new win.Blob([textContent], { type: "application/json" }), url = win.URL.createObjectURL(blob);
      const link = doc.createElement("a"); link.href = url; link.download = filename; doc.body.append(link); link.click(); link.remove();
      win.setTimeout(() => win.URL.revokeObjectURL(url), 1000);
    });
    const declared = clone({ replay: {}, bundle: {}, policy: {}, ...(options.declared || {}) });
    const identity = () => identityFromReplay(data, declared);
    let sidecar = createSidecar(identity()), dirty = false, decisionTouched = false, lastKey = "", context = null;
    const key = `ach.annotations.v1:${identity().replay.id}`;
    try {
      const saved = storage && storage.getItem(key);
      if (saved) { const restored = parseSidecar(saved).sidecar; if (sameReplay(restored.session_identity, sidecar.session_identity)) { sidecar = restored; dirty = restored.annotations.length > 0; } }
    } catch { /* unusable storage must never block review */ }
    const persist = () => { try { if (storage) storage.setItem(key, serializeSidecar(sidecar)); } catch { /* optional */ } };

    function el(tag, attrs = {}, ...kids) {
      const node = doc.createElement(tag);
      for (const [k, v] of Object.entries(attrs)) {
        if (k === "text") node.textContent = v; else if (k === "className") node.className = v;
        else if (k === "on") for (const [name, fn] of Object.entries(v)) node.addEventListener(name, fn);
        else if (v === true) node.setAttribute(k, ""); else if (v !== false && v != null) node.setAttribute(k, String(v));
      }
      node.append(...kids); return node;
    }
    const fields = {};
    function field(name, label, control, wide) {
      const id = `ach-ann-${name}`;
      control.id = id; fields[name] = control;
      return el("label", { for: id, className: wide ? "ann-wide" : "" }, label, control);
    }
    const select = (values, labels = {}) => el("select", {}, ...values.map(v => el("option", { value: v, text: labels[v] || human(v) })));
    const textInput = (placeholder = "", maxlength = LIMITS.id) => el("input", { type: "text", placeholder, maxlength, autocomplete: "off" });
    const ratingOptions = { not_rated: "Not rated", cannot_judge: "Cannot judge", 1: "1 (poor)", 2: "2", 3: "3", 4: "4", 5: "5 (excellent)" };
    const ratingSelect = () => select(["not_rated", "cannot_judge", "1", "2", "3", "4", "5"], ratingOptions);

    const status = el("p", { className: "ann-status", role: "status", "aria-live": "polite" });
    const context_ = el("p", { className: "ann-context" });
    const list = el("ol", { "aria-label": "Recorded annotations" });
    const badge = el("span", { className: "count-badge", text: "0" });
    const preview = el("pre", { "aria-label": "Sidecar JSON preview" });
    const exportButton = el("button", { type: "button", className: "primary" , text: "Export sidecar (.json)", on: { click: doExport } });
    const identityBox = el("fieldset", {}, el("legend", { text: "Evidence identity (bundle and policy required for export)" }), el("div", { className: "ann-grid" },
      field("replay-id", "Replay id (default: name and seed)", textInput()), field("replay-sha", "Replay SHA-256", textInput("64 hex characters", 64)), field("bundle-id", "Bundle id", textInput()),
      field("bundle-version", "Bundle version", textInput()), field("bundle-sha", "Bundle SHA-256", textInput("64 hex characters", 64)),
      field("policy-id", "Policy id", textInput()), field("policy-version", "Policy version", textInput()), field("policy-sha", "Policy SHA-256", textInput("64 hex characters", 64))));
    const decisionSelect = el("select", { on: { change: () => { decisionTouched = true; } } });
    const form = el("fieldset", {}, el("legend", { text: "New annotation at the current tick" }),
      el("div", { className: "ann-grid" },
        field("decision", "Decision it concerns", decisionSelect, true),
        field("judgment", "Judgment type", select(ENUMS.judgment, { unusual_but_effective: "Unusual but effective", cannot_judge: "Cannot judge", tie: "Tie" })),
        field("tier", "Responsible tier", select(ENUMS.tier)),
        field("finding", "Diagnostic tag (optional)", (() => { const s = select(["", ...ENUMS.finding]); s.firstChild.textContent = "None"; return s; })()),
        field("confidence", "Confidence", select(ENUMS.confidence)),
        field("effectiveness", "Effectiveness: did it accomplish the assigned effect in time?", ratingSelect()),
        field("efficiency", "Efficiency: was the expenditure justified by that effect?", ratingSelect()),
        field("sanity", "Sanity: coherent with its information, assignment and coordination?", ratingSelect()),
        el("label", { className: "inline ann-wide" }, (() => { const c = el("input", { type: "checkbox" }); fields.sacrifice = c; return c; })(), "Authorized sacrifice (expense alone must not lower efficiency)"),
        field("reason", "Reason (required)", el("textarea", { maxlength: LIMITS.reason }), true),
        field("tie", "Tie with (required for a tie)", textInput("what it is equal to, e.g. the other branch", LIMITS.label), true),
        field("alt-label", "Preferred alternative (optional, must be legal)", textInput("e.g. hold the ridge", LIMITS.label)),
        field("alt-kind", "Alternative kind", select(ENUMS.alternativeKind)),
        field("alt-ref", "Recorded candidate id (if listed)", textInput()),
        field("alt-legality", "Legality basis", select([...ENUMS.legality].reverse(), { recorded_candidate: "Listed in recorded candidates", reviewer_asserted_legal: "Reviewer asserts it was legal" })),
        el("label", { className: "inline ann-wide" }, (() => { const c = el("input", { type: "checkbox" }); fields["alt-referee"] = c; return c; })(), "Alternative relies on referee-only facts (referee view only)"),
        field("note-actor", "Fact the actor could see (actor view only)", el("textarea", { maxlength: LIMITS.note }), true),
        field("note-referee", "Fact NOT known to the actor (referee/debug only; never an observation)", el("textarea", { maxlength: LIMITS.note }), true)),
      el("div", { className: "ann-actions" }, el("button", { type: "button", className: "primary", text: "Add annotation", on: { click: doAdd } })));
    const importInput = el("input", { type: "file", accept: "application/json,.json", "aria-label": "Import a previously exported sidecar", on: { change: doImport } });
    const details = el("details", { on: { toggle: renderPreview } }, el("summary", { text: "Preview sidecar JSON" }), preview);
    host.replaceChildren(
      el("div", { className: "panel-heading" }, el("div", {}, el("h2", { id: "annotation-heading", text: "Reviewer feedback (sidecar)" }), badge)),
      el("div", { className: "ann-body" },
        el("p", { className: "ann-note", text: "Annotations stay in this page until you export them as a separate sidecar file. The replay is never modified, and an annotation is not a training label. Judge the actor view by what that side could know; keep omniscient notes in referee view." }),
        context_, identityBox, form,
        el("div", { className: "ann-actions" }, exportButton, el("label", { className: "inline" }, "Import sidecar", importInput)),
        status, list, details));
    host.classList.add("ach-annotations");
    if (doc && !doc.getElementById("ach-annotations-style")) { const style = el("style", { id: "ach-annotations-style", text: CSS }); (doc.head || host).append(style); }
    for (const name of ["replay-id", "replay-sha", "bundle-id", "bundle-version", "bundle-sha", "policy-id", "policy-version", "policy-sha"]) fields[name].addEventListener("input", readIdentity);
    fields.judgment.addEventListener("change", syncFields);
    host.hidden = false;
    const preset = (name, value) => { fields[name].value = value == null ? "" : String(value); };
    preset("replay-id", declared.replay.id); preset("replay-sha", declared.replay.sha256);
    preset("bundle-id", declared.bundle.id); preset("bundle-version", declared.bundle.version); preset("bundle-sha", declared.bundle.sha256);
    preset("policy-id", declared.policy.id); preset("policy-version", declared.policy.version); preset("policy-sha", declared.policy.sha256);
    // Playback would move the annotated tick under the reviewer while typing.
    host.addEventListener("focusin", () => { if (options.pause) options.pause(); });

    function say(message, isError) { status.textContent = message; status.className = `ann-status${isError ? " error" : ""}`; }
    function readIdentity() {
      const v = name => fields[name].value.trim() || null;
      declared.replay = { id: v("replay-id"), sha256: v("replay-sha") };
      declared.bundle = { id: v("bundle-id"), version: v("bundle-version"), sha256: v("bundle-sha") };
      declared.policy = { id: v("policy-id"), version: v("policy-version"), sha256: v("policy-sha") };
    }
    function badHashes() {
      return [["replay SHA-256", declared.replay.sha256], ["bundle SHA-256", declared.bundle.sha256], ["policy SHA-256", declared.policy.sha256]]
        .filter(([, value]) => value !== null && !SHA.test(value.toLowerCase())).map(([name]) => name);
    }
    function syncFields() {
      const referee = context?.view === "referee";
      fields["note-actor"].disabled = referee; fields["alt-referee"].disabled = !referee;
      if (!referee) fields["alt-referee"].checked = false;
      fields.tie.disabled = fields.judgment.value !== "tie";
    }
    function refreshContext() {
      context = contextFromViewer(options.getContext(), { isRoutine: options.isRoutine });
      const s = context.subject;
      context_.textContent = `Tick ${context.tick} · ${context.view === "actor" ? `ACTOR VIEW side ${context.actor_side}` : "REFEREE VIEW (omniscient)"}` +
        ` · unit ${s.unit ?? "none selected"}${s.unit_kind ? ` (${human(s.unit_kind)})` : ""} · platoon ${s.platoon ?? "none"} · mission ${s.mission ? `${s.mission.id} r${s.mission.revision ?? "?"}` : "none"}`;
      const stamp = `${context.view}|${context.actor_side}|${context.decisions.map(d => `${d.tick}${d.event}${d.detail_hash}`).join(",")}`;
      if (stamp !== lastKey) {
        lastKey = stamp;
        const previous = decisionSelect.value;
        decisionSelect.replaceChildren(el("option", { value: "", text: "None: annotate the tick only" }));
        context.decisions.forEach((d, i) => decisionSelect.append(el("option", { value: String(i), text: `t ${d.tick} · ${d.tier ?? "?"}${d.platoon ? ` · P${d.platoon}` : ""} · ${human(d.event ?? "?")}` })));
        decisionSelect.value = decisionTouched && previous === "" ? "" : context.decisions.length ? "0" : "";
      }
      syncFields();
    }
    // A review-panel fault must never interrupt replay playback: report it in the panel instead.
    function refresh() {
      try { refreshContext(); } catch (error) { say(`Review panel could not read the viewer state: ${error.message}`, true); }
    }
    function renderList() {
      badge.textContent = String(sidecar.annotations.length);
      list.replaceChildren(...sidecar.annotations.map(a => el("li", {},
        el("span", { className: `tag${a.view === "referee" ? " referee" : ""}`, text: `t${a.tick} ${a.view === "referee" ? "referee" : `side ${a.actor_side}`}` }),
        el("span", { className: "tag", text: `${human(a.responsible_tier)} · ${human(a.judgment)}` }),
        el("span", { className: "ann-text", text: a.reason }),
        el("button", { type: "button", text: "Go to", "aria-label": `Go to annotation ${a.annotation_id}`, on: { click: () => jump(a) } }),
        el("button", { type: "button", text: "Remove", "aria-label": `Remove annotation ${a.annotation_id}`, on: { click: () => { sidecar = removeAnnotation(sidecar, a.annotation_id); changed(); say(`Removed ${a.annotation_id}.`); } } }))));
      exportButton.disabled = sidecar.annotations.length === 0;
    }
    function renderPreview() {
      if (!details.open) return;
      try { preview.textContent = serializeSidecar(sidecar); } catch (error) { preview.textContent = error.message; }
    }
    function changed() { dirty = true; persist(); renderList(); renderPreview(); }
    function jump(a) {
      if (options.setView) options.setView(a.view === "referee" ? "referee" : `side${a.actor_side}`, a.view === "referee" ? a.decision?.side : undefined);
      if (options.seek) options.seek(a.tick);
    }
    function doAdd() {
      readIdentity();
      const bad = badHashes();
      if (bad.length) { say(`Fix the ${bad.join(", ")}: expected 64 hexadecimal characters, or leave it empty.`, true); return; }
      refresh();
      const c = context, v = name => fields[name].value;
      const notes = [];
      if (c.view === "actor" && v("note-actor").trim()) notes.push({ origin: "actor_view", actor_knowledge: "known", text: v("note-actor").trim() });
      if (v("note-referee").trim()) notes.push({ origin: "referee_view", actor_knowledge: "unknown", text: v("note-referee").trim() });
      const rating = name => { const value = v(name); return value === "not_rated" || value === "cannot_judge" ? value : Number(value); };
      const chosen = v("decision") === "" ? null : c.decisions[Number(v("decision"))];
      try {
        const annotation = createAnnotation({
          annotation_id: nextAnnotationId(sidecar, c.tick), created_at: now(), identity: identity(), tick: c.tick, decision: chosen || null,
          subject: c.subject, view: c.view, actor_side: c.actor_side, responsible_tier: v("tier"), finding: v("finding") || null, judgment: v("judgment"),
          ratings: { effectiveness: rating("effectiveness"), efficiency: rating("efficiency"), sanity: rating("sanity") },
          authorized_sacrifice: fields.sacrifice.checked, reason: v("reason").trim(), confidence: v("confidence"),
          comparison: v("judgment") === "tie" ? { relation: "tie", other: { label: v("tie").trim(), tick: null } } : null,
          preferred_alternative: v("alt-label").trim() ? { kind: v("alt-kind"), label: v("alt-label").trim(), candidate_ref: v("alt-ref").trim() || null,
            legality: v("alt-legality"), uses_referee_facts: c.view === "referee" && fields["alt-referee"].checked } : null,
          notes
        });
        sidecar = createSidecar(identity(), [...sidecar.annotations, annotation]);
        // Free text and judgments are per annotation; tier and confidence persist for fast successive reviews.
        for (const name of ["reason", "tie", "alt-label", "alt-ref", "note-actor", "note-referee"]) fields[name].value = "";
        for (const name of ["effectiveness", "efficiency", "sanity"]) fields[name].value = "not_rated";
        fields.judgment.value = "rating"; fields.finding.value = ""; fields.sacrifice.checked = false; fields["alt-referee"].checked = false;
        syncFields();
        changed(); say(`Added ${annotation.annotation_id}. ${sidecar.annotations.length} annotation(s) not yet exported.`);
      } catch (error) { say(error instanceof AnnotationError ? error.errors.slice(0, 3).join(" · ") : `Unexpected error: ${error.message}`, true); }
    }
    function doExport() {
      try {
        readIdentity();
        const bad = badHashes();
        if (bad.length) throw new AnnotationError(`Fix the ${bad.join(", ")} before exporting.`, []);
        const current = identity();
        const incomplete = ["bundle", "policy"].filter(part => !current[part].id || (!current[part].version && !current[part].sha256));
        if (incomplete.length) throw new Error(`Declare ${incomplete.map(part => `${part} identity`).join(" and ")} with an id and version or SHA-256 before exporting.`);
        const annotations = sidecar.annotations.map(annotation => {
          const recorded = annotation.identity;
          const mayRename = recorded.replay.id_source === "derived_name_seed" && recorded.replay.name === current.replay.name && recorded.replay.seed === current.replay.seed;
          if (!sameReplay(recorded, current) && (!mayRename || (recorded.replay.sha256 && current.replay.sha256 && recorded.replay.sha256 !== current.replay.sha256))) {
            throw new Error(`${annotation.annotation_id} names a different replay. Check its identity before exporting.`);
          }
          const merged = { ...current, replay: { ...current.replay, sha256: current.replay.sha256 ?? recorded.replay.sha256 } };
          for (const part of ["bundle", "policy"]) {
            merged[part] = { ...current[part] };
            for (const field of ["id", "version", "sha256"]) {
              const previous = recorded[part][field], next = current[part][field];
              if (previous !== null && next !== null && previous !== next) throw new Error(`${annotation.annotation_id}: ${part} ${field} conflicts with the export identity.`);
              merged[part][field] = next ?? previous;
            }
          }
          return { ...annotation, identity: merged };
        });
        const exported = createSidecar(current, annotations);
        const textContent = serializeSidecar(exported, { exported_at: now() }), filename = exportFilename(exported);
        download(textContent, filename);
        sidecar = exported; dirty = false; persist(); renderPreview();
        say(`Exported ${filename} (${sidecar.annotations.length} annotation(s)). Keep this file alongside the replay.`);
      } catch (error) { say(error.message, true); }
    }
    async function doImport(event) {
      const file = event.target.files && event.target.files[0];
      if (!file) return;
      try {
        const parsed = parseSidecar(await file.text());
        const merged = mergeSidecars(sidecar, parsed.sidecar);
        sidecar = merged.sidecar; changed();
        say(`Imported ${merged.added.length} annotation(s)${merged.skipped.length ? `, skipped ${merged.skipped.length} duplicate id(s)` : ""}${parsed.migrated_from !== null ? ` (migrated from version ${parsed.migrated_from})` : ""}.`);
      } catch (error) { say(`Import refused: ${error.message}`, true); }
      event.target.value = "";
    }
    if (win) win.addEventListener("beforeunload", event => { if (dirty && sidecar.annotations.length) { event.preventDefault(); event.returnValue = ""; } });
    refresh(); renderList();
    return { refresh, sidecar: () => sidecar, isDirty: () => dirty, fields, say };
  }

  const api = { SCHEMA, CANDIDATE_SCHEMA, VERSION, ENUMS, EVIDENCE_POLICY, KEYS, LIMITS, AnnotationError, canonical, fnv1a32,
    identityFromReplay, createAnnotation, createSidecar, addAnnotation, removeAnnotation, nextAnnotationId, mergeSidecars, validateAnnotation,
    validateSidecar, serializeSidecar, parseSidecar, exportFilename, observationFacts, actorViewCandidate, actorViewCandidates,
    decisionRef, contextFromViewer, mountPanel };
  root.ACHAnnotations = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(globalThis);
