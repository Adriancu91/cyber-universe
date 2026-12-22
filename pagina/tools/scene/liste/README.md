# Liste comparate cu Chromium
Trei pagini care scriu în consolă ce vede un script: toate numele (`nume.html`), valorile și felul lor (`valori.html`), datele scrise în tot felul (`date.html`). Aceeași pagină se rulează la noi (`examples/pagina`) și în Chromium, și se compară rândurile (`comm` sau `diff`). Arată repede ce lipsește; nu spun ce trebuie scris: multe nume sunt doar ale lui Chromium.

`erori.html`: ce spun erorile în 308 situații, rulată de `../erori.mjs`. `../nume-mdn.mjs`: numele pe care le au toate cele trei navigatoare mari, după datele MDN.

`text.html`: textul văzut (`innerText`), textul ales, mersul pe litere și cuvinte, pe o pagină cu de toate și pe 300 de bucăți făcute la întâmplare. `selectori.html`: ce găsesc selectorii, cum se scriu înapoi, ce spune `CSS.supports`, pe 700 făcuți la întâmplare. Amândouă se rulează cu `../erori.mjs text.html`, respectiv `selectori.html`.
