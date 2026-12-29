# Working on an area

Each area of the panel (metrics, services, storage and so on) owns one module in every
layer. The files that connect them, `areas.rs` and `registry.ts`, already know every area
and need no change.

| Layer | File | Holds |
| --- | --- | --- |
| Protocol | `crates/protocol/src/areas/NAME.rs` | `Request`, `Response` and `StreamRequest`, all typed. Never a command string |
| Agent | `crates/agent/src/areas/NAME.rs` | The work itself. Split it into `areas/NAME/*.rs` when it grows |
| Web | `crates/web/src/areas/NAME.rs` | Routes under `/api/NAME`, translating HTTP to requests |
| Frontend | `web/src/areas/NAME/index.ts` | Exports `area`. The navigation shows the area once this file exists |
| Tests | `tests/NAME*.rs`, `tests/frontend/NAME*.test.tsx` | Rust tests are listed in the crate's `Cargo.toml` |

`metrics` has a small complete example: the list of problems, as a request and as a stream.

## Agent

- `handle` runs on a blocking thread. Do not hold the database lock while a tool runs.
- Run tools with `command::run`. It uses no shell. Check every value that comes from the
  user, above all that it cannot start with a dash.
- Call `context.record` for every change, whether it worked or not.
- Edit system files only through `dependencies.config_writer`.
- An action that destroys data calls `require_confirmation`, and the page uses
  `ConfirmDialog` with `expected`.
- Report what needs attention with `dependencies.problems.publish`. Overview and alerts
  pick it up. The limits are in `thresholds`.
- Tables: call `database.migrate_area` in `new`. Settings: `settings::read` and `write`,
  with names that start with the area.
- The agent runs in a systemd sandbox with its own mount namespace. A mount, a login shell
  or work that must survive a restart of the agent goes in its own unit, through
  `systemd-run` or `systemctl`.
- Hold a guard from `dependencies.work` during long work that must not be cut off, and a
  disruptive one during work that can restart the agent or the server. Call
  `context.record` before work that destroys data as well as after it.
- With no browser open the whole agent stays under 1% of one CPU core. Prefer events to
  polling, and stop live work when the last viewer leaves.
- systemd kills and restarts the whole agent when the fan loop in `cooling` stands still for
  15 seconds. Nothing in that loop may wait for the database, a tool or another area.
- `graphics` has a loop of its own, because a graphics driver can hang. Tests give it a
  simulated card through `Dependencies::find_graphics_card`.
- `lights` writes to a bus that also reaches the memory modules. It may only write to a
  controller that `Controller::recognise` accepted. Tests give it a simulated one through
  `Dependencies::find_lights`.
- `runners` never changes a service: a restart ends the job of a runner. It reads only while
  somebody has the page open.
- `HOMEPANEL_SYS` replaces `/sys` for the cooling area, to test it with a simulated chip.

## Frontend

- `useResource(load, refreshMs)` loads and refreshes. Pass its `LoadOptions` on to
  `getJson`, or automatic refreshes keep the session alive for ever.
- `useLive(schema, path)` follows a stream of full states.
- `ResourceView` gives the loading, error and disconnected states. Write the empty state.
- Styles for one area go in `web/src/areas/NAME/NAME.css`, imported by its `index.ts`. Use
  the variables in `web/src/styles.css`. Inline styles are blocked by the content policy.
- Follow `docs/DESIGN.md`.
