# homepanel

A self-hosted web panel for managing one Linux home server. After installation,
everything it covers is configured in the panel: no shell, no config files and no
tokens.

It covers:

- live and past readings of the processor, memory, disks and network
- services, logs and a terminal
- disk health, preparing new disks and the storage pool
- Docker containers, images, volumes and compose stacks
- Samba and NFS shares, Ubuntu updates and restarts
- alerts by Discord and email
- remote access with WireGuard
- the processor fan
- self-hosted GitHub Actions runners

**Status: early.** It runs on one server so far. [SPEC.md](SPEC.md) lists what each part
must do. Keep another way into your server, such as SSH.

## How it works

One program runs as two services:

- `homepanel-web` runs as an unprivileged user. It serves the interface on
  `127.0.0.1:9180`, and a reverse proxy adds TLS.
- `homepanel-agent` runs as root and has no network port. It accepts a fixed set
  of typed requests over a Unix socket that only the web service can open. It
  checks the session on every request except sign-in.

You sign in with your Linux username and password. Only members of the `sudo`
group can sign in. After 5 failed attempts in 10 minutes, that username and that
address are refused for 10 minutes.

## Install

You need Ubuntu 24.04 on x86-64 and a reverse proxy with a TLS certificate. The
installer can set up the nginx site for you.

Download the archive from the
[releases page](https://github.com/Luke-6723/homepanel/releases), unpack it and run:

```sh
sudo ./install.sh \
  --hostname panel.example.com \
  --certificate /etc/ssl/panel.crt \
  --certificate-key /etc/ssl/private/panel.key \
  --allow 192.0.2.0/24
```

`--allow` is the network that may open the panel. Leave out the last three options
to set up the proxy yourself from [nginx.conf.example](deploy/nginx.conf.example).
Your proxy must set `X-Real-IP` to the address of the client.

To update, unpack the new archive and run `sudo ./install.sh`. It keeps your
settings, and copies any file it replaces to `/var/backups/homepanel`.

## Fan control

The Cooling page can run the processor fan on a curve of your own. It needs a kernel
driver for the fan controller on your mainboard. Many boards have one in Ubuntu
(`sensors-detect` finds it), others need a driver from elsewhere. The page says when no
fan can be controlled.

For boards with an ITE chip that Ubuntu does not support, such as the IT8655E, the installer
can add the [it87 driver](https://github.com/frankcrawford/it87):

```sh
sudo ./install.sh --fan-driver it87
```

The driver is not part of Ubuntu and runs in the kernel. It loads at every start and is
built again with every kernel update. If that fails, the firmware keeps the fan. It does not
work with Secure Boot on.

To remove it, turn the curve off, run
`sudo rm /etc/modules-load.d/it87.conf && sudo dkms remove it87/51341ba.20261125 --all`,
and restart the server.

The firmware keeps the fan until you turn the curve on. It gets the fan back when the
agent stops, crashes or hangs. `sudo homepanel release-fan` does the same by hand. A kernel
that hangs completely leaves the fan at its last speed.

## Graphics card

The Graphics card page appears on a server with an NVIDIA card and NVIDIA's own driver. It
shows the first card. The fan can follow a curve of your own when the driver supports that
(version 520 or newer).

The card keeps its fan until you turn the curve on. It gets the fan back when the agent
stops or crashes, and with `sudo homepanel release-fan`. If the driver hangs, the fan keeps
its last speed. After an update of the driver, restart the server.

## Lights

The Lights page appears on a server with an ASUS mainboard for AMD processors whose Aura
light controller is an `AUMA0-E8K4-0101`. The controller takes one color for all its
lights. Lights that get their color elsewhere, for example from a fan hub, do not change.

homepanel leaves the lights alone until you choose something. After that it sets your
choice again whenever the server starts. Nothing is stored in the controller, so the
mainboard's own setting returns when homepanel is gone and the power has been off.

## Where things are

| Path | Contents |
|---|---|
| `/usr/local/bin/homepanel` | The program |
| `/etc/homepanel/web.env` | The panel's address |
| `/etc/pam.d/homepanel` | How passwords are checked |
| `/var/lib/homepanel` | Settings, sessions and the activity log, readable only by root |

Logs are in the journal: `journalctl -u homepanel-agent -u homepanel-web`.

## Build it yourself

You need Rust, Node 26 and the PAM headers (`sudo apt install libpam0g-dev`). The
frontend is embedded in the program, so build it first:

```sh
npm ci
npm run build
cargo build --release
sudo deploy/install.sh --hostname panel.example.com
```

`tests/check.sh` runs every check. `deploy/dev.sh NAME PORT` runs a development copy beside
an installed panel. [docs/AREAS.md](docs/AREAS.md) explains how to add to the panel.

## Licence

[MIT](LICENSE)
