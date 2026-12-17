#!/usr/bin/env bash
# Variante de distribution macOS utilisée pour la compilation croisée 0.1.0.
set -euo pipefail
WORK=${1:?Dossier temporaire requis}
RES=${2:?Dossier Resources requis}
BASE=https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1
SRC=https://raw.githubusercontent.com/FFmpeg/FFmpeg/n6.1.1
mkdir -p "$WORK/arm64" "$WORK/amd64" "$RES"

download() {
  local url=$1 dest=$2 sha=$3
  curl -fsSL --retry 2 -o "$dest" "$url"
  echo "$sha  $dest" | shasum -a 256 -c -
}

binary() {
  local arch=$1 tool=$2 dir=$1
  if [[ $arch == x64 ]]; then dir=amd64; fi
  local archive="$WORK/$tool-darwin-$arch.gz"
  download "$BASE/$tool-darwin-$arch.gz" "$archive" "$3"
  gzip -dc "$archive" > "$WORK/$dir/$tool"
}

binary arm64 ffmpeg 8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa
binary arm64 ffprobe d986a8ec7b030899fe66a8a288ed809a3543338705a3ce178cfb85869c5d80be
binary x64 ffmpeg 929b375c1182d956c51f7ac25e0b2b0411fb01f6f407aa15c9758efeb4242106
binary x64 ffprobe d4da574d6e2e197bd259b47d69cf262df9e312af24ad960444f6d806d3d4c186
download "$BASE/darwin-arm64.LICENSE" "$RES/FFmpeg-arm64.txt" cb48bf09a11f5fb576cddb0431c8f5ed0a60157a9ec942adffc13907cbe083f2
download "$BASE/darwin-x64.LICENSE" "$RES/FFmpeg-x64.txt" 2e1d16c72fd74e12063776371da757322f8b77589386532f4fd8634bde7de1af
download "$SRC/COPYING.GPLv2" "$RES/GPL-2.txt" 8177f97513213526df2cf6184d8ff986c675afb514d4e68a404010521b880643
download "$SRC/COPYING.GPLv3" "$RES/GPL-3.txt" 8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903
cat > "$RES/FFmpeg.txt" <<'TXT'
FFmpeg et FFprobe sont des programmes distincts sous licence GPL.
Distribution macOS (Darwin arm64 et x64)
https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1
Sources de FFmpeg
https://ffmpeg.org/releases/
https://github.com/FFmpeg/FFmpeg
Licences et configuration de compilation
ffmpeg -L
ffmpeg -buildconf
TXT
