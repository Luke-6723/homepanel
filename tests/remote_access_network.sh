#!/usr/bin/env bash
# Runs tests/remote_access_network.rs with real WireGuard interfaces and firewall rules.
# Needs sudo, wireguard-tools and nftables. Each test gets network, mount and process
# namespaces of its own, so it cannot see or change the interfaces, files and services of
# this machine, and nothing is left when it ends.
# Usage: tests/remote_access_network.sh
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ ${1:-} != --inside ]]; then
  binary="$(cargo test --test remote_access_network --no-run --message-format=json |
    sed -n 's/.*"executable":"\([^"]*remote_access_network[^"]*\)".*/\1/p')"
  "$binary" --list --ignored | sed -n 's/: test$//p' | while read -r name; do
    sudo unshare --net --mount --pid --fork --kill-child --mount-proc \
      "$PWD/tests/remote_access_network.sh" --inside "$binary" "$name" </dev/null
  done
  exit
fi

# Hides the sockets of systemd, D-Bus and containerd, and what nginx would take over.
for folder in /run /var/log /etc/wireguard /etc/homepanel /var/lib/nginx /etc/nginx; do
  [[ ! -d $folder ]] || mount -t tmpfs tmpfs "$folder"
done
[[ ! -e /usr/sbin/nginx ]] || mount --bind /dev/null /usr/sbin/nginx

# Does for the one unit what systemd would do.
cat >/run/systemctl <<'STUB'
#!/usr/bin/env bash
unit="${*: -1}"
name="${unit#wg-quick@}"
name="${name%.service}"
if [[ $unit != wg-quick@hpvpn*.service ]]; then
  echo "refused in a test: systemctl $*" >&2
  exit 1
fi
is_up() { ip link show "$name" >/dev/null 2>&1; }

case "$*" in
  show*) if is_up; then echo active; else echo inactive; fi ;;
  disable*--now*) if is_up; then wg-quick down "$name"; fi ;;
  restart*)
    if is_up; then wg-quick down "$name" || true; fi
    wg-quick up "$name"
    ;;
  reload*)
    if [[ -e /run/fail-next-reload ]]; then
      rm /run/fail-next-reload
      echo "refused once" >&2
      exit 1
    fi
    wg syncconf "$name" <(wg-quick strip "$name")
    ;;
esac
STUB
chmod 755 /run/systemctl
mount --bind /run/systemctl /usr/bin/systemctl
HOMEPANEL_TEST_NETWORK=1 "$2" --ignored --exact "$3" --nocapture
