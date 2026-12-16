#!/usr/bin/env bash
# After scenario `auto-randuri-blocat` (P6-512): a write to the stick never came back. The same checks as `auto-randuri`,
# but the list is cut by the safety clock, another thread still wrote on the own disk, and the next boot (the list noted
# INTRERUPT) puts the rows on the stick.
BLOCAT=1 exec "$(dirname "${BASH_SOURCE[0]}")/after-auto-randuri.sh" "$@"
