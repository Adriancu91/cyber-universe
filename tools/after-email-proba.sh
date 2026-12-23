#!/usr/bin/env bash
# P6-585: what `email proba` prints can go to a public report (a list's raport goes to the hub), so its lines never
# carry the mail of the account: no address, no sender and no subject of the letters already in INBOX.
LOG="$(dirname "$0")/../build/serial-email-proba.log"
lines="$(tr -d '\r' < "$LOG" | grep -a -E '^(email proba|EMAIL PROBA)')"
[[ -n "$lines" ]] || { echo "[after-email-proba] EȘUAT: niciun rand 'email proba' in $LOG"; exit 1; }
for bad in '@' 'Factur' 'Ștefan' 'Ana Pop' 'Întâlnire' 'Salut simplu'; do
    if grep -a -q -F -- "$bad" <<<"$lines"; then
        echo "[after-email-proba] EȘUAT: un rand al probei arata '$bad':"
        grep -a -F -- "$bad" <<<"$lines"
        exit 1
    fi
done
echo "[after-email-proba] $(wc -l <<<"$lines") randuri ale probei, fara adrese, expeditori sau subiecte din casuta"
