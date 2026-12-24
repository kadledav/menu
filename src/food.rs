//! Which names mean the same food, and which food at home does for another.
//!
//! Small and careful on purpose: buying something twice is a lesser harm than
//! a list that keeps quiet about what is missing.

use std::borrow::Cow;
use std::sync::LazyLock;

use crate::text::fold;

mod forms;
mod mentions;
mod renamed;

pub use forms::basic_name;
pub use mentions::{How, Named, Place, is_verb, short_name};
pub use renamed::{ANY_SCHEMA, key_today, keys_today};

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
/// cheese, a grated roll is breadcrumbs, and so it is with coconut
/// and gingerbread. Herbs and spices that are mostly dried are bought fresh for one dinner.
const NOT_IGNORED_WITH: &[(&str, &str)] = &[
    ("cerstv", "chill"),
    ("cerstv", "kurkum"),
    ("cerstv", "majorank"),
    ("cerstv", "oregan"),
    ("cerstv", "rozmaryn"),
    ("cerstv", "syr"),
    ("cerstv", "tymian"),
    ("strouhan", "housk"),
    ("strouhan", "kokos"),
    ("strouhan", "pernik"),
];
/// Words ignored only next to this food.
const IGNORED_WITH: &[(&str, &str)] = &[("cern", "pepr"), ("mlet", "kmin"), ("mlet", "pepr")];

/// The kinds of a food that do where just the food is asked for: its key and
/// the words that may be added to it. Closed on purpose. What is not here is
/// another food: "drcená rajčata", "ovesné mléko", "strouhaná houska", also a
/// kind that would do only sometimes, such as "červená čočka".
const KINDS: &[(&str, &[&str])] = &[
    ("bil vin", &["such"]),
    ("bil zel", &["hlavkov"]),
    ("brambor", &["nov", "ran"]),
    (
        "bujon",
        &["drubez", "hovez", "kostk", "kurec", "masov", "zeleninov"],
    ),
    ("celer", &["bulvov"]),
    ("cerven vin", &["such"]),
    ("cerven zel", &["hlavkov"]),
    ("cesnk", &["cesk", "kuchynsk"]),
    ("chleb", &["konzumn", "krajen", "selsk"]),
    ("cibul", &["bil", "cerven", "kuchynsk", "zlut"]),
    ("cock", &["hned", "velkozrnn"]),
    (
        "cukr",
        &["bil", "krupic", "krupicov", "krystal", "krystalov"],
    ),
    ("drozd", &["pekarsk"]),
    ("dyn", &["hokkaid"]),
    ("eidam", &["syr"]),
    ("fet", &["syr"]),
    ("hladk mouk", &["psenicn"]),
    ("horcic", &["plnotucn"]),
    ("hovez", &["mas"]),
    ("hovez mlet", &["mas"]),
    ("hrask", &["mrazen"]),
    ("hrub mouk", &["psenicn"]),
    ("jablk", &["cerven", "zelen", "zlut"]),
    ("jogurt", &["bil"]),
    ("kapust", &["hlavkov"]),
    ("kar", &["koreni"]),
    ("kes", &["orech"]),
    ("kmin", &["drcen"]),
    ("kroup", &["jecn"]),
    ("krupic", &["detsk", "hrub", "psenicn"]),
    ("kysan zel", &["bil"]),
    ("losos", &["atlantsk", "norsk"]),
    ("mas mlet", &["hovez", "michan", "veprov"]),
    ("masl", &["nesolen"]),
    ("med", &["kvetov", "lesn", "vcel"]),
    ("mlek", &["kravsk", "plnotucn", "polotucn", "trvanliv"]),
    ("mlet veprov", &["mas"]),
    ("mouk", &["hladk", "polohrub", "psenicn", "univerzaln"]),
    ("mouk polohrub", &["psenicn"]),
    ("mozzarell", &["syr"]),
    ("muskatov orisk", &["mlet"]),
    ("niv", &["syr"]),
    ("ocet", &["kvasn", "lihov"]),
    ("olej", &["repkov", "rostlinn", "slunecnicov"]),
    ("olej olivov", &["extr", "panensk"]),
    ("paprik", &["bil", "cerven", "oranzov", "zelen", "zlut"]),
    ("parmazan", &["syr"]),
    ("pepr", &["kulick"]),
    ("piv", &["svetl"]),
    ("protlak", &["rajcatov"]),
    ("rajce", &["cherr", "kerikov", "koktejlov"]),
    ("rep", &["cerven"]),
    (
        "ryz",
        &["basmat", "bil", "dlouhozrnn", "jasminov", "parboiled"],
    ),
    ("salat", &["hlavkov", "listov"]),
    ("skoric", &["mlet"]),
    ("skrob", &["bramborov", "kukuricn"]),
    (
        "sul",
        &[
            "himalajsk",
            "hrub",
            "hrubozrnn",
            "jedl",
            "jemn",
            "jodidovan",
            "kamenn",
            "morsk",
        ],
    ),
    ("sunk", &["dusen", "krajen", "veprov"]),
    ("syr", &["eidam", "goud", "tvrd"]),
    ("syr tvrd", &["eidam", "goud"]),
    (
        "testovin",
        &[
            "casarecc",
            "farfall",
            "fusill",
            "kolink",
            "lungh",
            "penn",
            "semolinov",
            "spaget",
            "vreten",
        ],
    ),
    ("tvaroh", &["mekk", "polotucn", "tucn"]),
    ("vejce", &["slepic"]),
    ("veprov", &["mas"]),
    ("vlock", &["ovesn"]),
    ("vyvar", &["drubez", "hovez", "kurec", "masov", "zeleninov"]),
    ("zel", &["bil", "hlavkov"]),
];
/// Fats and the like, which are the same whatever they are for: "olej na smažení" and
/// "mouka na podsypání" are no other oil or flour. Not so rice for sushi.
const FOR_ANY_USE: &[&str] = &["cukr", "masl", "mouk", "olej", "sadl", "sul"];
/// What they are for, after "na".
const USES: &[&str] = &[
    "dochucen", "form", "fritovan", "obalen", "obalovan", "opecen", "osmazen", "panv", "pecen",
    "pekac", "plech", "podsypan", "polit", "posypan", "potiran", "potren", "restovan", "smazen",
    "val", "vymazan", "vysypan", "zahusten",
];
/// Words that go without saying next to all of these: whoever has marjoram in the
/// cupboard has it dried.
const GOES_WITHOUT_SAYING: &[(&str, &[&str])] = &[
    ("mlet", &["paprik", "sladk"]),
    ("mlet", &["paprik", "paliv"]),
    ("mlet", &["paprik", "uzen"]),
    ("mlet", &["chill"]),
    ("mlet", &["hrebick"]),
    ("mlet", &["kurkum"]),
    ("mlet", &["skoric"]),
    ("susen", &["bobkov", "list"]),
    ("susen", &["chill"]),
    ("susen", &["majorank"]),
    ("susen", &["oregan"]),
    ("susen", &["rozmaryn"]),
    ("susen", &["saturejk"]),
    ("susen", &["tymian"]),
];
/// What most kitchens have all the time and nobody thinks of when shopping:
/// salt, oil, sugar, flour, dried spices and what cakes and soups need a bit of.
/// Closed as the kinds are, but for spices that are called so, see `is_spice_mix`.
/// Herbs that are mostly fresh are not here, "sušená bazalka" is.
const STAPLES: &[&str] = &[
    "sůl",
    "pepř",
    "barevný pepř",
    "bílý pepř",
    "kajenský pepř",
    "olej",
    "olivový olej",
    "cukr",
    "hnědý cukr",
    "moučkový cukr",
    "třtinový cukr",
    "vanilkový cukr",
    "mouka",
    "hrubá mouka",
    "strouhanka",
    "škrob",
    "solamyl",
    "jedlá soda",
    "kypřicí prášek",
    "prášek do pečiva",
    "bujón",
    "masox",
    "podravka",
    "vegeta",
    "bobkový list",
    "cibulový prášek",
    "česnekový prášek",
    "granulovaná cibule",
    "granulovaný česnek",
    "hřebíček",
    "chilli",
    "chilli prášek",
    "cukr moučka",
    "garam masala",
    "italské koření",
    "chilli vločky",
    "jalovec",
    "kari",
    "kmín",
    "kumín",
    "kurkuma",
    "majoránka",
    "mletá kurkuma",
    "mletá paprika",
    "mletá pálivá paprika",
    "mletá sladká paprika",
    "mletá uzená paprika",
    "mleté chilli",
    "mletý zázvor",
    "mletý koriandr",
    "muškátový květ",
    "muškátový oříšek",
    "ocet",
    "balzamikový ocet",
    "jablečný ocet",
    "vinný ocet",
    "bílý balzamikový ocet",
    "bílý vinný ocet",
    "červený vinný ocet",
    "oregano",
    "provensálské bylinky",
    "provensálské koření",
    "bylinky na pizzu",
    "italské bylinky",
    "pálivá paprika",
    "rozmarýn",
    "římský kmín",
    "saturejka",
    "skořice",
    "sladká paprika",
    "sušená bazalka",
    "sušená majoránka",
    "sušená cibule",
    "sušená petržel",
    "sušená petrželka",
    "sušené bylinky",
    "sušené oregano",
    "sušený česnek",
    "sušený kopr",
    "sušený libeček",
    "tymián",
    "uzená paprika",
];
static STAPLE_FOODS: LazyLock<Vec<Food>> = LazyLock::new(|| {
    STAPLES
        .iter()
        .filter_map(|name| Food::named(name))
        .collect()
});

/// Stands between two foods on one line: "sůl a pepř".
const AND: &str = "a";
const PREPOSITIONS: &[&str] = &[
    "bez", "dle", "do", "k", "ke", "na", "od", "po", "podle", "pro", "s", "se", "v", "ve", "z",
    "ze",
];

/// Forms that the endings alone would not bring together, and those that they
/// would confuse with another word (koření and kořen, filé and filo).
const IRREGULAR: &[(&str, &[&str])] = &[
    ("file", &["file"]),
    ("houb", &["hub"]),
    ("jatr", &["jater"]),
    ("kedlubn", &["kedluben"]),
    ("koreni", &["koreni", "korenim"]),
    ("kridl", &["kridel"]),
    ("kroup", &["krup"]),
    // Without diacritics as müsli.
    ("musle", &["musle"]),
    ("kure", &["kure", "kurete", "kurat", "kurata"]),
    ("ocet", &["octa", "octu", "octem"]),
    ("piti", &["piti"]),
    ("pork", &["por", "poru", "porem"]),
    ("povidl", &["povidel"]),
    ("rajce", &["rajce", "rajcete", "rajcat", "rajcata"]),
    ("stehn", &["stehen"]),
    ("sul", &["soli"]),
    ("tresn", &["tresen"]),
    (
        "vejce",
        &[
            "vejce", "vejci", "vajec", "vajicko", "vajicka", "vajicek", "vajicku",
        ],
    ),
];
/// Stems of words that are spelled in two ways, and the one that keys have. For keys that
/// are stored already an entry here is enough, see `keys_today`.
const SPELLED_ALSO: &[(&str, &str)] = &[
    ("balsamikov", "balzamikov"),
    ("bryndz", "brynz"),
    ("chil", "chill"),
    ("cil", "chill"),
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

/// Meat and what it is from, in stems.
const ANIMALS: &[(&str, &str)] = &[("kralic", "kralik"), ("kurec", "kure")];

/// What is said about water that comes from the tap.
const WATER: &str = "vod";
const TAP_WATER: &[&str] = &[
    "hork", "ledov", "prevaren", "studen", "tepl", "varic", "vlazn", "vrouc",
];

const SPICE: &str = "koreni";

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
    /// does and so do the harmless kinds of it: "hladká mouka" for "mouka".
    /// Two foods written together do for each of them.
    pub fn does_for(&self, needed: &Self) -> bool {
        // Asked thousands of times for every offer, and mostly about foods that have
        // nothing in common.
        if !needed.words.iter().any(|word| self.words.contains(word)) {
            return false;
        }
        if self == needed {
            return true;
        }
        let (there, needed) = (self.plain(), needed.plain());
        there.parts().iter().any(|part| part.is_kind_of(&needed))
    }

    /// The same food without words that nobody shops by: what oil is for, or that
    /// marjoram is dried. Whoever has one always has the other. The key keeps them.
    pub fn plain(&self) -> Cow<'_, Self> {
        let has = |word: &str| self.words.iter().any(|other| other == word);
        let is_for_a_use = has("na")
            && FOR_ANY_USE.iter().any(|food| has(food))
            && USES.iter().any(|used| has(used));
        let goes = |word: &str| {
            GOES_WITHOUT_SAYING
                .iter()
                .any(|(other, foods)| *other == word && foods.iter().all(|food| has(food)))
        };
        let is_needless =
            |word: &str| (is_for_a_use && (word == "na" || USES.contains(&word))) || goes(word);
        if !self.words.iter().any(|word| is_needless(word)) {
            return Cow::Borrowed(self);
        }
        let mut words = self.words.clone();
        words.retain(|word| !is_needless(word));
        Cow::Owned(Self { words })
    }

    /// How many words this name has, when all of them are in the name of
    /// `other` as well.
    pub fn words_within(&self, other: &Self) -> Option<usize> {
        let is_there = |word| other.words.contains(word);
        self.words.iter().all(is_there).then_some(self.words.len())
    }

    /// The foods written together as one, "sůl a pepř", or just this one. Only
    /// with a single word for each: the words are not in order here, and
    /// "mletá paprika a sůl" is no paprika.
    pub fn parts(&self) -> Vec<Self> {
        let mut words = self.words.clone();
        words.retain(|word| word != AND);
        if words.len() == self.words.len() || words.len() != 2 {
            return vec![self.clone()];
        }
        words
            .into_iter()
            .map(|word| Self { words: vec![word] })
            .collect()
    }

    /// Half an egg is no use to anybody.
    pub fn is_never_halved(&self) -> bool {
        self.words == ["vejce"]
    }

    /// Is it among what most kitchens have all the time?
    pub fn is_staple(&self) -> bool {
        self.plain().parts().iter().all(|part| {
            part.is_spice_mix() || STAPLE_FOODS.iter().any(|staple| part.does_for(staple))
        })
    }

    /// "Gulášové koření", "koření na gyros": nobody could list them all. "Sýr s kořením"
    /// is none, nor is "tofu v koření".
    fn is_spice_mix(&self) -> bool {
        let has = |word: &str| self.words.iter().any(|other| other == word);
        has(SPICE) && ![AND, "s", "se", "v", "ve"].into_iter().any(has)
    }

    fn is_kind_of(&self, needed: &Self) -> bool {
        let key = needed.key();
        let kinds = KINDS
            .iter()
            .find(|(food, _)| *food == key)
            .map_or(&[][..], |(_, kinds)| kinds);
        needed.words.iter().all(|word| self.words.contains(word))
            && self
                .words
                .iter()
                .all(|word| needed.words.contains(word) || kinds.contains(&word.as_str()))
    }
}

/// Equal for names of the same food. Also for a name that is none, such as an
/// emoji.
pub fn key_of(name: &str) -> String {
    Food::named(name).map_or_else(|| fold(name), |food| food.key())
}

/// Does it name a food that the app knows?
pub fn is_known(name: &str) -> bool {
    forms::noun_of(name).is_some()
}

/// A word somebody looks for among meals and ingredients.
pub struct Asked {
    word: String,
    root: String,
}

impl Asked {
    /// The words that matter: of "vejce s mlékem" the first and the last.
    pub fn words(text: &str) -> Vec<Self> {
        let is_small = |word: &str| word == AND || PREPOSITIONS.contains(&word);
        let all = plain_words(text);
        let only_small = all.iter().all(|word| is_small(word));
        all.into_iter()
            .filter(|word| only_small || !is_small(word))
            .map(|word| Self {
                root: root(&word),
                word,
            })
            .collect()
    }

    /// Without háčky and capital letters.
    pub fn as_typed(&self) -> &str {
        &self.word
    }

    /// Is it this very word, in any form? Its start is not enough.
    pub fn means(&self, word: &str) -> bool {
        let root = root(&fold(word));
        root == self.root || (root.len() >= MANY_LETTERS && self.word.starts_with(&root))
    }

    /// Is it one of the words of the name, in any form? The start of a word is
    /// enough: people look while they are still typing, and "cibule" may be a
    /// "cibulka" as well.
    pub fn is_in(&self, name: &str) -> bool {
        plain_words(name).iter().any(|word| {
            word.starts_with(&self.word)
                || (self.root.len() >= MANY_LETTERS && word.starts_with(&self.root))
                || root(word) == self.root
        })
    }
}

/// So many letters of a root say what the word is about. Three do not: "maso"
/// and "máslo".
const MANY_LETTERS: usize = 4;

/// What a word has in common with the adjective made of it: "brambory" and
/// "bramborová", "rýže" and "rýžový", "kuře" and "kuřecí".
fn root(word: &str) -> String {
    let stem = stem(word);
    if let Some((_, animal)) = ANIMALS.iter().find(|(adjective, _)| *adjective == stem) {
        return (*animal).to_owned();
    }
    match stem.strip_suffix("ov") {
        Some(noun) if noun.len() >= 3 => self::stem(noun),
        _ => stem,
    }
}

pub fn is_preposition(word: &str) -> bool {
    PREPOSITIONS.contains(&fold(word).as_str())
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

/// The thing itself, without what it is for or where it is from: "citron" of
/// "citron do čaje".
pub fn head(name: &str) -> &str {
    let mut end = 0;
    for word in name.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let plain = fold(word.trim_end_matches(|c: char| !c.is_alphanumeric()));
        if PREPOSITIONS.contains(&plain.as_str()) {
            break;
        }
        end += word.len();
    }
    &name[..end]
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

/// The best of the names of one food for a list to shop by.
pub fn shown_name<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<String> {
    best_name(names).map(basic_name)
}

fn plain_words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Folded words of a name without the ones that do not matter, unless there
/// are no others.
fn deciding_words(name: &str) -> Vec<String> {
    let all = plain_words(name);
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
    spelled(stem).to_owned()
}

/// The stem as keys have it.
fn spelled(stem: &str) -> &str {
    let mut also = SPELLED_ALSO.iter();
    also.find(|(other, _)| *other == stem)
        .map_or(stem, |(_, usual)| usual)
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
    fn foods_with_nothing_in_common_are_told_apart_early_and_rightly() {
        let names = STAPLES.iter().chain(&[
            "olej na smažení",
            "sušená majoránka",
            "sůl a pepř",
            "hladká mouka",
            "kuřecí prsa",
            "sýr na smažení",
            "smetana ke šlehání",
        ]);
        let foods: Vec<Food> = names.map(|name| food(name)).collect();
        for there in &foods {
            for needed in &foods {
                let (home, wanted) = (there.plain(), needed.plain());
                let is_kind = home.parts().iter().any(|part| part.is_kind_of(&wanted));
                let is_enough = there == needed || is_kind;
                assert_eq!(there.does_for(needed), is_enough, "{there:?}, {needed:?}");
            }
        }
    }

    #[test]
    fn staples_are_what_most_kitchens_have() {
        for staple in [
            "sůl",
            "sůl a pepř",
            "Černý pepř",
            "olivový olej",
            "slunečnicový olej",
            "hladká mouka",
            "krupicový cukr",
            "kmín",
            "mletá paprika",
            "bobkový list",
            "bílý vinný ocet",
            "rozmarýn sušený",
            "balzamikový ocet",
            "balsamikový ocet",
            "balsamikového octa",
            "extra panenský olivový olej",
            "hrubozrnná sůl",
            "kuličky pepře",
            "čili",
            "mletá sladká paprika",
            "uzená mletá paprika",
            "sušené oregano",
            "provensálské bylinky",
            "čerstvě mletý černý pepř",
            "sladká paprika",
            "mleté sladké papriky",
            "mletá uzená paprika",
            "olej na smažení",
            "olivový olej na pánev",
            "mouky na podsypání",
            "sušená majoránka",
            "vanilkový cukr",
            "prášek do pečiva",
            "hovězí bujón",
            "gulášové koření",
            "koření na gyros",
            "nové koření",
            "sůl a koření",
        ] {
            assert!(food(staple).is_staple(), "{staple}");
        }
        for other in [
            "paprika",
            "červená paprika",
            "máslo",
            "česnek",
            "zázvor",
            "koriandr",
            "bazalka",
            "vejce",
            "rýže",
            "mléko",
            "sůl a máslo",
            "kari pasta",
            "sezamový olej",
            "nesolené máslo",
            "makarony",
            "mletý mák",
            "rumpsteak",
            "sůl do myčky",
            "tuňák v oleji",
            "čerstvé oregano",
            "čerstvého tymiánu",
            "rozmarýn čerstvý",
            "čerstvé chilli",
            "čerstvá kurkuma",
            "čerstvá majoránka",
            "chilli papričky",
            "balsamikový krém",
            "cukrový hrášek",
            "máslo na vymazání",
            "rýže na sushi",
            "kuřecí maso a koření",
            "sýr na smažení",
            "kuřecí prsa s kořením",
            "sýr s kořením",
            "tofu marinované v koření",
        ] {
            assert!(!food(other).is_staple(), "{other}");
        }
    }

    #[test]
    fn what_goes_without_saying_makes_no_other_food() {
        for (one, other) in [
            ("olej", "olej na smažení"),
            ("mouka", "mouka na vál"),
            ("máslo", "máslo na vymazání formy"),
            ("majoránka", "sušená majoránka"),
            ("sladká paprika", "mletá sladká paprika"),
            ("skořice", "mletá skořice"),
        ] {
            assert!(food(one).does_for(&food(other)), "{one}, {other}");
            assert!(food(other).does_for(&food(one)), "{other}, {one}");
        }
        // Rapeseed oil does for any frying, and olive oil still does not.
        assert!(food("řepkový olej").does_for(&food("olej na smažení")));
        assert!(!food("olivový olej").does_for(&food("olej na smažení")));
        assert!(!food("sýr").does_for(&food("sýr na smažení")));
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
            &["kuřecí stehna", "kuřecích stehen"],
            &["kuřecí křídla", "kuřecích křídel"],
            &["kuřecí játra", "kuřecích jater"],
            &["kroupy", "krup"],
            &["povidla", "povidel"],
            &["třešně", "třešní", "třešeň"],
            &["pórek", "pórku", "pór"],
            &["kedluben", "kedlubny", "kedlubnu"],
            // Spelled in two ways.
            &["balzamikový ocet", "balsamikový ocet", "balsamikového octa"],
            &["brynza", "bryndza", "brynzy", "bryndzu"],
            &["chilli", "čili", "chili"],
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
            ("filé", "filo"),
            ("pita", "pití"),
            ("kokos", "strouhaný kokos"),
            ("perník", "strouhaný perník"),
            ("rozmarýn", "čerstvý rozmarýn"),
            ("mák", "makarony"),
            ("müsli", "mušle"),
        ] {
            assert_ne!(food(one), food(other), "{one}, {other}");
        }
    }

    #[test]
    fn the_lists_are_written_in_stems() {
        let kinds = KINDS.iter().flat_map(|(food, kinds)| {
            assert_eq!(Food::from_key(food), self::food(food), "{food}");
            kinds.iter().chain(std::iter::once(food))
        });
        let pairs = NOT_IGNORED_WITH.iter().chain(IGNORED_WITH);
        for word in kinds
            .flat_map(|words| words.split(' '))
            .chain(IGNORED.iter().copied())
            .chain(TAP_WATER.iter().copied())
            .chain(pairs.flat_map(|(word, food)| [*word, *food]))
            .chain(IRREGULAR.iter().map(|(word, _)| *word))
            .chain(ANIMALS.iter().flat_map(|(meat, animal)| [*meat, *animal]))
            .chain(FOR_ANY_USE.iter().copied())
            .chain(USES.iter().copied())
            .chain(
                GOES_WITHOUT_SAYING
                    .iter()
                    .flat_map(|(word, foods)| foods.iter().chain([word]).copied()),
            )
            .chain([WATER, AND, SPICE])
        {
            assert_eq!(stem(word), word);
        }
        for foods in KINDS.windows(2) {
            assert!(foods[0].0 < foods[1].0, "{} twice or late", foods[1].0);
        }
    }

    #[test]
    fn only_the_same_food_or_a_harmless_kind_of_it_does() {
        for (home, needed) in [
            ("hladká mouka", "mouka"),
            ("mouka polohrubá", "mouka"),
            ("hladká pšeničná mouka", "hladká mouka"),
            ("rýže basmati", "rýže"),
            ("jasmínová rýže", "rýže"),
            ("cherry rajčata", "rajče"),
            ("červená paprika", "papriky"),
            ("červená cibule", "cibule"),
            ("bílý jogurt", "jogurt"),
            ("polotučné mléko", "mléka"),
            ("mleté hovězí maso", "mleté maso"),
            ("mleté hovězí maso", "mleté hovězí"),
            ("slunečnicový olej", "olej"),
            ("ovesné vločky", "vločky"),
            ("mořská sůl", "sůl"),
            ("sůl a pepř", "sůl"),
            ("sůl a pepř", "mletý pepř"),
            ("sůl a čerstvě mletý pepř", "sůl"),
            ("sůl a čerstvě mletý pepř", "pepř"),
        ] {
            assert!(food(home).does_for(&food(needed)), "{home}, {needed}");
            assert!(!food(needed).does_for(&food(home)), "{needed}, {home}");
        }
        assert!(food("rajčata").does_for(&food("velké rajče")));
        for (one, other) in [
            ("mléko", "kokosové mléko"),
            ("mléko", "kondenzované mléko"),
            ("mléko", "ovesné mléko"),
            ("olej", "olivový olej"),
            ("olej", "sezamový olej"),
            ("paprika", "mletá paprika"),
            ("paprika", "sladká paprika"),
            ("paprika", "sterilovaná paprika"),
            ("petržel", "kořenová petržel"),
            ("kmín", "římský kmín"),
            ("kmín", "mletý římský kmín"),
            ("kmín", "černý kmín"),
            ("pepř", "kajenský pepř"),
            ("chléb", "pita chléb"),
            ("chléb", "toastový chléb"),
            ("rýže", "rýže na sushi"),
            ("rýže", "rýže na rizoto"),
            ("sýr", "čerstvý sýr"),
            ("sýr", "kozí sýr"),
            ("tvrdý sýr", "čerstvý sýr"),
            ("smetana", "zakysaná smetana"),
            ("smetana", "rostlinná smetana"),
            ("rajčata", "rajčata krájená"),
            ("rajčata", "drcená rajčata"),
            ("rajčata", "rajčata pelati"),
            ("okurka", "sterilované okurky"),
            ("česnek", "granulovaný česnek"),
            ("hovězí", "hovězí vývar"),
            ("vepřové", "vepřové sádlo"),
            ("mouka", "kukuřičná mouka"),
            ("mouka", "žitná mouka"),
            ("houska", "strouhaná houska"),
            ("salát", "ovocný salát"),
            ("vejce", "křepelčí vejce"),
            ("vločky", "chilli vločky"),
            ("chilli", "chilli vločky"),
            ("kari", "kari listy"),
            ("kari", "kari pasta"),
            ("čočka", "červená čočka"),
            ("fazole", "bílé fazole"),
            ("uzené", "uzená makrela"),
            ("paprika", "mletá paprika a sůl"),
            ("mléko", "kokosové mléko a rýže"),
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
    fn the_thing_itself_stands_before_what_it_is_for() {
        for (name, thing) in [
            ("citron do čaje", "citron "),
            ("jahody", "jahody"),
            ("baterie AA (do ovladače)", "baterie AA ("),
            ("na okna", ""),
        ] {
            assert_eq!(head(name), thing);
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
