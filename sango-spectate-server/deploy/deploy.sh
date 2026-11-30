#!/bin/sh
# Installs or updates the relay on the server. Run from this folder's
# parent on a PC with ssh access:
#
#   sh deploy/deploy.sh root@<relay-host> [ssh options]
#
# Copies server.mjs, pages.mjs, banner.mjs, package files, the protocol and Sango's
# icon to /opt/sango-spectate,
# installs the dependencies, installs the service, and restarts it. The
# settings file /etc/sango-spectate.env is only written the first time, so
# changes made on the server stay.
#
#   sh deploy/deploy.sh --portraits root@<relay-host> [ssh options]
#
# Copies only the art that tools/portraits.sh made from your ROM
# (../portraits, gitignored: the portraits and banner-parts.json) to
# /opt/sango-spectate/portraits, for the link pages' embeds. No restart:
# the relay looks for them on each request (and reads the parts again
# when they change).
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
if [ "${1:-}" = "--portraits" ]; then
  shift
  target="$1"; shift
  ls "$here"/portraits/*.png >/dev/null 2>&1 || { echo "no portraits: run tools/portraits.sh first" >&2; exit 1; }
  [ -f "$here/portraits/banner-parts.json" ] || { echo "no banner-parts.json: run tools/portraits.sh again" >&2; exit 1; }
  (cd "$here/portraits" && tar -cf - *.png banner-parts.json) |
    ssh "$@" "$target" 'set -e
      d=/opt/sango-spectate/portraits
      install -d -m 0755 "$d"
      tar -C "$d" --no-same-owner --no-same-permissions -xf -
      chown -R root:root "$d"
      chmod 0644 "$d"/*.png "$d"/banner-parts.json
      ls "$d" | wc -l'
  exit 0
fi
target="$1"; shift
# Sango's own icon (the link pages' favicon and embed icon) goes next to
# server.mjs.
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp "$here/../tango/src/icon.png" "$stage/icon.png"
tar -cf - -C "$here" server.mjs pages.mjs banner.mjs package.json package-lock.json proto/spectate.proto \
  deploy/sango-spectate.service deploy/sango-spectate.env -C "$stage" icon.png |
  ssh "$@" "$target" 'set -e
    d=/opt/sango-spectate
    install -d -m 0755 "$d"
    tar -C "$d" --no-same-owner -xf -
    chown -R root:root "$d"
    cd "$d" && npm ci --omit=dev --no-audit --no-fund --loglevel=error
    [ -f /etc/sango-spectate.env ] || install -m 0644 deploy/sango-spectate.env /etc/sango-spectate.env
    install -m 0644 deploy/sango-spectate.service /etc/systemd/system/sango-spectate.service
    systemctl daemon-reload
    systemctl enable sango-spectate >/dev/null 2>&1
    systemctl restart sango-spectate
    sleep 1
    systemctl is-active sango-spectate'
