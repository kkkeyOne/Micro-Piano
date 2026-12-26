#!/usr/bin/env bash
# Downloads Salamander Grand Piano V3 (CC-BY 3.0, Alexander Holm) FLAC samples
# from github.com/sfzinstruments/SalamanderGrandPiano, keeps 4 velocity layers,
# trims/fades them and encodes to Ogg Vorbis for bundling with Micro-Piano.
# Requires: curl, ffmpeg (with libvorbis).
set -euo pipefail

DL_DIR="${DL_DIR:-${TMPDIR:-/tmp}/salamander_flac}"
OUT_DIR="${OUT_DIR:-$(dirname "$0")/../src-tauri/resources/samples}"
BASE="https://raw.githubusercontent.com/sfzinstruments/SalamanderGrandPiano/master/Samples"
# Salamander layer -> our layer index (1 = soft ... 4 = loud)
LAYERS=("3:1" "7:2" "11:3" "14:4")

mkdir -p "$DL_DIR" "$OUT_DIR"

# note name -> midi number
midi_of() {
  local name="$1" letter acc oct base
  letter="${name:0:1}"
  if [[ "${name:1:1}" == "#" ]]; then acc=1; oct="${name:2}"; else acc=0; oct="${name:1}"; fi
  case "$letter" in
    C) base=0;; D) base=2;; E) base=4;; F) base=5;; G) base=7;; A) base=9;; B) base=11;;
  esac
  echo $(( (oct + 1) * 12 + base + acc ))
}

notes="A0"
for o in 1 2 3 4 5 6 7; do notes="$notes C$o D#$o F#$o A$o"; done
notes="$notes C8"

for n in $notes; do
  midi=$(midi_of "$n")
  for pair in "${LAYERS[@]}"; do
    sv="${pair%%:*}"; lv="${pair##*:}"
    src="$DL_DIR/${n}v${sv}.flac"
    out="$OUT_DIR/n$(printf '%03d' "$midi")_v${lv}.ogg"
    [[ -f "$out" ]] && continue
    if [[ ! -s "$src" ]]; then
      enc="${n//#/%23}"
      curl -sSfL --retry 3 -o "$src" "$BASE/${enc}v${sv}.flac"
    fi
    dur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$src")
    # keep at most 9 s, fade the last 1.5 s
    keep=$(awk -v d="$dur" 'BEGIN { k = (d < 9 ? d : 9); printf "%.3f", k }')
    fst=$(awk -v k="$keep" 'BEGIN { s = k - 1.5; if (s < 0) s = 0; printf "%.3f", s }')
    ffmpeg -nostdin -v error -y -i "$src" -t "$keep" -af "afade=t=out:st=${fst}:d=1.5" \
      -ar 48000 -c:a libvorbis -q:a 6 "$out"
    echo "ok $n v$sv -> $(basename "$out")"
  done
done
echo "done: $(ls "$OUT_DIR"/*.ogg | wc -l) files, $(du -sh "$OUT_DIR" | cut -f1)"
