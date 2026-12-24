#!/bin/bash
set -euo pipefail

# Under Git Bash on Windows, /usr/bin/link.exe (an MSYS coreutil, not
# the MSVC linker) precedes MSVC's link.exe on PATH and rustc ends up
# invoking the wrong one. Promote MSVC's bin dir (located via cl.exe,
# which msvc-dev-cmd has put on PATH) to the front.
if command -v cl.exe >/dev/null 2>&1; then
    msvc_bin=$(dirname "$(command -v cl.exe)")
    export PATH="$msvc_bin:$PATH"
fi

# openssl-src (pulled in by datachannel-sys's vendored feature) builds
# OpenSSL from source via OpenSSL's Configure perl script, which needs
# modules (Locale::Maketext::Simple, etc.) that Git Bash's minimal MSYS
# perl doesn't ship. Strawberry Perl (preinstalled on the windows-2022
# runner) has them; promote it to the front of PATH.
if [ -d "/c/Strawberry/perl/bin" ]; then
    export PATH="/c/Strawberry/perl/bin:$PATH"
fi

# Cleanup.
function cleanup {
    rm -rf sango_win_workdir
}
trap cleanup EXIT
cleanup

# The icon (crates/sango/icon.ico) is checked in: its 16-256 px
# entries are each rendered at their own size (and the 16 px one is
# hand-made), so it is not regenerated from icon.png here. sango's
# build.rs embeds it.

# Build Windows binaries. MSVC target — statically links the MSVC
# runtime so no mingw DLL bundling is needed.
cargo build --bin sango --features gamesupport-all --profile release-dist --target x86_64-pc-windows-msvc

# Build installer.
mkdir sango_win_workdir
tools/mako_generate.py "$(dirname "${BASH_SOURCE[0]}")/installer.nsi.mako" >sango_win_workdir/installer.nsi

pushd sango_win_workdir

cp ../crates/sango/icon.ico .
cp ../target/x86_64-pc-windows-msvc/release-dist/sango.exe .

angle_zip_url="https://github.com/google/gfbuild-angle/releases/download/github%2Fgoogle%2Fgfbuild-angle%2Ff810e998993290f049bbdad4fae975e4867100ad/gfbuild-angle-f810e998993290f049bbdad4fae975e4867100ad-Windows_x64_Release.zip"
curl -L -o angle.zip "${angle_zip_url}"
# 7-Zip, not unzip: the Windows runner's Git Bash has no unzip.
7z e -y angle.zip "lib/libEGL.dll" "lib/libGLESv2.dll" >/dev/null
rm angle.zip

ffmpeg_version="8.1.2"
curl -L -o ffmpeg.exe "https://github.com/tangobattle/ffmpeg-build/releases/download/ffmpeg-${ffmpeg_version}/ffmpeg-windows-x86_64.exe"

# makensis from PATH, else NSIS's own install folder.
makensis="makensis"
if ! command -v makensis >/dev/null 2>&1; then
    makensis="/c/Program Files (x86)/NSIS/makensis.exe"
fi
"$makensis" installer.nsi
popd

mkdir -p dist
mv sango_win_workdir/installer.exe "dist/sango-x86_64-windows.exe"
# Publish the standalone PDB as a release asset so crash-log
# `module+offset` frames resolve offline (release-dist builds with
# debug = 1).
cp target/x86_64-pc-windows-msvc/release-dist/sango.pdb "dist/sango-x86_64-windows.pdb"
rm -rf sango_win_workdir
