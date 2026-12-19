#!/bin/bash
set -euo pipefail

# Cleanup.
function cleanup {
    rm -rf Sango.iconset Sango.app sango_macos_workdir
}
trap cleanup EXIT
cleanup

# Create directory structure.
mkdir Sango.app{,/Contents{,/{MacOS,Resources}}}

# Generate an appropriate Info.plist.
tools/mako_generate.py "$(dirname "${BASH_SOURCE[0]}")/Info.plist.mako" >Sango.app/Contents/Info.plist

# Create icon.
mkdir Sango.iconset
sips -z 16 16 crates/sango/src/icon.png --out Sango.iconset/icon_16x16.png
sips -z 32 32 crates/sango/src/icon.png --out Sango.iconset/icon_16x16@2x.png
sips -z 32 32 crates/sango/src/icon.png --out Sango.iconset/icon_32x32.png
sips -z 64 64 crates/sango/src/icon.png --out Sango.iconset/icon_32x32@2x.png
sips -z 128 128 crates/sango/src/icon.png --out Sango.iconset/icon_128x128.png
sips -z 256 256 crates/sango/src/icon.png --out Sango.iconset/icon_128x128@2x.png
sips -z 256 256 crates/sango/src/icon.png --out Sango.iconset/icon_256x256.png
sips -z 512 512 crates/sango/src/icon.png --out Sango.iconset/icon_256x256@2x.png
sips -z 512 512 crates/sango/src/icon.png --out Sango.iconset/icon_512x512.png
sips -z 1024 1024 crates/sango/src/icon.png --out Sango.iconset/icon_512x512@2x.png
iconutil -c icns Sango.iconset --output Sango.app/Contents/Resources/Sango.icns
rm -rf Sango.iconset

# Build macOS binaries.
cargo build --bin sango --features gamesupport-all --target=aarch64-apple-darwin --profile release-dist
cargo build --bin sango --features gamesupport-all --target=x86_64-apple-darwin --profile release-dist
lipo -create target/{aarch64-apple-darwin,x86_64-apple-darwin}/release-dist/sango -output Sango.app/Contents/MacOS/sango

ffmpeg_version="8.1.2"

mkdir -p sango_macos_workdir
wget -O sango_macos_workdir/ffmpeg-arm64 "https://github.com/tangobattle/ffmpeg-build/releases/download/ffmpeg-${ffmpeg_version}/ffmpeg-macos-arm64"
wget -O sango_macos_workdir/ffmpeg-x64 "https://github.com/tangobattle/ffmpeg-build/releases/download/ffmpeg-${ffmpeg_version}/ffmpeg-macos-x86_64"
lipo -create sango_macos_workdir/ffmpeg-{arm64,x64} -output Sango.app/Contents/MacOS/ffmpeg
chmod a+x Sango.app/Contents/MacOS/ffmpeg

# Build zip.
mkdir -p dist
python3 -m dmgbuild -s "$(dirname "${BASH_SOURCE[0]}")/dmgbuild.settings.py" Sango dist/sango-macos.dmg
rm -rf sango_macos_workdir
