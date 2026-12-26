#!/bin/bash
# Dump note-on features of every recorded test (filter off) for tools/gatefit.py.
cd "$(dirname "$0")/../livetests" || exit 1
LT=../src-tauri/target/release/livetest.exe
$LT score set1 --rec live1 --vf 0 --feats set1/feats_live1.csv >/dev/null 2>&1 &
$LT score set1 --rec digital --vf 0 --feats set1/feats_dig.csv >/dev/null 2>&1 &
$LT gsscore gs1 --vf 0 --feats gs1/feats_gs.csv >/dev/null 2>&1 &
for f in podcast_ru interview_ru cafe piano_nocturne; do $LT bg yt/$f.wav --vf 0 --feats yt/feats_$f.csv >/dev/null 2>&1 & done
wait
echo dumped
