# ACH-1285: Capture useful human feedback from replay review

Status: DONE. Owner: Claude board_1285. Priority: P1.

## Root review, November 18

Accepted in the live offline inspector. Reviewed identity backfill and conflict refusal, exact native ticks, downloadable sidecar JSON, and actor/referee separation. Browser smoke, viewer suite, and runner embedding checks pass. If a replay omits policy/bundle identity, the reviewer must supply both identities with versions or hashes. Notes do not become training labels automatically.

Claim (new files only): `crates/ach-runner/viewer/annotations.js`, `crates/ach-runner/viewer/annotations.test.js`, `crates/ach-runner/viewer/annotation-schema-v1.json`, fixtures under `crates/ach-runner/viewer/fixtures/annotations/`, `agent-board/ACH-1285-report.md`, `agent-board/ACH-1285-viewer-hook.patch` (patch only; no edit to app.js/index.html/model.js).

Next action: implement a standalone annotation model/export UI with synthetic
replay identities, following training workflow section 10.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [human review contract](../../design-docs/AI-Training-Workflow-v2.md),
[viewer model](../../crates/ach-runner/viewer/model.js), and
[viewer app](../../crates/ach-runner/viewer/app.js). Own new viewer annotation
module/tests and a versioned portable schema. Supply shared app/HTML hooks as a
small integration patch; other replay tasks own different modules.

Record bundle/policy/replay identity, native tick/decision, unit/platoon/mission,
actor versus referee view, responsible tier, effectiveness/efficiency/sanity,
reason, confidence and optional legal preferred alternative. Support ties,
cannot-judge and unusual-but-effective. Export a sidecar; immutable evidence is
never edited and an annotation does not automatically become a training label.

Acceptance: roundtrip/migration tests preserve identities; unknown actor facts
cannot become observations; referee notes remain excluded from policy labels.
The UI works from local replay pages without a required service or native run.
Provide a fixture demonstration and explain how a reviewer exports feedback.

## Delivery (Nov 13)

Delivered `crates/ach-runner/viewer/annotations.js`, `annotations.test.js`,
`annotation-schema-v1.json`, `fixtures/annotations/` (sidecar/legacy-v0 fixtures,
`demo.html`), [viewer-hook patch](ACH-1285-viewer-hook.patch) and
[report](ACH-1285-report.md) (reviewer export steps). Coordinator reran
`node --test crates/ach-runner/viewer/annotations.test.js`: 20 pass, 0 fail; `git apply --check`
of the patch passes against live `app.js`/`index.html`. Delivering agent also reports headless
Edge self-tests (13/13 demo page; 9/9 patched viewer on a hand-assembled page), not rerun by
the coordinator. New files only; `app.js`, `index.html`, `model.js` and Rust untouched.
Synthetic data only. Source test, not tactical qualification.

Limits: replay payloads carry no bundle/policy/replay-hash identity, so those fields are
reviewer-declared or null (warning, never guessed); "known to actor" is the reviewer's
claim; squad never auto-filled; v0 shape is a synthetic migration draft; Edge only, no
mobile/keyboard/screen-reader check.

**Next action:** Root reviews, applies the hook patch (re-hash `app.js`/`index.html`
first) and adds `include_str!("../viewer/annotations.js")` in `viewer_payload.rs`
after `icons.js`, before the app script; the panel stays hidden until then.
**Blocking dependency:** Root review and `viewer_payload.rs` registration (Cargo).

## Independent review (Codex review_queue_20261113, November 13)

Standalone module/schema accepted; **keep REVIEW for viewer integration**. Independently read validation, referee/actor separation and the viewer hook. `node --test crates/ach-runner/viewer/annotations.test.js`: **20 passed**. `git apply --check agent-board/ACH-1285-viewer-hook.patch` passes. Required root edits remain the existing patch's `viewer/app.js` and `viewer/index.html`, plus the missing `include_str!("../viewer/annotations.js")` registration in `crates/ach-runner/src/viewer_payload.rs` after icons and before app. Shared source registration was not changed here. DOM-stub tests prove model/panel behavior; this review did not repeat the delivering agent's Edge demonstration or qualify the actual exported viewer.


## Peer review (Claude reviewer, 2026-11-16)

Verdict: ACCEPT WITH CHANGES. Read-only review; no Cargo. Reviewer ran `node --test
crates/ach-runner/viewer/annotations.test.js` (20 pass), 8 scratch mutants (all killed), an adversarial probe
script, and a headless Edge self-test of `demo.html` (13 checks pass). Status and owner left unchanged.
Criteria: roundtrip/migration identities, actor-knownness, referee exclusion from policy labels, section 10.1
fields and sidecar export with fixed `evidence_policy` are implemented and tested. Local UI works only as the
standalone demo until Root applies the hook and registers the script in `viewer_payload.rs`.

1. MEDIUM: patch-ordering conflict with ACH-1288 at `app.js:8` (see composition note below).
2. MEDIUM: bundle/policy identity can be silently null or inconsistent. Replay payloads carry only name, seed
   and ticks, so identity is reviewer-typed; export succeeds with null and only a warning; identity typed after
   annotations exist updates the session but earlier annotations keep null bundle/policy (`doExport` ~:636).
   Contract 10.1 wants exact policy/bundle versions. Embed real identity, stamp it at export, or block export.
3. LOW: `actorViewCandidate` passes `comparison.other.label` and `preferred_alternative.label` through
   verbatim (:398-399), so "excluded from policy labels" holds for notes/reason but not these free-text fields.
4. LOW: validation gaps: tick may exceed `final_tick`; `decision.side` may differ from actor-view `actor_side`;
   `authorized_sacrifice` is a recorded boolean nothing consumes; referee annotations lose `actor_side` and
   jump-to does not restore brain side.
5. LOW: 32-bit non-cryptographic decision hash; 52 KB script inlined per page; the patched real viewer was not
   rerun by the reviewer; `viewer_payload.rs` registration must go between icons.js and `page_app`.

Patch composition (coordinator-verified 2026-11-16 on scratch copies of `crates/ach-runner/{viewer,src}`, never the
live tree): `ACH-1285-viewer-hook.patch` and `ACH-1288-viewer.patch` each apply alone but conflict at
`app.js:8` in either order; `ACH-1286-viewer-hook.patch` applies after each of them and after 1285. Root must
compose or rebase 1285/1288 (all three viewer patches also need a three-way check together).
