# Serverul de teste WPT — cum se pornește (doar în cloud, doar local)

Voie de la Adrian: DECIZII, 16 dec 2026, 07:44. Ascultă **numai pe 127.0.0.1**; nu se pornește pe calculatoarele lui Adrian și nu se deschide în afară. Nu e nevoie de schimbări în `/etc/hosts`: rulatorul leagă singur numele `web-platform.test` de 127.0.0.1.

1. Copia WPT, la commit-ul fixat în `PROGRES.md`, în afara hub-ului.
2. Fișierul de configurare (de exemplu `wpt-config.json`, în afara copiei):

```json
{
  "server_host": "127.0.0.1", "bind_address": true, "check_subdomains": false,
  "ports": {"http": [8000, 8001], "http-local": [8010], "http-public": [8011], "https": [8443, 8444], "https-local": [8445], "https-public": [8446], "h2": [9000], "ws": [8888], "wss": [8889]},
  "logging": {"level": "warning", "suppress_handler_traceback": true}
}
```

3. Din copia WPT: `nohup python3 wpt serve --config <config> --no-h2 > serve.log 2>&1 &` (prima dată își descarcă singur pachetele Python; ~10 s).
4. Din `navigator/pagina/`: `nohup python3 tools/tls_local.py <copia WPT> > tls.log 2>&1 &` — pune TLS între rulator și server (rulatorul e scris doar cu biblioteca standard, care nu știe TLS).
5. Verificare: `awk '$4=="0A"{print $2}' /proc/net/tcp` — porturile serverului trebuie să înceapă cu `0100007F` (127.0.0.1).
6. Măsurătoarea: `SERVER=1 cargo run --release --example wpt -- <copia WPT> fetch`. Fără `SERVER=1` merge ca înainte, doar cu fișiere de pe disc.

Ce nu are: HTTP/2, HTTP/3 (testele lor se numără ca picate).
