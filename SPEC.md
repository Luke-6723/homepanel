# homepanel v1 specification

homepanel is a self-hosted web panel for managing one Linux server. It replaces
Cockpit for a home server that stores files and runs containers.

**Guiding rule:** after installation, everything homepanel covers can be
configured in homepanel. No feature may require editing a file, running a
command or creating an API token on the server.

## Supported system

Ubuntu 24.04 on x86-64, with systemd. Docker, Samba, NFS, mergerfs and WireGuard
are optional: an area whose software is missing says so and offers to install it
where that is a normal Ubuntu package. Other areas keep working.

## Not in v1

Backups, IP and network settings, Linux user management, nginx site editing,
managing more than one server, and user roles inside the panel.

## Architecture

One binary with two roles, each its own systemd service.

- `homepanel web` runs as an unprivileged user. It serves HTTP, WebSockets and
  the embedded frontend on a loopback address. A reverse proxy provides TLS.
- `homepanel agent` runs as root. It has no network port and listens on a Unix
  socket that only the web user can open. It owns sessions, settings, metrics
  and every system action.

The agent accepts a fixed set of typed requests. It never accepts a command
string. It checks the session on every request except login. The terminal is the
one deliberate exception to "no commands": it starts a login shell as the
signed-in user, not as root.

State lives in one SQLite database readable only by root.

## Requirements

Each requirement has an ID. A phase is done when its requirements pass.

### Access (AUTH)

- AUTH-1: A user signs in with their Linux username and password, through PAM.
- AUTH-2: Only members of the `sudo` group can sign in. Other users get the same
  message as a wrong password.
- AUTH-3: After 5 failures in 10 minutes for a username or client address,
  further attempts are refused for 10 minutes, even with a correct password.
- AUTH-4: Sessions expire after 12 hours without use by default. The period is a
  setting. Settings lists active sessions and can end any of them.
- AUTH-5: The session cookie is `HttpOnly`, `Secure` and `SameSite=Strict`.
- AUTH-6: A state-changing request or WebSocket with a foreign or missing
  `Origin` is refused.
- AUTH-7: Password managers and paste work in the sign-in form.
- AUTH-8: The client address is read from the proxy header only when the request
  comes from the loopback address.

### Safe changes (SAFE)

- SAFE-1: Every system file edit is validated, backed up, written atomically,
  applied, then health-checked. A failure at any step restores the backup and
  reports the step and the tool's own error.
- SAFE-2: If a file changed outside homepanel since it was last read, the write
  stops and the user sees the difference.
- SAFE-3: Every change is recorded in the audit log with time, user, action,
  target and result. Secrets are never recorded.
- SAFE-4: An action that destroys data names what will be lost and needs typed
  confirmation.

### Overview and metrics (MET)

- MET-1: Shows CPU, memory, network, disk activity, temperatures and uptime,
  updated every 2 seconds.
- MET-2: Keeps one-minute averages for 30 days by default. The period is a
  setting.
- MET-3: Problems that need attention appear before any healthy status.
- MET-4: The agent uses under 1% of one CPU core on average with no browser open.

### Cooling (COOL)

- COOL-1: Shows the processor temperature and the fan speed live, and both in history on
  one time axis.
- COOL-2: The user edits the fan curve in the panel, and can go back to the default curve
  or to the firmware's own control. The firmware has control until the user turns the
  curve on.
- COOL-3: The default curve is smooth. It follows an averaged temperature, ignores small
  changes, limits how fast the fan speeds up, slows it down more gently still, and has no
  sudden jump.
- COOL-4: The fan is never left at a fixed low speed. When the agent stops, crashes or
  hangs, or the sensor or fan fails, the firmware takes control again. A high measured
  temperature gives full speed, whatever the curve says.
- COOL-5: Without a fan controller the panel says so, and still shows temperatures.

### Graphics card (GPU)

- GPU-1: Shows the temperature, load, memory and fan speed of an NVIDIA card live and in
  history, and the programs that use the card. Only the names of programs are shown.
- GPU-2: The user edits the fan curve in the panel, and can go back to the default curve
  or to the card's own control. The card has control until the user turns the curve on.
- GPU-3: The curve is smoothed as in COOL-3. The fan can stand still while the card is
  cool, and does not start and stop all the time.
- GPU-4: When the agent stops or crashes, or the fan does not turn, the card gets its
  fan back. A high measured temperature gives full speed, whatever the curve says.
- GPU-5: A graphics driver that hangs never holds up the processor's fan.
- GPU-6: Without an NVIDIA card the navigation does not have the page.

### GitHub Actions runners (RUN)

- RUN-1: Shows for each self-hosted runner whether it is stopped, offline, idle or busy, its
  job, and its memory and processor use, live.
- RUN-2: Lists the jobs of the last 7 days with their time and result.
- RUN-3: Says when a runner is stopped, has no connection to GitHub or reached its memory
  limit.
- RUN-4: Needs no GitHub token. Everything comes from the runners' services and logs.
- RUN-5: Only reads. Without a runner the navigation does not have the page.

### Lights (LGT)

- LGT-1: The user turns the mainboard's lights off and on, and chooses an effect, a color
  and a brightness. Each choice takes effect at once.
- LGT-2: The choice is set again whenever the agent starts. Until the user chooses,
  homepanel leaves the lights alone. Nothing is stored in the controller itself.
- LGT-3: Nothing is written to a bus before the controller there is recognised, because
  the memory modules' settings are on the same kind of bus.
- LGT-4: Without a supported controller the navigation does not have the page.

### Services and logs (SVC)

- SVC-1: Lists systemd services and timers, with search and a failed filter.
- SVC-2: Can start, stop, restart, enable and disable a unit.
- SVC-3: Stopping homepanel, its reverse proxy or SSH warns first that access
  may be lost.
- SVC-4: Logs can be filtered by unit, priority, time and text, and followed live.

### Terminal (TERM)

- TERM-1: Opens a login shell as the signed-in user, with resize, colour, copy
  and paste.
- TERM-2: A dropped connection can be resumed for 5 minutes.
- TERM-3: Ending the session closes its terminals.

### Storage (STO)

- STO-1: Shows each filesystem and disk with size, use, temperature, SMART
  result, power-on hours and reallocated or pending sectors.
- STO-2: Reading SMART data never wakes a sleeping disk.
- STO-3: Shows each mergerfs pool with its members and how full each one is.
- STO-4: Finds which member disk holds a given file or folder.
- STO-5: Changes a pool's create policy, minimum free space and members.
- STO-6: Prepares a new disk and adds it to a pool. The agent refuses any disk
  that is mounted or holds the running system. Formatting needs the disk's serial
  number typed in.
- STO-7: States plainly when a pool has no redundancy.

### Docker (DOC)

- DOC-1: Lists containers, images, volumes and networks.
- DOC-2: Can start, stop, restart and remove containers, and follow their logs.
- DOC-3: Creates, edits, starts, updates and stops compose stacks, with
  environment values editable in the panel.
- DOC-4: Imports an existing compose file in place, without moving or rewriting it.
- DOC-5: A compose file is validated before it is saved.
- DOC-6: Removing a volume follows SAFE-4. Removing a stack keeps its volumes
  unless chosen otherwise.

### Shares (SHR)

- SHR-1: Lists Samba shares from both `smb.conf` and the Samba registry, and
  marks where each is stored.
- SHR-2: Creates, edits and removes Samba shares. New ones go in the registry.
- SHR-3: Sets Samba passwords for existing Linux users.
- SHR-4: Creates, edits and removes NFS exports.
- SHR-5: Comments and settings homepanel does not understand are kept.

### Updates (UPD)

- UPD-1: Lists available packages, with security updates marked.
- UPD-2: Installs all or only security updates and shows live output.
- UPD-3: An update continues if the browser closes or homepanel restarts.
- UPD-4: Shows when a reboot is needed, and can reboot after confirmation.

### Alerts (ALR)

- ALR-1: Rules cover disk health, disk space, temperature, failed units, stopped
  containers, available security updates and sign-in from a new address. Each has
  its own switch and, where it applies, threshold.
- ALR-2: Sends direct messages from the user's own Discord app, to a Discord webhook
  and by email. Signing in with Discord chooses who gets the messages. Each has a
  test button that shows the real delivery error.
- ALR-3: Sends one alert when a problem starts and one when it ends.
- ALR-4: Failed deliveries are retried and visible in alert history.
- ALR-5: Webhook URLs, app secrets and mail passwords are never returned to the browser.

### Remote access (VPN)

- VPN-1: Sets up WireGuard from the panel, including port and public address.
- VPN-2: Adds a device by name and shows its QR code and config file once. The
  device's private key is not kept.
- VPN-3: Lists devices with last contact, and revokes one immediately.
- VPN-4: VPN devices can reach this server only, not the rest of the network.
- VPN-5: States which router port to forward and whether a handshake has arrived.

### Interface (UI)

Layout, colours and type are defined in `docs/DESIGN.md`.

- UI-1: Meets WCAG 2.2 AA: text contrast of 4.5:1, visible and unobscured
  focus, and everything usable by keyboard.
- UI-2: Touch targets are 44px on phones and never under 24px elsewhere.
- UI-3: Every feature works at 360px wide with no sideways page scroll.
- UI-4: Status is never shown by colour alone.
- UI-5: The dark theme is the default. Settings offers dark, light and follow the
  system.
- UI-6: Every view has loading, empty, error and disconnected states.
- UI-7: Respects reduced motion.

## Portability

No hostname, address, path or share name from any real server appears in code,
tests or documentation. Such values are detected or are settings.

## Delivery phases

1. Foundation: AUTH, SAFE, settings, audit log, app shell, installer.
2. Watch: MET, SVC, TERM.
3. Storage and alerts: STO, ALR.
4. Docker: DOC.
5. Shares and updates: SHR, UPD.
6. Remote access: VPN.
7. Security review, then retire Cockpit on the first server.

UI requirements apply in every phase.
