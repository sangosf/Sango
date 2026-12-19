#!/bin/sh
# Makes the link pages' art from your own SF3 ROMs into ../portraits,
# which git ignores: every Noise form's portrait (the Spectate tab's
# match-box art) as a PNG, and banner-parts.json, the pieces the embed's
# banner is put together from, plus live-hud.json for the web match card. Capcom's art never goes in a repo or
# in sango.exe; it is copied to the server with
#
#   sh deploy/deploy.sh --portraits root@<relay-host> -i ~/.ssh/<key>
#
# Run from this folder's parent, with Sango's build environment (see
# sango/docs/sango_sf3.md; CARGO_HOME and CARGO_TARGET_DIR as there):
#
#   sh tools/portraits.sh [roms folder]
#
# The roms folder defaults to Sango's (%APPDATA%\Sango\roms on Windows).
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
roms="${1:-${APPDATA:-$HOME/.local/share}/Sango/roms}"
out="$here/portraits"
set --
for f in "$roms"/*.nds; do
  [ -f "$f" ] && set -- "$@" "$f"
done
[ $# -gt 0 ] || { echo "no .nds files in $roms" >&2; exit 1; }
# From the workspace root (two folders up), with the build's own patches
# (as sango.exe's build, and ../ref beside the repository from there),
# so Cargo.lock stays as it is.
cd "$here/../.."
run_export() {
  cargo run --quiet --release \
    --config 'patch."https://github.com/sangosf/melonds-rs".melonds.path="../ref/melonds-rs"' \
    --config 'patch."https://github.com/sangosf/melonds-rollback".melonds-rollback.path="../ref/melonds-rollback"' \
    --config 'patch."https://github.com/sangosf/getgud".getgud.path="../ref/getgud"' "$@"
}
run_export -p sango-sf3-data --example noise_portraits -- "$out" "$@"
run_export -p sango-sf3 --example spectate_card_art -- "$out" "$@"
