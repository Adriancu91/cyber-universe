# Manualul Cyber Universe OS

Facut din paginile de ajutor ale sistemului (fereastra Ajutor, tasta F1). Nu se scrie de mana:
se schimba paginile din `boot/initrd/ajutor/`, apoi se ruleaza `tools/fa-manual.py`.

## Cuprins

- [Actualizarile OS-ului](#actualizari)
- [Agenda si contactele](#agenda)
- [Ajutorul](#ajutor)
- [Arhive](#arhive)
- [Blocarea ecranului](#blocare)
- [Calculatorul](#calculator)
- [Captura de ecran](#captura)
- [Cautarea in fisiere](#cauta)
- [Ceas, calendar si alarme](#ceas)
- [Claude](#claude)
- [Compararea fisierelor si dosarelor](#diferente)
- [Confidentialitate](#confidentialitate)
- [Copii de rezerva](#copii)
- [Descarcari rapide (descarca)](#descarca)
- [Desktopul si bara](#desktop)
- [Despre sistem](#despre)
- [Discuri](#discuri)
- [Dispozitivele si driverele](#dispozitive)
- [Documente (scrisori, rapoarte)](#documente)
- [Drepturile aplicatiilor](#drepturi)
- [E-mailul](#email)
- [Editorul de imagini](#foto)
- [Editorul de text](#editor)
- [Filme](#video)
- [Fisiere](#fisiere)
- [Git: depozitele de cod, fara Windows](#git)
- [GitHub si hub-ul](#github)
- [Harta discului](#harta)
- [Imagini](#imagini)
- [Inregistrarea audio](#inregistrare)
- [Jocuri: 2048, Mine, Sah](#jocuri)
- [Jurnale](#jurnale)
- [Kronos](#kronos)
- [Lansatorul si cautarea globala](#lansator)
- [Magazinul de aplicatii](#magazin)
- [Module (aplicatii instalate)](#module)
- [Monitorul de sistem](#monitor)
- [Mutarea setarilor pe alt calculator](#mutare-setari)
- [Navigatorul text](#web)
- [Navigatorul web](#navigator)
- [Notite](#notite)
- [PDF](#pdf)
- [Prezentarea de imagini](#prezentare)
- [Prezentarile PowerPoint (.pptx)](#diapozitive)
- [Prima pornire](#prima-pornire)
- [Profilul de putere](#putere)
- [Profilul tau](#profil)
- [Reteaua](#retea)
- [Sarcini planificate](#planificate)
- [Seiful](#seif)
- [Setarile](#setari)
- [Stickul e calculatorul tau (acasa, musafir)](#stick-acasa)
- [Sunet: playerul](#player)
- [Tabele (fisiere CSV)](#tabele)
- [Taste si obiceiuri](#taste)
- [Telefon <-> OS (poze si fisiere fara cablu)](#telefon)
- [Tema si marimea textului](#aspect)
- [Terminalul](#terminal)
- [Testeaza calculatorul (test-pc)](#test-pc)
- [Wi-Fi](#wifi)

<a id="actualizari"></a>
## Actualizarile OS-ului

Porneste: `terminal run actualizeaza`  
Cuvinte de cautare: update versiune noua stick repornire semnatura

actualizeaza (in terminal) ia ultima versiune de pe GitHub, verifica fiecare fisier si abia apoi o pune pe stick.  
Daca ceva nu merge, versiunea veche ramane si stickul porneste ca inainte.  
Dupa actualizare, pe bara apare "Repornire necesara". Versiunea de dinainte se pastreaza: Despre sistem > v.  
Setari > Actualizari: reparatiile de securitate singure sau doar anuntate, versiunile mari doar anuntate,  
"Sari" pentru o versiune anuntata.  

![Actualizarile OS-ului](../boot/initrd/ajutor/capturi/actualizari.png)

<a id="agenda"></a>
## Agenda si contactele

Porneste: `agenda`  
Cuvinte de cautare: agenda calendar evenimente intalniri contacte telefon email adrese criptat seif

Evenimente (data, ora daca vrei, ce) si contacte (nume, telefon, e-mail, nota), pe stick,  
in /usb/agenda/agenda.cus, mereu criptate. Cheia sta doar in seif: prima deschidere, cu seiful  
deschis, o face singura. Cu seiful inchis agenda ramane blocata (deschide seiful, apoi Enter).  
Tab sau un clic = Agenda / Contacte. Scrie ca sa cauti in lista; Esc sterge cautarea.  
Ctrl+N = nou (data de azi e deja scrisa), Enter = schimba ce e ales, Del de doua ori = sterge.  
In formular: Tab / sageti = alt camp, Enter = salveaza, Esc = renunta.  
Evenimentele de azi sunt albastre, cele trecute gri.  
Din terminal: agenda azi, agenda lista, agenda adauga 2026-12-24 18:00 Cina,  
agenda contacte [cuvant], agenda contact-nou Ion Pop, 0722 000 111, ion@exemplu.ro  
Fara seif nu exista agenda: fa unul cu seif creeaza. O parola de seif uitata = agenda pierduta.  

![Agenda si contactele](../boot/initrd/ajutor/capturi/agenda.png)

<a id="ajutor"></a>
## Ajutorul

Cuvinte de cautare: manual help pagini subiecte cautare f1

F1 in orice fereastra deschide ajutorul direct la pagina programului din fata.  
ajutor fara nimic deschide fereastra: subiectele in stanga, pagina in dreapta.  
Scrii ca sa cauti (in titluri, cuvinte si text); Sus / Jos alege subiectul;  
Enter porneste programul despre care e pagina; Esc sterge cautarea sau inchide.  
Din terminal: ajutor lista | ajutor <subiect> | ajutor cauta <cuvinte>.  
Subiectul se poate scrie si pe scurt: ajutor fis = Fisiere.  

![Ajutorul](../boot/initrd/ajutor/capturi/ajutor.png)

<a id="arhive"></a>
## Arhive

Porneste: `arhive`  
Cuvinte de cautare: zip tar gz arhiva despachetare impachetare

Deschide si face fisiere .zip, .tar si .tar.gz.  
Fereastra (arhive <arhiva>): lista si butonul "Scoate tot".  
Din terminal: arhive lista <arhiva> | arhive scoate <arhiva> [dosar] | arhive fa <arhiva> <cale>...  
Despachetarea scrie doar intr-un dosar nou (niciodata peste unul existent si niciodata in afara lui).  

![Arhive](../boot/initrd/ajutor/capturi/arhive.png)

<a id="blocare"></a>
## Blocarea ecranului

Porneste: `blocare`  
Cuvinte de cautare: blocare blocheaza ecran lock parola pauza plec siguranta seif inactivitate automat

"Blocheaza ecranul" (din lansator sau meniul Start; in terminal: blocare) ascunde toate ferestrele.  
Programele deschise merg mai departe. Se deblocheaza cu parola seifului: scrii parola, Enter.  
Seiful se inchide la blocare si se deschide din nou cu aceeasi parola. Fara seif nu se poate bloca  
(fa unul din "Seif"). Dupa 3 parole gresite astepti 30 s (apoi tot mai mult).  
Blocare automata: Setari > Sistem > "Blocare automata" (oprit, 5, 10, 15, 30, 60 min fara folosire);  
in terminal: blocare dupa <minute> (0 = niciodata). Pozele de ecran nu vad nimic in spatele blocarii.  

![Blocarea ecranului](../boot/initrd/ajutor/capturi/blocare.png)

<a id="calculator"></a>
## Calculatorul

Porneste: `calculator`  
Cuvinte de cautare: calcul socoteala stiintific conversie unitati matematica

Normal si stiintific in aceeasi fereastra, plus conversii: "5 km in mi", "100 c in f", "1 gib in mb".  
Scrii de la tastatura sau apesi butoanele; Enter sau = calculeaza; ans = ultimul rezultat.  
"deg/rad" schimba unitatea unghiurilor; Esc sterge, inca un Esc inchide.  
Din terminal: calculator <expresie> scrie rezultatul.  

![Calculatorul](../boot/initrd/ajutor/capturi/calculator.png)

<a id="captura"></a>
## Captura de ecran

Porneste: `captura`  
Cuvinte de cautare: screenshot poza ecran fereastra png

Tot ecranul sau fereastra de sus, salvate ca PNG (fara cursor si fara fereastra capturii).  
Fereastra: butoanele "Tot ecranul", "Fereastra" si o intarziere de 3 secunde.  
Fisierele ajung in capturi/captura-NNN.png pe stick; unul existent nu se scrie niciodata peste.  
Din terminal: captura ecran|fereastra [fisier] [--dupa N].  

![Captura de ecran](../boot/initrd/ajutor/capturi/captura.png)

<a id="cauta"></a>
## Cautarea in fisiere

Porneste: `cauta`  
Cuvinte de cautare: gaseste fisier nume continut index cuvinte

Gaseste un fisier dupa nume sau dupa cuvintele din el; rezultatele se schimba la fiecare litera.  
- Nume: prima cautare face un index al stickului si discului (pastrat pana la oprire).  
  Butonul "Index nou" il face din nou.  
- Continut: Tab trece la cautarea in textul fisierelor (txt, md, rs, toml, csv, log, json, html...).  
Diacriticele si literele mari nu conteaza ("craciun" gaseste "Craciun" scris cu diacritice).  
Enter deschide fisierul in programul lui; Dreapta deschide dosarul lui in Fisiere; Esc sterge / inchide.  
Din terminal: cauta nume <cuvinte>, cauta continut <cuvinte>, cauta index.  

![Cautarea in fisiere](../boot/initrd/ajutor/capturi/cauta.png)

<a id="ceas"></a>
## Ceas, calendar si alarme

Porneste: `ceas`  
Cuvinte de cautare: ora data calendar alarma sarbatori trezire

Ora calculatorului cu fusul orar din Setari. Calendarul arata luna, cu ziua de azi si sarbatorile legale.  
Alarmele (config/alarme.txt) suna cat timp fereastra e deschisa.  
Taste: Stanga / Dreapta = luna, t = azi, a = alarma noua, Sus / Jos = alege una, spatiu = pornita / oprita,  
Delete = sterge, n = ora din retea (doar citita si comparata; ceasul nu se schimba),  
Esc = opreste alarma sau inchide.  
Din terminal: ceas acum | calendar [AAAA-LL] | paste AAAA | alarme | alarma HH:MM <text> | sterge N.  

![Ceas, calendar si alarme](../boot/initrd/ajutor/capturi/ceas.png)

<a id="claude"></a>
## Claude

Porneste: `claude-app`  
Cuvinte de cautare: chat intrebare ai asistent agent api

Fereastra Claude: conversatia sus, casuta de scris jos; Enter trimite. Sus / Jos deruleaza, Esc inchide.  
Claude poate citi fisiere; scrierea si comenzile cer intai "Da".  
Din terminal: claude <intrebare>. Cheia e in claude.key (sau in seif); nu se afiseaza niciodata.  
agent: Claude pe calculator cu unelte doar de citire (agent ping, agent cheltuieli, agent <intrebare>).  

![Claude](../boot/initrd/ajutor/capturi/claude.png)

<a id="diferente"></a>
## Compararea fisierelor si dosarelor

Porneste: `diferente`  
Cuvinte de cautare: diferente compara diff fisiere dosare text schimbari versiuni

Doua fisiere text una langa alta: rosu = doar in primul, verde = doar in al doilea,  
galben = rand schimbat. n / p = diferenta urmatoare / precedenta, Sus / Jos / Spatiu = derulare,  
Stanga / Dreapta = lateral. Fisierele binare sunt doar spuse la fel sau diferite.  
Doua dosare: lista cu ce e doar intr-o parte, ce difera si ce e la fel (si in subdosare);  
Enter pe un fisier diferit il deschide, Esc te intoarce la lista.  
Din terminal: diferente --text <a> <b> scrie diferentele ca diff -u (sau lista, la dosare);  
codul de iesire: 0 = la fel, 1 = diferite, 2 = eroare. Fara nimic: diferente intreaba cele doua cai.  
(Comanda mica `compara` a sistemului ramane pentru rapoarte.)  

![Compararea fisierelor si dosarelor](../boot/initrd/ajutor/capturi/diferente.png)

<a id="confidentialitate"></a>
## Confidentialitate

Porneste: `confidentialitate`  
Cuvinte de cautare: acces secrete urme programe refuzuri intimitate

Doar afisare: cine ce are voie si ce urme pastreaza OS-ul. Cinci pagini:  
Programe (drepturile fiecarui program care merge), Secrete (doar numele, niciodata continutul),  
Module, Urme (fisiere temporare, istoricul, conversatiile; f = deschide locul in Fisiere), Refuzuri.  
Tab sau 1-5 = pagina, Sus / Jos = rand, r = citeste din nou, Esc.  
Ca sa retragi un drept: Setari > Aplicatii si drepturi (ajutor drepturi).  

![Confidentialitate](../boot/initrd/ajutor/capturi/confidentialitate.png)

<a id="copii"></a>
## Copii de rezerva

Porneste: `copii`  
Cuvinte de cautare: backup copie rezerva salvare restaurare pune la loc arhiva

Dosarele documente, config, sincron, agenda (si seiful) se copiaza pe stick, in /usb/copii, criptat.  
Fiecare copie e citita inapoi si verificata inainte sa primeasca numele final.  
Se pastreaza ultimele 7 copii, plus una pe saptamana, 4 saptamani; cele vechi merg in cos.  
Nu intra niciodata: firmware/, cheile (*.cheie), github.token, cyber.rw.  
Copiile programate: o data pe zi (ore = ... in config/copii.toml); se opresc din Setari > Pornire.  
Fereastra: Fa o copie acum, Verifica, Pune la loc tot (cere Sigur? inainte). Sus / Jos alege, Esc inchide.  
Din terminal: copii, copii acum, copii verifica <copie>, copii pune-la-loc <copie> [fisier], copii cheie.  
Pe alt calculator: tools/copii-deschide.py <copie> <cheie> face din copie un .tar obisnuit.  
Fara cheie copiile nu se deschid: pastreaz-o si in seif.  

![Copii de rezerva](../boot/initrd/ajutor/capturi/copii.png)

<a id="descarca"></a>
## Descarcari rapide (descarca)

Porneste: `terminal`  
Cuvinte de cautare: descarca download fisier mare viteza reluare intrerupere bucati suma sha256 internet

In terminal: descarca <adresa> [unde] - fisierul se imparte in 4-8 bucati luate deodata  
de pe server, deci merge mai repede. Daca se intrerupe (retea, curent), dai aceeasi  
comanda din nou si continua de unde a ramas; nu se ia nimic de doua ori.  
La final se lipesc bucatile si se arata suma SHA-256. Cu --sha256 <suma sau adresa>  
suma se si verifica: daca nu se potriveste, fisierul se sterge.  
Serverele sunt respectate: cel mult 8 conexiuni, iar daca serverul cere pauza se asteapta.  
Fara alta destinatie, fisierul ajunge in dosarul descarcari/ de pe stick.  

<a id="desktop"></a>
## Desktopul si bara

Porneste: `desktop`  
Cuvinte de cautare: start meniu categorii bara ceas pornire ecran anunt notificare

Desktopul porneste singur. Jos e bara:  
- Start: meniul cu toate programele, pe categorii (Birou, Internet, Imagini si sunet, Kronos si Claude, Sistem, Jocuri, Consola si probe).  
  Clic pe o categorie in stanga, apoi pe program in dreapta. Din tastatura: sageata sus deschide meniul, sagetile aleg, Enter porneste, Esc inchide.  
  Programele care scriu doar text (categoria Consola si probe) se deschid intr-un terminal.  
- Cauta: lansatorul cu cautare. La fel daca scrii o litera direct pe desktop.  
- Dreapta: profilul de putere si ceasul (cu fusul orar din Setari).  
Culorile (intunecat / luminos) si marimea literelor se aleg in Setari > Aspect (vezi: ajutor aspect).  
Anunturile de pe bara (clic pe ele):  
- rosu "... a cazut": un program s-a oprit singur; raportul e in Jurnale. Clic = ascunde.  
- rosu "... a fost oprit": o aplicatie a incercat ceva ce nu are voie. Clic = Setari > Aplicatii si drepturi.  
- "Repornire necesara": pe stick e o versiune noua a OS-ului.  
- "Versiune noua": anuntata de verificarea zilnica. Clic = Setari > Actualizari.  
Daca exista un seif inchis, la pornire apare fereastra lui de parola (vezi: ajutor seif).  
Esc pe desktop il inchide (ecranul revine la consola text).  

![Desktopul si bara](../boot/initrd/ajutor/capturi/desktop.png)

<a id="despre"></a>
## Despre sistem

Porneste: `despre`  
Cuvinte de cautare: versiune hardware procesor memorie calculator revenire versiunea veche

Versiunea OS-ului si hardware-ul exact: modelul, procesorul, memoria, ecranul, placile, discurile, temperatura.  
Fara numere de serie sau adrese de retea, ca o captura sa se poata trimite.  
s = salveaza textul in raport/despre-sistem.txt, f = citeste din nou, q = iesire.  
v de doua ori = "Versiunea anterioara": porneste versiunea pastrata in boot/vechi  
(refuzat cat placa poate fi ocupata).  

![Despre sistem](../boot/initrd/ajutor/capturi/despre.png)

<a id="discuri"></a>
## Discuri

Porneste: `discuri`  
Cuvinte de cautare: disc partitii spatiu sanatate smart nvme sata stick

Discurile vazute de OS, doar citire: modelul, marimea, partitiile, cat e de plin fiecare  
si sanatatea spusa de disc (bun / atentie / rau). Pe niciun disc nu se scrie nimic.  
Sus / Jos sau clic = discul, r = intreaba din nou de sanatate, Esc inchide.  
Din terminal: discuri lista, discuri sanatate <n>.  

![Discuri](../boot/initrd/ajutor/capturi/discuri.png)

<a id="dispozitive"></a>
## Dispozitivele si driverele

Porneste: `dispozitive`  
Cuvinte de cautare: hardware drivere driver pci usb placa controler gestionar periferice device manager

Arata tot ce e in calculator, pe trei file: PCI (placile si controlerele), USB (ce e conectat)  
si Drivere (ce driver merge pentru fiecare). Doar citire: nu schimba nimic.  
Stare: "pornit" = driverul nostru il foloseste; "nepornit" = avem driver, dar nu l-a pornit  
(de exemplu placa de sunet pe un calculator adevarat); "fara driver" = nu avem inca unul.  
Placa video: imaginea vine prin firmware (UEFI), fara driver propriu.  
Taste: Tab sau 1 2 3 = alta fila, Sus/Jos = alt rand, s = salveaza raportul in raport/dispozitive.txt  
(pe stick, sau pe disc), f = citeste din nou, q = iesire. Din terminal: lspci, lsusb, hw lista.  

![Dispozitivele si driverele](../boot/initrd/ajutor/capturi/dispozitive.png)

<a id="documente"></a>
## Documente (scrisori, rapoarte)

Porneste: `documente`  
Cuvinte de cautare: document scrisoare raport word titlu subtitlu lista aldin export text office redactare suita sdoc docx

Un document nou se face in /usb/documente (document.md, document-2.md...); documente <fisier.md> deschide unul.  
Scrii normal; Enter = paragraf nou. Butoanele de sus (sau Ctrl+T) aleg felul paragrafului:  
Titlu, Subtitlu, Text, Lista (cu puncte), 1. Lista (numerotata). Intr-o lista Enter face punctul urmator;  
Enter pe un punct gol inchide lista. Aldin (Ctrl+B) porneste / opreste literele groase pentru ce scrii.  
Salveaza (Ctrl+S) pastreaza documentul; Export text (Ctrl+E) face langa el un .txt simplu, bun de trimis.  
Esc inchide; daca ceva nu e salvat, intreaba o data. Fisierul e Markdown, se poate citi si in Editor.  

Documentele suitei office (.sdoc) se deschid tot aici: documente <fisier.sdoc>. Se scriu textul, titlurile si  
aldinul; celelalte parti (tabele, poze, liste, cuprinsul, textul cu alte stiluri) se vad cu gri si se pastreaza  
neschimbate la salvare. Un fisier care nu e document al suitei nu se deschide, ca sa nu fie scris peste.  
Documentele Word (.docx) la fel: documente <fisier.docx>. Paragrafele simple se scriu; tabelele, campurile,  
pozele si paragrafele cu mai multe feluri de litera se vad cu gri si raman exact cum erau, ca si restul fisierului.  
Proba fara pierderi: documente --verifica <fisier.sdoc sau .docx> (deschide, salveaza in memorie si compara).  

![Documente (scrisori, rapoarte)](../boot/initrd/ajutor/capturi/documente.png)

<a id="drepturi"></a>
## Drepturile aplicatiilor

Porneste: `settings drepturi`  
Cuvinte de cautare: permisiuni acces retragere refuz internet fisiere aplicatii

Fiecare aplicatie instalata are voie doar la ce ai aprobat (internetul, un dosar, sunetul...).  
Restul e ascuns sau refuzat. Isi tine mereu datele in dosarul ei.  
La instalare alegi Permite sau Anuleaza. O actualizare care cere mai mult merge cu drepturile vechi pana aprobi.  
Prima data cand o aplicatie e oprita, pe bara apare un anunt rosu; clic = panoul de mai jos.  
Setari > "Aplicatii si drepturi": ce cere si ce are fiecare aplicatie, ultimele refuzuri;  
Retrage = scoate un drept, Permite tot = le da inapoi. Aplicatia care merge deja le pastreaza pana se opreste.  

![Drepturile aplicatiilor](../boot/initrd/ajutor/capturi/drepturi.png)

<a id="email"></a>
## E-mailul

Porneste: `email`  
Cuvinte de cautare: email e-mail posta mail scrisoare scrisori imap smtp atasament gmail outlook yahoo dosar dosare cauta cautare arhiva proba

Citeste scrisorile din casuta postala (IMAP) si trimite scrisori (SMTP), cu atasamente. Legatura e mereu  
criptata (TLS 1.3, cu certificatul serverului verificat); fara criptare nu merge.  
Fereastra: "email" fara alte cuvinte. Lista scrisorilor (Enter sau un clic deschide una; Ctrl+N scrie;  
Ctrl+L reincarca; Ctrl+F cauta; Ctrl+D dosarele), scrisoarea (Ctrl+R raspunde; Ctrl+S salveaza atasamentele in primite/; Ctrl+E o salveaza  
ca email/scrisoare-N.eml; Esc inapoi), scrierea (Catre, Subiect, Atasamente = cai separate prin virgula, textul;  
Tab trece la campul urmator; Ctrl+T trimite; Esc de doua ori renunta, iar ciorna ramane in email/ciorne/).  
Ciornele: in lista, Ctrl+O arata ciornele pastrate (cea mai noua sus); Enter o deschide si scrii mai departe.  
Dupa trimitere, fisierul ciornei trece in email/ciorne/trimise; daca o lasi iar cu Esc, cea veche trece in  
email/ciorne/vechi. Nu se sterge nimic. In terminal: email ciorne. O ciorna pleaca din contul din care a fost scrisa.  
Atasamentele unei scrisori redirectionate nu raman in ciorna: fereastra scrie cu rosu care lipsesc.  
In scrisoarea deschisa, tastele 1-9 deschid atasamentul cu acel numar in programul lui (poze, PDF, tabele...);  
copia lui ramane in email/deschise. Un clic pe randul atasamentului face la fel (si dupa al noualea).  
Un program primit nu se deschide de aici, orice nume ar avea (Ctrl+S il salveaza).  
Un fisier .eml se deschide din Fisiere (sau "email <fisier.eml>"), fara cont.  
Din terminal:  
  email cont                       contul folosit (parola nu se arata niciodata)  
  email lista [n]                  ultimele n scrisori (20 daca nu spui)  
  email citeste <nr>               o scrisoare: de la, catre, data, subiect, text, atasamente  
  email citeste <fisier.eml>       o scrisoare salvata pe disc  
  email atasamente <nr> <dosar>    salveaza atasamentele (nu scrie peste fisiere care exista)  
  email salveaza <nr> <fisier.eml> salveaza scrisoarea intreaga  
  email trimite <catre> <subiect> <fisier-text> [atasament...]   (mai multi destinatari: a@x.ro,b@y.ro)  
  email dosare                     dosarele contului (Trimise, Arhiva, ...)  
  email cauta <text>               scrisorile care au textul (in antete sau in text; mari / mici nu conteaza)  
  email necitite [n]               doar scrisorile necitite din tot dosarul (cele mai noi n, 20 daca lipseste)  
  email cu-stea [n]                doar scrisorile cu stea  
  email dosar <nume> <comanda>     o comanda de mai sus in alt dosar, de ex.: email dosar Arhivă lista  
  email noi                        ce a venit in INBOX de la ultima privire; vestea apare pe bara de jos  
  email sterge <nr>                muta scrisoarea in Cos (de acolo o poti aduce inapoi: email dosar Coș muta <nr> INBOX)  
  email muta <nr> <dosar>          muta scrisoarea in alt dosar, de ex.: email muta 3 Arhivă  
  email necitita <nr>              pune la loc semnul "necitita" (email citita <nr> il scoate)  
  email redirectioneaza <nr> <catre> [fisier-text]   trimite scrisoarea altcuiva, cu atasamentele ei  
  email conturi                    conturile puse pe stick  
  email contul <nume> <comanda>    o comanda cu alt cont, de ex.: email contul birou lista  
  email contul <nume>              fereastra, direct pe contul acela  
  email adrese [text]              agenda de adrese (toate, sau cele care se potrivesc cu textul)  
  email adrese adauga <adresa>     pune o adresa in agenda, de ex.: email adrese adauga "Ana Pop <ana@exemplu.ro>"  
  email proba [secunde]            proba contului: citeste, trimite o scrisoare cu un cod catre tine si o  
                                   asteapta inapoi (120 s daca nu spui); la capat "EMAIL PROBA: TRECE" sau "PICA la pasul N".  
                                   Nu arata adrese sau subiecte si nu sterge nimic; scrisoarea de proba ramane in INBOX.  
In fereastra: Delete = in Cos, Ctrl+M = muta (alegi dosarul, Enter), pe scrisoarea deschisa sau cea aleasa din lista.  
Scrisorile necitite au un punct albastru si scris ingrosat (in terminal: * inaintea numarului). Cand deschizi o  
scrisoare, devine citita si pe server (o vezi citita si pe telefon); Ctrl+U o face iar necitita, sau citita.  
In scrisoarea deschisa: Ctrl+R raspunde celui care a scris, Ctrl+A raspunde tuturor (fara tine, fara dubluri),  
Ctrl+G o redirectioneaza (scrii destinatarul; atasamentele ei merg si ele, plus ce mai adaugi).  
Agenda de adrese: fiecare om caruia ii scrii intra singur in agenda (in email/adrese.txt, pe stick). Cand scrii la  
"Catre" primele litere ale numelui sau ale adresei, apare lista celor potriviti: Jos / Sus alegi, Tab sau Enter il  
pune (sau un clic pe el), Esc ascunde lista. O adresa scrisa intreaga ramane cum ai scris-o. Diacriticele nu  
conteaza ("s" gaseste si "Stefan" scris cu S-virgula).  
Contul se scrie pe stick, in /usb/email.conf, cate un rand "nume = valoare":  
  imap = imap.gmail.com         smtp = smtp.gmail.com  
  utilizator = eu@gmail.com     nume = Numele Meu  
Dupa trimitere, o copie a scrisorii ramane in dosarul de trimise al contului (cel marcat de server; altul cu  
"trimise = <dosar>", niciuna cu "trimise = nu"). La Gmail si Outlook copia o face serverul singur.  
Steaua: o scrisoare importanta primeste o stea cu Ctrl+I (in lista sau deschisa); Ctrl+I din nou o ia. Steaua  
ramane pe server, deci o vezi si pe telefon. In terminal: email stea <nr>, email fara-stea <nr>; lista scrie [stea].  
O scrisoare cu fisiere atasate are in lista o agrafa (in terminal: [atasamente] la capatul randului).  
Filtrul: in fereastra, Ctrl+T arata doar necititele, inca o data doar cele cu stea, inca o data iar toate; Esc  
inapoi la toata lista. Serverul cauta in tot dosarul, nu doar in cele mai noi 50. Merge si impreuna cu Ctrl+F.  
Mai multe deodata: in lista, Spatiu alege scrisoarea (si trece la urmatoarea), Ctrl+A le alege pe toate. Apoi  
Del, Ctrl+M, Ctrl+U sau Ctrl+I lucreaza pe toate cele alese. Esc renunta la alegere.  
Atasamentele se aleg dintr-o lista: in campul Atasamente apar fisierele de pe stick (apoi din dosarul ultimului  
fisier luat). Jos / Sus alege, Enter ia fisierul sau deschide dosarul, ".." urca un dosar, literele scrise  
strang lista, Esc o ascunde. Calea se poate scrie si de mana; una cu virgula, intre ghilimele. Fisierul cu  
parola contului nu apare si nu se trimite.  
Semnatura: "semnatura = Numele Meu\nTelefonul meu" in cont (\n = rand nou), sau "semnatura = /usb/semnatura.txt"  
(un fisier text, cel mult 12 randuri). Scrisorile noi, raspunsurile si redirectionarile incep cu ea sub "-- ";  
o poti sterge inainte sa trimiti. "email trimite" o pune la sfarsit, afara de textele care au deja una.  
Scrisorile noi: cu "verifica = 10" in cont, OS-ul se uita singur la 10 minute (de la pornire) si pune vestea  
pe bara de jos ("E-mail: scrisoare noua de la ..."); un clic pe ea deschide e-mailul. Vestea pleaca si cand  
deschizi lista scrisorilor. Fara "verifica", nu se uita singur.  
Mai multe conturi: fiecare cont in plus e alt fisier, /usb/email-<nume>.conf (nume cu litere mici, cifre si -), cu  
parola in /usb/email-<nume>.parola. In fereastra, Ctrl+K trece la contul urmator. Veghea se uita la toate conturile  
care au "verifica"; vestea de pe bara spune contul, de ex. "(birou) scrisoare noua de la ...".  
Parola sta in /usb/email.parola (un singur rand). La Gmail, Outlook si Yahoo trebuie o "parola de aplicatie",  
facuta din contul tau de pe site; parola obisnuita nu merge.  
Ce nu face: golirea Cosului (se face pe site-ul contului; nimic nu se pierde din OS); porturile fara criptare de la  
inceput (143 / 587).  

<a id="foto"></a>
## Editorul de imagini

Porneste: `foto`  
Cuvinte de cautare: foto editor imagini poze decupare rotire marime luminozitate gri png

Deschide o poza PNG, JPEG sau BMP si o salveaza, modificata, ca PNG nou langa ea  
(nume-editat.png); originalul ramane neatins.  
r / l = roteste un sfert la dreapta / stanga, h = in oglinda, v = rasturnata, g = gri,  
+ / - = mai multa / mai putina lumina.  
c = decupare: sagetile muta coltul, Tab sau un clic = celalalt colt, Enter = taie, Esc = renunta.  
z = marime: sus / jos = 10%, stanga / dreapta = 1%, Enter = aplica (5% ... 400%).  
u sau Ctrl+Z = anuleaza ultimul pas (ultimii 4), s sau Ctrl+S = salveaza, Esc = inchide  
(de doua ori daca nu ai salvat). Butoanele de jos fac acelasi lucru.  
Din Imagini: tasta e deschide poza curenta in editor.  
Din terminal, fara fereastra: foto <poza> -o <iesire.png> <pasi>, de exemplu  
foto /usb/poze/a.jpg -o /usb/poze/mic.png marime 50% dreapta lumina 20 decupeaza 0 0 100 80  
Pasi: dreapta, stanga, oglinda, rastoarna, gri, lumina N, decupeaza X Y L I, marime L I sau N%.  

![Editorul de imagini](../boot/initrd/ajutor/capturi/foto.png)

<a id="editor"></a>
## Editorul de text

Porneste: `editor`  
Cuvinte de cautare: text scriere fisier salvare cautare inlocuire tab rust markdown python toml json cod proiect arbore diferente rezumat anulare selectie copiere lipire indentare

editor [fisier...] deschide fiecare fisier intr-un tab (unul care lipseste e nou).  
Taste: Ctrl+S salveaza (cere un nume pentru un fisier nou), Ctrl+O deschide, Ctrl+N tab nou,  
Ctrl+T tab-ul urmator, Ctrl+W inchide tab-ul, Ctrl+F cauta (Enter = urmatorul),  
Ctrl+H inlocuieste (Enter = urmatorul, Ctrl+A = toate), Ctrl+G du-te la randul...,  
Ctrl+R rezumatul fisierului salvat cu Kronos (fereastra lui), Ctrl+Q iesire (de doua ori daca ceva nu e salvat).  
Culori pentru Rust, Python, Markdown, TOML si JSON. Fisiere UTF-8, cel mult 1 MiB.  
Ctrl+Z anuleaza (un cuvant odata), Ctrl+Y reface. Ctrl+K incepe selectia la cursor (sagetile sau un clic o intind,  
Esc o anuleaza), Ctrl+A selecteaza tot. Ctrl+C / Ctrl+X copiaza / taie selectia (fara selectie: randul intreg),  
Ctrl+V lipeste peste ea; ce scrii inlocuieste selectia. Tab cu selectie muta randurile la dreapta, Ctrl+U la stanga.  
Enter pastreaza indentarea (4 spatii in plus dupa { ( [ si dupa : in Python); perechea parantezei de la cursor e verde.  
Pentru cod: Ctrl+B arborele proiectului (Dreapta/Stanga deschide si inchide un dosar, Enter deschide fisierul),  
Ctrl+E cauta in toate fisierele proiectului (Enter deschide fisierul la randul gasit),  
Ctrl+D arata ce s-a schimbat fata de fisierul salvat (randurile scoase cu rosu, cele noi cu verde).  
Proiectul e dosarul de deasupra care are Cargo.toml, pyproject.toml, setup.py, .git sau .proiect;  
altfel dosarul fisierului.  
Deschide si Salveaza ca arata lista dosarului: Tab trece intre stick si disc, Sus/Jos alege,  
Enter intra in dosar sau deschide; inceputul numelui scris alege randul; .. urca un dosar.  
Cand salvezi peste un fisier, varianta lui de dinainte merge in cos (.cos/editor pe stick sau pe disc).  
Salveaza ca peste alt fisier care exista cere Enter de doua ori.  

![Editorul de text](../boot/initrd/ajutor/capturi/editor.png)

<a id="video"></a>
## Filme

Porneste: `video`  
Cuvinte de cautare: film avi mjpeg video

Reda filme AVI cu imagini Motion JPEG si sunet PCM. Sunetul tine ritmul; cadrele intarziate se sar.  
Taste: spatiu = reda / pauza, Stanga / Dreapta = 5 s, Esc = iesire.  
Din terminal: video info <fisier>, video cadru <fisier> <N> <iesire.png>.  

![Filme](../boot/initrd/ajutor/capturi/video.png)

<a id="fisiere"></a>
## Fisiere

Porneste: `files`  
Cuvinte de cautare: dosare stick disc copiere lipire stergere redenumire cos gunoi explorer

Rasfoiesti dosarele, deschizi, copiezi, lipesti, stergi, faci un dosar, redenumesti.  
Butonul "Stick" duce la /usb; orice schimbare pe stick se scrie imediat (il poti scoate).  
Taste: Enter = deschide, Backspace = un dosar mai sus, j / k = urmatorul / precedentul,  
c = copiaza, v = lipeste, s = sterge (un dosar plin: s inca o data), n = dosar nou,  
r = redenumeste (scrii numele, Enter; Esc renunta), u = stickul, q = iesire.  
Fisierele se deschid dupa tip: poze in Imagini, PDF, sunete in Player, filme in Video,  
arhive in Arhive, pachete .cum in Module (cu intrebarea Permite / Anuleaza), restul in Editor.  
Ce stergi de pe stick ajunge in cos (/usb/.cos); din Setari > Fisiere > Cosul de gunoi il poti repune.  
Scrierea merge doar pe discurile marcate cu fisierul cyber.rw (niciodata pe discurile calculatorului).  

![Fisiere](../boot/initrd/ajutor/capturi/fisiere.png)

<a id="git"></a>
## Git: depozitele de cod, fara Windows

Porneste: `git`  
Cuvinte de cautare: git depozit commit status diff istorie ramuri versiuni cod proiecte clone pull push github

Lucrezi cu un depozit Git obisnuit (dosarul .git), acelasi pe stick, pe TUF si pe Windows.  
Depozitele stau in /usb/proiecte/<nume>/; cu unul singur acolo, git il gaseste singur,  
altfel spui dosarul: git -C /usb/proiecte/<nume> <comanda>.  
  git status          ce s-a schimbat: pregatit pentru commit, schimbat, sters, neurmarit  
  git diff [fisier]   diferentele fata de index (ca git diff)  
  git adauga <fisier|dosar|.>   pune schimbarile in index (fisierele din .gitignore raman afara)  
  git commit -m "mesaj"         salveaza indexul ca un commit pe ramura curenta  
  git log [-n N] [--scurt]      istoria, cele mai noi sus; git show <commit>; git ramuri  
  git init <dosar>              un depozit nou, ramura main  
  git ramura-noua os/<nume>     o ramura noua la commit-ul curent; treci pe ea  
Autorul commit-urilor vine din setari: git_autor = "Nume <email>" (il scrie Adrian).  
Cu reteaua (doar https://, certificatul verificat):  
  git clone <https://github.com/...> [dosar]   copia depozitului (fara dosar: /usb/proiecte/<nume>)  
  git fetch           ramurile de pe server in origin/<ramura>  
  git pull            ia ce e nou pe ramura curenta, doar inainte (fast-forward); refuza daca  
                      ai schimbari nesalvate sau daca ramurile s-au despartit (uneste pe TUF)  
  git push [ramura]   arata ce ar trimite; git push [ramura] --da trimite. Doar ramurile permise  
                      (os/* implicit), niciodata main / master, niciodata force.  
Tokenul: /usb/git.token, pus in seif (un token separat, doar pentru Git). Lista permisa:  
/usb/config/git.conf (ramuri = os/* wip/*, depozite = https://github.com/Adriancu91/).  
Fiecare push reusit se noteaza in .git/push-jurnal.txt al depozitului.  
Fara unire, rebase sau stash: le faci pe TUF / Windows.  

<a id="github"></a>
## GitHub si hub-ul

Porneste: `terminal`  
Cuvinte de cautare: trimite ia rapoarte hub token depozit

gh-trimite <fisier> <proprietar/depozit> <cale> [mesaj] pune un fisier pe GitHub.  
gh-trimite --rapoarte trimite in hub rapoartele noi din /usb/raport.  
gh-ia <proprietar/depozit> <cale> <fisier> ia un fisier; gh-ia --hub comenzi | stare | decizii citeste hub-ul.  
Tokenul e in github.token (sau in seif) si nu se afiseaza niciodata.  

<a id="harta"></a>
## Harta discului

Porneste: `harta`  
Cuvinte de cautare: spatiu ocupat liber plin dosare mari

Unde s-a dus spatiul de pe stick sau disc: dosarul curent, cele mai mari primele, cu bare si procente.  
Enter sau clic = intra in dosar, Backspace = inapoi, f = deschide dosarul in Fisiere, Esc inchide.  
Din terminal: harta <dosar>.  

![Harta discului](../boot/initrd/ajutor/capturi/harta.png)

<a id="imagini"></a>
## Imagini

Porneste: `imagini`  
Cuvinte de cautare: poze fotografii png jpg jpeg bmp marire rotire

Deschide PNG, JPEG si BMP. n / p (sau butoanele) = poza urmatoare / precedenta din dosar; f = prezentare; e = editor de imagini.  
+ si - maresc / micsoreaza, 0 = toata poza, 1 = 100 %, sagetile muta o poza marita,  
r = roteste un sfert spre dreapta, Esc inchide.  
Din terminal: imagini <fisier>; fara fisier, prima poza de pe stick.  

![Imagini](../boot/initrd/ajutor/capturi/imagini.png)

<a id="inregistrare"></a>
## Inregistrarea audio

Porneste: `inregistrare`  
Cuvinte de cautare: inregistrare audio microfon sunet voce wav reportofon

Inregistreaza de la microfonul placii de sunet (sau de la intrarea de linie) intr-un fisier WAV  
(48 kHz, 16 biti, stereo), in inregistrari/inregistrare-NNN.wav pe stick.  
Spatiu, Enter sau un clic = porneste / opreste; Esc = inchide (salveaza ce inregistra).  
Bara de nivel arata cel mai tare sunet din ultima zecime de secunda. Cel mult 10 minute.  
Din terminal: inregistrare <secunde> [fisier.wav], de exemplu inregistrare 5  
Fisierul se asculta cu player. Doar programele sistemului pot inregistra; modulele instalate nu.  
Deocamdata incercat doar in masina virtuala (QEMU); pe laptop vine dupa verificarea placii.  

![Inregistrarea audio](../boot/initrd/ajutor/capturi/inregistrare.png)

<a id="jocuri"></a>
## Jocuri: 2048, Mine, Sah

Porneste: `lansator joc`  
Cuvinte de cautare: joc jocuri 2048 mine minesweeper sah chess distractie puzzle

Trei jocuri mici, din lansator (scrie "joc"):  
- 2048: sagetile (sau butoanele de sub tabla) muta toate piesele; doua piese egale  
  care se ating devin una, cu suma lor. Tinta: piesa 2048. N = joc nou.  
- Mine: clic pe un patrat il descopera; un numar spune cate mine il ating. F (sau  
  butonul "Steag") pune un steag pe unde crezi ca e o mina. Primul patrat nu are  
  niciodata mina. 1 = tabla mica (9 x 9), 2 = mare (16 x 16).  
- Sah: tu ai albele. Clic pe o piesa, apoi pe patrat (punctele arata unde poate  
  merge), sau scrie mutarea ("e2e4") si Enter. Calculatorul e slab: vede doar 2  
  semimutari (1, 2, 3 schimba asta). U = inapoi, N = joc nou.  
Esc inchide fiecare joc.  

![Jocuri: 2048, Mine, Sah](../boot/initrd/ajutor/capturi/jocuri.png)

<a id="jurnale"></a>
## Jurnale

Porneste: `jurnale`  
Cuvinte de cautare: log erori rapoarte evenimente panica

Jurnalul sistemului si rapoartele de pe stick (testele, jurnalele placii care raman dupa o panica).  
Butoane / taste: Sistem (1), Rapoarte (2; Enter deschide unul, Backspace inapoi),  
Nivel (l: toate / avertismente si erori / doar erori), Modul (m: net, gpu, usb...),  
Cauta (/: scrii un cuvant, Enter il pastreaza, Esc il sterge), Reia (f).  
j / k sau sagetile = un rand, J / K = o pagina, Home / End, q = iesire.  

![Jurnale](../boot/initrd/ajutor/capturi/jurnale.png)

<a id="kronos"></a>
## Kronos

Porneste: `kronos-chat`  
Cuvinte de cautare: model limbaj ai inteligenta text continuare chat conversatie intrebare rezumat rezuma document pdf intreaba

Modelul Kronos al proiectului, rulat pe procesor.  
Fereastra de conversatie: scrii intrebarea jos si apesi Enter; raspunsul apare in stanga.  
Conversatia se tine in /usb/kronos/conversatie.txt (aceeasi ca la kronos --conversatie).  
Sterge conversatia cere Sigur? si muta istoricul deoparte (conversatie-vechi-1.txt), nu il pierde.  
Modelul doar continua text: raspunsul poate fi fara legatura. Esc inchide fereastra.  
Din terminal: kronos <text> continua textul si arata cate simboluri pe secunda.  
Intrebare rapida din terminal: kronos intreaba "<intrebare>" raspunde pe procesor, fara placa video; schimbul ramane in istoric.  
Optiuni: --model <cale> (implicit kronos_513_q8_0.kgr din /usb/kronos), --n <simboluri>.  
Rezumatul unui document: Ctrl+R in editor (fisierul salvat) sau k in cititorul PDF.  
Fereastra arata doua parti: Pe scurt = ce scrie Kronos (doar inceputul documentului incape in model),  
si Frazele cheie = cele mai importante fraze, luate chiar din text (fara model, din tot documentul).  
s = salveaza rezumatul langa document (<nume>-rezumat.txt). Din terminal: kronos --rezuma <fisier>.  
Chatul cu Kronos e si in panoul de pe TUF (fila Kronos).  

![Kronos](../boot/initrd/ajutor/capturi/kronos.png)

<a id="lansator"></a>
## Lansatorul si cautarea globala

Porneste: `lansator`  
Cuvinte de cautare: pornire programe cautare globala start aplicatii setari manual fisiere gaseste

Scrii cateva litere si lansatorul cauta peste tot, intr-un singur loc:  
- programele (dupa nume, titlu sau la ce folosesc: "proces" gaseste Monitorul);  
- setarile (Enter deschide Setarile la randul gasit: "aranjament" gaseste Tastatura);  
- paginile acestui manual (Enter deschide Ajutorul la pagina gasita);  
- fisierele si dosarele al caror nume se potriveste (Enter deschide fisierul cu  
  programul lui, dosarul in Fisiere). Lista de nume o face Cautarea, o data pe sesiune.  
Ultimul rand cauta textul si in continutul fisierelor (la fel ca tasta Tab).  
Sus / Jos aleg; un clic deschide; Esc inchide.  
Din terminal: lansator <text> porneste cu textul deja scris.  

![Lansatorul si cautarea globala](../boot/initrd/ajutor/capturi/lansator.png)

<a id="magazin"></a>
## Magazinul de aplicatii

Porneste: `magazin`  
Cuvinte de cautare: aplicatii instalare catalog actualizare descarcare inapoi versiune veche revenire

Aplicatiile din catalogul semnat al proiectului, pe categorii; instalare, actualizare, stergere.  
Catalogul si pachetele se folosesc doar daca semnatura e buna. Inainte de "Sigur?" vezi drepturile cerute.  
Din terminal: magazin lista | cauta <cuvinte> | instaleaza <nume> | actualizari | actualizeaza <nume>|tot  
| sterge <nume> | aproba <nume> | fisier <cale.cum>.  
La actualizare, versiunea de dinainte a aplicatiei se pastreaza (doua versiuni in total): magazin inapoi <nume>  
o pune la loc, iar a doua oara revine la cea noua; datele aplicatiei raman. Tot asa: mod inapoi <nume> in terminal.  

![Magazinul de aplicatii](../boot/initrd/ajutor/capturi/magazin.png)

<a id="module"></a>
## Module (aplicatii instalate)

Porneste: `modules`  
Cuvinte de cautare: pachete instalare cum aplicatii pornire oprire stergere

Modulele instalate (porneste, opreste, sterge) si pachetele din /disk/pachete (instaleaza).  
Clic pe un rand, apoi un buton de sus; q sau Esc inchide.  
Instalarea intreaba intai: arata ce va putea face aplicatia, in cuvinte simple,  
cu "Permite" (Enter) si "Anuleaza" (Esc). Un pachet .cum deschis din Fisiere pune aceeasi intrebare.  
Din terminal (shell): mod list, mod install <cale.cum>, mod aproba <nume>, mod drepturi <nume>.  

![Module (aplicatii instalate)](../boot/initrd/ajutor/capturi/module.png)

<a id="monitor"></a>
## Monitorul de sistem

Porneste: `monitor`  
Cuvinte de cautare: procese procesor memorie task manager oprire program temperatura istoric grafic 24 ore

Memoria, procesorul si programele care merg, la fiecare secunda, cu grafice pe ultimele 60 de secunde.  
Clic pe un program, apoi o (sau butonul Opreste) = il opreste. q sau Esc inchide.  
i (sau butonul 24 h) arata temperatura procesorului si memoria pe ultimele 24 de ore.  
Sistemul le noteaza singur o data pe minut, si cand monitorul e inchis; o copie sta in /disk/config/istoric-sistem.txt,  
asa ca ziua se pastreaza si dupa o repornire. In masina virtuala nu exista senzor de temperatura.  

![Monitorul de sistem](../boot/initrd/ajutor/capturi/monitor.png)

<a id="mutare-setari"></a>
## Mutarea setarilor pe alt calculator

Porneste: `settings importa`  
Cuvinte de cautare: export import exporta importa setari mutare alt calculator copie transfer verificare

Toate setarile (fusul orar, tastatura, tema, profilul cu poza lui...) intra intr-un singur  
fisier, setari-cyber.txt, pe stick. Il duci pe celalalt calculator si il iei de acolo.  
- Setari > Fisiere > Exporta setarile: face fisierul.  
- Setari > Fisiere > Importa setarile: prima apasare verifica fisierul si spune cate  
  setari se schimba; a doua ("Sigur?") le ia. Setarile vechi raman ca  
  settings.toml.inainte-import, langa cele noi.  
Fisierul are o semnatura de verificare (SHA-256): daca e stricat sau schimbat de mana,  
importul e refuzat si nu se schimba nimic. Parolele, cheile si tokenurile nu intra  
niciodata in fisier (raman in seiful calculatorului lor).  
Din terminal: settings export [cale], settings verifica <cale>, settings import <cale>.  

![Mutarea setarilor pe alt calculator](../boot/initrd/ajutor/capturi/mutare-setari.png)

<a id="web"></a>
## Navigatorul text

Porneste: `web`  
Cuvinte de cautare: internet pagina site browser https legaturi

Navigator de text: titlul, paragrafele, listele, tabelele si legaturile numerotate [N].  
Paginile facute de JavaScript nu se vad (deocamdata pagini simple si documentatie).  
Din terminal: web <adresa> | web <N> (legatura N) | web --pagina <P> | web --legaturi  
| web --imagini | web --imagine <N>.  

![Navigatorul text](../boot/initrd/ajutor/capturi/web.png)

<a id="navigator"></a>
## Navigatorul web

Porneste: `navigator`  
Cuvinte de cautare: internet pagina site browser https legaturi semne favorite descarcari primite formular cautare file tab culori tabel

Scrie adresa sus si apasa Enter. Butoanele: < inapoi, > inainte, Reincarca, Acasa, Semn (pune pagina la semne).  
Tab trece prin legaturi, campuri si butoane; Enter deschide legatura sau trimite formularul.  
Ctrl+L = bara de adrese, Ctrl+D = semn, Backspace = inapoi. Pagina Acasa arata semnele tale.  
File: cel mult 6, pe banda de sub adresa. Ctrl+T = fila noua, Ctrl+W = inchide fila,  
Ctrl+J / Ctrl+K = fila urmatoare / anterioara. Clic pe fila o arata, clic pe x o inchide, + deschide una noua.  
Clic dreapta pe o legatura o deschide intr-o fila noua.  
Clic pe o legatura o deschide; clic pe un camp scrie in el (Enter trimite formularul); clic pe buton trimite.  
Paginile se deseneaza cu motorul nostru: HTML5, foile de stil ale paginii (si cele legate), litere de marimi  
diferite (fontul Go), float-uri, pozitionare, tabele, liste si imaginile la locul lor.  
Paginile foarte moderne (flexbox, grid, JavaScript) se vad deocamdata simplificat: le aduc treptele urmatoare.  
Doar HTTPS cu certificat verificat (sau HTTP simplu); nu exista "continua oricum".  
Fara JavaScript si fara parole salvate. Deocamdata nu foloseste cookie-uri (nici in memorie).  
Descarcarile merg in /usb/primite (sau /disk/primite), cel mult 16 MiB,  
nu pornesc singure si sunt notate in .de-pe-internet.txt ca venite de pe internet.  
Din terminal ramane si comanda text: web <adresa> (vezi pagina "Navigatorul text").  

![Navigatorul web](../boot/initrd/ajutor/capturi/navigator.png)

<a id="notite"></a>
## Notite

Porneste: `notite`  
Cuvinte de cautare: note lista bifat sarcini markdown

Text si liste de bifat, salvate singure ca fisiere mici in notite/ pe stick.  
Stanga: notitele; dreapta: notita deschisa. Se salveaza dupa Enter, dupa 2 s fara tastare si la Esc.  
Taste: Ctrl+N notita noua, Ctrl+T casuta (nimic / nebifata / bifata), Ctrl+S salveaza,  
Ctrl+D de doua ori = muta notita in notite/sterse/ (nimic nu se sterge), Tab = lista, Esc = salveaza si inchide.  
Din terminal: notite lista | arata N | noua <titlu> | adauga N <text>  
| sarcina N <text> | bifeaza N <al catelea>.  

![Notite](../boot/initrd/ajutor/capturi/notite.png)

<a id="pdf"></a>
## PDF

Porneste: `pdf`  
Cuvinte de cautare: document carte pagini citire rezumat kronos formular completare notita adnotare evidentiere

Arata textul fiecarei pagini la locul lui (desenele si pozele vin mai tarziu).  
Taste: n / p (sau spatiu / Backspace) = pagina urmatoare / precedenta, + / - / 0 = marire / latime,  
sagetile muta, g + numar + Enter = du-te la pagina, Esc inchide.  
k = rezumatul documentului cu Kronos, intr-o fereastra noua (vezi pagina Kronos).  
Notitele, evidentierile, legaturile si campurile de formular se vad pe pagina; a = lista lor, in dreapta.  
Formulare: Tab = campul urmator; scrii valoarea, Spatiu bifeaza o casuta, Enter sau Esc = gata cu campul.  
c + text + Enter = o notita in coltul de sus al paginii. Ctrl+S salveaza: schimbarile se adauga la sfarsitul  
fisierului, iar ce era in el ramane exact cum era (si o semnatura facuta inainte ramane valabila pe partea ei).  
Din terminal: pdf info <fisier>, pdf text <fisier> [pagina], pdf adnotari <fisier>,  
pdf completeaza <fisier> <camp>=<valoare>... [--in <nou.pdf>], pdf nota <fisier> <pagina> <text> [--in <nou.pdf>].  

![PDF](../boot/initrd/ajutor/capturi/pdf.png)

<a id="prezentare"></a>
## Prezentarea de imagini

Porneste: `prezentare`  
Cuvinte de cautare: prezentare slideshow poze fotografii ecran intreg diapozitive album

Arata pozele unui dosar pe rand, pe tot ecranul (PNG, JPEG, BMP), fiecare 5 secunde.  
Spatiu = pauza / mai departe, sageti (sau n / p) = alta poza, Home / End = prima / ultima,  
+ / - = mai mult / mai putin pe poza (2 ... 30 s), clic = urmatoarea, Esc = iesire.  
Din Imagini: tasta f porneste prezentarea de la poza deschisa.  
Din terminal: prezentare [dosar sau poza] [--secunde N]; fara nimic: /usb/poze, apoi /usb, /disk/poze, /disk.  

![Prezentarea de imagini](../boot/initrd/ajutor/capturi/prezentare.png)

<a id="diapozitive"></a>
## Prezentarile PowerPoint (.pptx)

Porneste: `diapozitive`  
Cuvinte de cautare: diapozitive prezentare powerpoint pptx slide slideuri diapozitiva

Arata o prezentare .pptx pe tot ecranul, diapozitiva cu diapozitiva: textul (marimi, ingrosat, inclinat,  
subliniat, culori, liste), formele, pozele PNG / JPEG, tabelele si fundalurile.  
Sageti, Spatiu, Enter sau clic = urmatoarea; Sageata stanga sau Backspace = precedenta; Home / End = prima /  
ultima; o = notitele vorbitorului; Esc = iesire. Diapozitivele ascunse se sar, ca in programele de prezentari.  
Din Fisiere: clic pe un fisier .pptx.  
Din terminal: diapozitive <fisier.pptx>; diapozitive info <fisier>; diapozitive text <fisier> [n];  
diapozitive poza <fisier> <n> <iesire.png> [latime] (o diapozitiva intr-o poza noua; nu scrie peste alta).  
Se vad doar: literele sunt cele ale sistemului (nu fonturile prezentarii); rotirile, umbrele, animatiile si  
graficele nu se deseneaza (graficele apar ca un chenar).  

<a id="prima-pornire"></a>
## Prima pornire

Porneste: `prima-pornire`  
Cuvinte de cautare: bun venit configurare instalare inceput nume limba tastatura fus orar

Cinci pasi, aratati de desktop cand stickul porneste fara setari (un stick nou):  
limba si tastatura (1 = romana, 2 = engleza), fusul orar (Stanga / Dreapta), numele (doar pentru salut),  
reteaua (ce are cablul acum; r = verifica din nou) si Gata (Termina salveaza in setari).  
Enter = inainte, Backspace = inapoi, Esc = mai tarziu (nimic salvat; intreaba din nou la pornirea urmatoare).  
Nu se cere si nu se salveaza nicio parola: tokenurile si cheile merg in seif (ajutor seif).  
Se poate porni oricand din Start > Sistem > Prima pornire; porneste de la setarile deja salvate.  

![Prima pornire](../boot/initrd/ajutor/capturi/prima-pornire.png)

<a id="putere"></a>
## Profilul de putere

Porneste: `putere`  
Cuvinte de cautare: energie baterie economic performanta ventilator caldura

Economic / echilibrat / performanta: deocamdata doar alegerea si afisarea pe bara.  
Efectul pe calculator vine dupa paza termica.  
1 / 2 / 3 sau clic = alege si salveaza, Esc inchide. Din terminal: putere info, putere <profil>.  

![Profilul de putere](../boot/initrd/ajutor/capturi/putere.png)

<a id="profil"></a>
## Profilul tau

Porneste: `profil`  
Cuvinte de cautare: profil nume poza avatar utilizator cont culoare salut panou initiale

Numele, poza si culoarea ta. Desktopul te saluta cu ele: poza in cerc langa "Salut, <nume>!", sau initialele  
pe culoarea aleasa cand nu ai poza. Sus/Jos alege randul; scrii direct numele; Enter schimba poza (pozele din  
/usb/poze, /disk/poze, apoi stickul si discul; dupa ultima revin initialele), culoarea si cele doua alegeri.  
Ctrl+S sau butonul Salveaza; Esc inchide. Poza se taie la mijloc, patrata, si se pastreaza mica (profil.bmp  
langa setari). "Nume in panou": numele si culoarea apar in panoul live (doar ele; poza niciodata).  
Din terminal: profil arata | nume <text> | poza <cale>|initiale | culoare <nume> | salut da|nu | panou da|nu.  

![Profilul tau](../boot/initrd/ajutor/capturi/profil.png)

<a id="retea"></a>
## Reteaua

Porneste: `network`  
Cuvinte de cautare: internet ip dhcp dns ping cablu wifi conexiune adresa fixa statica masca ruta poarta test setari

Aplicatia Retea arata adresa placii, masca, ruta (poarta), serverul DNS, DHCP si pachetele (la fiecare secunda),  
plus o casuta de ping: scrii o adresa sau un nume, Enter, vezi patru raspunsuri.  
Setari: "DHCP automat" (adresa vine de la router) sau "Adresa fixa" (scrii Adresa, Masca, Ruta, DNS).  
La DHCP poti alege doar serverul DNS (gol = cel dat de router). "Aplica" intreaba o data "Sigur?",  
apoi schimba acum si pastreaza alegerea pentru pornirea urmatoare (in setari, cheile retea*).  
"Test conexiune" verifica pe rand: placa si adresa, ruta, serverul DNS, internetul (github.com, HTTPS),  
si spune la fiecare pas ce sa verifici daca nu merge.  
Tab = urmatorul camp, Enter = ping / aplica / test, Esc = iesire. Wi-Fi e in lucru (vezi pagina Wi-Fi); merge cablul.  

![Reteaua](../boot/initrd/ajutor/capturi/retea.png)

<a id="planificate"></a>
## Sarcini planificate

Porneste: `planificate`  
Cuvinte de cautare: planificate program ora fixa zilnic saptamanal amintire alarma copii automat cron

Ce ruleaza singur la o ora fixa. Fiecare sarcina are un nume, cand ruleaza si ce face:  
  cand:    zilnic 08:00  |  vineri 20:30 (o zi a saptamanii)  |  la 4 ore (de la ultima rulare)  
  ce face: copii (o copie de rezerva)  |  amintire <text> (un anunt pe bara, pana dai clic pe el)  
           |  porneste <program> (un program al OS-ului, de ex. agenda)  
Ora e cea de pe bara (ceasul calculatorului + fusul orar din Setari).  
O sarcina noua incepe sa numere de cand o adaugi; una ratata cat calculatorul era oprit  
ruleaza o singura data, la prima ocazie.  
Fereastra: Ctrl+N = sarcina noua, Spatiu = porneste / opreste, Del = sterge.  
Orice schimbare intreaba intai "Sigur?": Enter = da, Esc = nu.  
Din terminal: planificate (lista), planificate adauga pastile zilnic 08:00 amintire ia pastilele,  
planificate opreste|porneste|sterge <nume>, apoi planificate confirma (sau renunta);  
planificate ruleaza <nume> o porneste acum.  
Lista e in config/planificate.txt pe stick; ce a rulat, in config/planificate.stare.  
Copiile automate ale sistemului (la cateva ore) raman in Setari > Pornire.  

![Sarcini planificate](../boot/initrd/ajutor/capturi/planificate.png)

<a id="seif"></a>
## Seiful

Porneste: `seif`  
Cuvinte de cautare: parola chei token secrete criptare github claude

Un singur fisier criptat (seif.cus) cu tokenurile si cheile; il deschide doar parola ta.  
La pornire, desktopul arata fereastra de parola: literele apar ca *, Tab sau butonul Arata le arata,  
Enter deschide, Esc = mai tarziu. Cheia sta doar in memoria nucleului.  
Din terminal: seif stare | creeaza | deschide | inchide | importa (muta fisierele text in seif) | lista  
| schimba-parola | inchide-dupa <minute> (0 = niciodata).  
O parola uitata inseamna seif pierdut; tokenurile se pot face din nou pe GitHub sau la Anthropic.  

![Seiful](../boot/initrd/ajutor/capturi/seif.png)

<a id="setari"></a>
## Setarile

Porneste: `settings`  
Cuvinte de cautare: configurare fus orar tastatura limba panouri optiuni

Panouri in stanga, o casuta de cautare sus: scrii ("wifi", "cos", "versiune") si apar randurile potrivite;  
Enter duce la panoul primului.  
Setari adevarate: fusul orar, tastatura (romana / engleza), profilul de putere, actualizarile.  
Le salveaza butonul Salveaza (pe stick, in config/settings.toml). Celelalte randuri deschid unealta potrivita.  
Panoul "Aplicatii si drepturi": vezi ajutor drepturi. Panoul "Aspect": tema si marimea textului (vezi ajutor aspect). Sus / Jos schimba panoul; Esc sterge cautarea sau inchide.  

![Setarile](../boot/initrd/ajutor/capturi/setari.png)

<a id="stick-acasa"></a>
## Stickul e calculatorul tau (acasa, musafir)

Porneste: `terminal`  
Cuvinte de cautare: stick acasa date documente musafir oaspete invitat privat portabil

Datele tale stau intr-un singur loc, numit "acasa": pe stick, daca stickul are  
cyber.rw; altfel pe discul calculatorului, doar daca are cyber.rw; altfel doar in  
memorie (dosarul /acasa, care se pierde la oprire). Asa, cu stickul in orice  
calculator ai setarile, seiful si documentele tale, si nu scrii nimic pe discul lui.  
In terminal, comanda acasa arata unde stau datele acum si unde e seiful.  
In setari, acasa = "disc" pune discul calculatorului tau inaintea stickului.  

Modul musafir: comanda musafir (sau pornirea cu cyber.musafir). De atunci si pana  
la repornire nu se mai scrie nimic nicaieri: nici pe disc, nici pe stick. Lucrezi  
doar in memorie, seiful nu se deschide si nu se trimite nimic in hub. La oprire  
nu ramane nicio urma.  

<a id="player"></a>
## Sunet: playerul

Porneste: `player`  
Cuvinte de cautare: muzica audio wav flac ogg vorbis volum difuzor

Reda WAV, FLAC si Ogg Vorbis prin placa de sunet.  
Taste: spatiu = reda / pauza, Stanga / Dreapta = 5 s inapoi / inainte, + / - = volum,  
n / p = sunetul urmator / precedent din dosar (merge si singur mai departe), Esc = iesire.  
Din terminal: player info <fisier>, player canta <fisier>.  
Placa de sunet: sunet (ce placa e), sunet porneste, sunet volum <0..100>, sunet ton <Hz> <ms>, sunet opreste.  

![Sunet: playerul](../boot/initrd/ajutor/capturi/player.png)

<a id="tabele"></a>
## Tabele (fisiere CSV)

Cuvinte de cautare: tabel csv excel foaie calcul coloane randuri sortare filtru cautare date

Deschide un fisier .csv din Fisiere (sau din terminal: tabele <fisier.csv>). Primul rand e capul de tabel.  
Clic pe numele unei coloane = sorteaza dupa ea (inca un clic = invers). Numerele se sorteaza ca numere  
(si "1 234,5"), textul in ordine romaneasca, cu sau fara diacritice.  
Scrii = filtreaza randurile (fiecare cuvant trebuie sa fie in rand). Esc sterge filtrul, apoi inchide.  
Sus / Jos / Home / End aleg randul (jos se vede intreg); Stanga / Dreapta muta coloanele.  
Ctrl+S salveaza ce vezi (filtrat si sortat) langa fisier, ca <nume>-vedere.csv; fisierul tau ramane neatins.  
Separatorul (; , sau tab) se ghiceste; merg si fisierele din Excel salvate in Windows-1250.  

![Tabele (fisiere CSV)](../boot/initrd/ajutor/capturi/tabele.png)

<a id="taste"></a>
## Taste si obiceiuri

Cuvinte de cautare: scurtaturi tastatura esc enter tab mouse diacritice romana f1 ajutor

F1 in orice fereastra deschide Ajutorul la pagina programului din fata.  
In aproape orice fereastra: Esc inchide (sau intai sterge ce ai scris), Enter alege, Sus / Jos muta,  
Tab schimba pagina sau campul, q iese din ferestrele fara text de scris.  
Pe desktop: o litera porneste lansatorul cu cautare.  
Aranjamentul tastaturii (romana / engleza): Setari > Ceas si limba > Tastatura.  
Cu aranjamentul roman, ă î â ș ț merg in toate ferestrele unde se scrie; cautarile gasesc la fel  
cu sau fara diacritice ("setări" = "setari"). Parola seifului: doar litere fara diacritice.  
In terminal: help arata comenzile shell-ului; ajutor <subiect> arata pagina de aici.  

![Taste si obiceiuri](../boot/initrd/ajutor/capturi/taste.png)

<a id="telefon"></a>
## Telefon <-> OS (poze si fisiere fara cablu)

Porneste: `files`  
Cuvinte de cautare: telefon poza fisier trimite primeste mobil transfer sincronizare primite trimise

De pe telefon: deschizi panoul (prin Tailscale), fila "Sincronizare, telefon si copii",  
alegi o poza sau un fisier (cel mult 25 MB) si apesi "Trimite in OS". La urmatoarea  
sincronizare (sinc acum) fisierul apare pe stick, in /usb/sincron/primite/.  
Fisierele primite doar se pastreaza: nimic nu se ruleaza sau se deschide singur.  
Spre telefon: pui fisierul in /usb/sincron/trimise/ (din Fisiere sau cu cp); dupa  
sincronizare il vezi in panou, la "De la OS", si il descarci pe telefon.  

<a id="aspect"></a>
## Tema si marimea textului

Porneste: `settings`  
Cuvinte de cautare: tema culori intunecat luminos fundal text litere mari marime font ochi aspect

Setari > Aspect (sau scrie "tema" in cautarea setarilor):  
- Tema: intunecata (albastru inchis, cum a fost mereu) sau luminoasa (gri-albastru deschis). Fara roz.  
- Marimea textului: normal sau mare (litere mai mari pe bara, in meniul Start si in lansator).  
Apasa "schimba", apoi Salveaza. Ramele ferestrelor se schimba pe loc, desktopul in cel mult 2 secunde,  
lansatorul la urmatoarea deschidere. Alegerea ramane si dupa repornire (in config/settings.toml).  

![Tema si marimea textului](../boot/initrd/ajutor/capturi/aspect.png)

<a id="terminal"></a>
## Terminalul

Porneste: `terminal`  
Cuvinte de cautare: shell comenzi linie tab istoric consola

Shell-ul intr-o fereastra, cu tab-uri. "help" in terminal arata comenzile shell-ului.  
Taste: Ctrl+T tab nou, Ctrl+W inchide tab-ul, Ctrl+J / Ctrl+K tab-ul din stanga / dreapta,  
Sus / Jos = comenzile de dinainte, Ctrl+R = cauta in istoric (Enter ruleaza, Tab pune pe linie, Esc renunta),  
Ctrl+U / Ctrl+D = derulare, Ctrl+L = curata ecranul tab-ului.  
Istoricul (ultimele 500 de comenzi) e in config/istoric-terminal.txt pe stick.  
Un program pornit din terminal scrie acolo: run <program> [argumente].  
exit inchide tab-ul; fereastra se inchide cu ultimul tab.  

![Terminalul](../boot/initrd/ajutor/capturi/terminal.png)

<a id="test-pc"></a>
## Testeaza calculatorul (test-pc)

Porneste: `test-pc`  
Cuvinte de cautare: test verificare calculator pc hardware memorie disc sanatate temperatura diagnostic raport

Pornesti orice calculator de pe stick si, in mai putin de 2 minute, afli cum sta:  
procesorul, memoria (testata), fiecare disc (sanatatea lui si cat de repede citeste),  
dispozitivele si cele fara driver, temperaturile, reteaua si sunetul.  
Sus scrie verdictul: BUN, sau ATENTIE cu lista problemelor (erori de memorie, disc  
bolnav sau care nu se citeste, temperaturi de peste 90 C).  
Nu se scrie nimic pe discurile calculatorului: doar raportul, pe stick, in  
raport/test-pc-<data>-<nr>.txt. Daca exista retea si tokenul GitHub e pe stick,  
raportul pleaca si in hub, ca orice raport.  
Din terminal: test-pc (sau test-pc --fara-hub). Pus in lista automata a stickului  
(auto/teste.txt), ruleaza singur la pornire.  

<a id="wifi"></a>
## Wi-Fi

Cuvinte de cautare: wifi wireless retea fara fir intel ax201 placa firmware scanare retele semnal canal

Wi-Fi e inca in lucru: pentru internet merge cablul. Comenzile din terminal:  
- "wifi identifica": gaseste placa Intel si citeste cateva registre. Nu scrie nimic in placa.  
- "wifi porneste": porneste placa cu firmware-ul de pe stick si asteapta raspunsul ei ("ALIVE").  
- "wifi scaneaza": porneste placa si asculta retelele din jur. Arata numele, canalul, semnalul si securitatea.  
  Placa doar asculta, nu trimite nimic.  
Inainte sa scrie ceva in placa, "porneste" si "scaneaza" iti cer sa scrii DA. Orice alt raspuns opreste, fara nicio scriere.  
Firmware-ul il pui tu pe stick, in dosarul firmware, impreuna cu SUME.txt (suma SHA-256 a fisierului).  
Fara suma potrivita, placa nu porneste.  
La sfarsit placa se opreste singura. In rapoarte apar doar numarul retelelor si canalele, niciodata numele lor.  
