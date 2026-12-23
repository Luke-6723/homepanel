#!/usr/bin/env bash
# Installs or updates homepanel. Safe to run again: files that are already right
# are left alone, and a file that is replaced is copied to the backup folder first.
set -euo pipefail

BACKUP_DIR="/var/backups/homepanel/$(date +%Y%m%d-%H%M%S)-$$"
readonly BACKUP_DIR
readonly WEB_ENV=/etc/homepanel/web.env
readonly NGINX_SITE=/etc/nginx/sites-available/homepanel
readonly NGINX_LINK=/etc/nginx/sites-enabled/homepanel
readonly HEALTH_URL=http://127.0.0.1:9180/api/session

# Newer commits of this driver do not build on the kernel of Ubuntu 24.04.
readonly DRIVER_REPOSITORY=https://github.com/frankcrawford/it87
readonly DRIVER_COMMIT=51341bae34c332aa4e989fe12f5a09cbda0b79a9
readonly DRIVER_VERSION=51341ba.20261125
readonly DRIVER_SOURCE=/usr/src/it87-$DRIVER_VERSION

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly here

binary=""
hostname=""
certificate=""
certificate_key=""
allowed=()
fan_driver=""

usage() {
  cat <<'TEXT'
Usage: sudo ./install.sh [options]

  --hostname NAME          Name the panel is opened at. Needed the first time.
  --binary PATH            The homepanel program. Found by itself in a release
                           archive or after "cargo build --release".

To also set up an nginx site, which needs nginx to be installed:
  --certificate PATH       TLS certificate for the name.
  --certificate-key PATH   Key of the certificate.
  --allow NETWORK          Network that may open the panel, for example
                           192.0.2.0/24. Repeat it for more networks.

To control the fan on a mainboard whose ITE chip Ubuntu has no driver for:
  --fan-driver it87        Build and load a driver that is not part of Ubuntu.
                           It is built again with every kernel update.
TEXT
}

fail() {
  echo "install: $*" >&2
  exit 1
}

read_options() {
  while [[ $# -gt 0 ]]; do
    if [[ $1 == --help ]]; then
      usage
      exit 0
    fi
    [[ $# -ge 2 ]] || fail "$1 needs a value. See --help."
    case $1 in
      --hostname) hostname=$2 ;;
      --binary) binary=$2 ;;
      --certificate) certificate=$2 ;;
      --certificate-key) certificate_key=$2 ;;
      --allow) allowed+=("$2") ;;
      --fan-driver) fan_driver=$2 ;;
      *) fail "unknown option $1. See --help." ;;
    esac
    shift 2
  done
}

find_binary() {
  local candidate
  for candidate in "$here/homepanel" "$here/../target/release/homepanel"; do
    if [[ -z $binary && -f $candidate ]]; then
      binary=$candidate
    fi
  done
}

wants_nginx() {
  [[ -n $certificate || -n $certificate_key || ${#allowed[@]} -gt 0 ]]
}

check_options() {
  [[ $EUID -eq 0 ]] || fail "run this with sudo."
  [[ -f $binary ]] || fail "cannot find the homepanel program. Build it or use --binary."
  "$binary" --version >/dev/null || fail "$binary does not run on this machine."
  [[ -n $hostname || -f $WEB_ENV ]] || fail "--hostname is needed the first time."
  if [[ -n $hostname && ! $hostname =~ ^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$ ]]; then
    fail "$hostname is not a valid host name."
  fi
  if wants_nginx; then
    check_nginx_options
  fi
  if [[ -n $fan_driver ]]; then
    check_fan_driver_options
  fi
}

driver_is_installed() {
  command -v dkms >/dev/null || return 1
  [[ "$(dkms status "it87/$DRIVER_VERSION" -k "$(uname -r)")" == *": installed"* ]]
}

check_fan_driver_options() {
  [[ $fan_driver == it87 ]] || fail "--fan-driver only knows it87."
  if driver_is_installed; then
    return
  fi

  [[ ! -d /sys/module/it87 ]] || fail "another it87 driver is already loaded. Leave out --fan-driver."
  if command -v mokutil >/dev/null && mokutil --sb-state 2>/dev/null | grep -q enabled; then
    fail "Secure Boot is on, so the kernel would refuse the fan driver. Leave out --fan-driver."
  fi
}

check_nginx_options() {
  local network
  command -v nginx >/dev/null || fail "nginx is not installed."
  [[ -n $hostname ]] || fail "--hostname is needed for the nginx site."
  [[ -r $certificate ]] || fail "cannot read the certificate. Use --certificate."
  [[ -r $certificate_key ]] || fail "cannot read the key. Use --certificate-key."
  [[ ${#allowed[@]} -gt 0 ]] || fail "--allow is needed for the nginx site."
  for network in "$certificate" "$certificate_key"; do
    [[ $network =~ ^/[A-Za-z0-9._/@+-]+$ ]] || fail "$network must be a full path without spaces."
  done
  for network in "${allowed[@]}"; do
    [[ $network =~ ^[0-9A-Fa-f.:]+(/[0-9]{1,3})?$ ]] || fail "$network is not a network."
  done
}

# Usage: put_file SOURCE TARGET MODE. Replaces the target in one step.
put_file() {
  local source=$1 target=$2 mode=$3
  if [[ -f $target ]] && cmp -s "$source" "$target"; then
    chown root:root "$target"
    chmod "$mode" "$target"
    return
  fi

  if [[ -e $target ]]; then
    install -d -m 0700 "$BACKUP_DIR$(dirname "$target")"
    cp -a "$target" "$BACKUP_DIR$target"
    echo "Backed up $target to $BACKUP_DIR$target"
  fi
  install -d "$(dirname "$target")"
  install -o root -g root -m "$mode" "$source" "$target.new"
  mv -f "$target.new" "$target"
  echo "Installed $target"
}

create_web_user() {
  if id homepanel >/dev/null 2>&1; then
    return
  fi

  useradd --system --user-group --no-create-home --home-dir /nonexistent \
    --shell /usr/sbin/nologin homepanel
  echo "Created the system user homepanel"
}

install_files() {
  put_file "$binary" /usr/local/bin/homepanel 0755
  put_file "$here/pam.conf" /etc/pam.d/homepanel 0644
  put_file "$here/homepanel-agent.service" /etc/systemd/system/homepanel-agent.service 0644
  put_file "$here/homepanel-web.service" /etc/systemd/system/homepanel-web.service 0644
}

install_web_env() {
  if [[ -z $hostname ]]; then
    return
  fi

  local rendered
  rendered="$(mktemp)"
  echo "HOMEPANEL_ORIGIN=https://${hostname,,}" >"$rendered"
  put_file "$rendered" "$WEB_ENV" 0644
  rm -f "$rendered"
}

start_services() {
  systemctl daemon-reload
  systemctl enable --quiet homepanel-agent.service homepanel-web.service
  systemctl restart homepanel-agent.service homepanel-web.service
}

# Without a session the right answer is 401. It also proves that the web service
# can reach the agent, because the agent is what checks the session.
check_services() {
  local status=""
  for _ in {1..20}; do
    status="$(curl -s -o /dev/null -w '%{http_code}' "$HEALTH_URL" || true)"
    if [[ $status == 401 ]]; then
      return
    fi
    sleep 0.5
  done

  journalctl -n 20 --no-pager -u homepanel-agent.service -u homepanel-web.service >&2
  fail "homepanel is not answering (last status: $status). Its log is above."
}

render_nginx_site() {
  local network allow_lines=""
  for network in "${allowed[@]}"; do
    allow_lines+="    allow $network;"$'\n'
  done

  local site
  site="$(<"$here/nginx.conf.example")"
  site="$(tail -n +3 <<<"$site")"
  site="${site//@HOSTNAME@/${hostname,,}}"
  site="${site//@CERTIFICATE@/$certificate}"
  site="${site//@CERTIFICATE_KEY@/$certificate_key}"
  site="${site//@ALLOW@/${allow_lines%$'\n'}}"
  printf '%s\n' "$site"
}

# Usage: undo_nginx_site HAD_SITE HAD_LINK. Undoes only what this run changed: a
# site that was already right has no backup and stays.
undo_nginx_site() {
  local had_site=$1 had_link=$2
  if [[ $had_link == no ]]; then
    rm -f "$NGINX_LINK"
  fi
  if [[ $had_site == no ]]; then
    rm -f "$NGINX_SITE"
  fi
  if [[ -e $BACKUP_DIR$NGINX_SITE ]]; then
    cp -a "$BACKUP_DIR$NGINX_SITE" "$NGINX_SITE"
  fi
}

install_nginx_site() {
  local rendered had_site=no had_link=no
  if [[ -e $NGINX_SITE ]]; then
    had_site=yes
  fi
  if [[ -L $NGINX_LINK ]]; then
    had_link=yes
  elif [[ -e $NGINX_LINK ]]; then
    fail "$NGINX_LINK is a file, not a link. Move it away and run this again."
  fi

  rendered="$(mktemp)"
  render_nginx_site >"$rendered"
  put_file "$rendered" "$NGINX_SITE" 0644
  rm -f "$rendered"
  ln -sfn "$NGINX_SITE" "$NGINX_LINK"

  if ! nginx -t; then
    undo_nginx_site "$had_site" "$had_link"
    fail "nginx refused its configuration, so the changes to the site were undone. nginx was not reloaded."
  fi
  systemctl reload nginx
  echo "Reloaded nginx"
}

# The header packages that follow the installed kernel packages, so that the driver
# can also be built for the next kernel.
kernel_header_packages() {
  echo "linux-headers-$(uname -r)"
  dpkg-query -W -f='${db:Status-Status} ${Package}\n' 'linux-image-generic*' 2>/dev/null |
    sed -n 's/^installed linux-image-/linux-headers-/p'
}

# Fetching by commit makes git check that the source is exactly the expected one.
download_driver() {
  local folder=$1
  git init --quiet "$folder"
  git -C "$folder" fetch --quiet --depth 1 "$DRIVER_REPOSITORY" "$DRIVER_COMMIT"
  git -C "$folder" checkout --quiet FETCH_HEAD
}

put_driver_source() {
  local folder=$1
  install -d "$DRIVER_SOURCE"
  install -m 0644 "$folder/it87.c" "$folder/compat.h" "$folder/Makefile" "$DRIVER_SOURCE"
  echo "$DRIVER_VERSION" >"$DRIVER_SOURCE/VERSION"
  cat >"$DRIVER_SOURCE/dkms.conf" <<TEXT
PACKAGE_NAME="it87"
PACKAGE_VERSION="$DRIVER_VERSION"
MAKE[0]="make TARGET=\${kernelver}"
BUILT_MODULE_NAME[0]="it87"
DEST_MODULE_LOCATION[0]="/kernel/drivers/hwmon"
AUTOINSTALL="yes"
NO_WEAK_MODULES="yes"
TEXT
}

remove_driver() {
  dkms remove "it87/$DRIVER_VERSION" --all >/dev/null 2>&1 || true
  rm -rf "$DRIVER_SOURCE"
}

build_driver() {
  local folder packages
  mapfile -t packages < <(kernel_header_packages)
  apt-get update -q
  DEBIAN_FRONTEND=noninteractive apt-get install -y -q dkms git "${packages[@]}"

  folder="$(mktemp -d)"
  if ! download_driver "$folder"; then
    rm -rf "$folder"
    fail "homepanel is running, but the fan driver could not be downloaded."
  fi
  put_driver_source "$folder"
  rm -rf "$folder"

  if ! dkms install "it87/$DRIVER_VERSION" -k "$(uname -r)"; then
    remove_driver
    fail "homepanel is running, but the fan driver does not build for this kernel. It was removed again."
  fi
  if ! modprobe it87; then
    remove_driver
    fail "homepanel is running, but the driver found no fan chip it knows. It was removed again."
  fi
}

install_fan_driver() {
  local rendered
  if ! driver_is_installed; then
    build_driver
  fi
  modprobe it87 || fail "homepanel is running, but the fan driver does not load."

  rendered="$(mktemp)"
  echo it87 >"$rendered"
  put_file "$rendered" /etc/modules-load.d/it87.conf 0644
  rm -f "$rendered"
  echo "The fan driver is loaded. The firmware keeps the fan until you turn on a curve."
}

main() {
  read_options "$@"
  find_binary
  check_options
  create_web_user
  install_files
  install_web_env
  start_services
  check_services
  if wants_nginx; then
    install_nginx_site
  fi
  if [[ -n $fan_driver ]]; then
    install_fan_driver
  fi
  echo "homepanel is running."
}

main "$@"
