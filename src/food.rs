//! Which names mean the same food, and which food at home does for another.
//!
//! Small and careful on purpose: buying something twice is a lesser harm than
//! a list that keeps quiet about what is missing.

use crate::text::fold;

/// Words that do not change what is bought, as stems.
const IGNORED: &[&str] = &[
    "cel",
    "cerstv",
    "mal",
    "mens",
    "nakrajen",
    "nasekan",
    "nastrouhan",
    "oloupan",
    "stredn",
    "strouhan",
    "velk",
    "vets",
    "zral",
];
/// Ignored words that do matter next to this food: fresh cheese is a kind of
/// cheese and a grated roll is breadcrumbs.
const NOT_IGNORED_WITH: &[(&str, &str)] = &[("cerstv", "syr"), ("strouhan", "housk")];
/// Words ignored only next to this food.
const IGNORED_WITH: &[(&str, &str)] = &[("cern", "pepr"), ("mlet", "kmin"), ("mlet", "pepr")];

/// Words that make another food out of the one they stand by. So do all words
/// that say what it is made of (kokosové, olivový) and what it is for (na
/// sushi); see `makes_another`.
const OTHER_KINDS: &[&str] = &[
    "cerstv", "chips", "cinsk", "cukr", "dash", "dzem", "dzus", "jatr", "koreni", "krajen",
    "kridl", "kysan", "kysel", "loupan", "mlet", "nakladan", "omack", "paliv", "past", "pit",
    "prasek", "prs", "rapikat", "rimsk", "sirup", "sklenen", "sladk", "smazen", "stehn", "susen",
    "taven", "uzen", "zakysan",
];
const PREPOSITIONS: &[&str] = &[
    "bez", "dle", "do", "k", "ke", "na", "od", "po", "podle", "pro", "s", "se", "v", "ve", "z",
    "ze",
];

/// Forms that the endings alone would not bring together, and one that they
/// would confuse with another word (koření and kořen).
const IRREGULAR: &[(&str, &[&str])] = &[
    ("houb", &["hub"]),
    ("koreni", &["koreni", "korenim"]),
    ("kure", &["kure", "kurete", "kurat", "kurata"]),
    ("ocet", &["octa", "octu", "octem"]),
    ("rajce", &["rajce", "rajcete", "rajcat", "rajcata"]),
    ("sul", &["soli"]),
    (
        "vejce",
        &[
            "vejce", "vejci", "vajec", "vajicko", "vajicka", "vajicek", "vajicku",
        ],
    ),
];
/// Genitives that look like a nominative.
const GENITIVES: &[&str] = &[
    "chleba",
    "eidama",
    "hermelina",
    "hub",
    "kapra",
    "kralika",
    "krocana",
    "kurat",
    "lososa",
    "octa",
    "pstruha",
    "rajcat",
    "syra",
    "tunaka",
    "vajec",
];

/// What is said about water that comes from the tap.
const WATER: &str = "vod";
const TAP_WATER: &[&str] = &[
    "hork", "ledov", "prevaren", "studen", "tepl", "varic", "vlazn", "vrouc",
];

/// A food by the words that decide what is bought. Equal for all the forms
/// and orders the words are written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Food {
    /// Stems, sorted.
    words: Vec<String>,
}

impl Food {
    /// `None` for a name without a letter or a digit.
    pub fn named(name: &str) -> Option<Self> {
        let mut words: Vec<String> = deciding_words(name)
            .into_iter()
            .map(|word| stem(&word))
            .collect();
        words.sort_unstable();
        words.dedup();
        (!words.is_empty()).then_some(Self { words })
    }

    /// The food that `key` was made from.
    pub fn from_key(key: &str) -> Self {
        Self {
            words: key.split(' ').map(str::to_owned).collect(),
        }
    }

    /// Equal for equal foods only.
    pub fn key(&self) -> String {
        self.words.join(" ")
    }

    /// Does this food at home do where `needed` is asked for? The same food
    /// and a more specific one do: "hladká mouka" for "mouka". A general one
    /// does not, nor does another kind: "mléko" and "kokosové mléko".
    pub fn does_for(&self, needed: &Self) -> bool {
        needed.words.iter().all(|word| self.words.contains(word))
            && !self
                .words
                .iter()
                .any(|word| !needed.words.contains(word) && makes_another(word))
    }
}

/// Equal for names of the same food. Also for a name that is none, such as an
/// emoji.
pub fn key_of(name: &str) -> String {
    Food::named(name).map_or_else(|| fold(name), |food| food.key())
}

/// Water from the tap, which nobody buys: "horká voda" or "voda na těstoviny",
/// not "perlivá voda".
pub fn is_tap_water(name: &str) -> bool {
    let words = deciding_words(name);
    let stems: Vec<String> = words
        .iter()
        .take_while(|word| !PREPOSITIONS.contains(&word.as_str()))
        .map(|word| stem(word))
        .collect();
    stems.iter().any(|stem| stem == WATER)
        && stems
            .iter()
            .all(|stem| stem == WATER || TAP_WATER.contains(&stem.as_str()))
}

/// The best of the names of one food to show: in the nominative when there is
/// such a one, then the shortest, then the first.
pub fn best_name<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    // Of equal ones `min_by_key` takes the first.
    names.into_iter().min_by_key(|name| {
        let likely: u32 = deciding_words(name)
            .iter()
            .take_while(|word| !PREPOSITIONS.contains(&word.as_str()))
            .map(|word| nominative_likelihood(word))
            .sum();
        (std::cmp::Reverse(likely), name.split_whitespace().count())
    })
}

/// Folded words of a name without the ones that do not matter, unless there
/// are no others.
fn deciding_words(name: &str) -> Vec<String> {
    let all: Vec<String> = fold(name)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let stems: Vec<String> = all.iter().map(|word| stem(word)).collect();
    let stands_by = |pairs: &[(&str, &str)], word: &str| {
        pairs
            .iter()
            .any(|(with, food)| *with == word && stems.iter().any(|stem| stem == food))
    };
    let matters = |stem: &str| {
        if IGNORED.contains(&stem) {
            stands_by(NOT_IGNORED_WITH, stem)
        } else {
            !stands_by(IGNORED_WITH, stem)
        }
    };
    let deciding: Vec<String> = all
        .iter()
        .zip(&stems)
        .filter(|(_, stem)| matters(stem))
        .map(|(word, _)| word.clone())
        .collect();
    if deciding.is_empty() { all } else { deciding }
}

fn makes_another(stem: &str) -> bool {
    // -ový, -ová, -ové: made of something else.
    stem.ends_with("ov") || OTHER_KINDS.contains(&stem) || PREPOSITIONS.contains(&stem)
}

/// The same for the usual forms of a folded word.
fn stem(word: &str) -> String {
    if PREPOSITIONS.contains(&word) {
        return word.to_owned();
    }
    if let Some((stem, _)) = IRREGULAR.iter().find(|(_, forms)| forms.contains(&word)) {
        return (*stem).to_owned();
    }
    let (stem, _) = split_ending(word);
    // The vowel that comes and goes: párek and párky, mrkev and mrkve.
    if stem.len() >= 5
        && let Some((start, last)) = stem.split_at_checked(stem.len() - 2)
        && ["ek", "ev"].contains(&last)
        && !start.ends_with(VOWELS)
    {
        return format!("{start}{}", &last[1..]);
    }
    stem.to_owned()
}

const VOWELS: [char; 6] = ['a', 'e', 'i', 'o', 'u', 'y'];

/// A folded word and its ending, which may be empty.
fn split_ending(word: &str) -> (&str, &str) {
    const LONG: &[&str] = &[
        "eho", "emu", "iho", "imu", "ych", "ymi", "ich", "imi", "ym", "im", "em", "ou",
    ];
    let long = LONG
        .iter()
        .filter_map(|ending| word.strip_suffix(ending))
        .find(|stem| stem.len() >= 3);
    let stem = long
        .or_else(|| word.strip_suffix(VOWELS).filter(|stem| stem.len() >= 2))
        .unwrap_or(word);
    word.split_at(stem.len())
}

/// How much a folded word looks like a nominative, next to other forms of the
/// same word: mléko before mléka, mouka before mouky, brambory before brambor,
/// olej before oleje.
fn nominative_likelihood(word: &str) -> u32 {
    if GENITIVES.contains(&word) {
        return 0;
    }
    match split_ending(word) {
        (_, "o") => 10,
        (_, "a") => 8,
        (_, "y") => 6,
        // brokolic: a genitive of brokolice.
        (stem, "") if stem.ends_with("ic") => 2,
        (_, "") => 4,
        (_, "e") => 3,
        (_, "i") => 2,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn food(name: &str) -> Food {
        Food::named(name).expect("a name with a word")
    }

    #[test]
    fn forms_of_one_word_are_one_food() {
        for same in [
            &["rajče", "rajčata", "rajčat", "Rajčete"][..],
            &["mrkev", "mrkve", "mrkví"],
            &["vejce", "vajec", "vejci", "vajíčka", "velká vejce"],
            &["mleté maso", "mletého masa", "maso mleté", "mletým masem"],
            &["tvrdý sýr", "tvrdého sýra", "strouhaný tvrdý sýr"],
            &["bazalka", "čerstvá bazalka", "čerstvé bazalky", "bazalku"],
            &["parmazán", "strouhaný parmazán", "strouhaného parmazánu"],
            &["česnek", "česneku"],
            &["párek", "párky", "párků"],
            &["okurka", "okurek", "okurky"],
            &["houby", "hub"],
            &["ocet", "octa"],
            &["sůl", "soli"],
            &["pepř", "mletý pepř", "černý pepř", "čerstvě mletý pepř"],
            &["kuřecí prsa", "kuřecích prsou"],
            &["hovězí", "hovězího"],
            &["smetana ke šlehání", "smetany ke šlehání"],
        ] {
            for name in same {
                assert_eq!(food(name), food(same[0]), "{name}");
            }
        }
    }

    #[test]
    fn different_foods_stay_apart() {
        for (one, other) in [
            ("maso", "máslo"),
            ("mleté maso", "maso"),
            ("koření", "kořen"),
            ("kakao", "kaki"),
            ("kuře", "kůra"),
            ("cibule", "cibulka"),
            ("sýr", "čerstvý sýr"),
            ("houska", "strouhaná houska"),
            ("rajčata", "rajčata krájená"),
            ("olivy", "olivový olej"),
            ("celer", "celá řepa"),
            ("krém", "křen"),
            ("houby", "sušené houby"),
        ] {
            assert_ne!(food(one), food(other), "{one}, {other}");
        }
    }

    #[test]
    fn only_the_same_food_or_a_more_specific_one_does() {
        for (home, needed) in [
            ("hladká mouka", "mouka"),
            ("mouka hladká", "mouka"),
            ("rýže basmati", "rýže"),
            ("cherry rajčata", "rajče"),
            ("červená paprika", "papriky"),
            ("bílý jogurt", "jogurt"),
            ("rajčata", "velké rajče"),
            ("polotučné mléko", "mléka"),
        ] {
            assert!(food(home).does_for(&food(needed)), "{home}, {needed}");
            // The other way round only when it is the same.
            let same = food(home) == food(needed);
            assert_eq!(food(needed).does_for(&food(home)), same, "{home}, {needed}");
        }
        for (one, other) in [
            ("mléko", "kokosové mléko"),
            ("olej", "olivový olej"),
            ("olej", "sezamový olej"),
            ("paprika", "mletá paprika"),
            ("paprika", "sladká paprika"),
            ("petržel", "kořenová petržel"),
            ("kmín", "římský kmín"),
            ("kmín", "mletý římský kmín"),
            ("chléb", "pita chléb"),
            ("chléb", "toastový chléb"),
            ("rýže", "rýže na sushi"),
            ("rýže", "rýže na rizoto"),
            ("sýr", "čerstvý sýr"),
            ("tvrdý sýr", "čerstvý sýr"),
            ("smetana", "zakysaná smetana"),
            ("rajčata", "rajčata krájená"),
            ("kari", "kari pasta"),
            ("celer", "řapíkatý celer"),
            ("krůta", "krůtí prsa"),
            ("hladká mouka", "hrubá mouka"),
        ] {
            assert!(!food(one).does_for(&food(other)), "{one}, {other}");
            assert!(!food(other).does_for(&food(one)), "{other}, {one}");
        }
    }

    #[test]
    fn the_shown_name_is_a_nominative_when_there_is_one() {
        for (names, best) in [
            (&["mletého masa", "mleté maso"][..], "mleté maso"),
            (&["tvrdého sýra", "tvrdý sýr"], "tvrdý sýr"),
            (&["sýra", "sýr"], "sýr"),
            (&["vajec", "vejce"], "vejce"),
            (&["mouky", "mouka"], "mouka"),
            (&["mléka", "mléko"], "mléko"),
            (&["brambor", "brambory"], "brambory"),
            (&["paprik", "papriky"], "papriky"),
            (&["česneku", "česnek"], "česnek"),
            (&["oleje", "olej"], "olej"),
            (&["brokolic", "brokolice"], "brokolice"),
            (&["lososa", "losos"], "losos"),
            (&["cibulek", "cibulka"], "cibulka"),
            (&["mrkve", "mrkev"], "mrkev"),
            (&["parmazánu", "strouhaný parmazán"], "strouhaný parmazán"),
            (&["čerstvá bazalka", "bazalka"], "bazalka"),
            (
                &["smetany ke šlehání", "smetana ke šlehání"],
                "smetana ke šlehání",
            ),
            (&["kešu"], "kešu"),
            // The only one there is.
            (&["mletého masa"], "mletého masa"),
        ] {
            assert_eq!(best_name(names.iter().copied()), Some(best));
            assert_eq!(best_name(names.iter().rev().copied()), Some(best));
        }
        assert_eq!(best_name([]), None);
    }

    #[test]
    fn only_tap_water_is_not_bought() {
        for name in [
            "voda",
            "Vody",
            "horká voda",
            "voda vlažná",
            "voda na těstoviny",
        ] {
            assert!(is_tap_water(name), "{name}");
        }
        for name in [
            "perlivá voda",
            "minerální voda",
            "kokosová voda",
            "růžová voda",
            "minerální voda bez bublinek",
            "vodka",
        ] {
            assert!(!is_tap_water(name), "{name}");
        }
    }

    #[test]
    fn a_key_gives_the_food_back() {
        for name in ["rýže na sushi", "mletého masa", "sůl"] {
            assert_eq!(Food::from_key(&food(name).key()), food(name));
        }
        assert_eq!(Food::named("???"), None);
    }
}
