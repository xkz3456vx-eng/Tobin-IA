#!/usr/bin/env bash
# Builds dist/Tobin-IA-Video-Studio-<version>-Windows.zip: native Windows app, FFmpeg/FFprobe included.
# Runs on Windows (Git Bash, MSVC toolchain) or on Linux (cross-compilation, needs mingw-w64 and zip).
# Usage, from the repository root:  ./packaging/windows/build-zip.sh
set -euo pipefail
cd "$(dirname "$0")/../.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
WORK=dist/windows
DIR="$WORK/Tobin IA Video Studio"
rm -rf "$WORK" && mkdir -p "$DIR/ffmpeg"

if [[ "${OS:-}" == "Windows_NT" ]]; then
  cargo build --release --locked -p studio-app
  EXE=target/release/tobin-studio.exe
else
  rustup target add x86_64-pc-windows-gnu
  cargo build --release --locked -p studio-app --target x86_64-pc-windows-gnu
  EXE=target/x86_64-pc-windows-gnu/release/tobin-studio.exe
fi
cp "$EXE" "$DIR/Tobin IA Video Studio.exe"

# FFmpeg 8.1 (gyan.dev build, GPL with libx264), shared variant: executables + DLLs.
# Pinned version and SHA-256: a replaced upstream archive stops the build.
FF_URL=https://github.com/GyanD/codexffmpeg/releases/download/8.1/ffmpeg-8.1-full_build-shared.zip
FF_SHA256=e184e012ca9a3527ed45d61f8e250c50b07b8661d90849820ea754239049efb4
curl -fsSL -o "$WORK/ffmpeg.zip" "$FF_URL"
echo "$FF_SHA256  $WORK/ffmpeg.zip" | sha256sum -c -
unzip -q "$WORK/ffmpeg.zip" -d "$WORK/ff"
BIN=$(echo "$WORK"/ff/*/bin)
cp "$BIN"/ffmpeg.exe "$BIN"/ffprobe.exe "$BIN"/*.dll "$DIR/ffmpeg/"

cat > "$DIR/LISEZ-MOI.txt" <<TXT
Tobin IA Vidéo Studio $VERSION — Windows 10/11 (64 bits)

1. Double-cliquez sur « Tobin IA Video Studio.exe ».
   Au premier lancement, Windows peut afficher « Windows a protégé votre ordinateur » (application non signée) :
   cliquez sur « Informations complémentaires » puis « Exécuter quand même ».
2. Gardez le dossier « ffmpeg » à côté de l'exécutable : il sert à fabriquer les vidéos.
3. Réglages → Clés API : collez vos clés Claude et ElevenLabs (stockées dans le Gestionnaire d'identification Windows).

Démo gratuite sans clé : écran « Sujet » → « Charger la démo hors ligne », puis « Valider et générer la vidéo ».
TXT

if [[ "${OS:-}" == "Windows_NT" ]]; then
  # Self-test with the bundled FFmpeg: offline demo → MP4 checked by FFprobe.
  "$DIR/Tobin IA Video Studio.exe" demo --out "$WORK/demo_9x16.mp4"
fi

ZIP="dist/Tobin-IA-Video-Studio-$VERSION-Windows.zip"
rm -f "$ZIP"
if command -v zip >/dev/null; then
  (cd "$WORK" && zip -q -r -9 "../$(basename "$ZIP")" "Tobin IA Video Studio")
else
  powershell -NoProfile -Command "Compress-Archive -Path '$DIR' -DestinationPath '$ZIP'"
fi
echo "$ZIP"
