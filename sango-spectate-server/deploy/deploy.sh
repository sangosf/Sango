#!/bin/sh
# Installs or updates the relay on the server. Run from this folder's
# parent on a PC with ssh access:
#
#   sh deploy/deploy.sh root@<relay-host> [ssh options]
#
# Copies server.mjs, package files and the protocol to /opt/sango-spectate,
# installs the dependencies, installs the service, and restarts it. The
# settings file /etc/sango-spectate.env is only written the first time, so
# changes made on the server stay.
set -eu
target="$1"; shift
here="$(cd "$(dirname "$0")/.." && pwd)"
tar -C "$here" -cf - server.mjs package.json package-lock.json deploy/sango-spectate.service deploy/sango-spectate.env \
  -C "$here/../sango-matchmaking-server" proto/spectate.proto |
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
