#!/usr/bin/env bash
# After scenario `auto-intrerupt-sha` (P6-470): a marker that names THIS list (its SHA-256) keeps the old rule: the cut-off
# list is not run again, its report gets INTRERUPT. Same checks as `auto-intrerupt`.
exec "$(dirname "$0")/after-auto-intrerupt.sh" "$@"
