# ACH replay and hierarchy inspector

The user approved the next milestone: watch an episode and explain the decisions behind it. This extends the existing scenario runner and recorded-action replay; training and tactical optimization are later milestones. Execution stays in the shared checkout so repository-relative MiniBAR paths and the agent board remain usable. The user's go-ahead authorizes implementation; this document records the working design.

## Delivery and alternatives

Generate an offline `replay.html` with every new episode, alongside `replay.json`. It opens directly in a browser without installation, a server, or network assets. `ach-runner --inspect RUN_DIRECTORY [--out NEW_HTML_FILE]` reconstructs an existing recording, including `runs/ach-demo`; by default it writes `RUN_DIRECTORY/replay.html`. Existing files are refused. A local service would add a process and port to manage; adapting MiniBAR's viewer would couple our inspector to another repository. A self-contained export fits the current CLI and sharing workflow.

## Evidence boundary

Reconstruct from effective configuration and actual engine actions, not by asking controllers to run again. Verify every recorded world hash, and refuse export on a mismatch or incomplete recording. Obtain both actor observations in their original order each native tick. Sampling only limits retained display frames, never observation/history updates or verification. Retain at most 2,001 regularly sampled frames including tick zero and the final tick; disclose the stride. Existing decision timestamps remain exact.

Side views show only owned units, legally disclosed contacts, own mission regions, own orders and decisions. Unknown contact type/health remain absent; ghosts and remembered contacts are visibly different from current contacts. Owned unit heading supplements check ownership; enemy heading is never inferred into an actor view. Referee mode shows authoritative units and both mission regions and is labeled as such. This is a developer inspector with referee data present in the file, not an access-control boundary. Replay data never becomes an actor input.

## Shared payload, schema 1

`{schema_version:1, name, seed, ticks_per_second:30, map_size:{x,z}, final_tick, sample_stride, verified_ticks, frames, decisions, summary}`.

- A frame is `{tick, actors:[ActorView,ActorView], referee:{units:[ReplayUnit]}}`.
- ActorView is `{side, units:[ReplayUnit], contacts:[ReplayContact], resources:{metal,energy}}`.
- ReplayUnit is `{id:string, side, definition, position:{x,z}, heading:number|null, weapon_heading:number|null, health, max_health, active, role, range}`. Role is `combat`, `factory`, or `builder`. Heading follows `(cos, sin)` in the x/z plane. Weapon heading is absent when unmodeled; do not invent a barrel.
- ReplayContact is `{id:string, position:{x,z}, identity:string|null, health_fraction:number|null, visibility, age_seconds, position_error}`. Visibility follows core names: line_of_sight, radar, sonar, ghost, remembered.
- Decisions use current DecisionRecord fields. Identifier-valued members and references (including proposal, squad, job, target, parent and recipient) are serialized as strings in the inspector payload to avoid JavaScript integer precision loss. Seeds are also preserved as strings; ticks, measurements and tier counters remain numeric. Existing JSONL artifacts retain their original format.
- Summary is the existing EpisodeSummary. Referee outcomes are shown only in referee mode; actor views explain actor reports.

Rust interface: `ach_minibar::replay::capture_replay(config: &EpisodeConfig, actions: &[minibar::QueuedAction], expected: &[(u64,u64)]) -> Result<ReplayCapture,AdapterError>`. ReplayCapture contains `sample_stride`, `verified_ticks`, `frames`; DTO structs are public and serializable. Final tick derives from consecutive expected hashes, required nonempty. Existing `replay_actions` remains unchanged.

## Interaction

The map is the primary pane. Playback includes play/pause, speed, stepping and a tick slider; selecting a unit links it to its owner and latest command. Side 0 is blue and side 1 orange. Body and primary weapon direction have distinct indicators. Unit health, construction status, mission circles, rallies, disclosed contacts/error circles and selected destinations have legends and toggles. No simulated shots or target locks are invented.

The inspector shows Strategy -> Operations -> Platoon -> Squads -> Units, with Quartermaster as the separate production branch under Strategy. It derives actual membership from recorded ownership epochs. It displays the latest mission/revision, status/reason, requested/accepted/executing formation and measured quality. A filtered event timeline explains objections, revisions, queue acceptance, production release, handoff and terminal reports. Sparse events mean the last recorded state continues; they do not mean a brain made a new decision every frame. Future events and summaries never backfill earlier inspector state. In referee mode a separate brain-side selector chooses whose decisions to inspect.

Use responsive, accessible HTML controls and a canvas with a textual selection panel. Scripts use textContent for recorded strings; safely escape embedded JSON/script terminators. No package install or frontend build is required for use. Node's built-in test runner tests the pure presentation model; browser automation is development-only.

## Acceptance

1. Existing ach-demo exports without changing its five original artifacts, and new scenarios also emit usable offline replay HTML/JSON.
2. Reconstruction verifies all hashes and preserves legal unknown/remembered contacts; bad/missing inputs and overwritten outputs fail clearly.
3. Side switches do not leak hidden units, unknown health, opponent orders or future decisions. Large identifiers and recorded text remain safe.
4. Scrubbing backward resets state correctly, including ownership before/after handoff and mission terminal reasons. Switching modes cannot retain a hidden selection.
5. Browser checks exercise playback, scrubbing, actor/referee modes, selection, the reinforcement handoff, unknown radar contacts and a real combat scenario. Inspect screenshots at desktop and narrow widths.
6. Existing Rust checks still pass. Viewer assets contribute to embedded build/worktree source identity. Document runnable commands, sampling, evidence limits and the distinction between actor failure and referee success.
