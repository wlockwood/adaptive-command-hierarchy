"use strict";
/* ACH-1288 stub-DOM harness. Runs the REAL, unmodified viewer scripts (model.js,
 * viewport.js, icons.js, app.js) in a node vm context against a stub DOM and a
 * draw-call-counting stub canvas context. Viewer files are only read.
 *
 * Everything measured here is CPU time of the JavaScript in node. It is NOT GPU,
 * rasterisation, layout, style or paint cost of a real browser, and the stub DOM
 * is far cheaper than a real DOM. Counts (draw calls, DOM nodes created) are
 * exact for the executed code and are the portable evidence.
 */
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { performance } = require("node:perf_hooks");

const VIEWER = path.resolve(__dirname, "..", "..", "crates", "ach-runner", "viewer");
const CHECKED_BY_DEFAULT = (() => {
  const html = fs.readFileSync(path.join(VIEWER, "index.html"), "utf8");
  const set = new Set();
  for (const m of html.matchAll(/<input[^>]*\bid="([^"]+)"[^>]*\bchecked\b[^>]*>/g)) set.add(m[1]);
  return set;
})();

const CTX_METHODS = ["save", "restore", "beginPath", "closePath", "moveTo", "lineTo", "arc", "rect", "fill", "stroke", "fillRect", "strokeRect",
  "clearRect", "fillText", "drawImage", "setTransform", "setLineDash", "clip", "measureText"];
const CTX_PROPS = ["fillStyle", "strokeStyle", "lineWidth", "font", "textAlign", "globalAlpha", "globalCompositeOperation", "imageSmoothingEnabled"];

class StubContext {
  constructor(sink) {
    this.counts = Object.create(null);
    this.total = 0;
    for (const name of CTX_METHODS) {
      this[name] = name === "measureText"
        ? text => { this.counts[name] = (this.counts[name] || 0) + 1; this.total++; if (sink) sink(name, [text]); return { width: String(text).length * 4 }; }
        : (...args) => { this.counts[name] = (this.counts[name] || 0) + 1; this.total++; if (sink) sink(name, args); };
    }
    for (const prop of CTX_PROPS) {
      let value = prop === "globalAlpha" ? 1 : "";
      Object.defineProperty(this, prop, { get: () => value, set: v => { value = v; this.counts["set:" + prop] = (this.counts["set:" + prop] || 0) + 1; this.total++; if (sink) sink("set:" + prop, [v]); } });
    }
  }
  snapshot() { return { ...this.counts, total: this.total }; }
  reset() { for (const k of Object.keys(this.counts)) delete this.counts[k]; this.total = 0; }
}

class StubElement {
  constructor(doc, tag, id) {
    this.ownerDocument = doc; this.tagName = String(tag).toUpperCase(); this.id = id || ""; this.className = "";
    this.children = []; this.attributes = Object.create(null); this.dataset = {}; this.style = {}; this.listeners = Object.create(null);
    this.hidden = false; this.disabled = false; this.value = ""; this.checked = false; this.type = ""; this.title = "";
    this.textContent = ""; this.scrollTop = 0; this.width = 300; this.height = 150; this._ctx = null;
    const self = this;
    const classes = new Set();
    this.classList = { toggle(name, on) { if (on === undefined ? !classes.has(name) : on) classes.add(name); else classes.delete(name); }, add(n) { classes.add(n); }, remove(n) { classes.delete(n); }, contains(n) { return classes.has(n); } };
    doc.stats.elements++;
    void self;
  }
  append(...nodes) { for (const n of nodes) { if (typeof n === "object") this.children.push(n); } }
  appendChild(node) { this.children.push(node); return node; }
  replaceChildren(...nodes) { this.children = nodes.filter(n => typeof n === "object"); }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  getAttribute(name) { return this.attributes[name] ?? null; }
  addEventListener(name, fn, options) { (this.listeners[name] ||= []).push({ fn, options }); }
  removeEventListener(name, fn) { this.listeners[name] = (this.listeners[name] || []).filter(l => l.fn !== fn); }
  fire(name, event) { for (const l of [...(this.listeners[name] || [])]) l.fn(event); }
  getBoundingClientRect() { return { left: 0, top: 0, width: this.viewWidth || 1200, height: this.viewHeight || 800 }; }
  getContext() { if (!this._ctx) { this._ctx = new StubContext(this.ownerDocument.sink); this.ownerDocument.contexts.push(this._ctx); } return this._ctx; }
  querySelector() { return new StubElement(this.ownerDocument, "div"); }
}

class StubImage {
  constructor() { this.complete = false; this.naturalWidth = 64; this.naturalHeight = 64; this.onload = null; this.onerror = null; }
  set src(value) { this._src = value; this.complete = true; }
  get src() { return this._src; }
}

/**
 * Load the real viewer for a payload (JSON text). Options: width/height (CSS px), search settings.
 * Returns an object with the sandbox, timing of the whole initialize() (JSON.parse + prepare +
 * first render in the viewer itself) and drivers for wheel/pan/click/seek/playback.
 */
function loadViewer(jsonText, iconBundle, options = {}) {
  const width = options.width || 1200, height = options.height || 800;
  const stats = { elements: 0 };
  const elements = Object.create(null);
  const doc = { stats, sink: options.sink || null, contexts: [], title: "", listeners: Object.create(null), defaultView: null,
    createElement(tag) { return new StubElement(doc, tag); },
    getElementById(id) {
      if (!elements[id]) {
        const el = new StubElement(doc, "div", id);
        if (CHECKED_BY_DEFAULT.has(id)) el.checked = true;
        elements[id] = el;
      }
      return elements[id];
    },
    querySelector() { return new StubElement(doc, "div"); },
    addEventListener(name, fn) { (doc.listeners[name] ||= []).push(fn); } };
  const rafQueue = [];
  const win = { devicePixelRatio: options.devicePixelRatio || 1, addEventListener() {}, removeEventListener() {} };
  doc.defaultView = win;
  const sandbox = { document: doc, window: win, console, Image: StubImage, Math, JSON, BigInt,
    requestAnimationFrame: cb => { rafQueue.push(cb); return rafQueue.length; }, cancelAnimationFrame: () => { rafQueue.length = 0; } };
  const context = vm.createContext(sandbox);
  const get = id => doc.getElementById(id);
  get("ach-data").textContent = jsonText;
  get("ach-icon-data").textContent = JSON.stringify(iconBundle);
  get("speed").value = String(options.speed || 1);
  get("event-tier").value = "all"; get("event-search").value = ""; get("view-mode").value = "side0"; get("brain-side").value = "0";
  const canvas = get("map"); canvas.viewWidth = width; canvas.viewHeight = height;
  canvas.ownerDocument = doc;
  const ctx = canvas.getContext("2d");

  for (const file of ["model.js", "viewport.js", "icons.js"]) vm.runInContext(fs.readFileSync(path.join(VIEWER, file), "utf8"), context, { filename: file });
  const M = context.ACHModel;
  // Instrumentation lives on the shared ACHModel object that app.js looks up at call time.
  const calls = { snapshot: 0, select: 0, filterEvents: 0, snapshotMs: 0 };
  if (options.instrument !== false) {
    const snapshot = M.snapshot, select = M.select, filterEvents = M.filterEvents;
    M.snapshot = (...a) => { calls.snapshot++; const t = performance.now(); try { return snapshot(...a); } finally { calls.snapshotMs += performance.now() - t; } };
    M.select = (...a) => { calls.select++; return select(...a); };
    M.filterEvents = (...a) => { calls.filterEvents++; return filterEvents(...a); };
  }
  let source = fs.readFileSync(path.join(VIEWER, "app.js"), "utf8");
  if (options.appTransform) source = options.appTransform(source); // in-memory only; viewer file is never written
  const t0 = performance.now();
  vm.runInContext(source, context, { filename: "app.js" });
  const initMs = performance.now() - t0;
  if (!context.ACHInspector) throw new Error("viewer failed to initialize: " + get("error").textContent);

  const inspector = context.ACHInspector;
  const resetCounters = () => { for (const c of doc.contexts) c.reset(); stats.elements = 0; calls.snapshot = calls.select = calls.filterEvents = 0; calls.snapshotMs = 0; };
  const now = () => performance.now();
  function time(fn) { const t = now(); fn(); return now() - t; }
  const harness = {
    context, ctx, calls, doc, stats, inspector, M, V: context.ACHViewport, initMs, canvas, get, resetCounters, time, width, height,
    seek: tick => inspector.seek(tick),
    wheel(deltaY, x = width / 2, y = height / 2) { canvas.fire("wheel", { deltaY, deltaMode: 0, clientX: x, clientY: y, preventDefault() {} }); },
    pan(dx, dy) {
      canvas.fire("pointerdown", { button: 1, pointerId: 7, clientX: 100, clientY: 100, preventDefault() {} });
      canvas.fire("pointermove", { pointerId: 7, buttons: 4, clientX: 100 + dx, clientY: 100 + dy, preventDefault() {} });
      canvas.fire("pointerup", { pointerId: 7, button: 1, buttons: 0 });
    },
    click(x, y) { canvas.fire("click", { button: 0, clientX: x, clientY: y }); },
    fit() { get("map-fit").fire("click", {}); },
    /** Screen position of a unit under the current camera (CSS px). */
    screenOf(position) {
      const p = context.ACHViewport.project(options.map, { width, height }, inspector.viewport());
      return { x: p.x(position), y: p.z(position) };
    },
    play() { get("play").fire("click", {}); },
    /** Run n animation frames with fixed dt; returns per-frame wall times (ms) and ticks advanced. */
    animate(n, dtMs = 1000 / 60) {
      const frameTimes = []; let t = 1000; const startTick = inspector.state().tick;
      for (let i = 0; i < n && rafQueue.length; i++) {
        const cb = rafQueue.shift(); t += dtMs;
        const s = now(); cb(t); frameTimes.push(now() - s);
      }
      return { frameTimes, ticks: inspector.state().tick - startTick };
    },
    setMode(mode, side) { inspector.setView(mode, side); },
  };
  return harness;
}

function stats(values) {
  if (!values.length) return { n: 0, median: 0, mean: 0, p95: 0, max: 0, min: 0 };
  const s = [...values].sort((a, b) => a - b), q = f => s[Math.min(s.length - 1, Math.floor(f * s.length))];
  return { n: s.length, median: q(0.5), mean: s.reduce((a, b) => a + b, 0) / s.length, p95: q(0.95), max: s[s.length - 1], min: s[0] };
}

module.exports = { loadViewer, StubContext, StubElement, StubImage, stats, VIEWER };
