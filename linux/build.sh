#!/usr/bin/env bash
set -euo pipefail

cleanup() {
    rm -rf sango_linux_workdir
}
trap cleanup EXIT
cleanup

# Grab a copy of appimagetool.
wget https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage
chmod a+x appimagetool-x86_64.AppImage

# Build Linux binaries.
target_arch="x86_64"
cargo build --bin sango --features gamesupport-all --target="${target_arch}-unknown-linux-gnu" --profile release-dist

# Assemble AppImage stuff.
mkdir -p "sango_linux_workdir/${target_arch}/bin"
cp crates/sango/src/icon.png sango_linux_workdir/sango.png
cp linux/AppRun sango_linux_workdir/AppRun
cp linux/sango.desktop sango_linux_workdir/sango.desktop
cp "target/${target_arch}-unknown-linux-gnu/release-dist/sango" "sango_linux_workdir/${target_arch}/bin/sango"

# Split the DWARF (release-dist builds with debug = 1) out of the
# shipped binary into a sidecar release asset — the ELF analogue of
# the Windows .pdb — so users don't download line tables with every
# update but crash-log module+offset frames still resolve offline.
mkdir -p dist
objcopy --only-keep-debug "sango_linux_workdir/${target_arch}/bin/sango" "dist/sango-${target_arch}-linux.debug"
objcopy --strip-debug --add-gnu-debuglink="dist/sango-${target_arch}-linux.debug" "sango_linux_workdir/${target_arch}/bin/sango"

# Bundle ffmpeg.
ffmpeg_version="8.1.2"

wget "https://github.com/tangobattle/ffmpeg-build/releases/download/ffmpeg-${ffmpeg_version}/ffmpeg-linux-x86_64" -O "sango_linux_workdir/${target_arch}/bin/ffmpeg"
chmod a+x "sango_linux_workdir/${target_arch}/bin/ffmpeg"

# Build AppImage. appimagetool defaults to gzip squashfs; xz roughly
# halves the download for a modest first-access decompression cost
# (blocks land in the page cache after that), and the AppImageKit
# runtime decompresses it natively.
./appimagetool-x86_64.AppImage --comp xz sango_linux_workdir "dist/sango-${target_arch}-linux.AppImage"
rm -rf sango_linux_workdir
