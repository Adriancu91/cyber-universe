//! Filtrul articolelor Wikipedia al lanțului de conversație Kronos (veriga C2, prima bucată): perechea întrebare →
//! răspuns din primul paragraf al unui articol, exact ca `unelte/conversatie_wikipedia.py` (v3) rulat cu Python 3.12.
//! Scris de noi din citirea uneltei (descrierea regulilor: `../FORMAT.md` §23), pe motorul [`crate::rex`].
//!
//! - [`articole`]: textul curat `…<|endoftext|>…` → articolele, ca `articole(cale)`;
//! - [`Filtru::curata_inceputul`], [`Filtru::pereche_din`]: primul paragraf fără parantezele scurte și perechea;
//! - [`Filtru::propozitie_rupta`], [`Filtru::are_lista`], [`Filtru::numeral_fara_de`], [`Filtru::greseala_de_tipar`]:
//!   filtrele folosite și de alte unelte (`conversatie_text.py`);
//! - [`oamenii_dupa_prenume`]: „Ce a fost X Y?” → „Cine a fost X Y?” după prenumele oamenilor.
//!
//! Listele de cuvinte (`LOCURI`, `PROFESII`, …) și tiparele sunt **datele** uneltei, copiate neschimbate.
//! Lungimile și tăieturile sunt în caractere (puncte de cod), ca în Python.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::pyjson;
use crate::json::Json;
use crate::rex::{Regex, I, S};
use crate::text_py::{cuvinte, e_spatiu, mici, strip};
use crate::unicode_clase::DECIMAL;
use crate::unicode_ascii::{ASCII, GOL};
use crate::unicode_sus::SUS;

fn in_intervale(t: &[(u32, u32)], c: u32) -> bool {
    t.binary_search_by(|&(a, b)| {
        if b < c {
            core::cmp::Ordering::Less
        } else if a > c {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    })
    .is_ok()
}

/// `c.isupper()` din Python, pe un caracter.
pub fn e_mare(c: char) -> bool {
    in_intervale(&SUS, c as u32)
}

/// Valoarea unei cifre zecimale (`int(c)`; cifrele Unicode vin în șiruri de câte 10, de la 0: verificat de
/// `proba/tabel_sus.py`).
fn cifra(c: char) -> u64 {
    let c = c as u32;
    let i = DECIMAL.partition_point(|&(_, b)| b < c);
    ((c - DECIMAL[i].0) % 10) as u64
}

fn ch(s: &str) -> Vec<char> {
    s.chars().collect()
}

fn lungime(s: &str) -> usize {
    s.chars().count()
}

/// `s.strip(semne)`.
fn strip_semne<'a>(s: &'a str, semne: &str) -> &'a str {
    s.trim_matches(|c| semne.contains(c))
}

/// `s[n:]` (în caractere).
fn de_la(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[i..],
        None => "",
    }
}

/// `s[:-1]`.
fn fara_ultimul(s: &str) -> &str {
    match s.char_indices().last() {
        Some((i, _)) => &s[..i],
        None => "",
    }
}

const TEXT_INTERZISE: &str = "=|{}[]<>#*•";
const T_LOCURI: &str = "sat oraș municipiu comună râu lac munte stat țară regiune județ insulă localitate cartier fluviu vârf deal peninsulă district provincie capitală comitat";
const T_PROFESII: &str = "actor actriță cântăreț cântăreață politician politiciană general regizor regizoare jucător jucătoare
scriitor scriitoare poet poetă pictor pictoriță compozitor compozitoare fotbalist fotbalistă sportiv sportivă cercetător
profesor profesoară inginer medic preot episcop rege regină prinț prințesă împărat împărăteasă filozof filosof istoric
matematician fizician chimist biolog arhitect sculptor muzician dirijor jurnalist jurnalistă avocat judecător economist
diplomat militar ofițer boxer ciclist atlet atletă handbalist handbalistă baschetbalist baschetbalistă model fotomodel
prezentator prezentatoare rapper solist solistă chitarist pianist pianistă violonist dansator balerină fotograf scenarist
producător antreprenor teolog lingvist filolog critic traducător traducătoare sfânt cardinal papă duce ducesă conte
contesă voievod domnitor senator deputat ministru președinte primar astronom geograf botanist zoolog explorator navigator
aviator pilot alpinist șahist tenismen gimnast gimnastă înotător înotătoare canotor canotoare luptător halterofil schior
patinator patinatoare arbitru antrenor informatician fost fostă";
const T_NATIONALITATI: &str = "român românc rus kazah ceh german francez american englez italian spaniol polonez ungur maghiar
sârb croat bulgar grec turc chinez japonez brazilian argentinian mexican canadian australian belgian olandez neerlandez
suedez norvegian danez finlandez elvețian austriac portughez irlandez scoțian ucrainean moldovean chilian cilian slovac
sloven bosniac albanez estonian leton lituanian belarus georgian armean azer israelian egiptean indian pakistanez iranian
irakian sirian libanez coreean vietnamez thailandez filipinez indonezian columbian venezuelean peruan uruguayan
paraguayan bolivian ecuadorian cubanez nigerian kenyan sud-african galez britanic islandez luxemburghez";
const T_NEPERSOANE: &str = "film serial album proiect joc roman program post partid club companie firmă grup ziar revistă trupă
formație cântec single operă festival monument tablou produs vehicul avion automobil tanc vas navă dans fel preparat
sport limbaj dialect stil curent concurs premiu turneu episod sistem aparat instrument organizație institut";
const T_ADJECTIVE_INAINTE: &str = "fost fostă important importantă mare celebru celebră cunoscut cunoscută renumit renumită
faimos faimoasă talentat talentată prolific prolifică influent influentă reputat reputată eminent eminentă";
const T_PERSOANE_IN_PLUS: &str = "dramaturg dramaturgă activist activistă cineast cineastă cântăreț cântăreață compozitoare
eseist eseistă romancier romancieră publicist publicistă cărturar savant savantă om femeie bărbat călugăr călugăriță
mitropolit patriarh pictoriță graficiană grafician artist artistă animator animatoare comic cântăreață ilustrator
ilustratoare poetă vocalist vocalistă interpret interpretă textier textieră muzicolog muzicologă aforist folclorist
etnograf arheolog arheologă psiholog psihologă sociolog sociologă antropolog filantrop om de afaceri
prozator prozatoare memorialist memorialistă nuvelist nuvelistă jurist juristă bancher industriaș negustor comerciant
revoluționar revoluționară monah monahie ierarh arhiepiscop arhimandrit egumen stareț stareță gravor medalist
medalistă desenator desenatoare caricaturist caricaturistă cineast designer creator creatoare tehnician cartograf
gastroenterolog cardiolog chirurg neurolog psihiatru farmacist farmacistă veterinar dentist stomatolog fiziolog
anatomist genetician biochimist geolog geologă meteorolog oceanograf astrofizician fizician fiziciană chimistă
matematiciană biologă istoriografă istoriograf cronicar cronicăreasă bibliograf bibliotecar editor editoare
tipograf librar ziarist ziaristă reporter reporteră comentator comentatoare critic poet poetă versificator
compozitor muzicolog organist organistă violoncelist violoncelistă flautist trompetist baterist basist chitaristă
cântăreață-compozitoare actor-regizor sculptoriță arhitectă ingineră inventator inventatoare aviatoare cosmonaut
astronaut marinar amiral comandant mareșal colonel căpitan locotenent soldat partizan luptător spion
activist sindicalist ideolog teoretician strateg politolog jurisconsult notar procuror magistrat
trăgător trăgătoare maior sublocotenent plutonier sergent caporal general-maior contraamiral viceamiral
mineralog mineraloagă prelat agronom agronomă magnat supraviețuitor supraviețuitoare criminal misionar misionară
scenograf scenografă evreu evreică personalitate microbiolog epidemiolog boier boieroaică domn domniță esperantist
esperantistă comedian comediană specialist specialistă personaj soție soț fiu fiică copil";
const T_NEPERSOANE_IN_PLUS: &str = "accident eveniment război bătălie luptă masacru cutremur incendiu atentat dezastru
catastrofă epidemie pandemie asediu campionat ediție sezon competiție meci conflict revoluție răscoală criză
alegeri referendum tratat acord lege genocid naufragiu explozie medalie ordin decorație distincție versiune
ediție reeditare";
const T_DUPA_NUMERAL: &str = "de și sau în la pe cu din a al ale ai până spre dintre între peste sub după pentru ce care
ianuarie februarie martie aprilie mai iunie iulie august septembrie octombrie noiembrie decembrie
km m cm mm kg g t ha l mp km² m² î d";
const T_SPORTIVI: &str = "fotbalist fotbalistă jucător jucătoare sportiv sportivă boxer ciclist ciclistă atlet atletă handbalist
handbalistă baschetbalist baschetbalistă tenismen gimnast gimnastă înotător înotătoare canotor canotoare luptător
luptătoare halterofil halterofilă schior schioare patinator patinatoare arbitru antrenor scrimer scrimeră judoka
voleibalist voleibalistă hocheist pilot bober jucătoare";
const T_LOCURI_MICI: &str = "sat comună localitate cătun cartier așezare raion district comitat";

const PREPOZITII_LA_INCEPUT: [&str; 18] = [
    "Un", "O", "Niște", "Unul", "Una", "În", "La", "Din", "Pe", "Prin", "După", "Pentru", "Cu", "Între", "Despre", "Sub",
    "Spre", "Dintre",
];
const INCEPUT_DEFINITIE: [&str; 16] = [
    "un ", "o ", "unul ", "una ", "cel ", "cea ", "cei ", "cele ", "singurul ", "singura ", "al ", "a ", "localitatea",
    "satul", "denumirea", "numele",
];
const RESEDINTA: [&str; 3] = ["localitatea de reședință", "satul de reședință", "o așezare"];

fn multime(t: &str) -> BTreeSet<String> {
    cuvinte(t).map(String::from).collect()
}

fn incepe_cu(s: &str, v: &[&str]) -> bool {
    v.iter().any(|p| s.starts_with(p))
}

/// Perechea scoasă dintr-un articol (dicționarul întors de `pereche_din`, aceleași chei, aceeași ordine).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pereche {
    pub tip: String,
    pub intrebare: String,
    pub raspuns: String,
    pub mic: bool,
    /// `len(articol)`, în caractere.
    pub lungime: usize,
    pub x: String,
    pub verb: String,
    pub poate_om: bool,
}

impl Pereche {
    /// Dicționarul, ca `pereche_din` (pentru `json.dumps`).
    pub fn json(&self) -> Json {
        Json::Obiect(alloc::vec![
            (String::from("tip"), Json::text(&self.tip)),
            (String::from("intrebare"), Json::text(&self.intrebare)),
            (String::from("raspuns"), Json::text(&self.raspuns)),
            (String::from("mic"), Json::Bool(self.mic)),
            (String::from("lungime"), Json::Int(self.lungime as i64)),
            (String::from("x"), Json::text(&self.x)),
            (String::from("verb"), Json::text(&self.verb)),
            (String::from("poate_om"), Json::Bool(self.poate_om)),
        ])
    }

    /// `json.dumps(p, ensure_ascii=False)`.
    pub fn scrie(&self) -> String {
        pyjson::scrie_pe_rand(&self.json())
    }
}

/// Tiparele și listele uneltei, compilate o dată.
pub struct Filtru {
    locuri: BTreeSet<String>,
    profesii: BTreeSet<String>,
    nationalitati: Vec<String>,
    nepersoane: BTreeSet<String>,
    adjective_inainte: BTreeSet<String>,
    persoane_in_plus: BTreeSet<String>,
    nepersoane_in_plus: BTreeSet<String>,
    dupa_numeral: BTreeSet<String>,
    sportivi: BTreeSet<String>,
    locuri_mici: BTreeSet<String>,
    semne_om_paranteza: Regex,
    anii_dupa_subiect: Regex,
    nascut: Regex,
    numerale_litere: Regex,
    numerale_cifre: Regex,
    acord: Regex,
    lipite: Regex,
    prep_semn: Regex,
    prep_si: Regex,
    goale: Regex,
    a_lui: Regex,
    verb: Regex,
    doua_puncte: Regex,
    rupt: Regex,
    prefix: Regex,
    propozitii: Regex,
    paranteza: Regex,
    prescurtare: Regex,
    paranteza_in_paranteza: Regex,
    spatii_multe: Regex,
    spatiu_semn: Regex,
    om_paragraf: Regex,
    loc_rest: Regex,
    lista_si: Regex,
    lista_inceput: Regex,
    cuvant_mic: Regex,
    paranteza_rupta: Regex,
    straine: Regex,
}

fn re(t: &str, f: u32) -> Regex {
    match Regex::nou(t, f) {
        Ok(r) => r,
        Err(e) => panic!("tiparul {} nu se compilează: {}", t, e.mesaj),
    }
}

impl Default for Filtru {
    fn default() -> Self {
        Self::nou()
    }
}

impl Filtru {
    pub fn nou() -> Filtru {
        Filtru {
            locuri: multime(T_LOCURI),
            profesii: multime(T_PROFESII),
            nationalitati: cuvinte(T_NATIONALITATI).map(String::from).collect(),
            nepersoane: multime(T_NEPERSOANE),
            adjective_inainte: multime(T_ADJECTIVE_INAINTE),
            persoane_in_plus: multime(T_PERSOANE_IN_PLUS),
            nepersoane_in_plus: multime(T_NEPERSOANE_IN_PLUS),
            dupa_numeral: multime(T_DUPA_NUMERAL),
            sportivi: multime(T_SPORTIVI),
            locuri_mici: multime(T_LOCURI_MICI),
            semne_om_paranteza: re(r"\([^()]*?\b(?:n\.|d\.)\s*(?:\d|[a-zăâîșț]+\s+\d)", 0),
            anii_dupa_subiect: re(
                r"[^(]{1,80}\(\s*(?:\d{1,2}\s+\w+\s+)?\d{3,4}\s*[–-]\s*(?:\d{1,2}\s+\w+\s+)?\d{3,4}[^)]*\)\s*(?:este|a fost)\b",
                0,
            ),
            nascut: re(r"\b(?:născut|născută|decedat|decedată)\b", 0),
            numerale_litere: re(
                r"\b(douăzeci|treizeci|patruzeci|cincizeci|șaizeci|șaptezeci|optzeci|nouăzeci|sute|sută|mii|mie|milioane|milion|miliarde|miliard)\s+([a-zăâîșț]+)\b",
                I,
            ),
            numerale_cifre: re(r"(?<![\d.,–-])\b(\d+)\s+([a-zăâîșț]+)\b", 0),
            acord: re(
                r"\bcel de-al \S+ [a-zăâîșț]+ a (?:celei|celui|unei|unui|lui)\b|\bcea de-a \S+ [a-zăâîșț]+ al (?:celei|celui|unei|unui|lui)\b|\b[a-zăâîșț]+ul a (?:celei|celui|unei|unui)\b",
                0,
            ),
            lipite: re(r"[a-zăâîșț][A-ZĂÂÎȘȚ]", 0),
            prep_semn: re(
                r"(?i)\b(de|din|la|cu|în|pe|lui|al|ale|ai|după|pentru|prin|către|despre|între|și|sau|ca|decât|iar)\s*[.,;:!?)]",
                0,
            ),
            prep_si: re(r"\b(de|din|la|cu|în|pe|după|pentru|prin|către|despre|între)\s+(și|sau|iar)\b", 0),
            goale: re(r#"\(\s*\)|„\s*”|"\s*"|«\s*»"#, 0),
            a_lui: re(r"\ba lui\s*[.,;:]", 0),
            verb: re(
                r"\b(este|sunt|era|erau|fost|fi|fie|are|au|avea|aveau|a|s-a|s-au|se|și-a|și-au|poate|pot|putea|devine|face|fac|\w+ează|\w+ește|\w+esc|\w+ază|\w+at|\w+ată|\w+ați|\w+ate|\w+it|\w+ită|\w+iți|\w+ite|\w+ut|\w+ută|\w+uți|\w+ute|\w+ât|\w+ește)\b",
                0,
            ),
            doua_puncte: re(r":\s*[.;]", 0),
            rupt: re(
                r"(?i)\b(circa de|aproximativ de|peste de|cu din|de de|la de|în de|din de|cu de|populație de locuitori|la,|are locuitori|avea locuitori|cu locuitori|cu sediul,|— sau —|—\s*—|de din|de în|de la,|de pe,)\b",
                0,
            ),
            prefix: re(r"^(?P<x>[A-ZĂÂÎȘȚ][^,;:]{1,60}?) (?P<verb>este|sunt|a fost|au fost) (?P<rest>\S.*)$", S),
            propozitii: re(r"(?<=[.!?])\s+(?=[A-ZĂÂÎȘȚ„])", 0),
            paranteza: re(r"\s*\(([^()]*)\)", 0),
            prescurtare: re(r"(?:\b[A-ZĂÂÎȘȚa-z]\.|\b(?:n|d|sec|etc|cca|aprox|nr|lb|î\.Hr|d\.Hr)\.)$", 0),
            paranteza_in_paranteza: re(r"\([^()]*\(", 0),
            spatii_multe: re(r"\s{2,}", 0),
            spatiu_semn: re(r"\s+([,.;:])", 0),
            om_paragraf: re(r"[^(]{1,80}\((?:n\.|născut|născută|\d{3,4}\s*[–-]\s*\d{3,4})[^)]*\)\s*(este|a fost)\b", 0),
            loc_rest: re(r"\b(din|în|situat|situată)\b", 0),
            lista_si: re(r" (?:și|sau) ", 0),
            lista_inceput: re(r"^\S+(?: \S+){0,2} (?:și|sau) ", 0),
            cuvant_mic: re(r"\b[a-zăâîșț]+\b", 0),
            paranteza_rupta: re(r"\s*\((?:[^()]*\bîn\s*,[^()]*|[^()]*\s)\)", 0),
            straine: re("[^\\x00-ɏ„”“–—’‘…²³°•·×]", 0),
        }
    }

    fn cauta(r: &Regex, s: &str) -> bool {
        r.search(&ch(s)).is_some()
    }

    /// `are_lista(p)`.
    pub fn are_lista(&self, p: &str) -> bool {
        let mut scurte = 0;
        for b in p.split(',').skip(1) {
            let b = strip_semne(b, " .;!?");
            let n = cuvinte(b).count();
            if 0 < n && n <= 3 {
                if scurte >= 1 && Self::cauta(&self.lista_si, b) {
                    return true;
                }
                scurte += 1;
                if scurte >= 3 {
                    return true;
                }
                continue;
            }
            if scurte >= 1 && self.lista_inceput.r#match(&ch(b)).is_some() {
                return true;
            }
            scurte = 0;
        }
        false
    }

    /// `numeral_fara_de(p)`: bucata găsită sau None.
    pub fn numeral_fara_de(&self, p: &str) -> Option<String> {
        let t = ch(p);
        for m in self.numerale_litere.finditer(&t) {
            if !self.dupa_numeral.contains(&mici(&m.text(2, &t).unwrap_or_default())) {
                return m.text(0, &t);
            }
        }
        for m in self.numerale_cifre.finditer(&t) {
            // int(m.group(1)): valoarea (oprită la 10^18, destul pentru comparații) și restul la 100, exact
            let (mut n, mut r100) = (0u64, 0u64);
            for c in m.text(1, &t).unwrap_or_default().chars() {
                let d = cifra(c);
                n = n.saturating_mul(10).saturating_add(d).min(1_000_000_000_000_000_000);
                r100 = (r100 * 10 + d) % 100;
            }
            if (1000..=2100).contains(&n) || (r100 < 20 && !(n >= 100 && r100 == 0)) {
                continue;
            }
            if !self.dupa_numeral.contains(&m.text(2, &t).unwrap_or_default()) {
                return m.text(0, &t);
            }
        }
        None
    }

    /// `propozitie_rupta(p)`: de ce e ruptă propoziția, sau None.
    pub fn propozitie_rupta(&self, p: &str) -> Option<&'static str> {
        let t = ch(p);
        if self.lipite.search(&t).is_some() {
            return Some("cuvinte lipite");
        }
        if self.prep_semn.search(&t).is_some() || self.a_lui.search(&t).is_some() {
            return Some("prepoziție fără cuvântul de după ea");
        }
        if self.prep_si.search(&t).is_some() {
            return Some("prepoziție urmată de „și”");
        }
        if self.goale.search(&t).is_some() || self.doua_puncte.search(&t).is_some() {
            return Some("paranteze sau ghilimele goale");
        }
        let nr = |c: char| t.iter().filter(|&&x| x == c).count();
        if nr('„') != nr('”') || nr('(') != nr(')') {
            return Some("ghilimele sau paranteze neînchise (propoziție tăiată)");
        }
        if Self::cauta(&self.prescurtare, p.trim_end_matches(e_spatiu)) {
            return Some("se termină într-o prescurtare (propoziție tăiată)");
        }
        if !Self::cauta(&self.verb, &mici(p)) {
            return Some("fără verb");
        }
        None
    }

    /// `greseala_de_tipar(text, numarate, raport, maxim)`: cuvântul sau None.
    pub fn greseala_de_tipar(&self, text: &str, numarate: &BTreeMap<String, u64>, raport: u64, maxim: u64) -> Option<String> {
        let get = |k: &str| numarate.get(k).copied().unwrap_or(0);
        let mic = ch(&mici(text));
        for m in self.cuvant_mic.finditer(&mic) {
            let cuvant = m.text(0, &mic).unwrap_or_default();
            let n = get(&cuvant);
            if n == 0 || n >= maxim {
                continue;
            }
            let rude = [
                format!("{}ă", cuvant),
                format!("{}a", cuvant),
                format!("{}e", cuvant),
                format!("{}i", cuvant),
                format!("{}u", cuvant),
                String::from(fara_ultimul(&cuvant)),
            ];
            if rude.iter().any(|r| *r != cuvant && get(r) >= raport * n) {
                return Some(cuvant);
            }
        }
        None
    }

    /// `curata_inceputul(articol, paranteza_max)`: primul paragraf fără parantezele scurte, sau None.
    pub fn curata_inceputul(&self, articol: &str, paranteza_max: usize) -> Option<String> {
        let paragraf = strip(strip(articol).split('\n').next().unwrap_or(""));
        let primul = paragraf.chars().next()?;
        if !e_mare(primul) || paragraf.chars().any(|c| TEXT_INTERZISE.contains(c)) {
            return None;
        }
        let p = ch(paragraf);
        let nr = |c: char| p.iter().filter(|&&x| x == c).count();
        if nr('(') != nr(')') || self.paranteza_in_paranteza.search(&p).is_some() {
            return None;
        }
        let par = self.paranteza.finditer(&p);
        if par.iter().any(|m| {
            let (a, b) = m.grupuri[1].unwrap();
            b - a > paranteza_max
        }) {
            return None;
        }
        let curat = self.paranteza.sub_cu(&p, |_, _| String::new());
        let unu = self.spatii_multe.sub_cu(&ch(&curat), |_, _| String::from(" "));
        let doi = self.spatiu_semn.sub_cu(&ch(&unu), |m, t| m.text(1, t).unwrap_or_default());
        Some(String::from(strip(&doi)))
    }

    /// `text_din(articol)` (`unelte/conversatie_text.py`): primul paragraf cu spațiile strânse, fără parantezele rupte,
    /// până la prima propoziție ruptă.
    pub fn text_din(&self, articol: &str) -> String {
        let primul = strip(articol).split('\n').next().unwrap_or("");
        let strans: Vec<&str> = cuvinte(primul).collect();
        let paragraf = self.paranteza_rupta.sub_cu(&ch(&strans.join(" ")), |_, _| String::new());
        let mut bune: Vec<String> = Vec::new();
        for p in self.propozitii.split(&ch(&paragraf)) {
            let p = p.unwrap_or_default();
            if self.propozitie_rupta(&p).is_some() || Self::cauta(&self.rupt, &p) || !p.ends_with(['.', '!', '?']) {
                break;
            }
            bune.push(p);
        }
        bune.join(" ")
    }

    /// `_STRAINE.search(text)`: un caracter din alt alfabet (în afara lui U+0000–U+024F și a câtorva semne).
    pub fn are_straine(&self, text: &str) -> bool {
        Self::cauta(&self.straine, text)
    }

    /// Filtrul pe articol din `conversatie_chat.candidati`, fără mulțimile de bucăți și fără ortografie (cer fișiere):
    /// perechea și textul, sau motivul (aceleași cuvinte ca unealta).
    pub fn articol_bun(&self, articol: &str) -> Result<(Pereche, String), &'static str> {
        let p = self.pereche_din(articol, 60, 30).ok_or("început necurat")?;
        let text = self.text_din(articol);
        let n = lungime(&text);
        let primul = cuvinte(&p.raspuns).next().unwrap_or("");
        if !(150..=700).contains(&n) || !text.starts_with(primul) || self.are_straine(&text) {
            return Err("textul prea scurt, prea lung sau rupt");
        }
        Ok((p, text))
    }

    /// `pereche_din(articol, paranteza_max, max_cuvinte)` (implicit 60 și 30).
    pub fn pereche_din(&self, articol: &str, paranteza_max: usize, max_cuvinte: usize) -> Option<Pereche> {
        let paragraf = strip(articol).split('\n').next().unwrap_or("");
        let curat = self.curata_inceputul(articol, paranteza_max)?;
        let propozitii = self.propozitii.split(&ch(&curat));
        let p0 = propozitii[0].clone().unwrap_or_default();
        let fara_semne = format!("{}.", p0.trim_end_matches(['.', '!', '?']));
        if Self::cauta(&self.prescurtare, &fara_semne) && lungime(&p0) < 40 {
            return None;
        }
        if p0.ends_with('.') {
            if let Some(ultim) = cuvinte(fara_ultimul(&p0)).last() {
                if Self::cauta(&self.prescurtare, &format!("{}.", ultim)) {
                    return None;
                }
            }
        }
        let t0 = ch(&p0);
        let m = self.prefix.r#match(&t0)?;
        if self.propozitie_rupta(&p0).is_some() {
            return None;
        }
        let mut x = String::from(strip(&m.text(1, &t0).unwrap_or_default()));
        let verb = m.text(2, &t0).unwrap_or_default();
        let rest = m.text(3, &t0).unwrap_or_default();
        if PREPOZITII_LA_INCEPUT.contains(&cuvinte(&x).next().unwrap_or("")) {
            return None;
        }
        let raspuns = String::from(strip(&p0));
        let n = lungime(&raspuns);
        if !(40..=350).contains(&n) || !raspuns.ends_with(['.', '!', '?']) || cuvinte(&raspuns).count() > max_cuvinte {
            return None;
        }
        if raspuns.chars().chain(x.chars()).any(|c| c == 'ǎ' || c == 'Ǎ') {
            return None;
        }
        if Self::cauta(&self.rupt, &raspuns)
            || self.are_lista(&raspuns)
            || self.numeral_fara_de(&raspuns).is_some()
            || Self::cauta(&self.acord, &raspuns)
        {
            return None;
        }
        let rs: Vec<&str> = cuvinte(&rest).collect();
        let cr: Vec<&str> = rs.iter().map(|c| strip_semne(c, ",.")).collect();
        let mut i = 1;
        while i + 1 < cr.len() && self.adjective_inainte.contains(cr[i]) {
            i += 1;
        }
        let cuvant = if cr.len() > i { cr[i] } else { "" };
        let la_locuri = self.locuri.contains(cuvant);
        let la_nepersoane = self.nepersoane.contains(cuvant);
        let la_nepersoane_plus = self.nepersoane_in_plus.contains(cuvant);
        let un = rest.starts_with("un ") || rest.starts_with("o ");
        let nationalitate = || {
            if rs.len() <= 2 {
                return false;
            }
            let c2 = mici(strip_semne(rs[2], ",."));
            self.nationalitati.iter().any(|n| c2.starts_with(n.as_str()))
                && !rs[2].chars().next().is_some_and(e_mare)
                && !(c2.ends_with("esc") || c2.ends_with("ească") || c2.ends_with("ești"))
                && !la_nepersoane
        };
        let mut om = (self.om_paragraf.r#match(&ch(paragraf)).is_some() && un && !la_locuri)
            || (un && self.profesii.contains(cuvant))
            || matches!(strip_semne(rs[0], ",."), "fiul" | "fiica")
            || (un && !la_locuri && nationalitate());
        let loc = (un && la_locuri) || incepe_cu(&rest, &RESEDINTA);
        let corp = de_la(articol, lungime(paragraf));
        om = om || (un && self.persoane_in_plus.contains(cuvant));
        let semne = self.semne_om_paranteza.search(&ch(paragraf)).is_some()
            || self.anii_dupa_subiect.r#match(&ch(paragraf)).is_some()
            || self.nascut.search(&t0).is_some();
        om = om || (semne && !la_locuri && !la_nepersoane && !la_nepersoane_plus);
        om = om
            || ((rest.starts_with("un fost ") || rest.starts_with("o fostă "))
                && !la_locuri
                && !la_nepersoane
                && !la_nepersoane_plus);
        if om && (la_nepersoane_plus || la_locuri) {
            om = false;
        }
        let mic = self.locuri_mici.contains(cuvant) || self.sportivi.contains(cuvant) || incepe_cu(&rest, &RESEDINTA);
        let primul = String::from(cuvinte(&x).next().unwrap_or(""));
        if !om
            && !x.contains(' ')
            && cuvinte(corp).any(|c| c == mici(&primul))
            && !corp.contains(&format!(" {} ", primul))
        {
            let mut c = x.chars();
            let p = c.next().map(|p| mici(&String::from(p))).unwrap_or_default();
            x = p + c.as_str();
        }
        if !om && !incepe_cu(&rest, &INCEPUT_DEFINITIE) {
            return None;
        }
        let (tip, intrebare) = if om {
            ("om", format!("Cine {} {}?", if verb == "a fost" { "a fost" } else { "este" }, x))
        } else if loc && Self::cauta(&self.loc_rest, &rest) {
            ("loc", format!("Unde se află {}?", x))
        } else if verb == "este" || verb == "sunt" {
            ("ce", format!("Ce {} {}?", if verb == "este" { "este" } else { "sunt" }, x))
        } else {
            ("ce", format!("Ce {} {}?", verb, x))
        };
        let xs: Vec<&str> = cuvinte(&x).collect();
        let poate_om = tip == "ce"
            && (2..=4).contains(&xs.len())
            && xs.iter().all(|c| c.chars().next().is_some_and(e_mare))
            && !la_locuri
            && !la_nepersoane
            && !la_nepersoane_plus
            && !self.locuri_mici.contains(cuvant);
        Some(Pereche {
            tip: String::from(tip),
            intrebare,
            raspuns,
            mic,
            lungime: lungime(articol),
            x: x.clone(),
            verb,
            poate_om,
        })
    }
}

/// `oamenii_dupa_prenume(candidati, minim)`: câte perechi s-au schimbat în „Cine …?”.
pub fn oamenii_dupa_prenume(candidati: &mut [Pereche], minim: usize) -> usize {
    let primul = |p: &Pereche| String::from(cuvinte(&p.x).next().unwrap_or(""));
    let mut prenume: BTreeMap<String, usize> = BTreeMap::new();
    let mut la_altele: BTreeMap<String, usize> = BTreeMap::new();
    for p in candidati.iter() {
        if p.tip == "om" {
            *prenume.entry(primul(p)).or_insert(0) += 1;
        } else if !p.poate_om {
            *la_altele.entry(primul(p)).or_insert(0) += 1;
        }
    }
    let mut schimbate = 0;
    for p in candidati.iter_mut() {
        let k = primul(p);
        let n = prenume.get(&k).copied().unwrap_or(0);
        if p.poate_om && n >= minim && n >= 2 * la_altele.get(&k).copied().unwrap_or(0) {
            p.tip = String::from("om");
            let v = if p.verb == "a fost" || p.verb == "au fost" { "a fost" } else { "este" };
            p.intrebare = format!("Cine {} {}?", v, p.x);
            schimbate += 1;
        }
    }
    schimbate
}

/// `articole(cale)`: textul fișierului (citit ca text: `\r\n` și `\r` → `\n`) tăiat la `<|endoftext|>`; ultima bucată
/// intră doar dacă nu e goală după `strip()`.
pub fn articole(text: &str) -> Vec<String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut parti: Vec<String> = t.split("<|endoftext|>").map(String::from).collect();
    let ultima = parti.pop().unwrap_or_default();
    if !strip(&ultima).is_empty() {
        parti.push(ultima);
    }
    parti
}

/// `normalizat(text)` (`unelte/genereaza_conversatie.py`): litere mici, NFKD, fără semnele combinante, doar
/// `[a-z0-9 ]`, cu spațiile strânse. Se face caracter cu caracter după `lower()`, cu tabelul `unicode_ascii.rs`.
pub fn normalizat(text: &str) -> String {
    let mut s = String::new();
    for c in mici(text).chars() {
        let u = c as u32;
        if in_intervale(&GOL, u) {
            continue;
        }
        match ASCII.binary_search_by_key(&u, |&(x, _)| x) {
            Ok(i) => s.push_str(ASCII[i].1),
            Err(_) => s.push(if c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ' { c } else { ' ' }),
        }
    }
    let v: Vec<&str> = s.split(' ').filter(|x| !x.is_empty()).collect();
    v.join(" ")
}

/// `cheie_subiect(x)` (`conversatie_chat.py`) = `normalizat(x)`.
pub fn cheie_subiect(x: &str) -> String {
    normalizat(x)
}

/// `bucati(text, n)`: toate șirurile de `n` cuvinte la rând din `normalizat(text)` (implicit n = 8, `FRAGMENT`).
pub fn bucati(text: &str, n: usize) -> BTreeSet<String> {
    let t = normalizat(text);
    let w: Vec<&str> = t.split(' ').filter(|x| !x.is_empty()).collect();
    let mut out = BTreeSet::new();
    if n == 0 {
        // range(len + 1) de șiruri goale: Python dă {""}
        out.insert(String::new());
        return out;
    }
    if w.len() >= n {
        for i in 0..=w.len() - n {
            out.insert(w[i..i + n].join(" "));
        }
    }
    out
}
