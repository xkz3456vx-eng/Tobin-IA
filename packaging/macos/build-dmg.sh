#!/usr/bin/env bash
# Builds dist/Tobin-IA-Video-Studio-<version>-macOS.dmg on a Mac:
# universal app (Apple Silicon + Intel), FFmpeg/FFprobe included, ad-hoc signed (no Apple account).
# Usage, from the repository root:  ./packaging/macos/build-dmg.sh
# Needs: Rust (https://rustup.rs) and the Xcode command line tools (xcode-select --install).
set -euo pipefail
cd "$(dirname "$0")/../.."

NAME="Tobin IA Video Studio"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
WORK=dist/macos
APP="$WORK/$NAME.app"
export MACOSX_DEPLOYMENT_TARGET=11.0

rm -rf "$WORK" && mkdir -p "$APP/Contents/MacOS/ffmpeg" "$APP/Contents/Resources"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release --locked -p studio-app --target "$t"
done
lipo -create -output "$APP/Contents/MacOS/tobin-studio" \
  target/aarch64-apple-darwin/release/tobin-studio target/x86_64-apple-darwin/release/tobin-studio

# Choix explicite de la source. Une empreinte incorrecte arrête la fabrication.
case "${TOBIN_FFMPEG_SOURCE:-riedl}" in
  riedl)
    # FFmpeg 9.1 static builds (https://ffmpeg.martin-riedl.de, GPL, with libx264), pinned by SHA-256.
    BASE=https://ffmpeg.martin-riedl.de/download/macos
    fetch() { # arch path tool sha256
      local f="$WORK/$1-$3.zip"
      curl -fsSL -o "$f" "$BASE/$2/$3.zip"
      echo "$4  $f" | shasum -a 256 -c -
      unzip -o -q "$f" -d "$WORK/$1"
    }
    fetch arm64 arm64/1795207104_9.1 ffmpeg 1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1
    fetch arm64 arm64/1795207104_9.1 ffprobe 6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd
    fetch amd64 amd64/1795212433_9.1 ffmpeg 35b3d82cccc2c1d644d49d15f5e57eb913a08ef68f798042c90eecec62c51f1e
    fetch amd64 amd64/1795212433_9.1 ffprobe 41ca7b7cba7992e33f1da3f1bf54db8ec103a4d387b1bfac3162062e8b1074ad
    ;;
  ffmpeg-static)
    ./packaging/macos/fetch-static.sh "$WORK" "$APP/Contents/Resources"
    ;;
  *) echo "Source FFmpeg inconnue" >&2; exit 1 ;;
esac
for tool in ffmpeg ffprobe; do
  lipo -create -output "$APP/Contents/MacOS/ffmpeg/$tool" "$WORK/arm64/$tool" "$WORK/amd64/$tool"
  chmod +x "$APP/Contents/MacOS/ffmpeg/$tool"
done

# Icon from the official logo.
"$APP/Contents/MacOS/tobin-studio" icone --out "$WORK/icon.png" --taille 1024
ICONSET="$WORK/AppIcon.iconset" && mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$WORK/icon.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$WORK/icon.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>$NAME</string>
  <key>CFBundleDisplayName</key><string>Tobin IA Vidéo Studio</string>
  <key>CFBundleIdentifier</key><string>fr.tobin-ia.video-studio</string>
  <key>CFBundleExecutable</key><string>tobin-studio</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSMinimumSystemVersionByArchitecture</key><dict>
    <key>arm64</key><string>12.0</string>
    <key>x86_64</key><string>11.0</string>
  </dict>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Le micro sert uniquement à dicter vos questions à l’assistant. L’audio est transcrit par Voxtral, selon le mode choisi dans les réglages.</string>
</dict></plist>
PLIST

# Ad-hoc signature: required on Apple Silicon, no developer account involved.
plutil -lint "$APP/Contents/Info.plist"
for file in "$APP/Contents/MacOS/tobin-studio" "$APP/Contents/MacOS/ffmpeg/"*; do
  lipo -verify_arch arm64 x86_64 "$file"
done
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

# Self-test with the bundled FFmpeg: offline demo → MP4 checked by FFprobe.
"$APP/Contents/MacOS/tobin-studio" demo --out "$WORK/demo_9x16.mp4"

STAGE="$WORK/dmg" && mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
cp packaging/macos/Installation.html "$STAGE/"
if python3 -c 'import ds_store' 2>/dev/null; then
  python3 packaging/macos/finder-layout.py "$STAGE"
else
  echo "Module ds_store absent, présentation standard du Finder." >&2
fi
DMG="dist/Tobin-IA-Video-Studio-$VERSION-macOS.dmg"
hdiutil create -volname "Tobin IA Vidéo Studio" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
hdiutil verify "$DMG"
MOUNT="$WORK/controle"
mkdir -p "$MOUNT"
hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT" "$DMG"
trap 'hdiutil detach "$MOUNT"' EXIT
test "$(readlink "$MOUNT/Applications")" = /Applications
test -s "$MOUNT/Installation.html"
codesign --verify --deep --strict "$MOUNT/$NAME.app"
(cd dist && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
echo "$DMG"
