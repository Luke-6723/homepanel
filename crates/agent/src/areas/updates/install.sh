#!/bin/sh
# Installs packages without ever asking a question. homepanel runs this in a systemd unit
# of its own, so that it goes on when homepanel restarts.
# Usage: install.sh FOLDER upgrade | upgrade-only PACKAGE... | install PACKAGE...
# Writes `result` and `kept` in FOLDER, where `run.json` is as old as the start.
folder=$1
action=$2
shift 2

export HOME=/root LC_ALL=C.UTF-8 DEBIAN_FRONTEND=noninteractive
# Keep changed settings files, and restart services that still use old libraries.
export UCF_FORCE_CONFFOLD=1 NEEDRESTART_MODE=a

# Better no installation than one that removes something the server already uses.
apt_get() {
  apt-get --yes --quiet --no-remove \
    -o DPkg::Lock::Timeout=1800 \
    -o Dpkg::Use-Pty=0 \
    -o Dpkg::Options::=--force-confdef \
    -o Dpkg::Options::=--force-confold \
    "$@"
}

run() {
  # Something is left here when an earlier installation was cut short. This fails without
  # harm when another program is installing right now, and apt-get then waits for it.
  if [ -n "$(ls -A /var/lib/dpkg/updates)" ]; then
    dpkg --force-confdef --force-confold --configure -a
  fi

  case $action in
    upgrade)
      apt_get --with-new-pkgs upgrade
      ;;
    upgrade-only)
      # Naming a package marks it as wanted by the user, and autoremove would then keep it.
      automatic=$(apt-mark showauto -- "$@")
      apt_get --only-upgrade install -- "$@"
      code=$?
      # shellcheck disable=SC2086 # One word for each package.
      [ -z "$automatic" ] || apt-mark auto -- $automatic >/dev/null
      return "$code"
      ;;
    install)
      apt_get update
      apt_get install -- "$@"
      ;;
    *)
      echo "Unknown action: $action" >&2
      return 2
      ;;
  esac
}

run "$@"
code=$?
find /etc -cnewer "$folder/run.json" \( -name '*.dpkg-dist' -o -name '*.ucf-dist' \) >"$folder/kept"
echo "$code" >"$folder/result.new"
mv "$folder/result.new" "$folder/result"
exit "$code"
