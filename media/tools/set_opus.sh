#!/bin/sh
# Opus files made by libopus (through ffmpeg) in the CELT mode only, for tools/proba_opus_dec.py.
# Usage: sh tools/set_opus.sh <dir>
set -e
d=$1
mkdir -p "$d"
src() {
  case $1 in
    sinus) echo "sine=f=440:d=2" ;;
    acord) echo "aevalsrc=0.2*sin(2*PI*261.6*t)+0.2*sin(2*PI*329.6*t)+0.2*sin(2*PI*392*t):d=2" ;;
    zgomot) echo "anoisesrc=d=2:a=0.3:c=white" ;;
    clicuri) echo "aevalsrc=if(lt(mod(t\,0.1)\,0.0005)\,0.9\,0):d=2" ;;
    voce) echo "aevalsrc=(0.5+0.5*sin(2*PI*3*t))*0.15*(sin(2*PI*140*t)+sin(2*PI*280*t)/2+sin(2*PI*420*t)/3+sin(2*PI*560*t)/4):d=2" ;;
    stereo) echo "aevalsrc=0.4*sin(2*PI*440*t)|0.3*sin(2*PI*660*t)+0.05*random(0):d=2" ;;
  esac
}
n=0
for s in sinus acord zgomot clicuri voce stereo; do
  for fd in 2.5 5 10 20 40 60; do
    for b in 16 64 256; do
      for ch in 1 2; do
        [ $s = stereo ] && [ $ch = 1 ] && continue
        n=$((n+1))
        # every other file at a fixed bit rate
        vbr=on; [ $((n % 2)) = 0 ] && vbr=off
        ffmpeg -v error -f lavfi -i "$(src $s)" -ac $ch -c:a libopus -application lowdelay -frame_duration $fd -b:a ${b}k -vbr $vbr -y "$d/lib_${s}_${fd}ms_${b}k_${ch}c_$vbr.opus"
      done
    done
  done
done
echo "$n fișiere în $d"
