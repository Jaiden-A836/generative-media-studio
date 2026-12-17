//! Phoneme inventory, rule-based English pronunciation and syllabification.
//!
//! The rules are deliberately small: they produce a readable, singable
//! approximation of English, which is what the formant synthesizer needs.

use std::collections::HashMap;

/// How a phoneme is produced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Vowel,
    Diphthong,
    Nasal,
    Liquid,
    /// Frication from a noise band: `(center Hz, Q, amplitude)`.
    Fricative {
        voiced: bool,
        center: f64,
        q: f64,
        amp: f64,
    },
    /// Closure, burst and aspiration.
    Stop {
        voiced: bool,
        center: f64,
        q: f64,
        amp: f64,
    },
    /// Stop released into a fricative.
    Affricate {
        voiced: bool,
        center: f64,
        q: f64,
        amp: f64,
    },
    Aspirate,
}

/// Acoustic definition of one phoneme for an adult male vocal tract.
#[derive(Debug, Clone, Copy)]
pub struct Def {
    pub sym: &'static str,
    pub kind: Kind,
    /// First three formants in Hz.
    pub f: [f64; 3],
    /// Formants at the end of a diphthong.
    pub end_f: Option<[f64; 3]>,
    /// Nominal spoken duration in seconds.
    pub dur: f64,
}

/// Builds a phoneme definition from its formants and manner.
const fn def(sym: &'static str, kind: Kind, f: [f64; 3], dur: f64) -> Def {
    Def {
        sym,
        kind,
        f,
        end_f: None,
        dur,
    }
}

/// Builds a diphthong definition that glides between two vowel targets.
const fn dip(sym: &'static str, f: [f64; 3], end: [f64; 3], dur: f64) -> Def {
    Def {
        sym,
        kind: Kind::Diphthong,
        f,
        end_f: Some(end),
        dur,
    }
}

/// Builds a fricative definition with its noise band and voicing.
const fn fric(sym: &'static str, voiced: bool, center: f64, q: f64, amp: f64, dur: f64) -> Def {
    def(
        sym,
        Kind::Fricative {
            voiced,
            center,
            q,
            amp,
        },
        [400.0, 1400.0, 2500.0],
        dur,
    )
}

/// Builds a stop definition with its closure, burst and voicing.
const fn stop(sym: &'static str, voiced: bool, center: f64, q: f64, amp: f64, f2: f64) -> Def {
    def(
        sym,
        Kind::Stop {
            voiced,
            center,
            q,
            amp,
        },
        [350.0, f2, 2500.0],
        0.07,
    )
}

/// Every phoneme the synthesizer knows.
pub const PHONEMES: &[Def] = &[
    def("IY", Kind::Vowel, [270.0, 2290.0, 3010.0], 0.11),
    def("IH", Kind::Vowel, [390.0, 1990.0, 2550.0], 0.09),
    def("EH", Kind::Vowel, [530.0, 1840.0, 2480.0], 0.1),
    def("AE", Kind::Vowel, [660.0, 1720.0, 2410.0], 0.12),
    def("AA", Kind::Vowel, [730.0, 1090.0, 2440.0], 0.13),
    def("AO", Kind::Vowel, [570.0, 840.0, 2410.0], 0.13),
    def("AH", Kind::Vowel, [640.0, 1190.0, 2390.0], 0.09),
    def("UH", Kind::Vowel, [440.0, 1020.0, 2240.0], 0.09),
    def("UW", Kind::Vowel, [300.0, 870.0, 2240.0], 0.12),
    def("ER", Kind::Vowel, [490.0, 1350.0, 1690.0], 0.12),
    dip("EY", [480.0, 1900.0, 2500.0], [290.0, 2200.0, 2900.0], 0.17),
    dip("AY", [730.0, 1100.0, 2440.0], [380.0, 1950.0, 2550.0], 0.18),
    dip("OW", [460.0, 900.0, 2400.0], [320.0, 800.0, 2250.0], 0.17),
    dip("AW", [730.0, 1100.0, 2440.0], [380.0, 900.0, 2250.0], 0.18),
    dip("OY", [570.0, 850.0, 2410.0], [380.0, 1950.0, 2550.0], 0.18),
    def("M", Kind::Nasal, [250.0, 1100.0, 2200.0], 0.07),
    def("N", Kind::Nasal, [250.0, 1700.0, 2600.0], 0.07),
    def("NG", Kind::Nasal, [250.0, 2000.0, 2700.0], 0.08),
    def("L", Kind::Liquid, [360.0, 1300.0, 2900.0], 0.07),
    def("R", Kind::Liquid, [420.0, 1300.0, 1600.0], 0.08),
    def("W", Kind::Liquid, [300.0, 610.0, 2200.0], 0.07),
    def("Y", Kind::Liquid, [270.0, 2200.0, 3000.0], 0.06),
    fric("F", false, 6200.0, 0.5, 0.28, 0.09),
    fric("V", true, 6200.0, 0.5, 0.22, 0.07),
    fric("TH", false, 7200.0, 0.4, 0.18, 0.09),
    fric("DH", true, 7200.0, 0.4, 0.15, 0.05),
    fric("S", false, 7600.0, 1.1, 0.55, 0.11),
    fric("Z", true, 7600.0, 1.1, 0.4, 0.09),
    fric("SH", false, 3300.0, 1.3, 0.6, 0.11),
    fric("ZH", true, 3300.0, 1.3, 0.45, 0.09),
    def("HH", Kind::Aspirate, [500.0, 1500.0, 2500.0], 0.07),
    stop("P", false, 1200.0, 0.8, 0.5, 1100.0),
    stop("B", true, 900.0, 0.8, 0.35, 1100.0),
    stop("T", false, 4600.0, 1.2, 0.55, 1800.0),
    stop("D", true, 4200.0, 1.2, 0.4, 1800.0),
    stop("K", false, 2000.0, 1.3, 0.55, 1500.0),
    stop("G", true, 1800.0, 1.3, 0.4, 1500.0),
    def(
        "CH",
        Kind::Affricate {
            voiced: false,
            center: 3300.0,
            q: 1.3,
            amp: 0.6,
        },
        [350.0, 1800.0, 2500.0],
        0.12,
    ),
    def(
        "JH",
        Kind::Affricate {
            voiced: true,
            center: 3300.0,
            q: 1.3,
            amp: 0.45,
        },
        [350.0, 1800.0, 2500.0],
        0.11,
    ),
];

/// Finds a phoneme by its ARPAbet-style symbol.
pub fn phoneme(sym: &str) -> Option<&'static Def> {
    PHONEMES.iter().find(|p| p.sym == sym)
}

/// Looks up the definition of a phoneme symbol.
fn ph(sym: &str) -> &'static Def {
    phoneme(sym).unwrap_or(&PHONEMES[0])
}

impl Def {
    /// True for vowels, diphthongs and the syllabic `ER`.
    pub fn is_nucleus(&self) -> bool {
        matches!(self.kind, Kind::Vowel | Kind::Diphthong)
    }

    /// Rough mouth opening in `0..=1`, from the first formant.
    pub fn openness(&self) -> f64 {
        match self.kind {
            Kind::Vowel | Kind::Diphthong => ((self.f[0] - 250.0) / 500.0).clamp(0.15, 1.0),
            Kind::Nasal => 0.0,
            Kind::Stop { .. } | Kind::Affricate { .. } => 0.1,
            Kind::Aspirate => 0.4,
            _ => 0.25,
        }
    }

    /// Lip rounding in `0..=1`, from the second formant.
    pub fn rounding(&self) -> f64 {
        match self.kind {
            Kind::Vowel | Kind::Diphthong | Kind::Liquid => {
                ((1300.0 - self.f[1]) / 700.0).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }
}

/// One sung or spoken syllable.
#[derive(Debug, Clone)]
pub struct Syllable {
    pub onset: Vec<&'static Def>,
    pub nucleus: &'static Def,
    pub coda: Vec<&'static Def>,
    pub stressed: bool,
}

const EXCEPTIONS: &[(&str, &str)] = &[
    ("the", "DH AH"),
    ("a", "AH"),
    ("of", "AH V"),
    ("to", "T UW"),
    ("you", "Y UW"),
    ("your", "Y AO R"),
    ("are", "AA R"),
    ("was", "W AH Z"),
    ("were", "W ER"),
    ("is", "IH Z"),
    ("have", "HH AE V"),
    ("said", "S EH D"),
    ("they", "DH EY"),
    ("there", "DH EH R"),
    ("their", "DH EH R"),
    ("what", "W AH T"),
    ("who", "HH UW"),
    ("one", "W AH N"),
    ("two", "T UW"),
    ("do", "D UW"),
    ("does", "D AH Z"),
    ("done", "D AH N"),
    ("love", "L AH V"),
    ("above", "AH B AH V"),
    ("come", "K AH M"),
    ("some", "S AH M"),
    ("could", "K UH D"),
    ("would", "W UH D"),
    ("should", "SH UH D"),
    ("been", "B IH N"),
    ("eye", "AY"),
    ("eyes", "AY Z"),
    ("i", "AY"),
    ("my", "M AY"),
    ("by", "B AY"),
    ("fly", "F L AY"),
    ("sky", "S K AY"),
    ("cry", "K R AY"),
    ("high", "HH AY"),
    ("die", "D AY"),
    ("lie", "L AY"),
    ("tie", "T AY"),
    ("give", "G IH V"),
    ("live", "L IH V"),
    ("fire", "F AY R"),
    ("desire", "D IH Z AY R"),
    ("higher", "HH AY ER"),
    ("hour", "AW R"),
    ("our", "AW R"),
    ("four", "F AO R"),
    ("door", "D AO R"),
    ("floor", "F L AO R"),
    ("more", "M AO R"),
    ("shore", "SH AO R"),
    ("before", "B IH F AO R"),
    ("heart", "HH AA R T"),
    ("hearts", "HH AA R T S"),
    ("earth", "ER TH"),
    ("world", "W ER L D"),
    ("soul", "S OW L"),
    ("gold", "G OW L D"),
    ("cold", "K OW L D"),
    ("old", "OW L D"),
    ("hold", "HH OW L D"),
    ("told", "T OW L D"),
    ("bold", "B OW L D"),
    ("rolled", "R OW L D"),
    ("go", "G OW"),
    ("no", "N OW"),
    ("so", "S OW"),
    ("know", "N OW"),
    ("show", "SH OW"),
    ("slow", "S L OW"),
    ("glow", "G L OW"),
    ("flow", "F L OW"),
    ("grow", "G R OW"),
    ("throw", "TH R OW"),
    ("snow", "S N OW"),
    ("below", "B IH L OW"),
    ("how", "HH AW"),
    ("now", "N AW"),
    ("down", "D AW N"),
    ("town", "T AW N"),
    ("crown", "K R AW N"),
    ("brown", "B R AW N"),
    ("drown", "D R AW N"),
    ("wow", "W AW"),
    ("me", "M IY"),
    ("he", "HH IY"),
    ("we", "W IY"),
    ("she", "SH IY"),
    ("be", "B IY"),
    ("the", "DH AH"),
    ("this", "DH IH S"),
    ("that", "DH AE T"),
    ("then", "DH EH N"),
    ("them", "DH EH M"),
    ("with", "W IH TH"),
    ("through", "TH R UW"),
    ("though", "DH OW"),
    ("thought", "TH AO T"),
    ("light", "L AY T"),
    ("night", "N AY T"),
    ("fight", "F AY T"),
    ("right", "R AY T"),
    ("sight", "S AY T"),
    ("bright", "B R AY T"),
    ("flight", "F L AY T"),
    ("tonight", "T AH N AY T"),
    ("again", "AH G EH N"),
    ("against", "AH G EH N S T"),
    ("away", "AH W EY"),
    ("beyond", "B IY AA N D"),
    ("body", "B AA D IY"),
    ("head", "HH EH D"),
    ("dead", "D EH D"),
    ("bread", "B R EH D"),
    ("ready", "R EH D IY"),
    ("breath", "B R EH TH"),
    ("death", "D EH TH"),
    ("heaven", "HH EH V AH N"),
    ("great", "G R EY T"),
    ("break", "B R EY K"),
    ("wake", "W EY K"),
    ("good", "G UH D"),
    ("wood", "W UH D"),
    ("look", "L UH K"),
    ("book", "B UH K"),
    ("blood", "B L AH D"),
    ("flood", "F L AH D"),
    ("young", "Y AH NG"),
    ("country", "K AH N T R IY"),
    ("mountain", "M AW N T AH N"),
    ("mountains", "M AW N T AH N Z"),
    ("fountain", "F AW N T AH N"),
    ("river", "R IH V ER"),
    ("never", "N EH V ER"),
    ("ever", "EH V ER"),
    ("forever", "F ER EH V ER"),
    ("over", "OW V ER"),
    ("under", "AH N D ER"),
    ("thunder", "TH AH N D ER"),
    ("wonder", "W AH N D ER"),
    ("shadow", "SH AE D OW"),
    ("shadows", "SH AE D OW Z"),
    ("follow", "F AA L OW"),
    ("yellow", "Y EH L OW"),
    ("golden", "G OW L D AH N"),
    ("silver", "S IH L V ER"),
    ("angel", "EY N JH AH L"),
    ("danger", "D EY N JH ER"),
    ("stranger", "S T R EY N JH ER"),
    ("once", "W AH N S"),
    ("only", "OW N L IY"),
    ("friend", "F R EH N D"),
    ("friends", "F R EH N D Z"),
    ("again", "AH G EH N"),
    ("alone", "AH L OW N"),
    ("believe", "B IH L IY V"),
    ("remember", "R IH M EH M B ER"),
    ("forget", "F ER G EH T"),
    ("beautiful", "B Y UW T AH F AH L"),
    ("burning", "B ER N IH NG"),
    ("rain", "R EY N"),
    ("pain", "P EY N"),
    ("sorrow", "S AA R OW"),
    ("tomorrow", "T AH M AA R OW"),
    ("time", "T AY M"),
    ("mine", "M AY N"),
    ("shine", "SH AY N"),
    ("find", "F AY N D"),
    ("mind", "M AY N D"),
    ("behind", "B IH HH AY N D"),
    ("kind", "K AY N D"),
    ("blind", "B L AY N D"),
    ("wild", "W AY L D"),
    ("child", "CH AY L D"),
    ("all", "AO L"),
    ("fall", "F AO L"),
    ("call", "K AO L"),
    ("wall", "W AO L"),
    ("tall", "T AO L"),
    ("small", "S M AO L"),
    ("walk", "W AO K"),
    ("talk", "T AO K"),
    ("water", "W AO T ER"),
    ("war", "W AO R"),
    ("warm", "W AO R M"),
    ("storm", "S T AO R M"),
    ("sword", "S AO R D"),
    ("swords", "S AO R D Z"),
    ("word", "W ER D"),
    ("words", "W ER D Z"),
    ("work", "W ER K"),
    ("born", "B AO R N"),
    ("morning", "M AO R N IH NG"),
    ("dawn", "D AO N"),
    ("lost", "L AO S T"),
    ("across", "AH K R AO S"),
    ("beneath", "B IH N IY TH"),
    ("whisper", "W IH S P ER"),
    ("people", "P IY P AH L"),
    ("every", "EH V R IY"),
    ("energy", "EH N ER JH IY"),
    ("oh", "OW"),
    ("yeah", "Y EH"),
    ("ah", "AA"),
    ("ooh", "UW"),
    ("hey", "HH EY"),
    ("la", "L AA"),
    ("na", "N AA"),
    ("woah", "W OW"),
    ("hello", "HH AH L OW"),
    ("gonna", "G AH N AH"),
    ("wanna", "W AA N AH"),
    ("okay", "OW K EY"),
    ("rick", "R IH K"),
    ("morty", "M AO R T IY"),
];

/// Tells whether a letter is a vowel letter.
fn is_vowel_letter(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')
}

/// Looks up a word in the table of irregular pronunciations.
fn exceptions() -> &'static HashMap<&'static str, &'static str> {
    use std::sync::OnceLock;
    static CELL: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    CELL.get_or_init(|| EXCEPTIONS.iter().copied().collect())
}

/// Returns the voiced counterpart of a consonant symbol.
fn voiced_sym(sym: &str) -> bool {
    !matches!(sym, "P" | "T" | "K" | "F" | "TH" | "S" | "SH" | "CH" | "HH")
}

/// Converts the letters of `word` to phoneme symbols.
pub fn pronounce(word: &str) -> Vec<&'static str> {
    let word: String = word
        .to_ascii_lowercase()
        .chars()
        .filter(char::is_ascii_alphabetic)
        .collect();
    if word.is_empty() {
        return Vec::new();
    }
    if let Some(known) = exceptions().get(word.as_str()) {
        return known.split(' ').map(|s| ph(s).sym).collect();
    }
    if word.len() > 3 {
        for (suffix, adds) in [("s", true), ("ed", false), ("ing", false), ("ly", false)] {
            if let Some(base) = word.strip_suffix(suffix) {
                let known = exceptions().get(base).copied().or_else(|| {
                    let with_e = format!("{base}e");
                    exceptions().get(with_e.as_str()).copied()
                });
                if let Some(base_syms) = known {
                    let mut out: Vec<&'static str> =
                        base_syms.split(' ').map(|s| ph(s).sym).collect();
                    let last = out.last().copied().unwrap_or("AH");
                    match suffix {
                        "s" if adds => out.push(if voiced_sym(last) { "Z" } else { "S" }),
                        "ed" => {
                            if matches!(last, "T" | "D") {
                                out.extend(["IH", "D"]);
                            } else {
                                out.push(if voiced_sym(last) { "D" } else { "T" });
                            }
                        }
                        "ing" => out.extend(["IH", "NG"]),
                        _ => out.extend(["L", "IY"]),
                    }
                    return out;
                }
            }
        }
    }
    rule_pronounce(&word)
}

/// Pronounces a word from spelling rules when it is not an exception.
fn rule_pronounce(word: &str) -> Vec<&'static str> {
    let c: Vec<char> = word.chars().collect();
    let n = c.len();
    let mut out: Vec<&'static str> = Vec::new();
    let at = |i: usize| -> char { c.get(i).copied().unwrap_or(' ') };
    let starts =
        |i: usize, s: &str| -> bool { s.chars().enumerate().all(|(k, ch)| at(i + k) == ch) };
    let end_e = n >= 3 && c[n - 1] == 'e' && !is_vowel_letter(c[n - 2]);
    let mut i = 0;
    while i < n {
        let ch = c[i];
        let next = at(i + 1);
        let word_end = |k: usize| i + k >= n;
        let step = if starts(i, "tch") {
            out.push("CH");
            3
        } else if starts(i, "igh") {
            out.push("AY");
            3
        } else if starts(i, "ch") {
            out.push("CH");
            2
        } else if starts(i, "ss") {
            out.push("S");
            2
        } else if starts(i, "sh") {
            out.push("SH");
            2
        } else if starts(i, "th") {
            out.push("TH");
            2
        } else if starts(i, "ph") {
            out.push("F");
            2
        } else if starts(i, "wh") {
            out.push("W");
            2
        } else if starts(i, "ck") {
            out.push("K");
            2
        } else if starts(i, "ng") {
            out.push("NG");
            2
        } else if starts(i, "nk") {
            out.extend(["NG", "K"]);
            2
        } else if starts(i, "qu") {
            out.extend(["K", "W"]);
            2
        } else if i == 0 && (starts(i, "kn") || starts(i, "gn")) {
            out.push("N");
            2
        } else if i == 0 && starts(i, "wr") {
            out.push("R");
            2
        } else if starts(i, "mb") && word_end(2) {
            out.push("M");
            2
        } else if starts(i, "ire") && word_end(3) {
            out.extend(["AY", "R"]);
            3
        } else if starts(i, "ight") {
            out.extend(["AY", "T"]);
            4
        } else if starts(i, "tion") || starts(i, "sion") {
            out.extend(["SH", "AH", "N"]);
            4
        } else if starts(i, "ould") {
            out.extend(["UH", "D"]);
            4
        } else if starts(i, "ough") {
            out.extend(["AH", "F"]);
            4
        } else if starts(i, "ou") {
            out.push(if starts(i + 2, "r") { "AO" } else { "AW" });
            2
        } else if starts(i, "ee") || starts(i, "ea") || starts(i, "ie") && !word_end(2) {
            out.push("IY");
            2
        } else if starts(i, "ie") {
            out.push("AY");
            2
        } else if starts(i, "oo") {
            out.push("UW");
            2
        } else if starts(i, "ai") || starts(i, "ay") || starts(i, "ey") && word_end(2) {
            out.push("EY");
            2
        } else if starts(i, "oa") || starts(i, "ow") && word_end(2) {
            out.push("OW");
            2
        } else if starts(i, "ow") {
            out.push("AW");
            2
        } else if starts(i, "oi") || starts(i, "oy") {
            out.push("OY");
            2
        } else if starts(i, "au") || starts(i, "aw") {
            out.push("AO");
            2
        } else if starts(i, "ue") || starts(i, "ew") || starts(i, "ui") {
            out.push("UW");
            2
        } else if starts(i, "air") {
            out.extend(["EH", "R"]);
            3
        } else if starts(i, "ear") {
            out.extend(["IH", "R"]);
            3
        } else if starts(i, "are") && word_end(3) {
            out.extend(["EH", "R"]);
            3
        } else if starts(i, "ar") {
            out.extend(["AA", "R"]);
            2
        } else if starts(i, "or") {
            out.extend(["AO", "R"]);
            2
        } else if starts(i, "er") || starts(i, "ir") || starts(i, "ur") {
            out.push("ER");
            2
        } else if ch == 'e' && i == n - 1 && end_e {
            1
        } else if is_vowel_letter(ch) {
            let magic = !word_end(1)
                && !is_vowel_letter(next)
                && at(i + 2) == 'e'
                && i + 3 == n
                && ch != 'e';
            let long_before_cluster =
                matches!(ch, 'i' | 'o') && (starts(i + 1, "nd") || starts(i + 1, "ld"));
            let sym = match ch {
                'a' if magic => "EY",
                'i' if magic || long_before_cluster => "AY",
                'o' if magic || long_before_cluster => "OW",
                'u' if magic => "UW",
                'a' if starts(i + 1, "ll") => "AO",
                'a' => "AE",
                'e' if i == n - 1 && n <= 2 => "IY",
                'e' => "EH",
                'i' => "IH",
                'o' if i == n - 1 && n <= 3 => "OW",
                'o' => "AA",
                _ => "AH",
            };
            out.push(sym);
            1
        } else {
            match ch {
                'c' => out.push(if matches!(next, 'e' | 'i' | 'y') {
                    "S"
                } else {
                    "K"
                }),
                'g' => out.push(if matches!(next, 'e' | 'i' | 'y') && n > 3 {
                    "JH"
                } else {
                    "G"
                }),
                's' => {
                    let prev_vowel = i > 0 && is_vowel_letter(c[i - 1]);
                    let next_vowel = is_vowel_letter(next);
                    let after_voiced = out.last().is_some_and(|l| voiced_sym(l));
                    out.push(
                        if (prev_vowel && next_vowel) || (word_end(1) && i > 0 && after_voiced) {
                            "Z"
                        } else {
                            "S"
                        },
                    );
                }
                'x' => out.extend(["K", "S"]),
                'j' => out.push("JH"),
                'q' => out.push("K"),
                'h' => out.push("HH"),
                'y' => {
                    if i == 0 {
                        out.push("Y");
                    } else if word_end(1) {
                        let vowels = c.iter().filter(|x| is_vowel_letter(**x)).count();
                        out.push(if vowels <= 1 { "AY" } else { "IY" });
                    } else {
                        out.push("IH");
                    }
                }
                'b' => out.push("B"),
                'd' => out.push("D"),
                'f' => out.push("F"),
                'k' => out.push("K"),
                'l' => out.push("L"),
                'm' => out.push("M"),
                'n' => out.push("N"),
                'p' => out.push("P"),
                'r' => out.push("R"),
                't' => out.push("T"),
                'v' => out.push("V"),
                'w' => out.push("W"),
                'z' => out.push("Z"),
                _ => {}
            }
            1
        };
        i += step;
    }
    out
}

/// Splits a phoneme string into syllables (onset / nucleus / coda).
pub fn syllabify(syms: &[&str]) -> Vec<Syllable> {
    let defs: Vec<&'static Def> = syms.iter().map(|s| ph(s)).collect();
    let nuclei: Vec<usize> = defs
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            p.is_nucleus() && !(p.sym == "ER" && *i > 0 && defs[*i - 1].kind == Kind::Diphthong)
        })
        .map(|(i, _)| i)
        .collect();
    if nuclei.is_empty() {
        return Vec::new();
    }
    let mut cuts = Vec::with_capacity(nuclei.len());
    cuts.push(0);
    for pair in nuclei.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let between = b - a - 1;
        cuts.push(a + 1 + usize::from(between >= 2));
    }
    cuts.push(defs.len());
    let mut out = Vec::new();
    for (k, &nuc) in nuclei.iter().enumerate() {
        let start = cuts[k];
        let end = cuts[k + 1];
        out.push(Syllable {
            onset: defs[start..nuc].to_vec(),
            nucleus: defs[nuc],
            coda: defs[nuc + 1..end].to_vec(),
            stressed: k == 0,
        });
    }
    out
}

/// Pronounces and syllabifies a word.
pub fn word_syllables(word: &str) -> Vec<Syllable> {
    syllabify(&pronounce(word))
}

/// Rhyme key: the phonemes from the last nucleus to the end of the word.
pub fn rhyme_key(word: &str) -> String {
    let syms = pronounce(word);
    let defs: Vec<&Def> = syms.iter().map(|s| ph(s)).collect();
    match defs.iter().rposition(|p| p.is_nucleus()) {
        Some(pos) => syms[pos..].join(" "),
        None => syms.join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pronounces a word and returns its phonemes as one string for tests.
    fn say(word: &str) -> String {
        pronounce(word).join(" ")
    }

    /// Checks that common words get the expected phonemes.
    #[test]
    fn common_words_are_pronounced_sensibly() {
        assert_eq!(say("night"), "N AY T");
        assert_eq!(say("fire"), "F AY R");
        assert_eq!(say("stars"), "S T AA R Z");
        assert_eq!(say("dream"), "D R IY M");
        assert_eq!(say("ground"), "G R AW N D");
        assert_eq!(say("sing"), "S IH NG");
        assert_eq!(say("stone"), "S T OW N");
        assert_eq!(say("time"), "T AY M");
        assert_eq!(say("hello"), "HH AH L OW");
        assert_eq!(say("loved"), "L AH V D");
    }

    /// Checks that every symbol produced by the rules has a definition.
    #[test]
    fn every_symbol_resolves() {
        for word in [
            "thunderstorm",
            "zephyr",
            "chasing",
            "knight",
            "wrapped",
            "queen",
            "rhythm",
            "jungle",
            "xylophone",
        ] {
            for sym in pronounce(word) {
                assert!(phoneme(sym).is_some(), "{word}: {sym}");
            }
        }
    }

    /// Checks that the syllable count matches the number of vowels in the word.
    #[test]
    fn syllable_counts_match_the_word() {
        assert_eq!(word_syllables("night").len(), 1);
        assert_eq!(word_syllables("fire").len(), 1);
        assert_eq!(word_syllables("river").len(), 2);
        assert_eq!(word_syllables("remember").len(), 3);
        assert_eq!(word_syllables("beautiful").len(), 3);
        let syl = word_syllables("stars");
        assert_eq!(syl[0].onset.len(), 2);
        assert_eq!(syl[0].coda.len(), 2);
    }

    /// Checks that rhyming words share a rhyme key and others do not.
    #[test]
    fn rhymes_share_a_key() {
        assert_eq!(rhyme_key("night"), rhyme_key("light"));
        assert_eq!(rhyme_key("fire"), rhyme_key("desire"));
        assert_ne!(rhyme_key("night"), rhyme_key("day"));
    }
}
