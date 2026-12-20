# P6-523 — C-202: puntea Claude ↔ OS (conector MCP propriu). PLANUL, înainte de cod

> Comanda C-202 („Da”, Adrian, 17 dec 10:10; PLAN-OS 3.0). Starea: **plan de citit de centru și laborator; niciun cod.** Copia: hub
> `integrare/cyber-universe/C-202_puntea_plan.md`. Planul nu dă niciun „da” nou. Adresa și cheia nu se scriu în repo sau hub.

## Scop
Claude, din claude.ai, citește un fișier și pregătește sau pornește o probă în OS, fără API și fără Windows. „Gata” = centrul face asta doar prin conector.

## 1. Drumul
```
claude.ai ──HTTPS 443──▶ TUF (Funnel → releul, calea /mcp) ◀── legătura o sună OS-ul (GET /punte, TLS) ── OS-ul de pe workstation
```
- claude.ai se leagă din rețeaua Anthropic, nu de pe telefon, și **doar pe portul 443** [1]. Funnel are deja 443: releul primește încă o cale, fără port nou.
- Nimic deschis în routerul workstation-ului: OS-ul sună el, ca la telecomandă (`telecomanda_releu.rs`), pe un loc separat, ca ecranul și puntea să meargă odată.
- **Diferența față de telecomandă, spusă clar:** ecranul e criptat până la telefon; aici TLS se termină pe TUF, deci **TUF vede cererile, răspunsurile și cheia
  conectorului**. Cine stăpânește TUF stăpânește puntea. Nu se poate ocoli cu un conector obișnuit; de aceea gărzile stau în OS, nu pe TUF.

## 2. Cine intră (autentificarea)
| Varianta | Ce trebuie | Observație |
|---|---|---|
| **K: cheie fixă** (`Authorization: Bearer`) | Adrian o lipește o dată în Setări → Conectori | cea mai simplă; documentația se contrazice: ajutorul arată „API key” la Pro / Max [1], ghidul spune „beta, doar unele organizații” [2] |
| **O: OAuth** | releul de pe TUF: 401, metadatele, înregistrare, PKCE S256, reînnoire [2]; pagina de „da” doar în tailnet | mai mult cod, la laborator |
- **Propunere:** K, dacă Adrian vede câmpul „API key” în cont; altfel O. **Se verifică înainte de cod** (§7, întrebarea 1). „Fără autentificare” nu se folosește.
- Cheia: `punte.cheie`, 32 de octeți la întâmplare, pe stick, pusă de Adrian sau de centru cu „da”-ul lui. OS-ul o compară el, în timp constant; nume adăugat la secretele
  citite doar de nucleu. Niciodată în adresă (`?token=`), jurnal sau raport. 10 chei greșite la rând opresc puntea până la pornirea din consolă.

## 3. Uneltele și gărzile (toate verificate în OS)
| Unealta | Ce face | Garda |
|---|---|---|
| `stare` | versiunea, placa, lista, antrenarea, discurile | doar citire |
| `listeaza`, `citeste` | dosare și fișiere, în bucăți de cel mult 64 KiB | doar `/disk/raport`, `/disk/punte`, `/disk/antrenare`, `/usb/raport`, `/usb/auto`, `/usb/VERSIUNE`; orice secret (`rights::is_secret`) = „nu există” |
| `scrie` | un fișier text nou, cel mult 256 KiB | **doar sub `/disk/punte`**; nu scrie peste unul existent |
| `copiaza` | disc ↔ stick, cu SHA-256 recitit | din dosarele citibile în `/disk/punte` sau `/usb/punte`; nu peste un fișier existent |
| `lista-verifica` | spune pentru fiecare rând PRIMIT / REFUZAT | codul listei automate (`auto::allowed`, `ciclu.rs`); nu pornește nimic |
| `lista-porneste` | pune lista și o pornește | §4; intră ultima |
- Nu există unealtă de șters, formatat, firmware, drepturi, parole, oprire de urgență sau comandă liberă. O cale se judecă după `rights::canonical` (`..` nu scapă).
- Un fișier citit poate conține text care „cere” ceva (o pagină, un raport). Claude îl poate lua drept ordin: de aceea scrierea nu suprascrie, iar pornirea are gardă proprie.
- Limite: o cerere odată, 64 KiB pe cerere (256 KiB la `scrie`), 30 de cereri pe minut. Cât rulează placa: doar `stare`, `listeaza`, `citeste`.

## 4. `lista-porneste`: de ce are gardă în plus
O listă ajunge la placă. Azi centrul verifică întâi că placa nu e a lui Kronos, ceea ce OS-ul nu știe singur. Deci:
1. unealta cere textul listei și SHA-256 al celei verificate cu `lista-verifica`; altă listă = refuz;
2. pornește doar dacă nu rulează nimic și există cheia `/usb/hub/permite-punte-lista` (o pune Adrian; fără ea lista rămâne pregătită în `/disk/punte`);
3. rămân toate regulile listei: `ore-max`, ceasul de siguranță, cheile plăcii. Puntea nu poate da niciuna din ele.

## 5. Protocolul (MCP, scris de noi după specificația publică)
- Un singur punct, `POST /mcp`, răspuns `application/json`; fluxul SSE nu e obligatoriu [3]. GET / DELETE → 405. `Origin` străin → 403 [3].
- Versiunea 2026-07-28 nu mai are `initialize` și nici sesiuni: `server/discover`, `tools/list`, `tools/call`, cu antetele `MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name` egale cu
  corpul [3][4]. Ce versiune trimite claude.ai azi **nu scrie** în paginile citite, deci facem și drumul vechi (`initialize`, 2025-11-25; pagina lui e de citit înainte de cod).
- Uneltele de citire sunt marcate ca atare; aprobarea fiecărei scrieri o cere claude.ai, nu ne bazăm doar pe ea.

## 6. Ce se vede
Fiecare cerere: ora, unealta, calea, octeții, rezultatul, în `/disk/raport/punte.txt` și în `live/os-agent.md` din hub. Niciodată conținutul, cheia sau adresa.
`punte porneste` / `punte opreste` / `punte stare` din consolă; pe bara de jos se vede că puntea e pornită. **Oprită implicit**: pornește doar cu `punte.cheie` + adresa pe stick.

## 7. Pașii și cine îi face
1. Centrul + Adrian: răspunsurile de mai jos.
2. **OS a:** `mcp/` (crate `no_std`, fără rețea): HTTP + JSON-RPC + uneltele peste un sistem de fișiere de probă; teste pe gazdă, cu cereri stricate.
3. **OS b:** `net/punte.rs`: legătura spre releu, gărzile, jurnalul; QEMU `punte` cu un releu și un client de probă: cheie greșită, cale cu `..`, secret, suprascriere, cereri prea mari.
4. **Laborator:** calea `/mcp` și locul `GET /punte` în releu (și OAuth, la varianta O).
5. Proba cap-coadă pe TUF cu OS-ul în QEMU, din claude.ai, **doar unelte de citire**; apoi `scrie` / `copiaza`; abia apoi workstation-ul; `lista-porneste` ultima.

**Întrebări:** (1) Adrian: la Setări → Conectori → adaugă, apare „API key” la felul de autentificare? (2) Centrul: ajunge scrierea doar sub `/disk/punte`, fără suprascriere?
(3) Adrian: e în regulă că laptopul TUF vede ce trece prin punte? (4) Centrul: garda din §4 (cheia separată pentru pornire) e bună?

**Răspunsurile, toate din 20 dec 2026** (hub, `placa/COADA.md` 09:34 și 09:40, `DECIZII.md` 09:32): (1) în claude.ai apare doar „Server URL”, fără „API key” → **varianta O (OAuth)**, în releul
de pe TUF; cheia în adresă rămâne exclusă (§2: ajunge în jurnale). (2) DA. (3) DA. (4) DA; centrul păstrează regula plăcii. Urmarea: cine intră hotărăște releul, iar `punte.cheie` rămâne între
releu și OS; forma ei se scrie la pasul b, împreună cu laboratorul. Pasul a, partea fără protocol: gata, P6-559.

## Riscuri
- O ușă nouă spre workstation, din internet. Ce o ține: cheia, lista scurtă de dosare, fără ștergeri, pornirea plăcii separat, oprită implicit.
- Anunțul de pornire al listei prin punte nu știe de rulările Kronos din Windows; regula plăcii rămâne la centru.

## Surse
[1] support.claude.com/en/articles/11175166 · [2] claude.com/docs/connectors/building/authentication · [3] modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http ·
[4] modelcontextprotocol.io/specification/2026-07-28/changelog. Citite 17 dec 2026. Forma legăturii: P6-455, README-ul releului. Niciun cod străin.
