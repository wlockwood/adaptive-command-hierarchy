"use strict";
/* ACH-1288 synthetic replay workload generator (seeded, bounded, no real captures).
 *
 * Produces an object in the viewer payload shape (schema_version 1, see
 * crates/ach-runner/src/viewer_payload.rs and viewer/model.js). Every dimension
 * is an independent parameter. Output is a pure function of (params, seed).
 * The payload has no projectile entities: "launches" is the number of units per
 * side per frame whose native shots_fired counter increases (what the viewer draws
 * as launch halos) and which cause an HP drop on an opposing unit (damage pulse).
 */

const DEFAULTS = Object.freeze({
  seed: 1288,
  map: 4096,             // square map edge in world units
  units_per_side: 8,     // mobile combat/builder units per side
  buildings: 2,          // extra static structures per side
  contacts: 4,           // legal contacts disclosed to each side per frame
  launches: 2,           // launch-counter increments (and HP drops) per side per frame
  frames: 20,            // sampled world frames (capture length)
  stride: 30,            // ticks between world frames
  decision_every: 1,     // a decision record every N frames
  events_per_decision: 2,
  operations_per_decision: 0,
  platoons: 0,           // 0 = legacy single-brain records, >0 = team records
  terrain: 32,           // terrain height grid is terrain x terrain samples
  metal_nodes: 8,
  features: 0,           // neutral referee features
});

// Hard caps so a bad parameter cannot make an unbounded fixture.
const LIMITS = Object.freeze({
  units_per_side: 2000, buildings: 2000, contacts: 2000, launches: 2000, frames: 5000,
  terrain: 1024, metal_nodes: 4096, features: 4096, platoons: 64, events_per_decision: 200,
  operations_per_decision: 200,
  max_unit_samples: 2500000,   // frames x (referee + actor unit entries)
  max_bytes_estimate: 48 * 1024 * 1024,
});

function mulberry32(seed) {
  let a = seed >>> 0;
  return function () {
    a = (a + 0x6D2B79F5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function normalize(input) {
  const p = { ...DEFAULTS, ...(input || {}) };
  for (const key of Object.keys(p)) {
    if (!(key in DEFAULTS)) throw new Error(`unknown workload parameter ${key}`);
    if (!Number.isInteger(p[key]) || p[key] < 0) throw new Error(`parameter ${key} must be a non-negative integer`);
  }
  if (p.frames < 1) throw new Error("frames must be >= 1");
  if (p.stride < 1) throw new Error("stride must be >= 1");
  if (p.decision_every < 1) throw new Error("decision_every must be >= 1");
  if (p.terrain < 2) throw new Error("terrain must be >= 2");
  if (p.map < 64) throw new Error("map must be >= 64");
  for (const key of Object.keys(LIMITS)) {
    if (key in p && p[key] > LIMITS[key]) throw new Error(`parameter ${key}=${p[key]} exceeds bound ${LIMITS[key]}`);
  }
  p.launches = Math.min(p.launches, p.units_per_side);
  return p;
}

/** Conservative size estimate, checked before anything is generated. */
function estimate(input) {
  const p = normalize(input);
  const perSide = p.units_per_side + p.buildings;
  const unitSamples = p.frames * 2 * 2 * perSide;
  const decisions = Math.ceil(p.frames / p.decision_every) * 2;
  const bytes = unitSamples * 250 + p.frames * 2 * p.contacts * 170 +
    decisions * (perSide * (p.platoons ? 130 : 60) + p.events_per_decision * 140 + p.operations_per_decision * 140 + 900) +
    p.terrain * p.terrain * 6 + Math.ceil(p.terrain / 4) ** 2 * 6 + p.features * 400 + p.metal_nodes * 80;
  return { unit_samples: unitSamples, bytes_estimate: bytes };
}

function checkBounds(input) {
  const e = estimate(input);
  if (e.unit_samples > LIMITS.max_unit_samples) throw new Error(`unit samples ${e.unit_samples} exceed bound ${LIMITS.max_unit_samples}`);
  if (e.bytes_estimate > LIMITS.max_bytes_estimate) throw new Error(`estimated bytes ${e.bytes_estimate} exceed bound ${LIMITS.max_bytes_estimate}`);
  return e;
}

const MOBILE = [
  ["armpw", "combat", 200], ["armrock", "combat", 300], ["armham", "combat", 280], ["armwar", "combat", 250],
  ["armfast", "combat", 180], ["armck", "builder", 0],
];
const STRUCTURES = [["armsolar", "economy", 0], ["armllt", "defense", 380], ["armlab", "factory", 0], ["armmex", "economy", 0]];

/** Synthetic icon bundle with valid PNG-signature data URLs (a stub image decodes them). */
function iconBundle() {
  const png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB";
  const units = {}, icons = { "synthetic.png": { data_url: png } };
  for (const [name, , ] of [...MOBILE, ...STRUCTURES]) {
    units[name] = { icon_type: "synthetic", asset: "synthetic.png", size: 1, draw_order: STRUCTURES.some(s => s[0] === name) ? 0 : 1 };
  }
  return { schema_version: 1, provenance: { synthetic: true }, units, icons };
}

function generate(input) {
  const p = normalize(input);
  checkBounds(p);
  const rng = mulberry32(p.seed);
  const rand = (lo, hi) => lo + (hi - lo) * rng();
  const pick = list => list[Math.floor(rng() * list.length)];
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const finalTick = (p.frames - 1) * p.stride;
  const map = p.map;

  // --- entities ---
  const sides = [0, 1].map(side => {
    const list = [];
    const xBase = side === 0 ? map * 0.25 : map * 0.75;
    for (let n = 0; n < p.units_per_side; n++) {
      const [definition, role, range] = MOBILE[n % MOBILE.length];
      list.push({ id: String(1000000000000 + side * 100000 + n), side, definition, role, range,
        x: clamp(xBase + rand(-0.2, 0.2) * map, 10, map - 10), z: rand(0.1, 0.9) * map,
        vx: rand(-6, 6), vz: rand(-6, 6), heading: rand(0, 6.28), max_health: 300 + (n % 7) * 40,
        health: 0, active: true, shots: 0, mobile: true, dead_from: Infinity });
    }
    for (let n = 0; n < p.buildings; n++) {
      const [definition, role, range] = STRUCTURES[n % STRUCTURES.length];
      list.push({ id: String(1000000000000 + side * 100000 + p.units_per_side + n), side, definition, role, range,
        x: clamp(xBase + rand(-0.3, 0.3) * map, 10, map - 10), z: rand(0.05, 0.95) * map,
        vx: 0, vz: 0, heading: 0, max_health: 800, health: 0, active: n % 10 !== 9, shots: 0, mobile: false, dead_from: Infinity });
    }
    for (const u of list) u.health = u.max_health;
    // Attrition: ~8% of mobile units are destroyed at a seeded frame (absent from later samples);
    // unit 0 (the mission protect target) always dies mid-capture so the "absent now, known at start" path is exercised.
    if (p.frames >= 4) {
      for (let n = 0; n < p.units_per_side; n++) {
        if (rng() < 0.08) list[n].dead_from = 1 + Math.floor(rng() * (p.frames - 1));
      }
      if (p.units_per_side > 0) list[0].dead_from = Math.floor(p.frames / 2);
    }
    return list;
  });
  const contactBase = [0, 1].map(side => Array.from({ length: p.contacts }, (_, n) => ({
    id: String(9000000000000 + side * 1000000 + n), x: rand(0, map), z: rand(0, map), vx: rand(-4, 4), vz: rand(-4, 4),
    identity: pick(MOBILE)[0], kind: n % 4,
  })));

  const unitJson = (u, since) => ({ id: u.id, side: u.side, definition: u.definition, role: u.role,
    position: { x: Math.round(u.x * 10) / 10, z: Math.round(u.z * 10) / 10 }, health: Math.round(u.health * 10) / 10,
    max_health: u.max_health, active: u.active, range: u.range, heading: Math.round(u.heading * 1000) / 1000,
    weapon_heading: u.mobile && u.range > 0 ? Math.round((u.heading + 0.3) * 1000) / 1000 : null,
    shots_fired: u.range > 0 ? [u.shots] : [] });

  const frames = [];
  for (let f = 0; f < p.frames; f++) {
    const tick = f * p.stride;
    if (f > 0) {
      for (const list of sides) for (const u of list) {
        if (!u.mobile) continue;
        u.x = clamp(u.x + u.vx + rand(-1, 1), 10, map - 10); u.z = clamp(u.z + u.vz + rand(-1, 1), 10, map - 10);
        if (u.x <= 10 || u.x >= map - 10) u.vx = -u.vx;
        if (u.z <= 10 || u.z >= map - 10) u.vz = -u.vz;
        u.heading = Math.atan2(u.vz, u.vx);
      }
      for (let side = 0; side < 2; side++) {
        // Launch evidence and HP loss: a bounded number of random units per side per frame.
        for (let k = 0; k < p.launches; k++) {
          const shooter = sides[side][Math.floor(rng() * p.units_per_side)];
          if (shooter && shooter.range > 0) shooter.shots += 1 + (k % 3);
          const targets = sides[1 - side], victim = targets[Math.floor(rng() * targets.length)];
          if (victim) victim.health = Math.max(1, victim.health - 5 - (k % 5));
        }
      }
    }
    const perSide = sides.map(list => list.filter(u => u.dead_from > f).map(u => unitJson(u)));
    frames.push({
      tick,
      referee: { units: [...perSide[0], ...perSide[1]] },
      actors: [0, 1].map(side => {
        for (const c of contactBase[side]) {
          c.x = clamp(c.x + c.vx, 0, map); c.z = clamp(c.z + c.vz, 0, map);
        }
        return { side, units: perSide[side],
          contacts: contactBase[side].map(c => {
            const visibility = ["line_of_sight", "radar", "ghost", "remembered"][c.kind];
            return { id: c.id, position: { x: Math.round(c.x), z: Math.round(c.z) },
              identity: visibility === "radar" ? null : c.identity, health_fraction: visibility === "line_of_sight" ? 0.5 + 0.5 * ((c.kind + tick / p.stride) % 5) / 5 : null,
              visibility, age_seconds: visibility === "line_of_sight" || visibility === "radar" ? 0 : 1 + c.kind, position_error: visibility === "line_of_sight" ? 0 : 20 + c.kind * 10 };
          }), resources: { metal: 500 + f, energy: 1000 + 2 * f } };
      }),
    });
  }

  // --- decisions ---
  const mission = (side, f, target) => ({ id: String(side + 1), revision: 1 + Math.floor(f / 4), kind: "hold", intent: "defend",
    region: { center: { x: map * (side ? 0.7 : 0.3) + ((f * 13) % 200), z: map / 2 }, radius: map / 10 }, rally: { x: map * (side ? 0.8 : 0.2), z: map / 2 },
    deadline: finalTick, success: target === undefined ? { kind: "reach", region: { center: { x: map / 2, z: map / 2 }, radius: 64 } }
      : { kind: "protect_until", target, tick: finalTick } });
  const decisions = [];
  for (let f = 0; f < p.frames; f += p.decision_every) {
    const tick = f * p.stride;
    for (let side = 0; side < 2; side++) {
      const own = sides[side];
      const events = Array.from({ length: p.events_per_decision }, (_, n) => ({
        tier: ["strategy", "operations", "platoon", "unit"][n % 4], event: n % 3 === 0 ? "command_proposals" : `note_${n % 5}`,
        detail: `synthetic event ${f}.${n}` }));
      const issued = own.slice(0, Math.min(3, own.length)).map((u, n) => ({ id: String(500000 + f * 10 + side * 5 + n),
        owner: "11", epoch: 1, valid_until: tick + 60, command: { kind: "move", unit: u.id, destination: { x: rand(0, map), z: rand(0, map) } } }));
      const alive = own.filter(u => u.dead_from > f);
      const record = { tick, side, mission: mission(side, f), ownership: alive.map(u => ({ unit: u.id, owner: "11", epoch: 1 })),
        events, issued,
        squads: [{ squad: "1", requested: "line", accepted: "line", executing: "line", quality: 0.8 }],
        reports: [{ mission: { id: String(side + 1), revision: 1 + Math.floor(f / 4) }, status: "active", progress: f / p.frames }],
        feedback: { commands: issued.map(c => ({ proposal: c.id, accepted: true })), production: [], destructions: [] } };
      if (p.platoons > 0) {
        const platoonIds = Array.from({ length: p.platoons }, (_, n) => `p${side}${n + 1}`);
        const assignments = own.map((u, n) => u.dead_from <= f ? { unit: u.id, platoon: u.mobile ? platoonIds[n % p.platoons] : null, state: "lost" }
          : u.mobile ? { unit: u.id, platoon: platoonIds[n % p.platoons], state: "assigned" } : { unit: u.id, platoon: null, state: "reserve" });
        const children = platoonIds.map((platoon, k) => ({ platoon, decision: {
          tick, side, team: null, mission: { ...mission(side, f, own[k % Math.max(1, p.units_per_side)]?.id), id: `m${platoon}` },
          ownership: alive.filter((u, n) => u.mobile && own.indexOf(u) % p.platoons === k).map(u => ({ unit: u.id, owner: `o${platoon}`, epoch: "1" })),
          reports: [], squads: [{ squad: `s${platoon}`, requested: "line", accepted: "line", executing: "line", quality: 0.8 }],
          events: [], order_acks: [], closures: [] }, squad_owners: [{ squad: `s${platoon}`, owner: `o${platoon}` }] }));
        record.team = { tick, side, platoons: children, assignments, transfers: [],
          operations: Array.from({ length: p.operations_per_decision }, (_, n) => ({ tier: "operations", event: `op_${n}`, detail: `op ${f}.${n}` })) };
      } else if (p.operations_per_decision) {
        record.events.push(...Array.from({ length: p.operations_per_decision }, (_, n) => ({ tier: "operations", event: `op_${n}`, detail: `op ${f}.${n}` })));
      }
      decisions.push(record);
    }
  }

  // --- terrain ---
  const cols = p.terrain, rows = p.terrain, phases = Array.from({ length: 6 }, () => rand(0, 6.28));
  const samples = new Array(cols * rows);
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
    const u = c / (cols - 1), v = r / (rows - 1);
    const h = 0.5 + 0.25 * Math.sin(6 * u + phases[0]) * Math.cos(5 * v + phases[1]) + 0.15 * Math.sin(17 * u + phases[2]) * Math.sin(13 * v + phases[3]) + 0.1 * Math.sin(41 * (u + v) + phases[4]);
    samples[r * cols + c] = clamp(Math.round(h * 40000), 0, 65535);
  }
  const passCols = Math.max(2, Math.ceil(p.terrain / 4));
  const passable = Array.from({ length: passCols * passCols }, (_, n) => (n * 2654435761 >>> 0) % 7 !== 0);
  const battlefield = { schema_version: 1, width: map, depth: map, water_level: 100, map_name: "synthetic", content_hash: "synthetic",
    heights: { cols, rows, origin_x: 0, origin_z: 0, step_x: map / (cols - 1), step_z: map / (rows - 1), offset: 0, scale: 0.01, samples },
    passability: [{ movement_class: "bot", cols: passCols, rows: passCols, cell_size_x: map / passCols, cell_size_z: map / passCols, passable }],
    metal_nodes: Array.from({ length: p.metal_nodes }, () => ({ x: rand(0, map), y: 10, z: rand(0, map), yield_value: 2 })),
    continuous_metal_present: false };

  const neutral_features = Array.from({ length: p.features }, (_, n) => {
    const radius = 8 + (n % 5) * 3, firstTick = 0;
    return { id: String(7000000 + n), kind: ["map_feature", "wreck", "heap", "unclassified"][n % 4], definition: `feature_${n % 6}`,
      position: { x: rand(0, map), z: rand(0, map) }, first_tick: firstTick, max_health: 100, blocks_movement: n % 2 === 0, blocks_fire: n % 3 === 0,
      health: [{ tick: firstTick, health: 100 }], radius: n % 2 ? radius : undefined,
      footprint: n % 2 ? undefined : { min_x: 0, min_z: 0, max_x: 0, max_z: 0 } };
  }).map(feature => {
    if (feature.footprint) {
      feature.footprint = { min_x: feature.position.x - 10, min_z: feature.position.z - 10, max_x: feature.position.x + 10, max_z: feature.position.z + 10 };
    }
    return feature;
  });

  return { schema_version: 1, name: `scale-${p.units_per_side}u-${p.frames}f`, seed: String(p.seed), ticks_per_second: 30,
    map_size: { x: map, z: map }, final_tick: finalTick, sample_stride: p.stride, verified_ticks: finalTick + 1,
    capture_mode: "synthetic_scale_bench", frames, decisions, battlefield, neutral_features: p.features ? neutral_features : undefined,
    summary: { outcomes: [], platoon_outcomes: [], team_outcomes: [] } };
}

/** Deterministic canonical text; also the cost of "parsing" in the viewer is JSON.parse of this. */
function generateJson(input) {
  const text = JSON.stringify(generate(input));
  if (text.length > LIMITS.max_bytes_estimate) throw new Error(`generated ${text.length} bytes exceeds bound`);
  return text;
}

module.exports = { DEFAULTS, LIMITS, normalize, estimate, checkBounds, generate, generateJson, iconBundle, mulberry32 };

if (require.main === module) {
  // node workload.js '{"units_per_side":50}'  -> prints size summary only (bounded output).
  const params = process.argv[2] ? JSON.parse(process.argv[2]) : {};
  const text = generateJson(params);
  const crypto = require("node:crypto");
  const data = JSON.parse(text), first = data.frames[0];
  console.log(JSON.stringify({ params: normalize(params), estimate: estimate(params), bytes: text.length,
    counts: { frames: data.frames.length, referee_units_f0: first.referee.units.length, actor_units_f0: first.actors.map(a => a.units.length),
      contacts_f0: first.actors.map(a => a.contacts.length), terrain_samples: data.battlefield.heights.samples.length,
      features: (data.neutral_features || []).length, decisions: data.decisions.length },
    sha256_16: crypto.createHash("sha256").update(text).digest("hex").slice(0, 16) }));
}
