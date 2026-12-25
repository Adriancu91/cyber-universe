#!/bin/sh
# Builds the test set for `examples/compara.rs` with ffmpeg (a tool for testing only: nothing it makes goes into the hub).
# Each file X.flac / X.wav gets X.s32, X.f32 or X.f64: the samples as ffmpeg decodes them, interleaved.
# Usage: tools/set_proba.sh <empty folder> [<WPT copy>]
set -e
out=$1; wpt=$2
mkdir -p "$out"; cd "$out"
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }
src() { # name, channel layout, rate, seconds, expression
  ff -f lavfi -i "aevalsrc=$5:c=$2:s=$3:d=$4" -c:a pcm_f32le "$1.src.wav"
}
src music stereo 44100 3 "0.6*sin(440*2*PI*t)+0.2*sin(1234*2*PI*t)*sin(3*t)|0.5*sin(660*2*PI*t)+0.1*(random(0)-0.5)"
src noise mono 48000 1 "random(0)*2-1"
src quiet stereo 22050 1 "0|0.00001*sin(100*t)"
src surround 5.1 48000 1 "sin(200*2*PI*t)|sin(300*2*PI*t)|sin(400*2*PI*t)|0.1*sin(50*2*PI*t)|0.5*(random(1)-0.5)|0.3*sin(900*2*PI*t)"
src mono8k mono 8000 2 "0.9*sin(700*2*PI*t)*sin(t)"
src same stereo 44100 1 "0.4*sin(440*2*PI*t)|0.4*sin(440*2*PI*t)"
ref() { # file, kind
  ff -i "$1" -f "$2le" -c:a "pcm_$2le" "${1%.*}.$2"
}
i=0
for lvl in 0 1 2 3 4 5 6 7 8 9 10 11 12; do
  ff -i music.src.wav -c:a flac -compression_level $lvl -sample_fmt s16 m16_l$lvl.flac; ref m16_l$lvl.flac s32
done
for lvl in 0 5 8 12; do
  ff -i music.src.wav -c:a flac -compression_level $lvl -sample_fmt s32 -bits_per_raw_sample 24 m24_l$lvl.flac; ref m24_l$lvl.flac s32
  ff -i surround.src.wav -c:a flac -compression_level $lvl -sample_fmt s16 s51_l$lvl.flac; ref s51_l$lvl.flac s32
  ff -i noise.src.wav -c:a flac -compression_level $lvl -sample_fmt s16 noise_l$lvl.flac; ref noise_l$lvl.flac s32
done
for mode in indep left_side right_side mid_side; do
  ff -i music.src.wav -c:a flac -ch_mode $mode m16_$mode.flac; ref m16_$mode.flac s32
  ff -i same.src.wav -c:a flac -ch_mode $mode same_$mode.flac; ref same_$mode.flac s32
done
for lpc in none fixed levinson cholesky; do
  ff -i music.src.wav -c:a flac -lpc_type $lpc -compression_level 8 m16_lpc_$lpc.flac; ref m16_lpc_$lpc.flac s32
done
for fs in 16 192 1000 4096 4608 16384 65535; do
  ff -i music.src.wav -c:a flac -frame_size $fs m16_fs$fs.flac; ref m16_fs$fs.flac s32
done
# ffmpeg's own decoder reads nothing from frames of 65535 samples; lossless, so the samples are those of fs4096.
cp m16_fs4096.s32 m16_fs65535.s32
ff -i quiet.src.wav -c:a flac -sample_fmt s16 quiet16.flac; ref quiet16.flac s32
ff -i mono8k.src.wav -c:a flac -sample_fmt s16 mono8k.flac; ref mono8k.flac s32
# 16-bit samples in a 24-bit stream: every subframe has 8 wasted bits.
ff -i music.src.wav -c:a pcm_s16le m16.tmp.wav
ff -i m16.tmp.wav -c:a flac -sample_fmt s32 -bits_per_raw_sample 24 wasted24.flac; ref wasted24.flac s32
ff -i music.src.wav -c:a flac -exact_rice_parameters 1 -compression_level 12 m16_exact.flac; ref m16_exact.flac s32
ff -i music.src.wav -c:a flac -strict experimental -sample_fmt s32 -bits_per_raw_sample 32 m32.flac 2>/dev/null && ref m32.flac s32 || true
ff -i music.src.wav -c:a flac -sample_fmt s16 -ar 96000 m16_96k.flac; ref m16_96k.flac s32
ff -i music.src.wav -c:a flac -sample_fmt s16 -ar 11025 m16_11k.flac; ref m16_11k.flac s32
ff -i music.src.wav -c:a flac -sample_fmt s16 -ar 37800 m16_37800.flac; ref m16_37800.flac s32
# WAV
for k in u8 s16le s24le s32le; do ff -i music.src.wav -c:a pcm_$k w_$k.wav; ref w_$k.wav s32; done
ff -i surround.src.wav -c:a pcm_s24le w51_s24.wav; ref w51_s24.wav s32
ff -i music.src.wav -c:a pcm_f32le w_f32.wav; ref w_f32.wav f32
ff -i music.src.wav -c:a pcm_f64le w_f64.wav; ref w_f64.wav f64
ff -i music.src.wav -c:a pcm_alaw w_alaw.wav; ref w_alaw.wav s32
ff -i music.src.wav -c:a pcm_mulaw w_mulaw.wav; ref w_mulaw.wav s32
ff -i noise.src.wav -c:a pcm_alaw w_noise_alaw.wav; ref w_noise_alaw.wav s32
ff -i noise.src.wav -c:a pcm_mulaw w_noise_mulaw.wav; ref w_noise_mulaw.wav s32
ff -i music.src.wav -c:a pcm_s16be -f wav -rf64 always w_rf64.wav 2>/dev/null || ff -i music.src.wav -c:a pcm_s16le -rf64 always w_rf64.wav; ref w_rf64.wav s32
ff -i surround.src.wav -c:a pcm_s16le -write_bext 1 w51_s16.wav; ref w51_s16.wav s32
# Ogg Vorbis (libvorbis); the samples as the reference decoder libvorbis gives them.
vref() { ff -c:a libvorbis -i "$1" -f f32le -c:a pcm_f32le "${1%.*}.f32"; }
for q in -1 0 2 4 6 8 10; do
  ff -i music.src.wav -c:a libvorbis -q:a $q v_music_q$q.ogg; vref v_music_q$q.ogg
done
for q in 0 5 10; do
  ff -i surround.src.wav -c:a libvorbis -q:a $q v_s51_q$q.ogg; vref v_s51_q$q.ogg
  ff -i noise.src.wav -c:a libvorbis -q:a $q v_noise_q$q.ogg; vref v_noise_q$q.ogg
done
ff -i quiet.src.wav -c:a libvorbis v_quiet.ogg; vref v_quiet.ogg
ff -i mono8k.src.wav -c:a libvorbis v_mono8k.ogg; vref v_mono8k.ogg
ff -i same.src.wav -c:a libvorbis v_same.ogg; vref v_same.ogg
for ar in 11025 22050 32000 48000 96000; do
  ff -i music.src.wav -ar $ar -c:a libvorbis v_music_$ar.ogg; vref v_music_$ar.ogg
done
ff -i music.src.wav -ac 1 -c:a libvorbis -b:a 32k v_music_32k.ogg; vref v_music_32k.ogg
ff -i music.src.wav -c:a libvorbis -b:a 320k v_music_320k.ogg; vref v_music_320k.ogg
# FLAC in Ogg: the same samples as ffmpeg gives (a "f" in the name: compared bit for bit).
ff -i music.src.wav -c:a flac -sample_fmt s16 -f ogg of_music16.ogg; ref of_music16.ogg s32
ff -i music.src.wav -c:a flac -sample_fmt s32 -bits_per_raw_sample 24 -compression_level 12 -f ogg of_music24.ogg; ref of_music24.ogg s32
ff -i surround.src.wav -c:a flac -sample_fmt s16 -f ogg of_s51.ogg; ref of_s51.ogg s32
ff -i noise.src.wav -c:a flac -sample_fmt s16 -compression_level 0 -f ogg of_noise.ogg; ref of_noise.ogg s32
ff -i mono8k.src.wav -c:a flac -sample_fmt s16 -f ogg of_mono8k.ogg; ref of_mono8k.ogg s32
ff -i music.src.wav -c:a flac -sample_fmt s16 -frame_size 4608 -f ogg of_music_fs4608.ogg; ref of_music_fs4608.ogg s32
if [ -n "$wpt" ]; then
  for f in webcodecs/sfx-vorbis.ogg media/sound_5.oga; do
    n=wpt_$(echo $f | tr '/' '_'); n=${n%.*}.ogg; cp "$wpt/$f" "$n"; vref "$n"
  done
  for f in webcodecs/sfx.flac webcodecs/sfx-alaw.wav webcodecs/sfx-ulaw.wav webcodecs/sfx-pcm-u8.wav webcodecs/sfx-pcm-s16.wav \
           webcodecs/sfx-pcm-s24.wav webcodecs/sfx-pcm-s32.wav webcodecs/sfx-pcm-f32.wav media/speech.wav \
           webaudio/resources/4ch-440.wav webaudio/resources/sin_440Hz_-6dBFS_1s.wav; do
    n=wpt_$(echo $f | tr '/' '_'); cp "$wpt/$f" "$n"
    case $f in *f32*) ref "$n" f32;; *) ref "$n" s32;; esac
  done
fi
rm -f *.src.wav *.tmp.wav
ls | grep -cE '\.(flac|wav|ogg)$'
