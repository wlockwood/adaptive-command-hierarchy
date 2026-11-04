# Workshop Guide Implementation Plan

> **For agentic workers:** execute disjoint implementation tasks, then inspect newcomer feedback and verify the documented flow in a real browser. User already authorized the work; no new approval checkpoint or commits.

**Goal:** A clear in-app and repository usage guide with a real screenshot tour, plus UI improvements discovered by following it.

**Architecture:** Single-source Markdown documents rendered by fixed local HTTP guide routes; whitelisted real PNG screenshots; existing browser app gains bounded first-use affordances.

**Tech Stack:** Python standard library, buildless HTML/CSS/JS, cached Chromium via existing CDP QA helper.

**Spec:** `design-docs/ACH-Workshop-Guide.md`.

## Global constraints

- Preserve existing layouts/evidence and native behavior; no automatic native evaluations or training.
- Use actual UI screenshots and recorded demonstration outcomes, with honest qualification labels.
- Guide opens separately; guided steps/presets never discard layouts or silently start tests.
- Only fixed document/asset routes, escaped Markdown HTML and valid internal links.
- Keep source/frozen artifacts and other Codex tree's Rust/host changes untouched.

### Task1: Walkthrough and newcomer findings

- [x] Review the current guide and actual screenshots as a new workshop user.
- [x] Verify confusion against the implementation, record decisions and feed fixes to UI/docs owners.

### Task2: UI and screenshots

- [x] Add bounded onboarding/tour, duration in seconds, visible paired workload, small-first-test preset and save-state feedback with meaningful helper/browser tests.
- [x] Preserve settings payloads, staleness/replay and old server capability behavior.
- [x] Capture five real numbered tour images from separate QA data; reuse recorded native results and make zero evaluation requests.

### Task3: User documentation

- [x] Rewrite WORKSHOP.md around one runnable first-example flow, define notation/units and add numbered screenshot tour.
- [x] Refine OUTPOST-ASSESSMENT.md and move setup/storage/advanced troubleshooting to WORKSHOP-REFERENCE.md.
- [x] New uninformed reader review; verify/fix findings, captions and exact UI names.

### Task4: Guide hosting and integration

- [x] Tests first for fixed guide routes, safe Markdown, internal links/images, traversal rejection and CSP compatibility.
- [x] Serve `/guide`, `/guide/outpost`, `/guide/reference` and the fixed image set; expose guide_url in bootstrap.
- [x] Real browser validation of the full documented flow including guide navigation, tour/preset/duration/save feedback, mobile layout and screenshot correctness, with zero new native calls.
- [x] Final code/docs review, focused checks and idle user-service update preserving examples; archive task.
