# ACH-1285 report: replay review annotation sidecar

Worker: Claude board_1285. Status requested: REVIEW (root wiring pending). Source tests are not tactical
qualification and are not permission to train.

## Files written (all new; nothing else touched)

Under `crates/ach-runner/viewer/`:

- `annotations.js` - pure model plus optional review panel (UMD pattern: `globalThis.ACHAnnotations`, `module.exports`).
- `annotations.test.js` - 20 tests (node built-in runner, `node:assert/strict`).
- `annotation-schema-v1.json` - JSON Schema (2020-12) for the portable v1 sidecar.
- `fixtures/annotations/`: `sidecar-v1-demo.json` (valid v1 sidecar, 5 annotations), `actor-view-candidates-demo.json`
  (its actor-view projection), `legacy-v0-draft.json` (pre-release v0 shape, for migration), `demo-data.js`
  (synthetic identities and a viewer-state stand-in), `write-demo-sidecar.js` (regenerates the two JSON outputs),
  `demo.html` (standalone demonstration page that opens from disk).

Under `agent-board/`: `ACH-1285-viewer-hook.patch`, this report.

## Design (what the sidecar records)

Schema `ach.replay-review-annotations`, `schema_version` 1. Header: `exported_at`, a fixed `evidence_policy`
(sidecar_only true; evidence_edited, automatic_training_label, referee_notes_in_policy_labels,
unknown_actor_facts_as_observations all false; any other value is rejected), `session_identity`, `annotations`.

Each annotation: `annotation_id`, `created_at`, `identity` {replay (id, id_source, name, seed, sha256, final_tick,
ticks_per_second), bundle (id, version, sha256), policy (id, version, sha256)}, native `tick`, optional `decision`
{tick, side, tier, event, platoon, detail_hash}, `subject` {unit, unit_kind, platoon, squad, mission {id, revision}},
`view` (actor | referee) with `actor_side`, `responsible_tier`, optional diagnostic `finding` (the section 10.2
routing categories; a tag, never a corrective action), `judgment` (rating | unusual_but_effective | tie | preference |
cannot_judge), `ratings` for effectiveness/efficiency/sanity (each not_rated | cannot_judge | integer 1-5),
`authorized_sacrifice` (so expense alone does not lower efficiency), `reason`, `confidence`, optional `comparison`
(tie), optional `preferred_alternative` (kind, label, candidate_ref, legality basis, uses_referee_facts), `notes`
(each with origin actor_view|referee_view and actor_knowledge known|unknown|unverified), and `training_use` which
must be the string "none".

Observation boundary (enforced in `validateAnnotation` and mirrored where possible in the schema):

- A referee-view note can never be marked known to the actor; a referee-view annotation can hold only referee-view notes.
- `observationFacts()` returns only notes that are actor_view AND known AND inside an actor-view annotation.
- `actorViewCandidate()` returns null for referee-view annotations; for actor-view ones it omits `reason`, `notes`
  and timestamps, lists only the observation facts plus a count of withheld notes, and is stamped
  `training_use: "none"`, `requires_explicit_promotion: true`. Nothing here promotes anything to a label.
- An actor-view preferred alternative cannot be marked as relying on referee-only facts.
- Unknown fields are errors (a forged `training_label`/`label` key is rejected on import and on construction).

Migration: `parseSidecar` accepts v1 and the v0 draft (`MIGRATIONS` table), refuses newer versions and unknown
schemas. v0 migration preserves replay/bundle/policy ids and annotation ids verbatim, maps hidden facts to
referee-view unknown notes, discards any v0 training flag (with a warning), and never fabricates a reason (a visible
placeholder plus a warning). Output is a byte-stable fixed point of serialize/parse.

Serialization is canonical (sorted keys, 2-space indent, trailing newline). All timestamps are supplied by the
caller; the pure model never reads a clock.

## Commands run and results (all from `d:\code\BAR\adaptive-command-hierarchy`)

1. `node --test crates/ach-runner/viewer/annotations.test.js` -> tests 20, pass 20, fail 0 (about 0.1 s). Named file only.
2. `node crates/ach-runner/viewer/fixtures/annotations/write-demo-sidecar.js` -> "wrote 5 annotations" (regenerates
   fixtures; test 2 and test 8 fail if the checked-in fixtures drift from it).
3. Mutation checks on scratch copies (scratchpad `ach1285/mutate.js`): 8 deliberate breakages (referee notes become
   observations; referee facts may be "known"; referee annotations become candidates; training_use unenforced;
   migration loses replay id; migration turns hidden fact into actor note; actor alternative may use referee facts;
   evidence_policy unchecked) -> 8 killed, 0 survived.
4. Real browser, headless Microsoft Edge (installed), screenshot read back by eye:
   - `fixtures/annotations/demo.html#selftest` (needs `--allow-file-access-from-files` only for its optional fixture-import
     check): 13 of 13 checks PASS, covering mount, validation message, add from tick/view/unit/mission state,
     decision attachment, referee-view disabling of actor notes, the real Blob download path (link captured, content fetched
     and parsed), actor-view candidate projection excluding the referee annotation, dirty flag, and import of the demo sidecar
     through a real file input. A first run exposed my own test-script timing bug (fixed) and a UX bug (judgment/ratings
     persisted between annotations; the form now resets them).
   - Integration page assembled in the scratchpad from the PATCHED copies of app.js/index.html plus the real model.js,
     viewport.js, icons.js, annotations.js and synthetic data (model.test.js `fixture()`), mimicking `viewer_payload.rs`
     with annotations.js prepended: 9 of 9 checks PASS on a fresh browser profile (panel mounted by the hook,
     inspector loads, context follows seek, unit selection with a large id verbatim, referee switch, annotation added,
     canvas still renders). An earlier run on a reused profile showed one "FAIL" that was only the persisted draft
     (id `ann-t12-2` instead of `-1`), which incidentally demonstrated draft restore.
5. `git apply --check agent-board/ACH-1285-viewer-hook.patch` from the repo root -> OK against the live working tree.
   Applied for real only to a scratch copy: results byte-identical to the expected modified files.

Command line used for the browser runs (Edge as a GUI app does not write stdout, so results are read from a screenshot):
`msedge.exe --headless=new --disable-gpu --user-data-dir=<scratch> --virtual-time-budget=8000 --window-size=1500,3100 --screenshot=<png> file:///...`

## Hook patch

`agent-board/ACH-1285-viewer-hook.patch` (unified diff, a/ b/ prefixes, repo-root relative; generated by
`git diff --no-index` between scratch copies, so it is LF-normalised like git's index, and `git apply` accepts it on the
CRLF working tree). It changes only `app.js` (4 small hunks: `annotationPanel` variable; `refresh()` after the
ACHOpening call in `render()`; `refresh()` in `choose()` since selection changes do not call `render()`; mount just
before the first `render()`, guarded by `globalThis.ACHAnnotations`) and `index.html` (one empty hidden
`<section id="annotation-panel">` between the timeline and outcome panels). `style.css` needs NO change: the module
injects its own scoped stylesheet (`#ach-annotations-style`) and its `grid-column:1/-1` rule. Until root wires the
script (below) the panel stays hidden and the viewer behaves exactly as before.

Required root-owned follow-up (not done; I did not touch Rust): in
`crates/ach-runner/src/viewer_payload.rs`, add `include_str!("../viewer/annotations.js")` to the script concatenation
(after `icons.js`, before the page app script), so the module is inlined into every generated replay page. Updating the
Rust payload tests is left to root.

sha256 of the live files the patch was built against (all unchanged when I finished):

- `crates/ach-runner/viewer/app.js` 11bca4750550c587894218601a4ce3a509ade64088fb4d3b46eaaa8133b10811
- `crates/ach-runner/viewer/index.html` 00ce272f8fceaf606b43fcae5196ea7ed7e1c908616beb2fe8d6cbe248061982
- `crates/ach-runner/viewer/style.css` 3d1e920a489717881589a3f297facc88234b45151e1f060ab771532a008ab6d9
- patch `ACH-1285-viewer-hook.patch` 95a71001f2036c61373a5fab7c4caa4435f1b676d4ab2c5923b9b73a3f9b8ec6

If another agent edits those files first, re-run `git apply --check`; the hunks use small, local anchors.

New file hashes: annotations.js 9464063cb21a9e2d1de9185924eeebb303759048f3605cf3ccc02062837adfdf;
annotations.test.js 0e1e711add114b85828522049e705a623ae1364c859ba0dc4f95a7c962dda70b;
annotation-schema-v1.json 2490465f42a654ae47b60df6a2cb1790471773abf489d370b478381383dfba97.

## How a reviewer exports feedback

1. Open a replay page (or `fixtures/annotations/demo.html` straight from disk). Scrub to the moment, choose the
   perspective (Side N actor view for judgments about what the actor could know; Referee view for omniscient debugging),
   optionally select a unit or platoon. The "Reviewer feedback (sidecar)" panel shows the captured tick, view,
   unit, platoon and mission.
2. Optionally fill the evidence identity (replay id, replay/bundle/policy ids, versions, SHA-256 as 64 lowercase hex).
   The replay id defaults to the recording name and seed (marked `derived_name_seed`); a hash typed wrongly blocks saving.
3. Pick the recorded decision it concerns, the judgment type (rating, unusual but effective, tie, preference, cannot
   judge), responsible tier, confidence, optional ratings (each can be "Cannot judge"), a required reason, and optionally a
   tie description or a legal preferred alternative. Put things the actor could see in "Fact the actor could see" (actor
   view only) and omniscient facts in "Fact NOT known to the actor", which is never an observation. Press Add annotation.
4. Press "Export sidecar (.json)". The browser saves `<replay-id>.review-annotations.v1.json`. Keep it beside the replay;
   the replay file is never modified. "Import sidecar" merges a previously exported file for the same replay (ids already
   present are skipped; another replay is refused). Drafts are also kept in the browser's `localStorage` per replay id
   (best effort; ignored if storage is blocked), and closing the page with unexported annotations triggers the browser's
   leave-page warning.

## Not run

- No Cargo, no Rust build or Rust tests, no native/World run, no training, optimizer, calibration or replay capture,
  no commit/stage/push, no real replay or historical run read. Synthetic data only.
- Not run: the real `ach-runner` renderer; the proposed `viewer_payload.rs` change (I mimicked it in a scratch page).
- Not run: any browser other than Edge headless; Firefox/Safari; touch/phone width; screen-reader or keyboard-only
  checks (labels, `role=status` and a focus-pause hook exist but are unexercised); in-page printing.
- The existing viewer tests (`model.test.js` etc.) were not re-run (the hook leaves model.js untouched).

## Limits and unverified assumptions

- Current replay payloads carry no bundle/policy/replay-hash identity (only `name`, `seed`, tick counts). Those fields are
  reviewer-declared or null; a sidecar with an undeclared bundle/policy gets a warning and `null`, never a guess. Root
  should have the exporter embed real identities when available; the model already accepts them via `declared`.
- "Known to the actor" is a reviewer assertion; the model enforces what an annotation may claim, not whether the claim is
  true, and free-text `reason` can still mention hidden facts, which is why it is omitted from candidates.
- Squad is never auto-filled (ownership records carry no squad id); `subject.squad` exists for later use.
- The in-test JSON Schema checker is a subset implementation written for this test file; it is not a general validator.
  Rules the schema cannot express (decision tick <= annotated tick, unit_kind iff unit, unique ids) live only in
  `validateSidecar`.
- `demo.html` reuses the real `style.css` by relative path (viewer sources are the layout reference).
- The v0 shape is a synthetic pre-release draft defined here for migration testing; no deployed v0 data is known to exist.
- The node DOM-stub tests (last 4 tests) exercise panel logic against a hand-written minimal DOM, NOT browser rendering;
  browser behavior is evidenced only by the Edge runs above.
- One mid-task Bash heredoc script (a small find-and-replace on annotations.js) was used despite the preference for the
  Write tool; later scripts were written with Write.
- `crates/ach-runner/viewer/bar-icons.json` shows a type change in git status; ignored as instructed.
