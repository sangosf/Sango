#!/bin/bash
# Local Windows playtest installer. Runs the normal local build
# ($CARGO_TARGET_DIR/release/build.sh: the gnullvm release build with the
# ref/ melonDS and getgud patches, SF3 only) unless --no-build is given,
# then packages that same sango.exe instead of rebuilding with MSVC like
# win/build.sh does. No running Sango is closed: the installed one doesn't
# use this build's files. Only a copy started from the release folder
# would keep the build from replacing it, and has to be closed by hand.
#
# Needs: makensis (NSIS 3) and Python with mako, semver and toml.
# Output: $CARGO_TARGET_DIR/installer/sango-x86_64-windows.exe
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
target_dir="${CARGO_TARGET_DIR:-$HOME/.sango-target}"
release="${target_dir}/release"
out_dir="${target_dir}/installer"
cache="${out_dir}/downloads"
work="${out_dir}/work"

makensis="makensis"
if ! command -v makensis >/dev/null 2>&1; then
    makensis="/c/Program Files (x86)/NSIS/makensis.exe"
fi

if [ "${1:-}" != "--no-build" ]; then
    [ -f "${release}/build.sh" ] || { echo "missing ${release}/build.sh" >&2; exit 1; }
    bash "${release}/build.sh"
fi

for f in sango.exe libc++.dll libunwind.dll; do
    [ -f "${release}/${f}" ] || { echo "missing ${release}/${f}: build first" >&2; exit 1; }
done

mkdir -p "$cache"
rm -rf "$work"
mkdir -p "$work"

# Same pinned downloads as win/build.sh, cached between runs.
angle_zip_url="https://github.com/google/gfbuild-angle/releases/download/github%2Fgoogle%2Fgfbuild-angle%2Ff810e998993290f049bbdad4fae975e4867100ad/gfbuild-angle-f810e998993290f049bbdad4fae975e4867100ad-Windows_x64_Release.zip"
ffmpeg_version="8.1.2"
if [ ! -f "${cache}/libEGL.dll" ] || [ ! -f "${cache}/libGLESv2.dll" ]; then
    curl -fL -o "${cache}/angle.zip" "${angle_zip_url}"
    unzip -o -j "${cache}/angle.zip" "lib/libEGL.dll" "lib/libGLESv2.dll" -d "$cache"
    rm "${cache}/angle.zip"
fi
if [ ! -f "${cache}/ffmpeg-${ffmpeg_version}.exe" ]; then
    curl -fL -o "${cache}/ffmpeg-${ffmpeg_version}.exe" \
        "https://github.com/tangobattle/ffmpeg-build/releases/download/ffmpeg-${ffmpeg_version}/ffmpeg-windows-x86_64.exe"
fi

python tools/mako_generate.py win/installer.nsi.mako >"${work}/installer.nsi"
cp crates/sango/icon.ico "${release}/sango.exe" "${release}/libc++.dll" "${release}/libunwind.dll" "$work/"
cp "${cache}/libEGL.dll" "${cache}/libGLESv2.dll" "$work/"
cp "${cache}/ffmpeg-${ffmpeg_version}.exe" "${work}/ffmpeg.exe"

# The Mods and Patches this build ships: every .sangomod in
# SANGO_BUNDLE_MODS (a folder; default: none). They install to a mods
# folder beside sango.exe, which Sango reads as built-ins.
mkdir -p "${work}/mods"
if [ -n "${SANGO_BUNDLE_MODS:-}" ]; then
    find "${SANGO_BUNDLE_MODS}" -name '*.sangomod' -exec cp {} "${work}/mods/" \;
fi
ls "${work}/mods"

(cd "$work" && "$makensis" -V2 installer.nsi)
mv "${work}/installer.exe" "${out_dir}/sango-x86_64-windows.exe"
rm -rf "$work"
# A copy named for the version (0.9.4-1 and so on), one per build.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/sango/Cargo.toml | head -1)
cp -f "${out_dir}/sango-x86_64-windows.exe" "${out_dir}/sango-x86_64-windows-${version}.exe"
echo "built ${out_dir}/sango-x86_64-windows.exe (copy: sango-x86_64-windows-${version}.exe)"
