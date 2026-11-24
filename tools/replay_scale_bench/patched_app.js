"use strict";
/* ACH-1288 presentation-only app.js optimization, expressed as reversible in-memory edits.
 *
 * The shared viewer file is never written. `transform(source)` returns the proposed app.js text;
 * `make_patch.js` turns the same transform into agent-board/ACH-1288-viewer.patch. Every edit is
 * a pure memoisation of a value that the unmodified code already recomputes identically:
 *   1. drawMission() called M.snapshot(prepared, 0, side) (tick 0, immutable recording) once per
 *      mission per draw(), even though the result is only consulted when a target is absent from
 *      the current snapshot. It is now computed lazily once per side.
 *   2. Referee draw() called M.snapshot(prepared, tick, "referee", side) twice per draw() (every
 *      wheel/pan event). The pair is now cached for the current tick.
 *   3. drawUnit() did state.team.assignments.find(...) per unit (O(units x assignments) per draw).
 *      A first-match Map is built once per draw().
 * No tick selection, sampling, actor-knowledge or drawing call is altered.
 */
const LF = String.fromCharCode(10), CRLF = String.fromCharCode(13, 10);

function once(source, from, to) {
  // The checkout may hold CRLF working-tree text; edits are written with LF and adapted.
  if (source.includes(CRLF)) { from = from.split(LF).join(CRLF); to = to.split(LF).join(CRLF); }
  const first = source.indexOf(from);
  if (first < 0 || source.indexOf(from, first + 1) >= 0) throw new Error(`expected exactly one occurrence of: ${from.slice(0, 60)}`);
  return source.replace(from, () => to);
}

const EDITS = [
  [
    "  let terrainCache = null;\n",
    `  let terrainCache = null;
  // Snapshots are pure functions of this page's immutable recording.
  const initialSnapshots = [null, null];
  function initialSnapshot(side) {
    if (!initialSnapshots[side]) initialSnapshots[side] = M.snapshot(prepared, 0, \`side\${side}\`, side);
    return initialSnapshots[side];
  }
  let refereeContexts = null;
  function refereeContext(side) {
    if (refereeContexts?.tick !== tick) refereeContexts = { tick, sides: [null, null] };
    if (!refereeContexts.sides[side]) refereeContexts.sides[side] = M.snapshot(prepared, tick, "referee", side);
    return refereeContexts.sides[side];
  }
  let assignmentIndex = null;
  function assignmentFor(unitId) {
    if (!assignmentIndex) {
      assignmentIndex = new Map();
      for (const value of state.team.assignments) {
        if (!assignmentIndex.has(value.unit)) assignmentIndex.set(value.unit, value);
      }
    }
    return assignmentIndex.get(unitId);
  }
`,
  ],
  [
    "          const context = M.snapshot(prepared, tick, \"referee\", side);\n",
    "          const context = refereeContext(side);\n",
  ],
  [
    "    hitTargets = [];\n    ctx.fillStyle = \"#14243a\";",
    "    hitTargets = [];\n    assignmentIndex = null;\n    ctx.fillStyle = \"#14243a\";",
  ],
  [
    "      const initial = M.snapshot(prepared, 0, `side${side}`, side);\n      const known = [...context.ownUnits, ...context.contacts].find(unit => String(unit.id) === target)\n        || [...initial.ownUnits, ...initial.contacts].find(unit => String(unit.id) === target);\n",
    `      let known = [...context.ownUnits, ...context.contacts].find(unit => String(unit.id) === target);
      if (!known) {
        const initial = initialSnapshot(side);
        known = [...initial.ownUnits, ...initial.contacts].find(unit => String(unit.id) === target);
      }
`,
  ],
  [
    "      const assignment = state.team.assignments.find(value => value.unit === String(unit.id));\n      if (assignment) {\n        const label",
    "      const assignment = assignmentFor(String(unit.id));\n      if (assignment) {\n        const label",
  ],
];

function transform(source) {
  let out = source;
  for (const [from, to] of EDITS) out = once(out, from, to);
  return out;
}

function reference(source) {
  let out = source;
  for (const [from, to] of EDITS.slice().reverse()) out = once(out, to, from);
  return out;
}

module.exports = { transform, reference };
