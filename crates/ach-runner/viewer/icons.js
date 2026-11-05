/* Source BAR strategic PNGs, team-tinted at display time. No controller state. */
(function (root) {
  "use strict";
  const finite = value => typeof value === "number" && Number.isFinite(value);
  const own = (object, key) => object !== null && typeof object === "object" &&
    !Array.isArray(object) && Object.prototype.hasOwnProperty.call(object, key);
  const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

  function pngDataURL(value) {
    if (typeof value !== "string" || !/^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/.test(value)) return false;
    const bytes = value.slice("data:image/png;base64,".length);
    // A PNG signature, not a path or another MIME type wearing a .png name.
    // The browser decoder still validates chunks/content before onload.
    return bytes.length % 4 === 0 && bytes.startsWith("iVBORw0KGgo");
  }

  function definitionFor(marker, contact = false) {
    if (!marker || typeof marker !== "object" || Array.isArray(marker) || typeof contact !== "boolean") return null;
    if (contact) {
      if (!["line_of_sight", "ghost", "remembered"].includes(marker.visibility)) return null;
      return own(marker, "identity") && typeof marker.identity === "string" && marker.identity.trim().length ? marker.identity : null;
    }
    return own(marker, "definition") && typeof marker.definition === "string" && marker.definition.trim().length ? marker.definition : null;
  }

  function create(bundle, options = {}) {
    options = options || {};
    const valid = bundle?.schema_version === 1;
    const units = valid ? bundle.units : null, icons = valid ? bundle.icons : null;
    const metadata = new Map(), sources = new Map(), assets = new Map();
    const imageFactory = typeof options.imageFactory === "function" ? options.imageFactory :
      () => typeof root.Image === "function" ? new root.Image() : null;
    const canvasFactory = typeof options.canvasFactory === "function" ? options.canvasFactory :
      (width, height) => root.document?.createElement ? root.document.createElement("canvas") :
        typeof root.OffscreenCanvas === "function" ? new root.OffscreenCanvas(width, height) : null;

    function lookup(definition) {
      if (typeof definition !== "string" || !definition.length) return null;
      if (metadata.has(definition)) return metadata.get(definition);
      let result = null;
      if (own(units, definition)) {
        const unit = units[definition];
        if (unit && typeof unit === "object" && !Array.isArray(unit) &&
            own(unit, "icon_type") && typeof unit.icon_type === "string" && unit.icon_type.length &&
            own(unit, "asset") && typeof unit.asset === "string" &&
            own(unit, "size") && finite(unit.size) && unit.size >= 0) {
          const source = own(icons, unit.asset) ? icons[unit.asset] : null;
          if (unit.size === 0 || (own(source, "data_url") && pngDataURL(source.data_url))) {
            // BAR explicitly hides some strategic icons with size zero. That
            // source intent is not a missing-asset fallback and needs no PNG.
            const diameter = unit.size === 0 ? 0 : clamp(16 * unit.size, 12, 36);
            result = Object.freeze({ icon_type: unit.icon_type, asset: unit.asset, size: unit.size,
              diameter, radius: diameter / 2,
              radius_adjust: typeof unit.radius_adjust === "boolean" || finite(unit.radius_adjust) ? unit.radius_adjust : undefined,
              draw_order: finite(unit.draw_order) ? unit.draw_order : undefined });
            if (unit.size > 0) sources.set(unit.asset, source.data_url);
          }
        }
      }
      metadata.set(definition, result);
      return result;
    }

    function load(asset) {
      if (assets.has(asset)) return assets.get(asset);
      const record = { status: "loading", image: null, width: 0, height: 0, tints: new Map() };
      assets.set(asset, record);
      const fail = () => { if (record.status === "loading") record.status = "failed"; };
      try {
        const image = imageFactory();
        if (!image || typeof image !== "object") { fail(); return record; }
        record.image = image;
        const ready = () => {
          if (record.status !== "loading") return;
          const width = finite(image.naturalWidth) ? image.naturalWidth : image.width;
          const height = finite(image.naturalHeight) ? image.naturalHeight : image.height;
          if (!finite(width) || !finite(height) || width <= 0 || height <= 0 ||
              width > 4096 || height > 4096 || !Number.isInteger(width) || !Number.isInteger(height)) { fail(); return; }
          record.width = width; record.height = height; record.status = "ready";
          // Publish readiness before redrawing: a synchronous render may draw
          // this same asset, and must not construct another Image or callback.
          if (typeof options.onLoad === "function") {
            try { options.onLoad(asset); } catch (_) { /* Callback failure cannot corrupt a decoded asset. */ }
          }
        };
        image.onload = ready;
        image.onerror = fail;
        image.src = sources.get(asset); // Embedded PNG only; never an asset path.
        if (image.complete === true) ready();
      } catch (_) { fail(); }
      return record;
    }

    function tinted(record, color) {
      if (record.tints.has(color)) return record.tints.get(color);
      let canvas = null;
      try {
        const candidate = canvasFactory(record.width, record.height);
        if (candidate) {
          candidate.width = record.width; candidate.height = record.height;
          const brush = candidate.getContext?.("2d");
          if (brush) {
            brush.globalCompositeOperation = "source-over";
            brush.drawImage(record.image, 0, 0, record.width, record.height);
            // Multiply preserves the original black outlines/details. A flat
            // source-in tint would erase them. Restore source alpha afterward.
            brush.globalCompositeOperation = "multiply";
            brush.fillStyle = color;
            brush.fillRect(0, 0, record.width, record.height);
            brush.globalCompositeOperation = "destination-in";
            brush.drawImage(record.image, 0, 0, record.width, record.height);
            canvas = candidate;
          }
        }
      } catch (_) { canvas = null; }
      record.tints.set(color, canvas);
      return canvas;
    }

    function draw(ctx, definition, x, y, color, settings = {}) {
      settings = settings || {};
      const opacity = settings.opacity === undefined ? 1 : settings.opacity;
      if (!ctx || typeof ctx.drawImage !== "function" || typeof ctx.save !== "function" ||
          typeof ctx.restore !== "function" || !finite(x) || !finite(y) ||
          typeof color !== "string" || !color.trim().length || !finite(opacity)) return null;
      const info = lookup(definition);
      if (!info) return null;
      if (info.radius === 0) return 0;
      const record = load(info.asset);
      if (record.status !== "ready") return null;
      const canvas = tinted(record, color);
      if (!canvas) return null;
      let saved = false;
      try {
        ctx.save(); saved = true;
        const alpha = finite(ctx.globalAlpha) ? ctx.globalAlpha : 1;
        ctx.globalAlpha = alpha * clamp(opacity, 0, 1) * (settings.inactive === true ? 0.5 : 1);
        ctx.drawImage(canvas, x - info.radius, y - info.radius, info.diameter, info.diameter);
        return info.radius;
      } catch (_) { return null; }
      finally { if (saved) ctx.restore(); }
    }

    return Object.freeze({ lookup, draw });
  }

  const api = { create, definitionFor };
  root.ACHIcons = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(globalThis);
