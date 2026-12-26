#!/bin/bash
# Run every recorded test with the given detector options (in parallel); summary lines.
# usage: tools/fullbench.sh [livetest options, e.g. --vf 0]
cd "$(dirname "$0")/../livetests" || exit 1
LT=../src-tauri/target/release/livetest.exe
T=$(mktemp -d)
$LT score set1 --rec live1 "$@" 2>/dev/null | grep -E "^(user|song|voice|noise|silence|MUSIC)" > $T/a &
$LT gsscore gs1 "$@" 2>/dev/null | grep -E "^(program|ALL)" > $T/b &
i=0; for f in podcast_ru interview_ru cafe piano_nocturne; do i=$((i+1)); $LT bg yt/$f.wav "$@" 2>/dev/null > $T/c$i & done
wait
echo "== set1 live (mic):"; cat $T/a
echo "== GS synth timbres (mic):"; cat $T/b
echo "== real recordings via mic (all notes false except the piano):"; cat $T/c1 $T/c2 $T/c3 $T/c4
rm -rf $T
