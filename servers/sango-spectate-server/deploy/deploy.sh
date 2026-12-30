#!/bin/sh
# Installs or updates the relay on the server. Run from this folder's
# parent on a PC with ssh access:
#
#   sh deploy/deploy.sh root@<relay-host> [ssh options]
#
# Copies the relay, protocol and web page assets to /opt/sango-spectate,
# installs the dependencies, installs the service, and restarts it. The
# settings file /etc/sango-spectate.env is only written the first time, so
# changes made on the server stay.
#
#   sh deploy/deploy.sh --portraits root@<relay-host> [ssh options]
#
# Copies only the art that tools/portraits.sh made from your ROM
# (../portraits, gitignored) to /opt/sango-spectate/portraits for the
# link page and its embeds. No restart:
# the relay looks for them on each request (and reads the parts again
# when they change).
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
if [ "${1:-}" = "--portraits" ]; then
  shift
  target="$1"; shift
  ls "$here"/portraits/*.png >/dev/null 2>&1 || { echo "no portraits: run tools/portraits.sh first" >&2; exit 1; }
  [ -f "$here/portraits/banner-parts.json" ] || { echo "no banner-parts.json: run tools/portraits.sh again" >&2; exit 1; }
  [ -f "$here/portraits/live-hud.json" ] || { echo "no live-hud.json: run tools/portraits.sh again" >&2; exit 1; }
  (cd "$here/portraits" && tar -cf - *.png banner-parts.json live-hud.json) |
    ssh "$@" "$target" 'set -e
      d=/opt/sango-spectate/portraits
      install -d -m 0755 "$d"
      tar -C "$d" --no-same-owner --no-same-permissions -xf -
      chown -R root:root "$d"
      chmod 0644 "$d"/*.png "$d"/banner-parts.json "$d"/live-hud.json
      ls "$d" | wc -l'
  exit 0
fi
# sh deploy/deploy.sh --shots root@<relay-host> [ssh options]: the main
# page's app screenshots (../shots/*.webp, gitignored: game art in them).
if [ "${1:-}" = "--shots" ]; then
  shift
  target="$1"; shift
  ls "$here"/shots/*.webp >/dev/null 2>&1 || { echo "no screenshots in shots/" >&2; exit 1; }
  (cd "$here/shots" && tar -cf - *.webp) |
    ssh "$@" "$target" 'set -e
      d=/opt/sango-spectate/shots
      install -d -m 0755 "$d"
      tar -C "$d" --no-same-owner --no-same-permissions -xf -
      chown -R root:root "$d"
      chmod 0644 "$d"/*.webp
      ls "$d" | wc -l'
  exit 0
fi
# sh deploy/deploy.sh --mods <folder> root@<relay-host> [ssh options]:
# Sango's main mod list, served at /mods/. The folder holds index.json
# and the .sangomod files it lists (sango_mod index writes the list);
# only those files are copied.
# Packages already there stay: a published version never changes, and
# players keep downloading versions the list still names. No restart.
if [ "${1:-}" = "--mods" ]; then
  shift
  src="$1"; shift
  target="$1"; shift
  [ -f "$src/index.json" ] || { echo "no index.json in $src" >&2; exit 1; }
  # Only the packages the list names, so nothing else in the folder
  # goes up by mistake.
  files="$(node -e 'const i = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); for (const v of Object.values(i.packages ?? {})) for (const e of Object.values(v)) if (e.path) console.log(e.path)' "$src/index.json")"
  for f in $files; do [ -f "$src/$f" ] || { echo "index.json names $f, which isn't in $src" >&2; exit 1; }; done
  (cd "$src" && tar -cf - index.json $files) |
    ssh "$@" "$target" 'set -e
      d=/opt/sango-spectate/mods
      install -d -m 0755 "$d"
      tar -C "$d" --no-same-owner --no-same-permissions -xf -
      chown -R root:root "$d"
      chmod 0644 "$d"/*
      ls "$d"'
  exit 0
fi
target="$1"; shift
# Use the desktop app's own icon and fonts in the web pages.
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp "$here/../../crates/sango/src/icon.png" "$stage/icon.png"
mkdir "$stage/fonts"
cp "$here/../../crates/sango/fonts/NotoSans-Regular.ttf" "$stage/fonts/"
# The banner's names: Noto Sans, and the CJK ones for names that need them.
cp "$here/../../crates/sango/fonts/NotoSansJP-Regular.otf" "$here/../../crates/sango/fonts/NotoSansSC-Regular.otf" "$here/../../crates/sango/fonts/NotoSansTC-Regular.otf" "$stage/fonts/"
# The main page's link preview picture (Sango's logo and words).
node "$here/tools/og-card.mjs" "$stage/og-card.png" >/dev/null
node "$here/tools/og-card.mjs" "$stage/og-card-embed.png" 400 round >/dev/null
tar -cf - -C "$here" server.mjs pages.mjs spectate.css spectate.js spectate-hud.js constellations.json live-card.mjs lucide.mjs banner.mjs samples.mjs licenses.html landing/c-app.mjs \
  package.json package-lock.json proto/spectate.proto \
  deploy/sango-spectate.service deploy/sango-spectate.env -C "$stage" icon.png fonts og-card.png og-card-embed.png |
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
