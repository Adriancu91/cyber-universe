#!/usr/bin/env bash
# P6-740 (C-221 (B)): the same checks as `antrenare-model-pe-stick`, after a copy with `usb scriere mare` (64 KiB per
# WRITE(10)): the model on the stick byte for byte, the other file unchanged, no leftovers, fsck.fat clean.
exec "$(dirname "$0")/after-antrenare-model-pe-stick.sh" "$@"
