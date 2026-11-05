"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const Icons = require("./icons.js");
const PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a3ioAAAAASUVORK5CYII=";

function bundle() {
  return { schema_version: 1, units: {
    armflea: { icon_type: "explicit_flea", asset: "bot_t1_flea.png", size: 1.5, radius_adjust: true, draw_order: 2 },
    armwar: { icon_type: "shared", asset: "bot_t1_flea.png", size: 2.5 },
    tiny: { icon_type: "tiny", asset: "bot_t1_flea.png", size: 0.1 }
  }, icons: { "bot_t1_flea.png": { data_url: PNG } } };
}

function harness() {
  const images = [], canvases = [], notifications = [];
  const imageFactory = () => {
    const image = { naturalWidth: 0, naturalHeight: 0, complete: false };
    images.push(image); return image;
  };
  const canvasFactory = () => {
    const calls = [];
    const brush = { globalCompositeOperation: "source-over", fillStyle: "black",
      drawImage(...args) { calls.push(["drawImage", this.globalCompositeOperation, ...args]); },
      fillRect(...args) { calls.push(["fillRect", this.globalCompositeOperation, this.fillStyle, ...args]); } };
    const canvas = { width: 0, height: 0, calls, getContext: kind => kind === "2d" ? brush : null };
    canvases.push(canvas); return canvas;
  };
  const target = { globalAlpha: 0.8, calls: [], stack: [],
    save() { this.stack.push(this.globalAlpha); },
    restore() { this.globalAlpha = this.stack.pop(); },
    drawImage(...args) { this.calls.push({ alpha: this.globalAlpha, args }); } };
  const renderer = Icons.create(bundle(), { imageFactory, canvasFactory, onLoad: asset => notifications.push(asset) });
  const load = (index = 0) => {
    const image = images[index]; image.naturalWidth = 128; image.naturalHeight = 128; image.complete = true; image.onload();
  };
  return { renderer, target, images, canvases, notifications, load, imageFactory, canvasFactory };
}

test("marker identity policy never promotes radar, sonar, roles or IDs into BAR icons", () => {
  assert.equal(Icons.definitionFor({ definition: "armflea", role: "combat", id: "1" }), "armflea");
  for (const visibility of ["line_of_sight", "ghost", "remembered"]) {
    assert.equal(Icons.definitionFor({ visibility, identity: "armflea" }, true), "armflea");
    assert.equal(Icons.definitionFor({ visibility, identity: null, definition: "armwar" }, true), null);
  }
  for (const visibility of ["radar", "sonar", "unknown", undefined]) {
    assert.equal(Icons.definitionFor({ visibility, identity: "armflea", definition: "armwar", role: "armflea", id: "armflea" }, true), null);
  }
  for (const marker of [null, {}, { role: "armflea", id: "armflea" }, { definition: 1 }, { definition: "" }, { definition: { name: "armflea" } }]) {
    assert.equal(Icons.definitionFor(marker), null);
  }
  assert.equal(Icons.definitionFor({ visibility: "line_of_sight", identity: 7 }, true), null);
  assert.equal(Icons.definitionFor({ identity: "armflea" }), null, "unit path never falls back to contact identity");
});

test("lookup uses explicit source metadata, stable metrics and safe own keys", () => {
  const h = harness();
  assert.equal(h.renderer.lookup("armflea").icon_type, "explicit_flea");
  assert.equal(h.renderer.lookup("armflea").diameter, 24);
  assert.equal(h.renderer.lookup("armwar").diameter, 36);
  assert.equal(h.renderer.lookup("tiny").diameter, 12);
  assert.equal(h.renderer.lookup("unknown"), null);
  assert.equal(h.renderer.lookup("__proto__"), null);
  assert.equal(h.renderer.lookup("constructor"), null);
  assert.equal(h.images.length, 0, "lookup is metadata-only, with no image creation");
  const data = bundle();
  data.units = Object.create({ inherited: data.units.armflea });
  assert.equal(Icons.create(data).lookup("inherited"), null);
});

test("invalid sizes, schemas and external or non-PNG URLs never load", () => {
  const h = harness();
  for (const size of [-1, NaN, Infinity, "1.5", null]) {
    const data = bundle(); data.units.armflea.size = size;
    assert.equal(Icons.create(data, h).lookup("armflea"), null);
  }
  for (const data_url of ["https://example.com/icon.png", "../icon.png", "data:image/svg+xml;base64,AAAA", "data:image/jpeg;base64,AAAA", "data:image/png;base64,???"]) {
    const data = bundle(); data.icons["bot_t1_flea.png"].data_url = data_url;
    const renderer = Icons.create(data, h);
    assert.equal(renderer.draw(h.target, "armflea", 20, 30, "#59a5ff"), null);
  }
  assert.equal(Icons.create({ ...bundle(), schema_version: 2 }).lookup("armflea"), null);
  assert.equal(h.images.length, 0);
});

test("source size zero means intentionally hidden, distinct from missing icons", () => {
  const data = bundle(), h = harness();
  data.units.hidden = { icon_type: "raptor_antinuke", asset: "hidden.png", size: 0 };
  const renderer = Icons.create(data, h);
  const info = renderer.lookup("hidden");
  assert.equal(info.size, 0);
  assert.equal(info.diameter, 0);
  assert.equal(info.radius, 0);
  assert.equal(renderer.draw(h.target, "hidden", 20, 30, "#59a5ff"), 0);
  assert.equal(renderer.draw(h.target, "not-in-source", 20, 30, "#59a5ff"), null);
  assert.equal(h.images.length, 0);
  assert.equal(h.canvases.length, 0);
  assert.equal(h.target.calls.length, 0);
});

test("assets load once asynchronously and notify redraw only on readiness", () => {
  const h = harness();
  assert.equal(h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff"), null);
  assert.equal(h.renderer.draw(h.target, "armwar", 20, 30, "#59a5ff"), null);
  assert.equal(h.images.length, 1);
  assert.equal(h.images[0].src, PNG);
  assert.equal(h.notifications.length, 0);
  h.load();
  assert.deepEqual(h.notifications, ["bot_t1_flea.png"]);
  h.images[0].onload();
  assert.equal(h.notifications.length, 1);
  assert.equal(h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff"), 12);
  assert.equal(h.images.length, 1);
});

test("cached team tint multiplies original black details then restores source alpha", () => {
  const h = harness();
  h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff"); h.load();
  h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff");
  assert.equal(h.canvases.length, 1);
  assert.deepEqual(h.canvases[0].calls.map(c => c.slice(0, 2)), [
    ["drawImage", "source-over"], ["fillRect", "multiply"], ["drawImage", "destination-in"]
  ]);
  assert.ok(!h.canvases[0].calls.some(c => c[1] === "source-in"));
  h.renderer.draw(h.target, "armwar", 20, 30, "#59a5ff");
  assert.equal(h.canvases.length, 1, "shared source/color reuses tint across sizes");
  h.renderer.draw(h.target, "armflea", 20, 30, "#f0a15d");
  assert.equal(h.canvases.length, 2);
});

test("draw geometry and returned radius agree while target opacity is restored", () => {
  const h = harness();
  h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff"); h.load();
  const radius = h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff", { opacity: 0.5 });
  assert.equal(radius, 12);
  assert.deepEqual(h.target.calls.at(-1).args.slice(1), [8, 18, 24, 24]);
  assert.equal(h.target.calls.at(-1).alpha, 0.4);
  assert.equal(h.target.globalAlpha, 0.8);
  h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff", { inactive: true });
  assert.equal(h.target.calls.at(-1).alpha, 0.4);
  assert.equal(h.target.globalAlpha, 0.8);
  assert.equal(h.canvases.length, 1, "opacity/inactive reuse the cached tint");
});

test("corrupt assets and canvas failures retain null fallback without retry loops", () => {
  const h = harness();
  h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff");
  h.images[0].onerror();
  assert.equal(h.renderer.draw(h.target, "armflea", 20, 30, "#59a5ff"), null);
  assert.equal(h.images.length, 1);
  assert.equal(h.notifications.length, 0);
  const bad = Icons.create(bundle(), { imageFactory: h.imageFactory, canvasFactory: () => null });
  bad.draw(h.target, "armflea", 20, 30, "#59a5ff"); h.load(1);
  assert.equal(bad.draw(h.target, "armflea", 20, 30, "#59a5ff"), null);
});

test("malformed requests never create assets or mutate the bundle", () => {
  const data = bundle(), original = JSON.stringify(data), h = harness();
  const renderer = Icons.create(data, h);
  assert.equal(renderer.draw(h.target, "armflea", NaN, 20, "#59a5ff"), null);
  assert.equal(renderer.draw(h.target, "armflea", 20, Infinity, "#59a5ff"), null);
  assert.equal(renderer.draw(null, "armflea", 20, 30, "#59a5ff"), null);
  assert.equal(renderer.draw(h.target, "armflea", 20, 30, "#59a5ff", { opacity: NaN }), null);
  assert.equal(h.images.length, 0);
  assert.equal(JSON.stringify(data), original);
});
