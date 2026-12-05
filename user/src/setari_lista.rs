//! The settings' entries (P6-TUF-75, coada #74 of the TUF lab): the panels and every entry with its label, hint and
//! search words. Shared by `settings` (the window) and `lansator` (the global search finds settings too).
//! Included with `#[path]`; plain data, our own code.
#![allow(dead_code)]

pub const PANELS: [&str; 10] = ["Ceas si limba", "Retea", "Sistem", "Fisiere", "Jurnale", "Programe", "Actualizari", "Aplicatii si drepturi", "Pornire", "Aspect"];
/// P6-TUF-48: the panel of the theme and the text size.
pub const LOOK_PANEL: usize = 9;
/// P6-TUF-27: the panel drawn from the installed modules instead of `ENTRIES`.
pub const RIGHTS_PANEL: usize = 7;
/// P6-TUF-40: the panel of what starts with the OS (`settings::SERVICES`), one line each.
pub const START_PANEL: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Zone,
    Layout,
    /// Starts a program (path, argument or "").
    Open(&'static str, &'static str),
    Clock,
    Restart,
    Crashes,
    /// P6-TUF-31: the power profile (only the choice; no effect on the machine yet).
    Power,
    /// P6-TUF-25 step 3: the release announced by the daily check (its "Sari" skips it).
    Announced,
    /// P6-TUF-25 step 3: security fixes by themselves (`automat`) or only announced (`intreaba`).
    UpdateSecurity,
    /// P6-TUF-25 step 3: other releases announced (`intreaba`) or not even that (`oprit`).
    UpdateOthers,
    /// P6-TUF-27: goes to the panel "Aplicatii si drepturi".
    Rights,
    /// P6-TUF-40: goes to the panel "Pornire".
    Startup,
    /// P6-TUF-48: the colour theme (`tema`: intunecat / luminos) and the text size (`text`: normal / mare).
    Theme,
    TextSize,
    /// P6-TUF-56: lock the screen after this many idle minutes (`blocare_dupa`; 0 = never).
    LockAfter,
    /// P6-TUF-76: all the settings into one file (`setari-cyber.txt` on the stick), and back from it (checked).
    Export,
    Import,
}

pub struct Entry {
    pub panel: usize,
    pub label: &'static str,
    pub hint: &'static str,
    /// Lower case, no diacritics (typed text has none).
    pub words: &'static str,
    pub kind: Kind,
}

pub const ENTRIES: [Entry; 29] = [
    Entry { panel: 0, label: "Fus orar", hint: "ora ceasului = UTC + fusul (desktopul o arata)", words: "ora timp utc zona ceas vara iarna", kind: Kind::Zone },
    Entry { panel: 0, label: "Tastatura", hint: "aranjamentul; se aplica la urmatoarea pornire", words: "aranjament limba romana engleza taste diacritice", kind: Kind::Layout },
    Entry { panel: 0, label: "Ora acum", hint: "ceasul calculatorului cu fusul ales", words: "ora ceas timp data", kind: Kind::Clock },
    Entry { panel: 1, label: "Retea", hint: "adresa, DHCP, placa de retea, Wi-Fi", words: "internet ip wifi dhcp conexiune cablu", kind: Kind::Open("/bin/network", "") },
    Entry { panel: 1, label: "Navigator web", hint: "pagini de internet", words: "internet pagini browser site", kind: Kind::Open("/bin/navigator", "") },
    Entry { panel: 2, label: "Actualizeaza OS", hint: "ia versiunea noua pe stick (intr-un terminal)", words: "update versiune noua actualizare stick", kind: Kind::Open("/bin/terminal", "run actualizeaza") },
    Entry { panel: 2, label: "Repornire necesara", hint: "dupa o actualizare, pana la repornire", words: "versiune noua restart repornire", kind: Kind::Restart },
    Entry { panel: 2, label: "Despre sistem", hint: "hardware, versiunea, revenirea la cea veche", words: "hardware versiune veche anterioara revenire procesor memorie calculator", kind: Kind::Open("/bin/despre", "") },
    Entry { panel: 2, label: "Profil de putere", hint: "economic / echilibrat / performanta; doar alegerea, efectul vine mai tarziu", words: "putere energie baterie economie performanta caldura ventilator zgomot profil", kind: Kind::Power },
    Entry { panel: 2, label: "Monitor", hint: "procese, procesor, memorie; oprirea unui program", words: "procese cpu procesor memorie grafice task manager opreste", kind: Kind::Open("/bin/monitor", "") },
    Entry { panel: 3, label: "Fisiere", hint: "stickul, discul, dosarele", words: "dosare stick disc usb documente explorer", kind: Kind::Open("/bin/files", "") },
    Entry { panel: 3, label: "Cosul de gunoi", hint: "ce ai sters de pe stick; se poate repune", words: "cos gunoi sterse recuperare repune golire", kind: Kind::Open("/bin/files", "/usb/.cos") },
    Entry { panel: 3, label: "Harta discului", hint: "unde s-a dus spatiul de pe stick sau disc", words: "spatiu liber plin ocupat marime dosare stocare", kind: Kind::Open("/bin/harta", "") },
    Entry { panel: 4, label: "Jurnale", hint: "jurnalul sistemului si rapoartele", words: "log erori rapoarte evenimente", kind: Kind::Open("/bin/jurnale", "") },
    Entry { panel: 4, label: "Programe cazute", hint: "de la pornire; raportul e in Jurnale", words: "cadere caderi crash erori raport", kind: Kind::Crashes },
    Entry { panel: 5, label: "Module", hint: "pachete instalate, pornite, oprite", words: "pachete instalare extensii module", kind: Kind::Open("/bin/modules", "") },
    Entry { panel: 6, label: "Versiune noua", hint: "anuntata de verificarea zilnica; Sari = nu o mai anunta", words: "update actualizare versiune noua disponibila sari peste", kind: Kind::Announced },
    Entry { panel: 6, label: "Reparatii de securitate", hint: "semnate: se instaleaza singure, niciodata cand placa e ocupata", words: "update actualizare securitate automat reparatii", kind: Kind::UpdateSecurity },
    Entry { panel: 6, label: "Versiuni mari si mici", hint: "doar anuntate; se instaleaza numai cu acordul tau", words: "update actualizare versiune mare mica anunt", kind: Kind::UpdateOthers },
    Entry { panel: 6, label: "Instaleaza acum", hint: "ia ultima versiune pe stick (intr-un terminal)", words: "update actualizare instaleaza acum versiune noua", kind: Kind::Open("/bin/terminal", "run actualizeaza") },
    Entry { panel: RIGHTS_PANEL, label: "Aplicatii si drepturi", hint: "ce are voie fiecare aplicatie; retragere; refuzuri", words: "drepturi permisiuni aplicatii retrage refuz refuzuri confidentialitate acces", kind: Kind::Rights },
    Entry { panel: START_PANEL, label: "Pornire", hint: "ce porneste cu OS-ul: pornit / oprit", words: "pornire servicii start automat boot oprit desktop consola hub seif", kind: Kind::Startup },
    Entry { panel: LOOK_PANEL, label: "Tema", hint: "culorile desktopului, ale lansatorului si ale ramelor", words: "tema culori culoare intunecat luminos intunecata luminoasa negru alb dark light aspect fundal", kind: Kind::Theme },
    Entry { panel: LOOK_PANEL, label: "Marimea textului", hint: "litere mai mari pe bara, in meniul Start si in lansator", words: "text litere mari marime font scris citire ochi aspect", kind: Kind::TextSize },
    Entry { panel: 2, label: "Blocare automata", hint: "ecranul se blocheaza dupa atatea minute fara folosire (parola seifului)", words: "blocare blocheaza ecran parola inactivitate pauza siguranta seif minute", kind: Kind::LockAfter },
    // P6-TUF-74: the profile (name, picture, colour) has its own window.
    Entry { panel: LOOK_PANEL, label: "Profil", hint: "numele, poza si culoarea ta", words: "profil nume poza avatar utilizator cont culoare salut", kind: Kind::Open("/bin/profil", "") },
    // P6-TUF-76: moving the settings to another computer.
    Entry { panel: 3, label: "Exporta setarile", hint: "toate setarile in setari-cyber.txt, pe stick", words: "export exporta salvare mutare alt calculator copie setari fisier transfer", kind: Kind::Export },
    Entry { panel: 3, label: "Importa setarile", hint: "din setari-cyber.txt, cu verificare", words: "import importa restaurare mutare alt calculator setari fisier transfer", kind: Kind::Import },
    Entry { panel: 5, label: "Lansator", hint: "cauta un program si porneste-l", words: "cautare programe aplicatii pornire start", kind: Kind::Open("/bin/lansator", "") },
];
