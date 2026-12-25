//! Generat de `../../proba/tabel_fapte.py` din uneltele Kronos (date: tipare, liste, șabloane). Nu se scrie de mână.

pub(crate) static TIPARE: [(&str, &str, u32); 42] = [
    ("PARANTEZA", "\\s*\\([^()]*\\)", 0),
    ("JUDET", "\\bjudețul ([A-ZĂÂÎȘȚ][\\w-]*(?:[- ][A-ZĂÂÎȘȚ][\\w-]*)?)", 0),
    ("COMUNA", "\\bcomuna ([A-ZĂÂÎȘȚ][\\w-]*(?: [A-ZĂÂÎȘȚ][\\w-]*)?)", 0),
    ("LOCUITORI", "\\b(\\d{1,3}(?:\\.\\d{3})*|\\d+) (?:de )?locuitori\\b", 0),
    ("DISTANTA", "\\bla (?:aproximativ |circa )?(\\d+ km) (?:(?:spre )?(?:nord|sud|est|vest)(?:-(?:est|vest))? )?de ([A-ZĂÂÎȘȚ][\\w-]*(?:[- ][A-ZĂÂÎȘȚ][\\w-]*)?)", 0),
    ("REGIUNE", "\\bîn regiunea ([A-ZĂÂÎȘȚ][\\w-]*(?:[- ][A-ZĂÂÎȘȚ][\\w-]*)?)", 0),
    ("CAPITALA", "\\b(?:cu capitala (?:la|în)|[Aa]re capitala în orașul|[Cc]apitala (?:sa|lui|ei) este(?: orașul)?) ([A-ZĂÂÎȘȚ][\\w-]*(?:[- ][A-ZĂÂÎȘȚ][\\w-]*)?)", 0),
    ("SUPRAFATA", "\\bsuprafață (?:totală )?de (?:aproximativ )?(\\d[\\d.,]* (?:km²|ha))", 0),
    ("NASCUT", "\\(n\\. (?:\\d{1,2} [a-zăâîșț]+ )?(1[0-9]{3}|20[0-2][0-9])\\b", 0),
    ("MURIT", "\\bd\\. (?:\\d{1,2} [a-zăâîșț]+ )?(1[0-9]{3}|20[0-2][0-9])\\b", 0),
    ("OPERA", "^[^.]*?\\b(?:film|album|joc video|roman|serial|cântec|single)\\b[^.]*?\\bdin (1[0-9]{3}|20[0-2][0-9])\\b", 0),
    ("F_REGIZAT", "\\bregizat(?:ă)? de ([A-ZĂÂÎȘȚ][\\w-]*(?: [A-ZĂÂÎȘȚ][\\w-]*){1,2})", 0),
    ("F_SCRIS", "\\bscris(?:ă)? de ([A-ZĂÂÎȘȚ][\\w-]*(?: [A-ZĂÂÎȘȚ][\\w-]*){1,2})", 0),
    ("F_FONDAT", "\\b(?:fondat|fondată|înființat|înființată) de ([A-ZĂÂÎȘȚ][\\w-]*(?: [A-ZĂÂÎȘȚ][\\w-]*){1,2})", 0),
    ("F_DEZVOLTAT", "\\bdezvoltat de ([A-ZĂÂÎȘȚ][\\w-]*(?: [A-ZĂÂÎȘȚ][\\w-]*){1,2})", 0),
    ("TARA", "\\b(?:din|în) (?:țara )?(România|Republica Moldova|Ucraina|Rusia|Franța|Germania|Italia|Spania|Portugalia|Grecia|Turcia|Bulgaria|Serbia|Ungaria|Austria|Elveția|Olanda|Țările de Jos|Belgia|Polonia|Cehia|Slovacia|Croația|Slovenia|Bosnia și Herțegovina|Muntenegru|Albania|Macedonia de Nord|Suedia|Norvegia|Finlanda|Danemarca|Islanda|Irlanda|Regatul Unit|Marea Britanie|Anglia|Scoția|Țara Galilor|Statele Unite ale Americii|Statele Unite|SUA|Canada|Mexic|Brazilia|Argentina|Chile|Peru|Columbia|Venezuela|Cuba|China|Japonia|Coreea de Sud|Coreea de Nord|India|Pakistan|Iran|Irak|Israel|Egipt|Maroc|Algeria|Tunisia|Nigeria|Africa de Sud|Kenya|Etiopia|Australia|Noua Zeelandă|Indonezia|Filipine|Vietnam|Thailanda|Belarus|Lituania|Letonia|Estonia|Armenia|Azerbaidjan|Kazahstan|Uzbekistan|Luxemburg|Liechtenstein|Monaco|Malta|Cipru|Arabia Saudită|Siria|Liban|Iordania|Afganistan|Bangladesh|Nepal|Mongolia|Bolivia|Ecuador|Uruguay|Paraguay|Ghana|Senegal|Camerun|Angola|Mozambic|Madagascar|Tanzania)\\b(?! de )", 0),
    ("TOATE_TARILE", "\\b(România|Republica Moldova|Ucraina|Rusia|Franța|Germania|Italia|Spania|Portugalia|Grecia|Turcia|Bulgaria|Serbia|Ungaria|Austria|Elveția|Olanda|Țările de Jos|Belgia|Polonia|Cehia|Slovacia|Croația|Slovenia|Bosnia și Herțegovina|Muntenegru|Albania|Macedonia de Nord|Suedia|Norvegia|Finlanda|Danemarca|Islanda|Irlanda|Regatul Unit|Marea Britanie|Anglia|Scoția|Țara Galilor|Statele Unite ale Americii|Statele Unite|SUA|Canada|Mexic|Brazilia|Argentina|Chile|Peru|Columbia|Venezuela|Cuba|China|Japonia|Coreea de Sud|Coreea de Nord|India|Pakistan|Iran|Irak|Israel|Egipt|Maroc|Algeria|Tunisia|Nigeria|Africa de Sud|Kenya|Etiopia|Australia|Noua Zeelandă|Indonezia|Filipine|Vietnam|Thailanda|Belarus|Lituania|Letonia|Estonia|Armenia|Azerbaidjan|Kazahstan|Uzbekistan|Luxemburg|Liechtenstein|Monaco|Malta|Cipru|Arabia Saudită|Siria|Liban|Iordania|Afganistan|Bangladesh|Nepal|Mongolia|Bolivia|Ecuador|Uruguay|Paraguay|Ghana|Senegal|Camerun|Angola|Mozambic|Madagascar|Tanzania)\\b", 0),
    ("E_LOC", "\\b(?:comun|oraș|sat|localitat|munte|munți|râu|lac|insul|parc|pod|palat|catedral|biseric|mănăstir|castel|muze|stadion|aeroport|peșter|cetat|templ|monument|clădir|regiun|provinci|district|comitat|departament|universitat|școal|liceu|club|cartier|zon|rezervați|port|gar[aă]|piaț|strad|bulevard|cascad|vulcan|deal|vârf|câmpi|golf|peninsul|arhipelag|mină|baraj|far|hotel|teatru|sală|arenă)", 0),
    ("SEDIU", "\\bsediul (?:central |principal |social )?(?:se află |este |își are |e |în )?(?:în|la) (?:orașul |municipiul )?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?:[- ](?:de |pe |la )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){0,2})", 0),
    ("IN_ORAS", "\\b(?:din|în) (?:orașul|municipiul) ([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?:[- ](?:de |pe |la )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){0,2})", 0),
    ("MEDALIE", "\\b(?:câștigat|obținut|cucerit|câștigă|obține|cucerește)\\w* (?:și )?(medalia de (?:aur|argint|bronz))\\b", 0),
    ("PREMIU", "\\b(?:câștigat|obținut|primit|câștigă|obține|primește)\\w* (?:și )?((?:[Pp]remiul|[Tt]rofeul) [^,.;()]{2,60}?)(?= la | în | pentru | cu | din | al | acordat|[,.;]|$)", 0),
    ("ACTORI", "(?:[Rr]olurile principale (?:au fost |sunt )?(?:interpretate|jucate) de(?: către)?(?: actorii| actori)?|[Îî]n rolurile principale(?: (?:joacă|apar|au jucat|i-au avut pe|îi are pe))?(?: actorii)?|[Cc]u actorii|[Ii]nterpretat\\w* de actorii|[Îî]n distribuție (?:se află |apar |sunt )?(?:actorii )?) ([^.;()]+)", 0),
    ("PROF_FRAZA", "\\b(este|era|a fost) (?:un|o) (?:(?:fost|fostă|celebru|celebră|renumit|renumită|mare|cunoscut|cunoscută|important|importantă) )?([\\wăâîșț-]+)(?: și ([\\wăâîșț-]+))?", 0),
    ("POST", "\\b(joacă|evoluează|juca|evolua|a jucat|a evoluat|activează|activa|a activat) (?:pe (?:postul|poziția) de|ca|pe post de) ((?:fundaș central|fundaș stânga|fundaș dreapta|fundaș|portar|mijlocaș|atacant|extremă|inter|vârf|pivot|coordonator|intermediar|aripă|libero|centru|conducător de joc)(?: (?:central|centrală|dreapta|stânga|defensiv|ofensiv|lateral|de bandă|de margine))?)\\b", 0),
    ("E_PICTURA", "\\b(?:pictur|tablou|portret|frescă|acuarel)", 0),
    ("PICTOR", "\\b(?:pictat\\w*|realizat\\w*|executat\\w*|creat\\w*) de (?:către )?(?:(?:pictorul|artistul|pictorița) (?:[a-zăâîșț-]+ ){0,2})?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3})|\\b(?:pictur[ăa]|tablou\\w*|portret\\w*|frescă) (?:[^.]{0,60}? )?(?:a|al) (?:pictorului |artistului )(?:[a-zăâîșț-]+ ){0,2}([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3})|\\bde pictorul (?:[a-zăâîșț-]+ ){0,2}([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3})", 0),
    ("PRODUS", "\\bprodus\\w* de (?:către )?(?:(?:compania|studioul|studiourile|casa de producție|casa de discuri|firma|producătorul|producătoarea) )?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?:[ -](?:(?:of|de|and|&|the|for|du|des) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){0,4})", 0),
    ("FUNCTIE", "\\b(a fost|este|era|a deținut funcția de|a ocupat funcția de|a îndeplinit funcția de|deține funcția de|ocupă funcția de|a ocupat postul de|a servit ca) (?:în funcția de |ca )?((?:prim-ministru|prim-ministrul|ministru|ministrul|președinte|președintele|primar|primarul|guvernator|guvernatorul|ambasador|ambasadorul|prefect|prefectul|rector|rectorul|cancelar|cancelarul|vicepreședinte|vicepreședintele|premier|director|directorul|secretar general|secretarul general|consul|consulul)\\b[^,.;()]{3,80}?)(?= în (?:perioada |anii |anul |timpul )?\\d| între \\d| din \\d| până | sub | în guvernul| în cabinetul| în mandatul|[,.;]|$)", 0),
    ("E_EMISIUNE", "\\b(?:serial|emisiun|show|desen|program|telenovel|sitcom|reality|documentar|talk)", 0),
    ("CANAL", "\\b(?:difuzat\\w*|transmis\\w*|premiera|rulat\\w*) (?:în premieră |inițial |original |pentru prima dată )?(?:pe|de) (?:canalul |postul |rețeaua |televiziunea |postul de televiziune |canalul de televiziune )?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?:[ -](?:[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*|\\d{1,2}\\b)){0,3})", 0),
    ("E_COMPETITIE", "\\b(?:ediți|turul|cursa|campionat|cupa|competiți|turneu|maraton|grand prix|marele premiu|concurs|finala|sezonul)", 2),
    ("CASTIGAT_DE", "\\b(?:câștigat\\w*|cucerit\\w*) de (?:către )?(?:(?:ciclistul|echipa|clubul|jucătorul|jucătoarea|pilotul|tenismanul|sportivul|sportiva|formația|selecționata) (?:[a-zăâîșț-]+ )?)?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?:[ -](?:(?:of|de|and|&|the|for|du|des) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){0,4})", 0),
    ("CASTIGATOR", "\\bcâștigător(?:ul|ii)?(?: [^.]{0,40}?)? (?:a fost|este|au fost|e) (?:(?:ciclistul|echipa|clubul|jucătorul|jucătoarea|pilotul|tenismanul|sportivul|sportiva|formația|selecționata) (?:[a-zăâîșț-]+ )?)?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?:[ -](?:(?:of|de|and|&|the|for|du|des) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){0,4})", 0),
    ("CASATORIT", "\\b(căsătorit|căsătorită|s-a căsătorit|se căsătorește) (?:(?:în |din )(?:\\d{1,2} [a-zăâîșț-]+ )?\\d{4},? )?cu ([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3}(?: (?:al |a )?[IVX]+(?:-lea)?)?)", 0),
    ("SOTIA_LUI", "\\b(?:a fost|este|era|fiind) (?:a doua |prima )?soția (?:lui |regelui |împăratului |prințului |ducelui )([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3}(?: (?:al |a )?[IVX]+(?:-lea)?)?)", 0),
    ("ALT_SUBIECT", "([A-ZĂÂÎȘȚ][\\w'’-]+|\\bcare|\\bce) (?:a|au|și-a) (?:mai )?$", 0),
    ("PROPOZITII", "(?<=[.!?])\\s+(?=[A-ZĂÂÎȘȚ„])", 0),
    ("COPULA", "\\b(?:este|era|e|a fost|sunt|au fost)\\s+(?:(?:un|o|unul|una|cel|cea|niște)\\s+)?([^\\s,.;()]+)(?:\\s+([^\\s,.;()]+))?", 0),
    ("ROL_FILM", "\\b(?:rolul|personajul) (?:lui |ei |principal al lui |principal, )?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3})\\b,? (?:din|în) (?:serialul |filmul |filmele |sitcomul |telenovela |serialul de televiziune |producția )?(?:„([^”]{2,50})”|([A-ZĂÂÎȘȚ0-9][^,.;()]{1,50}?)(?=[,.;(]| și | pentru | alături | unde |$))", 0),
    ("ROL_CUNOSCUT", "\\b(cunoscut|cunoscută) (?:mai ales |în special |mai ales )?(?:pentru|prin) rolul (?:lui |ei |său |sau )?([A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3})", 0),
    ("MIC_TITLU_SFARSIT", "(?: (?:de|din|la|și|of|the|and|în|cu|pe|a|al|le|la))+$", 0),
];
pub(crate) static NUME_TIPURI: &str = "[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*(?: (?:(?:von|van|de|der|du|da|la|del|della|di|dos|y) )?[A-ZĂÂÎȘȚÀ-ÖØ-ÞŠŽČĆŁ][\\w'’-]*){1,3}";
pub(crate) static DESPRE: [&str; 21] = ["A ", "Ea ", "El ", "Acesta", "Aceasta", "Filmul", "Romanul", "Cartea", "Albumul", "Piesa", "Serialul", "Cântecul", "Melodia", "Lucrarea", "Jocul", "Opera", "Nuvela", "Poemul", "Între ", "Din ", "În perioada "];
pub(crate) static LUNI: [&str; 12] = ["Aprilie", "August", "Decembrie", "Februarie", "Ianuarie", "Iulie", "Iunie", "Mai", "Martie", "Noiembrie", "Octombrie", "Septembrie"];
pub(crate) static PROFESII: [&str; 127] = ["actor", "actriță", "alpinist", "antrenor", "antreprenor", "arbitru", "arhitect", "astronom", "atlet", "atletă", "aviator", "avocat", "balerină", "baschetbalist", "baschetbalistă", "biolog", "botanist", "boxer", "canotoare", "canotor", "cardinal", "cercetător", "chimist", "chitarist", "ciclist", "compozitoare", "compozitor", "conte", "contesă", "critic", "cântăreață", "cântăreț", "dansator", "deputat", "diplomat", "dirijor", "domnitor", "duce", "ducesă", "economist", "episcop", "explorator", "filolog", "filosof", "filozof", "fizician", "fost", "fostă", "fotbalist", "fotbalistă", "fotograf", "fotomodel", "general", "geograf", "gimnast", "gimnastă", "halterofil", "handbalist", "handbalistă", "informatician", "inginer", "istoric", "jucătoare", "jucător", "judecător", "jurnalist", "jurnalistă", "lingvist", "luptător", "matematician", "medic", "militar", "ministru", "model", "muzician", "navigator", "ofițer", "papă", "patinatoare", "patinator", "pianist", "pianistă", "pictor", "pictoriță", "pilot", "poet", "poetă", "politician", "politiciană", "preot", "prezentatoare", "prezentator", "președinte", "primar", "prinț", "prințesă", "producător", "profesoară", "profesor", "rapper", "rege", "regină", "regizoare", "regizor", "scenarist", "schior", "scriitoare", "scriitor", "sculptor", "senator", "sfânt", "solist", "solistă", "sportiv", "sportivă", "tenismen", "teolog", "traducătoare", "traducător", "violonist", "voievod", "zoolog", "împărat", "împărăteasă", "înotătoare", "înotător", "șahist"];
pub(crate) static ADJECTIVE_INAINTE: [&str; 23] = ["celebru", "celebră", "cunoscut", "cunoscută", "eminent", "eminentă", "faimoasă", "faimos", "fost", "fostă", "important", "importantă", "influent", "influentă", "mare", "prolific", "prolifică", "renumit", "renumită", "reputat", "reputată", "talentat", "talentată"];
pub(crate) static CATEGORIE: [(&str, &str); 27] = [("definitie", "ce_este"), ("nascut", "cand"), ("murit", "cand"), ("an", "cand"), ("locuitori", "cati"), ("suprafata", "cati"), ("judet", "unde"), ("comuna", "unde"), ("regiune", "unde"), ("tara", "unde"), ("oras", "unde"), ("capitala", "cine_ce"), ("regizat", "cine_ce"), ("scris", "cine_ce"), ("fondat", "cine_ce"), ("dezvoltat", "cine_ce"), ("profesie", "cine_ce"), ("post", "cine_ce"), ("functie", "cine_ce"), ("actori", "cine_ce"), ("producator", "cine_ce"), ("pictor", "cine_ce"), ("canal", "cine_ce"), ("castigator", "cine_ce"), ("sot", "cine_ce"), ("premiu", "cine_ce"), ("personaj", "cine_ce")];
pub(crate) static FORMULARI: [(&str, &[&str]); 16] = [
    ("definitie_ce", &["Ce este {x}?", "Ce e {x}?", "Spune-mi ce este {x}.", "Ce știi despre {x}?"]),
    ("definitie_om_e", &["Cine este {x}?", "Cine e {x}?", "Spune-mi cine este {x}.", "Ce știi despre {x}?"]),
    ("definitie_om_a", &["Cine a fost {x}?", "Cine era {x}?", "Spune-mi cine a fost {x}.", "Ce știi despre {x}?"]),
    ("nascut", &["În ce an s-a născut {x}?", "Când s-a născut {x}?", "În ce an a venit pe lume {x}?"]),
    ("murit", &["În ce an a murit {x}?", "Când a murit {x}?", "În ce an s-a stins din viață {x}?"]),
    ("an", &["Din ce an este {x}?", "Când a apărut {x}?", "În ce an a apărut {x}?"]),
    ("locuitori", &["Câți locuitori are {x}?", "Ce populație are {x}?", "Câți oameni locuiesc în {x}?"]),
    ("suprafata", &["Ce suprafață are {x}?", "Cât de mare este {x}?", "Ce întindere are {x}?"]),
    ("judet", &["În ce județ se află {x}?", "În ce județ este {x}?", "{x} se află în ce județ?"]),
    ("comuna", &["În ce comună se află {x}?", "Din ce comună face parte {x}?", "{x} ține de ce comună?"]),
    ("regiune", &["În ce regiune se află {x}?", "În ce regiune este {x}?", "{x} se află în ce regiune?"]),
    ("capitala", &["Ce capitală are {x}?", "Care este capitala pentru {x}?", "Care e orașul capitală pentru {x}?"]),
    ("regizat", &["Cine a regizat {x}?", "Cine este regizorul pentru {x}?", "Cine a făcut regia pentru {x}?"]),
    ("scris", &["Cine a scris {x}?", "Cine este autorul pentru {x}?", "Cine e cel care a scris {x}?"]),
    ("fondat", &["Cine a fondat {x}?", "Cine a înființat {x}?", "Cine este fondatorul pentru {x}?"]),
    ("dezvoltat", &["Cine a dezvoltat {x}?", "Cine este dezvoltatorul pentru {x}?", "Cine s-a ocupat de dezvoltarea {x}?"]),
];
pub(crate) static RASPUNS: [(&str, &str); 13] = [("nascut", "{x} s-a născut în {v}."), ("murit", "{x} a murit în {v}."), ("an", "{x} este din {v}."), ("locuitori", "{x} are {v} locuitori."), ("suprafata", "{x} are o suprafață de {v}."), ("judet", "{x} se află în județul {v}."), ("comuna", "{x} se află în comuna {v}."), ("regiune", "{x} se află în regiunea {v}."), ("capitala", "Capitala este {v}."), ("regizat", "{x} a fost regizat de {v}."), ("scris", "{x} a fost scris de {v}."), ("fondat", "{x} a fost fondat de {v}."), ("dezvoltat", "{x} a fost dezvoltat de {v}.")];
pub(crate) static GENERATOR: [(&str, &str, &[&str]); 20] = [
    ("tara", "", &["În ce țară se află {x}?", "{x} se află în ce țară?", "În ce țară se găsește {x}?", "Care e țara în care se află {x}?"]),
    ("oras", "sediu", &["În ce oraș își are sediul {x}?", "Unde își are sediul {x}?", "{x} își are sediul în ce oraș?", "În ce oraș se află sediul lui {x}?"]),
    ("oras", "loc", &["În ce oraș se află {x}?", "În ce oraș se găsește {x}?", "{x} se află în ce oraș?", "În ce oraș e {x}?"]),
    ("premiu", "premiu", &["Ce premiu a câștigat {x}?", "Ce premiu a obținut {x}?", "Ce premiu a primit {x}?"]),
    ("premiu", "medalie", &["Ce medalie a câștigat {x}?", "Ce medalie a obținut {x}?", "Ce medalie a cucerit {x}?"]),
    ("actori", "", &["Ce actori joacă rolurile principale în {x}?", "Cine joacă în rolurile principale din {x}?", "Ce actori apar în {x}?", "Cine sunt actorii principali din {x}?"]),
    ("profesie", "prezent", &["Ce profesie are {x}?", "Cu ce se ocupă {x}?", "Ce meserie are {x}?", "Care e profesia lui {x}?"]),
    ("profesie", "trecut", &["Ce profesie a avut {x}?", "Cu ce se ocupa {x}?", "Ce meserie a avut {x}?", "Care a fost profesia lui {x}?"]),
    ("post", "prezent", &["Pe ce post joacă {x}?", "Pe ce post evoluează {x}?", "Ce post ocupă {x} în echipă?", "{x} joacă pe ce post?"]),
    ("post", "trecut", &["Pe ce post a jucat {x}?", "Pe ce post a evoluat {x}?", "Ce post ocupa {x} în echipă?", "{x} a jucat pe ce post?"]),
    ("pictor", "", &["Cine a pictat {x}?", "Al cui tablou este {x}?", "Ce pictor a realizat {x}?", "Cine e pictorul lui {x}?"]),
    ("producator", "", &["Cine a produs {x}?", "Cine e producătorul lui {x}?", "Cine s-a ocupat de producția lui {x}?", "Cine a realizat producția lui {x}?"]),
    ("functie", "prezent", &["Ce funcție are {x}?", "Ce funcție ocupă {x}?", "Ce funcție îndeplinește {x}?", "Care e funcția lui {x}?"]),
    ("functie", "trecut", &["Ce funcție a avut {x}?", "Ce funcție a ocupat {x}?", "Ce funcție a îndeplinit {x}?", "Care a fost funcția lui {x}?"]),
    ("canal", "", &["Pe ce canal a avut premiera {x}?", "Pe ce canal a rulat {x}?", "Ce canal a difuzat {x}?", "Pe ce post de televiziune a rulat {x}?"]),
    ("personaj", "film", &["Ce rol a interpretat {x} în {y}?", "Pe cine a jucat {x} în {y}?", "Ce personaj a jucat {x} în {y}?", "Ce rol a avut {x} în {y}?"]),
    ("personaj", "cunoscut", &["Pentru ce rol e {c} {x}?", "Prin ce rol e {c} {x}?", "Datorită cărui rol e {c} {x}?"]),
    ("castigator", "", &["Cine a câștigat {x}?", "Cine a fost câștigătorul în {x}?", "Cine a ieșit învingător în {x}?"]),
    ("sot", "cu", &["Cu cine s-a căsătorit {x}?", "{x} s-a căsătorit cu cine?", "Cu cine s-a unit prin căsătorie {x}?"]),
    ("sot", "sotia_lui", &["Cu cine a fost căsătorită {x}?", "Cine a fost soțul lui {x}?", "A cui soție a fost {x}?"]),
];
pub(crate) static SOCIAL_INTREBARI: [(&str, &[&str]); 7] = [
    ("salut", &["Salut!", "Salut", "Bună!", "Bună", "Bună ziua!", "Bună ziua", "Bună dimineața!", "Bună seara!", "Hei!", "Salutare!", "Salut, Kronos!", "Bună, Kronos!", "Hei, Kronos!", "Bună ziua, Kronos!", "Servus!", "Salut tuturor!", "Bună ziua, cum merge?"]),
    ("ce_faci", &["Ce faci?", "Ce mai faci?", "Cum ești?", "Cum te simți?", "Ce mai faci, Kronos?", "Cum îți merge?", "Totul bine?", "Ești bine?", "Cum o mai duci?", "Ce faci azi?"]),
    ("multumesc", &["Mulțumesc!", "Mulțumesc", "Mersi!", "Mersi", "Mulțumesc mult!", "Îți mulțumesc!", "Mulțumesc pentru răspuns!", "Mersi frumos!", "Mulțumesc, Kronos!", "Îți mulțumesc mult!"]),
    ("la_revedere", &["La revedere!", "La revedere", "Pa!", "Pa", "Pe curând!", "Ne vedem!", "Noapte bună!", "O zi bună!", "Pa, Kronos!", "La revedere, Kronos!", "Plec acum, pa!"]),
    ("cine_esti", &["Cine ești?", "Cine ești tu?", "Ce ești?", "Ce ești tu?", "Cum te cheamă?", "Cum te numești?", "Care e numele tău?", "Ești un om?", "Ești om sau program?", "Tu cine ești?", "Cine te-a făcut?"]),
    ("ce_poti", &["Ce poți face?", "Ce știi să faci?", "La ce mă poți ajuta?", "Cu ce mă poți ajuta?", "Ce poți face pentru mine?", "Ce întrebări pot să îți pun?", "Ce fel de întrebări știi?", "Cum mă poți ajuta?"]),
    ("nu_stiu", &["La ce număr mă gândesc acum?", "Ce am mâncat ieri?", "Câți bani am în buzunar?", "Cum mă cheamă pe mine?", "Ce vreme va fi mâine la mine acasă?", "Ce culoare are mașina mea?", "Câți ani am?", "Unde am lăsat cheile?", "Ce o să mănânc diseară?", "Cine va câștiga meciul de mâine?", "Ce număr va ieși la loto săptămâna viitoare?", "Ce face acum prietenul meu?", "Ce gândește vecinul meu?", "Cât e ceasul la mine acum?", "Ce scrie în scrisoarea din sertarul meu?"]),
];
pub(crate) static SOCIAL_RASPUNSURI: [(&str, &[&str]); 7] = [
    ("salut", &["Salut! Cu ce te pot ajuta?", "Bună! Ce vrei să afli?", "Salut! Pune-mi o întrebare.", "Bună ziua! Cu ce te pot ajuta?"]),
    ("ce_faci", &["Sunt bine, mulțumesc! Cu ce te pot ajuta?", "Bine, mulțumesc. Tu ce faci?", "Sunt un program, dar merg bine. Ce vrei să afli?"]),
    ("multumesc", &["Cu plăcere!", "Cu plăcere! Mai ai o întrebare?", "Nicio problemă, cu plăcere!"]),
    ("la_revedere", &["La revedere! O zi bună!", "Pa! Pe curând!", "La revedere! Mai vorbim."]),
    ("cine_esti", &["Sunt Kronos, un model mic de limbă română, făcut de la zero.", "Mă numesc Kronos. Sunt un model mic de limbă română, făcut de la zero.", "Sunt Kronos, un program care scrie în română. Am fost făcut de la zero."]),
    ("ce_poti", &["Pot răspunde la întrebări scurte în română, mai ales despre lucruri din enciclopedie.", "Pot să răspund la întrebări scurte în română și să găsesc răspunsul într-un text pe care mi-l dai.", "Răspund la întrebări scurte în română. Cu un text alături, răspund mai bine."]),
    ("nu_stiu", &["Nu știu. Nu am de unde să știu asta.", "Nu știu asta.", "Nu pot să știu asta, îmi pare rău."]),
];
pub const PLAFON_PE_TIP: usize = 1000;
pub const SAMANTA_GENERATOR: i128 = 1126;
pub const SAMANTA_DEOPARTE: i128 = 126;
pub const FRACTIE_DEOPARTE: f64 = 0.05;
