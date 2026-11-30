#!/bin/sh
# Installs or updates the relay on the server. Run from this folder's
# parent on a PC with ssh access:
#
#   sh deploy/deploy.sh root@<relay-host> [ssh options]
#
# Copies server.mjs, pages.mjs, package files, the protocol and Sango's
# icon to /opt/sango-spectate,
# installs the dependencies, installs the service, and restarts it. The
# settings file /etc/sango-spectate.env is only written the first time, so
# changes made on the server stay.
set -eu
target="$1"; shift
here="$(cd "$(dirname "$0")/.." && pwd)"
# Sango's own icon (the link pages' favicon and embed icon) goes next to
# server.mjs.
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp "$here/../tango/src/icon.png" "$stage/icon.png"
tar -cf - -C "$here" server.mjs pages.mjs package.json package-lock.json proto/spectate.proto \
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
