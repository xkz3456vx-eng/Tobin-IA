#!/usr/bin/env bash
# Regenerates the offline demo narration (test voice, espeak-ng) and its alignment.
# Run from the repository root. Needs espeak-ng, ffmpeg, ffprobe, python3.
set -euo pipefail
cd examples/demo/audio
python3 - <<'PY'
import json, subprocess
sb = json.load(open("../storyboard.json"))
for s in sb["scenes"]:
    sid, text = s["id"], s["narration"]
    subprocess.run(["espeak-ng", "-v", "fr", "-s", "150", "-w", f"{sid}.wav", text], check=True)
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", f"{sid}.wav", "-ac", "1", "-ar", "24000", "-b:a", "48k", f"{sid}.mp3"], check=True)
    dur = float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", f"{sid}.mp3"], capture_output=True, text=True, check=True).stdout)
    n = len(text)
    step = dur / n
    json.dump({"characters": list(text),
               "character_start_times_seconds": [round(i * step, 4) for i in range(n)],
               "character_end_times_seconds": [round((i + 1) * step, 4) for i in range(n)]},
              open(f"{sid}.json", "w"), ensure_ascii=False)
    subprocess.run(["rm", f"{sid}.wav"], check=True)
    print(sid, round(dur, 2), "s")
PY
