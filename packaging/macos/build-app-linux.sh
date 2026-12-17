#!/usr/bin/env bash
# Fabrique depuis Linux dist/Tobin-IA-Video-Studio-<version>-macOS.zip : app universelle
# (Apple Silicon + Intel), FFmpeg/FFprobe inclus, signature ad hoc par rcodesign.
# Le .dmg reste fabriqué sur un Mac par build-dmg.sh (hdiutil n'existe pas sous Linux).
# Prérequis : cargo-zigbuild (+ pip ziglang), rcodesign, llvm-lipo-18, png2icns (icnsutils),
# ImageMagick, zip, et un SDK macOS désigné par SDKROOT.
# shortcut: le SDK Apple est réservé par sa licence au matériel Apple ; préférer build-dmg.sh sur un Mac.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${SDKROOT:?SDKROOT doit désigner un SDK macOS}"
export SDKROOT MACOSX_DEPLOYMENT_TARGET=11.0

NAME="Tobin IA Video Studio"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
WORK=dist/macos-linux
APP="$WORK/$NAME.app"
LIPO=$(command -v llvm-lipo || command -v llvm-lipo-18)
rm -rf "$WORK" && mkdir -p "$APP/Contents/MacOS/ffmpeg" "$APP/Contents/Resources"

cargo zigbuild --release --locked -p studio-app --target universal2-apple-darwin
cp target/universal2-apple-darwin/release/tobin-studio "$APP/Contents/MacOS/"
cargo build --release --locked -p studio-app # binaire Linux, seulement pour dessiner l'icône

./packaging/macos/fetch-static.sh "$WORK" "$APP/Contents/Resources"
for tool in ffmpeg ffprobe; do
  "$LIPO" -create -output "$APP/Contents/MacOS/ffmpeg/$tool" "$WORK/arm64/$tool" "$WORK/amd64/$tool"
  chmod +x "$APP/Contents/MacOS/ffmpeg/$tool"
done

target/release/tobin-studio icone --out "$WORK/icon.png" --taille 1024
for s in 16 32 128 256 512; do convert "$WORK/icon.png" -resize ${s}x${s} "$WORK/icon_$s.png"; done
png2icns "$APP/Contents/Resources/AppIcon.icns" "$WORK"/icon_{16,32,128,256,512}.png >/dev/null

# Même Info.plist que build-dmg.sh.
sed -n "/^cat > \"\$APP\/Contents\/Info.plist\" <<PLIST$/,/^PLIST$/p" packaging/macos/build-dmg.sh \
  | sed "1d;\$d;s/\\\$NAME/$NAME/g;s/\\\$VERSION/$VERSION/g" > "$APP/Contents/Info.plist"
python3 -c 'import plistlib,sys; plistlib.load(open(sys.argv[1],"rb"))' "$APP/Contents/Info.plist"

for f in "$APP/Contents/MacOS/tobin-studio" "$APP/Contents/MacOS/ffmpeg/"*; do
  test "$("$LIPO" -archs "$f" | tr ' ' '\n' | sort | xargs)" = "arm64 x86_64"
done
rcodesign sign "$APP"
# `rcodesign verify` ne sait pas relire une signature ad hoc : on contrôle une signature
# ad hoc par architecture, sans runtime renforcé (qui bloquerait le micro sans entitlement).
for f in "$APP/Contents/MacOS/tobin-studio" "$APP/Contents/MacOS/ffmpeg/"*; do
  test "$(rcodesign print-signature-info "$f" | grep -c 'flags: CodeSignatureFlags(ADHOC)$')" = 2
done

STAGE="$WORK/zip" && mkdir -p "$STAGE"
cp -a "$APP" packaging/macos/Installation.html "$STAGE/"
ZIP="$PWD/dist/Tobin-IA-Video-Studio-$VERSION-macOS.zip"
rm -f "$ZIP" && (cd "$STAGE" && zip -qry "$ZIP" .)
(cd dist && sha256sum "$(basename "$ZIP")" > "$(basename "$ZIP").sha256")
echo "$ZIP"
