//! In which encoding is a page that does not say it? Looked for in the text itself: every encoding that the old pages of the
//! world used is tried, and the letters that come out are weighed against those of the languages written with it.
//!
//! The tables are ours: the letters of each language beyond a–z, the more frequent first, and the commonest signs of Chinese,
//! Japanese and Korean. A page in UTF-8 that does not say so is not told apart from the others on purpose: the "HTML" standard
//! (and the tests of the browsers) want the author to say it.

use crate::encoding;
use alloc::string::String;
use alloc::vec::Vec;

/// A way of writing: the name of the encoding, the language (as in the address of a site: "ro", "pl"), what it looks like.
struct Way {
    name: &'static str,
    tongue: &'static str,
    look: Look,
}
enum Look {
    /// Latin letters besides a–z, the more frequent first.
    Latin(&'static str),
    /// Another alphabet: all its letters, the more frequent first.
    Own(&'static str),
    Thai,
    /// Two bytes for a sign: those that fill half of any text.
    Signs(&'static str),
}
use Look::*;

const ROMANIAN: &str = "ăîâșțşţ";
const RUSSIAN: &str = "оеаинтсрвлкмдпуяыьгзбчйхжшюцщэфъё";
const UKRAINIAN: &str = "оаниіевртслкудмпзябьгчйхжїцшюєщфґ";
const BULGARIAN: &str = "аеиотнрсвлкпдмзгбуъячцщшйхжфюь";
const SERBIAN: &str = "аиоенрстукјвдмплзбгчшхцжљњћђџф";
const GREEK: &str = "αοιετσνηυρπκμλςάωίόέγήδθφχβύξζώψϊϋΐΰ";
const ARABIC: &str = "اليمونرتبةعدسفهكقأحجشصطخىضذثزءغئإظآؤ";
const PERSIAN: &str = "ایرندهموتبسلشکيكزفگعخقجآپحصطچضظغذئثژء";
const HEBREW: &str = "יוהלאמרתבשנעדחקפםצטגכזןסךץף";
const YIDDISH: &str = "יאענרטדסװלגםױקבשהפזוכײמצךןחףץתַָ";
const CHINESE: &str = "的一是不了在人有我他这中大来上国个到说们为子和你地出道也时年得就那要下以生会自着去之过家学对可她里后小么心多天而能好都然没日于起还发成事只作当想看文无开手十用主行方又如前所本见经头面公同三已老从动两长知民样现分将外但身些与高意进把法此实回二理美点月明其种声全工己话儿者向情部正名定女问力机给等几很业最间新什打便位因重被走电四第门相次东政海口使教西再平真听世气信北少关并内加化由却代军产入先山五太水万市眼体别处总才场师书比住员九笑性通目华报立马命张活难神数件安表原车白应路期叫死常提感金何更反合放做系计或司利受光王果亲界及今京务制解各任至清物台象记边共风战干接它许八特觉望直服毛林题建南度统色字请交爱让认算论百吃义科怎元社术结六功指思非流每青管夫连远资队跟带花快条院变联言权往展该领传近留红治决周保达办运武半候七必城父强步完革深区即求品士转量空甚众技轻程告江语英基派满式李息写呢识极令黄德收脸钱党倒未持取设始版双历越史商千片容研像找友孩站广改议形委早房音火际则首单据导影失拿网香似斯专石若兵弟谁校读志飞观争究包组造落视济喜离虽坏兴阳息测试验编码字符网页";
const TAIWANESE: &str = "的一是不了在人有我他這中大來上國個到說們為子和你地出道也時年得就那要下以生會自著去之過家學對可她里後小麼心多天而能好都然沒日於起還發成事只作當想看文無開手十用主行方又如前所本見經頭面公同三已老從動兩長知民樣現分將外但身些與高意進把法此實回二理美點月明其種聲全工己話兒者向情部正名定女問力機給等幾很業最間新什打便位因重被走電四第門相次東政海口使教西再平真聽世氣信北少關並內加化由卻代軍產入先山五太水萬市眼體別處總才場師書比住員九笑性通目華報立馬命張活難神數件安表原車白應路期叫死常提感金何更反合放做系計或司利受光王果親界及今京務制解各任至清物台象記邊共風戰干接它許八特覺望直服毛林題建南度統色字請交愛讓認算論百吃義科怎元社術結六功指思非流每青管夫連遠資隊跟帶花快條院變聯言權往展該領傳近留紅治決周保達辦運武半候七必城父強步完革深區即求品士轉量空甚眾技輕程告江語英基派滿式測試驗編碼符網頁";
const KOREAN: &str = "이다는의에을하가고지은한로를기사도리서인대자어시나정일해그보스있으게아들부라과장제수원상전구적주만동안여것니면공문경비국와조화성년신위오학용세관연내요무소실었모마생방우단유치회분계드중선업금했개물미설음습트간통입당된거발할영진행재글등바출체건려교현되결양형론속산심반종강운합품검살본말감너없민법직외추명였시험테터인코딩문자";
const KANJI: &str = "日一人大年出本中子見国言上分生手自行者二間事思時気会十家女三前的方入小地合後目長場代私下立部学物月田何来彼話体動社知理山内同心発高実作当新世今書度明五戦力名金性対意用男主通関文屋感郎業定政持道外取所現最化四先民身不口川東相法全聞情野考向平成軍開教経信近以語面連問原顔正機九次数美回表声報要変神記和引治決太込受解市期様活頭組指説能葉流然初足円在調笑験字試";

const WAYS: &[Way] = &[
    // The first of those that weigh the same wins: the usual one.
    Way { name: "windows-1252", tongue: "fr", look: Latin("éèàêçîôâûùœëï") },
    Way { name: "windows-1252", tongue: "de", look: Latin("äüößé") },
    Way { name: "windows-1252", tongue: "es", look: Latin("óíáéñúü") },
    Way { name: "windows-1252", tongue: "pt", look: Latin("ãçéáíóêõúâôà") },
    Way { name: "windows-1252", tongue: "it", look: Latin("èàùòìéî") },
    Way { name: "windows-1252", tongue: "cat", look: Latin("àéèóíòçúïü") },
    Way { name: "windows-1252", tongue: "se", look: Latin("äåöé") },
    Way { name: "windows-1252", tongue: "dk", look: Latin("øåæéòó") },
    Way { name: "windows-1252", tongue: "nl", look: Latin("ëéïèöü") },
    Way { name: "windows-1252", tongue: "is", look: Latin("ðáíþæöóéúý") },
    Way { name: "windows-1252", tongue: "fi", look: Latin("äöåšž") },
    Way { name: "windows-1250", tongue: "ro", look: Latin(ROMANIAN) },
    Way { name: "windows-1250", tongue: "pl", look: Latin("ąęłżóśćńź") },
    Way { name: "windows-1250", tongue: "cz", look: Latin("íáéěčřžýšůúťňóď") },
    Way { name: "windows-1250", tongue: "sk", look: Latin("áíéčžýšúľťňôóäďĺŕ") },
    Way { name: "windows-1250", tongue: "hu", look: Latin("áéőíöóüűú") },
    Way { name: "windows-1250", tongue: "hr", look: Latin("čšžćđ") },
    Way { name: "windows-1250", tongue: "si", look: Latin("čšž") },
    Way { name: "ISO-8859-2", tongue: "ro", look: Latin(ROMANIAN) },
    Way { name: "ISO-8859-2", tongue: "pl", look: Latin("ąęłżóśćńź") },
    Way { name: "ISO-8859-2", tongue: "cz", look: Latin("íáéěčřžýšůúťňóď") },
    Way { name: "ISO-8859-2", tongue: "sk", look: Latin("áíéčžýšúľťňôóäďĺŕ") },
    Way { name: "ISO-8859-2", tongue: "hu", look: Latin("áéőíöóüűú") },
    Way { name: "ISO-8859-2", tongue: "hr", look: Latin("čšžćđ") },
    Way { name: "windows-1254", tongue: "tr", look: Latin("ıüşğçöİâî") },
    Way { name: "windows-1257", tongue: "lt", look: Latin("ėšųįūžąčę") },
    Way { name: "windows-1257", tongue: "lv", look: Latin("āīēšūņļžčķģ") },
    Way { name: "windows-1257", tongue: "ee", look: Latin("äõüöšž") },
    Way { name: "windows-1258", tongue: "vn", look: Latin("đưôơăâêéàáèíóúùíýãõ\u{300}\u{301}\u{309}\u{323}\u{303}") },
    Way { name: "windows-1251", tongue: "ru", look: Own(RUSSIAN) },
    Way { name: "windows-1251", tongue: "ua", look: Own(UKRAINIAN) },
    Way { name: "windows-1251", tongue: "bg", look: Own(BULGARIAN) },
    Way { name: "windows-1251", tongue: "rs", look: Own(SERBIAN) },
    Way { name: "KOI8-R", tongue: "ru", look: Own(RUSSIAN) },
    Way { name: "KOI8-U", tongue: "ua", look: Own(UKRAINIAN) },
    Way { name: "IBM866", tongue: "ru", look: Own(RUSSIAN) },
    Way { name: "ISO-8859-5", tongue: "ru", look: Own(RUSSIAN) },
    Way { name: "windows-1253", tongue: "gr", look: Own(GREEK) },
    Way { name: "ISO-8859-7", tongue: "gr", look: Own(GREEK) },
    Way { name: "windows-1256", tongue: "eg", look: Own(ARABIC) },
    Way { name: "windows-1256", tongue: "ir", look: Own(PERSIAN) },
    Way { name: "ISO-8859-6", tongue: "eg", look: Own(ARABIC) },
    Way { name: "windows-1255", tongue: "il", look: Own(HEBREW) },
    Way { name: "windows-1255", tongue: "yi", look: Own(YIDDISH) },
    Way { name: "ISO-8859-8", tongue: "il", look: Own(HEBREW) },
    Way { name: "windows-874", tongue: "th", look: Thai },
    Way { name: "Shift_JIS", tongue: "jp", look: Signs(KANJI) },
    Way { name: "EUC-JP", tongue: "jp", look: Signs(KANJI) },
    Way { name: "EUC-KR", tongue: "kr", look: Signs(KOREAN) },
    Way { name: "GBK", tongue: "cn", look: Signs(CHINESE) },
    Way { name: "Big5", tongue: "tw", look: Signs(TAIWANESE) },
];

/// How much of the page is looked at: its first bytes, and so many pieces that are not ASCII.
const FAR: usize = 1 << 20;
const PIECES: usize = 4000;

/// The parts of the page that are not plain ASCII, with the words around them; what stands between `<script>` and its end, or in
/// `<style>`, says little of the language, but it does no harm.
fn parts(b: &[u8]) -> Vec<u8> {
    let b = &b[..b.len().min(FAR)];
    let mut out = Vec::new();
    let (mut i, mut kept, mut seen) = (0, 0, 0);
    while i < b.len() && seen < PIECES {
        if b[i] < 0x80 {
            i += 1;
            continue;
        }
        // From the beginning of the word to the end of the next one.
        let from = (kept..i).rev().take(16).take_while(|k| b[*k].is_ascii_alphanumeric() || b[*k] == b'.' || b[*k] >= 0x80).last().unwrap_or(i).max(kept);
        if from > kept && !out.is_empty() {
            out.push(b' ');
        }
        // (A second byte may be ASCII: what follows is taken to a blank.)
        let mut to = i;
        while to < b.len() && (b[to] >= 0x80 || !matches!(b[to], b' ' | b'\n' | b'\r' | b'\t' | b'<')) {
            seen += (b[to] >= 0x80) as usize;
            to += 1;
        }
        out.extend_from_slice(&b[from..to]);
        kept = to;
        i = to;
    }
    out
}

/// Cases matter less than letters: the small one (simple forms only, which is all that these alphabets have).
fn small(c: char) -> char {
    match c {
        'İ' => 'İ',
        'I' => 'i',
        _ => {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(x), None) => x,
                _ => c,
            }
        }
    }
}
const ACCENT: core::ops::RangeInclusive<char> = '\u{300}'..='\u{323}';
fn letter(c: char) -> bool {
    c.is_alphabetic() && !matches!(c, 'ª' | 'º') || ACCENT.contains(&c) || ('\u{5b0}'..='\u{5c2}').contains(&c) || ('\u{64b}'..='\u{652}').contains(&c)
}
/// Signs that any text may have beside its words.
fn quiet(c: char) -> bool {
    matches!(c, '\u{a0}' | '“' | '”' | '„' | '‘' | '’' | '‚' | '«' | '»' | '‹' | '›' | '–' | '—' | '…' | '•' | '·' | '©' | '®' | '™' | '°' | '€' | '£' | '§' | '№' | '¿' | '¡' | '،' | '؛' | '؟' | '×' | '±' | '\u{200c}' | '\u{200d}' | '\u{200e}' | '\u{200f}' | '\u{ad}' | '²' | '³' | '½' | '¼' | '¾' | 'ª' | 'º')
}

/// How well a text reads as one of these ways. About 3 for a usual letter in its place, much less than nothing for what cannot be.
fn weigh(text: &str, way: &Way) -> i32 {
    let c: Vec<char> = text.chars().collect();
    let at = |i: usize| if i < c.len() { c[i] } else { ' ' };
    let mut sum = 0i32;
    for i in 0..c.len() {
        let x = c[i];
        if x.is_ascii() {
            continue;
        }
        let (prev, next) = (if i > 0 { c[i - 1] } else { ' ' }, at(i + 1));
        if x == '\u{fffd}' || ('\u{80}'..='\u{9f}').contains(&x) || ('\u{e000}'..='\u{f8ff}').contains(&x) {
            sum -= 12;
            continue;
        }
        if let Signs(common) = way.look {
            sum += sign(x, common, way.tongue);
            // One sign alone in a word of a–z: the second byte was a letter of it.
            if !matches!(x, '€' | '“' | '”' | '‘' | '’' | '…' | '·' | '—') && prev.is_ascii() && next.is_ascii() && (prev.is_ascii_alphanumeric() || next.is_ascii_alphanumeric()) {
                sum -= 9;
            }
            if matches!(x, 'ﾞ' | 'ﾟ') {
                // The two small marks belong to some of the kana only.
                sum += if ('ｳ'..='ﾎ').contains(&prev) { 3 } else { -7 };
            }
            continue;
        }
        if !letter(x) {
            sum += if !quiet(x) {
                -5
            } else if letter(prev) && letter(next) && !matches!(x, '’' | '\u{ad}' | '·' | '\u{200c}') {
                // A sign in the middle of a word.
                -5
            } else if matches!(x, 'ª' | 'º') {
                // "1º", "Mª", "nº"; not the end of a word.
                let own = prev.is_ascii_digit() || prev == '.' && i > 1 && c[i - 2].is_ascii_alphanumeric() || matches!(prev, 'n' | 'N') && !letter(if i > 1 { c[i - 2] } else { ' ' }) || prev.is_uppercase() && (i < 2 || !letter(c[i - 2]) || "IVXLCM".contains(prev) && "IVXLCM".contains(c[i - 2]));
                if own { 4 } else { -3 }
            } else if matches!(x, '²' | '³' | '½' | '¼' | '¾' | '±' | '×') && letter(prev) {
                -3
            } else if matches!(x, '¿' | '¡') && letter(next) && !letter(prev) && way.tongue == "es" {
                2
            } else if matches!(x, '€' | '£' | '©' | '\u{a0}') {
                1
            } else {
                0
            };
            continue;
        }
        let l = small(x);
        // A large letter after a small one in the same word.
        if x != l && x.is_uppercase() && letter(prev) && prev.is_lowercase() {
            sum -= 4;
        }
        // The same letter three times.
        if i > 1 && c[i - 1] == x && c[i - 2] == x {
            sum -= 6;
            continue;
        }
        // A word of one letter says nothing.
        let alone = !letter(prev) && !letter(next);
        match way.look {
            Latin(own) => {
                // Beside a letter of another alphabet there is no Latin word.
                if alone {
                    sum += if own.contains(l) && l != 'ş' && l != 'ţ' { 0 } else { -1 };
                    continue;
                }
                if ACCENT.contains(&x) {
                    sum += if "aeiouyâêôăơưAEIOUYÂÊÔĂƠƯ".contains(prev) && own.contains(x) { 4 } else { -8 };
                    continue;
                }
                sum += match own.chars().position(|k| k == l) {
                    Some(k) => (if k < 4 { 3 } else if k < 8 { 2 } else { 1 }) - misplaced(l, small(prev), small(next), way.tongue),
                    None => -4,
                };
            }
            Own(own) => {
                let n = own.chars().count();
                if alone && n > 0 {
                    sum -= 1;
                    continue;
                }
                // A word is written in one alphabet.
                if prev.is_ascii_alphabetic() || next.is_ascii_alphabetic() {
                    sum -= 3;
                }
                sum += match own.chars().position(|k| k == l) {
                    Some(k) => (if k * 3 < n { 3 } else if k * 3 < 2 * n { 1 } else { -1 }) - misplaced(l, small(prev), small(next), way.tongue),
                    None => -4,
                };
                if way.tongue == "eg" && x == 'ا' && next == 'ل' && !letter(prev) {
                    sum += 3;
                }
                if way.tongue == "il" && matches!(x, 'ם' | 'ן' | 'ץ' | 'ף' | 'ך') {
                    // These five are only at the end of a word, which in old ISO-8859-8 pages is its first sign: they are
                    // written as one sees them, from left to right.
                    let backwards = way.name == "ISO-8859-8";
                    let (end, begin) = (letter(prev) && !letter(next), !letter(prev) && letter(next));
                    let right = if backwards { begin } else { end };
                    sum += if right { 3 } else { -6 };
                }
            }
            Thai => {
                let mark = |k: char| matches!(k, '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}');
                let main = |k: char| ('\u{e01}'..='\u{e2e}').contains(&k);
                if prev.is_ascii_alphanumeric() || next.is_ascii_alphanumeric() {
                    sum -= 4;
                }
                sum += if mark(x) {
                    if main(prev) || mark(prev) && !('\u{e34}'..='\u{e39}').contains(&x) { 4 } else { -8 }
                } else if ('\u{e40}'..='\u{e44}').contains(&x) {
                    if main(next) { 3 } else { -8 }
                } else if matches!(x, '\u{e30}' | '\u{e32}' | '\u{e33}') {
                    if main(prev) || mark(prev) { 3 } else { -6 }
                } else if "นรอกงมยลวดทสตปบคหพชขจถ".contains(x) {
                    2
                } else {
                    0
                };
            }
            Signs(_) => {}
        }
    }
    sum
}

/// Letters that cannot stand just anywhere: > 0 = this one is strange here.
fn misplaced(l: char, prev: char, next: char, tongue: &str) -> i32 {
    // ("manhã" is right, but seldom.)
    if tongue == "pt" && l == 'ã' && !letter(next) {
        return 2;
    }
    let strange = match (tongue, l) {
        ("pt", 'ã') => !(matches!(next, 'o' | 'e' | 's') || !letter(next)),
        ("pt", 'õ') => next != 'e',
        ("pt" | "fr", 'â') => !letter(next),
        ("pt" | "fr" | "cat" | "es", 'ç') => matches!(next, 'e' | 'i') || tongue == "es",
        ("fr", 'î') => !letter(next),
        ("gr", 'ς') => letter(next),
        ("gr", 'σ') => !letter(next),
        ("ru" | "ua", 'ь' | 'ы') => !letter(prev) || "аеиоуяюэ".contains(prev),
        ("bg" | "ru", 'ъ') => !letter(prev) && tongue == "ru",
        ("tr", 'ğ') => !letter(prev) || !"aeıioöuüâ".contains(prev),
        ("is", 'ð') => !letter(prev),
        ("eg" | "ir", 'ة' | 'ى') => letter(next),
        ("eg" | "ir", 'ء') => false,
        _ => false,
    };
    if strange { 5 } else { 0 }
}

/// A sign of two bytes, for both of them.
fn sign(x: char, common: &str, tongue: &str) -> i32 {
    let jp = tongue == "jp";
    match x {
        '\u{3041}'..='\u{3093}' => if jp { 7 } else { -2 },
        '\u{30a1}'..='\u{30f6}' | 'ー' => if jp { 5 } else { -2 },
        // Half as wide, one byte each.
        '\u{ff66}'..='\u{ff9f}' => if jp { 1 } else { -4 },
        '。' | '、' | '，' | '「' | '」' | '（' | '）' | '\u{3000}' | '・' | '？' | '！' | '：' | '；' | '《' | '》' | '．' => 2,
        '\u{ff61}'..='\u{ff65}' => if jp { 1 } else { -4 },
        '\u{ac00}'..='\u{d7a3}' => if tongue != "kr" { -8 } else if common.contains(x) { 6 } else { 2 },
        '\u{4e00}'..='\u{9fa5}' => if tongue == "kr" { -2 } else if common.contains(x) { 6 } else if jp { 0 } else { 1 },
        '\u{ff01}'..='\u{ff5e}' => 0,
        '€' | '“' | '”' | '‘' | '’' | '…' | '·' | '—' => 0,
        _ => -6,
    }
}

/// The encoding of a page that does not say it, guessed from its bytes (the more of them, the better; at best all). `host` = the name
/// of its site ("www.ziar.ro"): the country decides between guesses that are as good. ASCII alone, or nothing better: windows-1252.
pub fn guess(b: &[u8], host: &str) -> &'static str {
    let text = parts(b);
    // (What is UTF-8 is left as it is: see above.)
    if text.iter().all(|c| *c < 0x80 || *c == 0xA0) || core::str::from_utf8(b).is_ok() || core::str::from_utf8(b).is_err_and(|e| e.error_len().is_none() && b[..e.valid_up_to()].iter().any(|c| *c >= 0x80)) {
        return "windows-1252";
    }
    let country = host.rsplit('.').next().unwrap_or("");
    let (mut best, mut most) = ("windows-1252", i32::MIN);
    let (mut last, mut read) = ("", String::new());
    for w in WAYS {
        if w.name != last {
            read = encoding::decode(w.name, &text, false).unwrap_or_default();
            last = w.name;
        }
        let mut n = weigh(&read, w);
        if n > 0 && (w.tongue == country || w.tongue == "dk" && country == "no" || w.tongue == "de" && matches!(country, "at" | "ch") || w.tongue == "pt" && country == "br" || w.tongue == "eg" && matches!(country, "sa" | "ae" | "iq" | "ma")) {
            n += 2 + n / 8;
        }
        // (One letter alone is no language.)
        let least = if w.tongue == country { 0 } else { 3 };
        if (n > least || w.name == "windows-1252") && n > most + if w.name != best && best == "windows-1252" { 1 } else { 0 } {
            (best, most) = (w.name, n);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same text written in an encoding and given without a name.
    fn back(name: &str, text: &str, host: &str) -> &'static str {
        guess(&encoding::encode_html(name, text), host)
    }

    #[test]
    fn old_romanian_pages() {
        let news = "<title>Ziarul de azi</title><p>Guvernul a hotărât ieri că şcolile vor rămâne închise până săptămâna viitoare, iar părinţii vor fi anunţaţi.</p>";
        assert_eq!(back("windows-1250", news, ""), "windows-1250");
        // (The letters of Romanian are at the same places in both; what is of the other alone is the quotes.)
        assert_eq!(back("windows-1250", "<p>„Bună ziua”, a spus bătrânul şi a plecat.", ""), "windows-1250");
        assert_eq!(back("windows-1250", "<p>pîine, sînt, cînd, tîrziu, pămînt", ""), "windows-1250");
        assert_eq!(back("windows-1250", "<h1>Casa mea e mică</h1>", "www.casa.ro"), "windows-1250");
        assert_eq!(back("windows-1250", "<b>PREŢURI ŞI CONDIŢII", ""), "windows-1250");
        assert_eq!(guess("<p>Ştiri în română, părinţi".as_bytes(), "x.ro"), "windows-1252", "UTF-8 has to be said");
        assert_eq!(guess(b"<p>numai ASCII", "x.ro"), "windows-1252");
    }

    #[test]
    fn the_west_stays_as_it_is() {
        for t in [
            "Déjà vu, l'été à la plage où l'on dîne ; ça me plaît, Noël, cœur",
            "Über die Brücke geht's nach Köln, schöne Grüße, Straße",
            "El niño comió mañana en España. ¿Qué tal? ¡Adiós! Nº 5, 1ª, Mª José",
            "Não há informações sobre a situação, porém você já começou amanhã",
            "perché così è più, città, 1º, XIVº",
            "© 2004 – “Quotes” and ’apostrophes’… 5 € only, 20°",
            "På svenska är det här en fråga om kött, øl og æbler",
            "Það er íslenska, þú sérð það á stöfunum",
            "a\u{a0}b\u{a0}\u{a0}c\u{a0}\u{a0}\u{a0}",
        ] {
            assert_eq!(back("windows-1252", t, ""), "windows-1252", "{t}");
        }
    }

    #[test]
    fn neighbours_and_farther() {
        for (n, t) in [
            ("windows-1250", "Zażółć gęślą jaźń, dziś są święta"),
            ("ISO-8859-2", "Zażółć gęślą jaźń, dziś są święta"),
            ("windows-1250", "Příliš žluťoučký kůň úpěl ďábelské ódy"),
            ("ISO-8859-2", "Příliš žluťoučký kůň úpěl ďábelské ódy"),
            ("windows-1250", "Öt szép szűzlány őrült írót nyúz, kőműves"),
            ("windows-1251", "Съешь же ещё этих мягких французских булок да выпей чаю"),
            ("KOI8-R", "Съешь же ещё этих мягких французских булок да выпей чаю"),
            ("IBM866", "Съешь же ещё этих мягких французских булок да выпей чаю"),
            ("windows-1251", "Това е българска страница за новини от днес и вчера"),
            ("windows-1253", "Αυτή είναι μια ελληνική σελίδα με νέα από όλη τη χώρα"),
            ("windows-1254", "Bugün hava çok güzel, dışarı çıkıp yürüyüş yapalım; ışık, ağaç"),
            ("windows-1255", "זהו דף ישן בעברית שאינו אומר באיזה קידוד הוא כתוב"),
            ("windows-1256", "هذه صفحة قديمة باللغة العربية لا تقول بأي ترميز كتبت"),
            ("Shift_JIS", "このページは文字コードを言いません。東京の天気"),
            ("EUC-JP", "このページは文字コードを言いません。東京の天気"),
            ("EUC-KR", "이 페이지는 어떤 문자 코드로 쓰였는지 말하지 않습니다"),
            ("GBK", "这个网页没有说明它使用的是什么编码，中国的新闻"),
            ("Big5", "這個網頁沒有說明它使用的是什麼編碼，台灣的新聞"),
            ("windows-874", "หน้านี้ไม่ได้บอกว่าใช้รหัสอะไรในการเขียน"),
        ] {
            assert_eq!(back(n, t, ""), n, "{t}");
        }
    }
}
