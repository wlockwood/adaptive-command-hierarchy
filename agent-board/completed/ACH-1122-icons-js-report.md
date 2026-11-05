# ACH-1122: BAR icon display renderer

Implemented only new `crates/ach-runner/viewer/icons.js` and `icons.test.js`. Root owns camera/app integration, visibility presentation and Rust embedding; the native helper owns source PNG export. No Cargo, native simulation, Git operation or other source edit was performed by this helper.

## API

`ACHIcons.create(bundle, {imageFactory?, canvasFactory?, onLoad?})` returns `lookup(definition)` and `draw(ctx, definition, x, y, color, {opacity?, inactive?})`.

- Bundle schema 1 uses explicit source `units[definition].icon_type/asset/size` and `icons[asset].data_url`. No type or class is inferred from names, roles, prefixes or unit IDs.
- `lookup` is metadata-only and creates no image. It returns null for unknown/invalid entries; positive source size maps to `clamp(16 * size, 12, 36)` display diameter and half that radius. Source size zero is intentionally hidden: metadata has diameter/radius zero, and draw returns zero without loading any image/canvas, even if no PNG was exported. Negative sizes remain invalid. `radius_adjust` and `draw_order` are retained as metadata without inventing native body-radius behavior.
- `draw` returns the painted radius or null for the caller's existing vector fallback. The caller must pass a legal known definition. Coordinates/opacity are checked; inactive markers multiply alpha by 0.5, and the existing target canvas alpha/state is restored.
- Each embedded asset creates one asynchronous Image. A successfully decoded, positive-sized PNG publishes readiness before invoking `onLoad(asset)` once, permitting a synchronous redraw without duplicate loads. Failed images remain cached failures rather than retrying every frame.
- Team tint uses the original source PNG, a multiply color pass and destination-in alpha restoration. It preserves source black detail rather than using a flat source-in silhouette. Tinted canvases are cached per source asset/color, shared across icon sizes, opacity and inactive state.
- Only embedded PNG data URLs with a PNG signature prefix are loaded. Asset names are dictionary keys, never image URLs or filesystem/network paths. Own-property checks and Map caches avoid prototype traversal. Canvas/image failures retain the null fallback.

`ACHIcons.definitionFor(marker, contact=false)` supplies the independently testable identity boundary. Units use their own definition string only. Contacts use identity strings only for line_of_sight, ghost or remembered visibility. Radar/sonar return null even if a known identity/definition has been injected into the record. There is no fallback to role, type prefix or ID.

## Verification

Tests were written first and the initial run failed for missing `icons.js`. Seven renderer tests passed after implementation. The requested identity-policy regression was then added, observed failing for the absent API and passed after the policy implementation.

```text
node --test crates/ach-runner/viewer/icons.test.js
9 passed, 0 failed
```

Tests use pure stub images/canvases: explicit source mapping, size clamps, intentionally hidden source zero versus missing icon, prototype-safe keys, malformed/non-PNG/network URLs, asynchronous readiness/redraw notification, one-image loading, tint-cache reuse, multiply/destination-in composition, geometry/radius consistency, alpha restoration, corrupt-image/canvas fallback, input immutability and strict sensor identity policy. Both the zero-size exception and identity policy were tested RED before implementation. Tests verify the composition sequence; real-browser pixel appearance and exported BAR PNG fidelity remain root's integrated visual qualification.
