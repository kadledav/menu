//! The basic form of the names of foods, for a list to shop by: recipes say "2 stroužky
//! česneku" and "300 g mletého masa".
//!
//! A closed list on purpose, as in `food`: Czech cannot be declined by endings alone. A
//! name with a noun that is not here, or with a word that is no adjective of it, stays as
//! it was written. The key of a name never changes by this.

use std::sync::LazyLock;

use super::{AND, PREPOSITIONS, fold, split_ending, stem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gender {
    Masculine,
    Feminine,
    Neuter,
}

use Gender::{Feminine as F, Masculine as M, Neuter as N};

/// Nouns that are bought as one thing or by weight, in the nominative of the singular.
/// Some are here with a word that tells them from the noun alone.
const ONE: &[(Gender, &[&str])] = &[
    (
        M,
        &[
            "ananas",
            "biftek",
            "bobkový list",
            "bok",
            "bujon",
            "bujón",
            "bulgur",
            "bůček",
            "celer",
            "chléb",
            "chřest",
            "cukr",
            "džem",
            "eidam",
            "ementál",
            "fenykl",
            "hermelín",
            "hrách",
            "hrášek",
            "kapr",
            "kečup",
            "kmín",
            "kokos",
            "kopr",
            "koriandr",
            "krocan",
            "králík",
            "kuskus",
            "květák",
            "křen",
            "losos",
            "lilek",
            "mák",
            "med",
            "meloun",
            "ocet",
            "olej",
            "parmazán",
            "pepř",
            "protlak",
            "prášek",
            "pstruh",
            "pórek",
            "rozmarýn",
            "rum",
            "salám",
            "salát",
            "sirup",
            "sýr",
            "špenát",
            "šafrán",
            "škrob",
            "tuňák",
            "tvaroh",
            "tymián",
            "vývar",
            "zázvor",
            "česnek",
            "špek",
        ],
    ),
    (
        F,
        &[
            "bazalka",
            "brokolice",
            "cibule",
            "cizrna",
            "čekanka",
            "čočka",
            "čokoláda",
            "dýně",
            "feta",
            "gouda",
            "hlíva",
            "hořčice",
            "kachna",
            "kapusta",
            "krkovice",
            "krkovička",
            "krupice",
            "krůta",
            "kukuřice",
            "kurkuma",
            "kýta",
            "majonéza",
            "majoránka",
            "marmeláda",
            "máta",
            "mletá paprika",
            "mouka",
            "mozzarella",
            "mrkev",
            "niva",
            "omáčka",
            "panenka",
            "pancetta",
            "pažitka",
            "petržel",
            "petrželka",
            "polenta",
            "pálivá paprika",
            "ricotta",
            "rukola",
            "rýže",
            "sladká paprika",
            "slanina",
            "smetana",
            "soda",
            "sójová omáčka",
            "strouhaná houska",
            "strouhanka",
            "svíčková",
            "sůl",
            "šalvěj",
            "šlehačka",
            "šťáva",
            "šunka",
            "treska",
            "uzená paprika",
            "vanilka",
            "voda",
            "vodka",
            "želatina",
        ],
    ),
    (
        N,
        &[
            "avokádo",
            "droždí",
            "hovězí",
            "kakao",
            "koření",
            "maso",
            "máslo",
            "mléko",
            "oregano",
            "pesto",
            "pivo",
            "pyré",
            "sádlo",
            "telecí",
            "tofu",
            "těsto",
            "uzené",
            "vepřové",
            "víno",
            "zelí",
        ],
    ),
];

/// Nouns that are bought by pieces: one of them and more of them. Those with only more of
/// them are written twice.
const MANY: &[(Gender, &[(&str, &str)])] = &[
    (
        M,
        &[
            ("banán", "banány"),
            ("batát", "batáty"),
            ("citron", "citrony"),
            ("fík", "fíky"),
            ("grep", "grepy"),
            ("hrozny", "hrozny"),
            ("jogurt", "jogurty"),
            ("kapary", "kapary"),
            ("kedluben", "kedlubny"),
            ("knedlík", "knedlíky"),
            ("ořech", "ořechy"),
            ("oříšek", "oříšky"),
            ("párek", "párky"),
            ("pomeranč", "pomeranče"),
            ("rohlík", "rohlíky"),
            ("řízek", "řízky"),
            ("toast", "toasty"),
            ("žampion", "žampiony"),
        ],
    ),
    (
        F,
        &[
            ("ančovička", "ančovičky"),
            ("bageta", "bagety"),
            ("borůvky", "borůvky"),
            ("brambora", "brambory"),
            ("broskev", "broskve"),
            ("cibulka", "cibulky"),
            ("cuketa", "cukety"),
            ("datle", "datle"),
            ("fazole", "fazole"),
            ("fazolky", "fazolky"),
            ("houby", "houby"),
            ("houska", "housky"),
            ("hruška", "hrušky"),
            ("jahody", "jahody"),
            ("klobása", "klobásy"),
            ("krevety", "krevety"),
            ("kroupy", "kroupy"),
            ("limetka", "limetky"),
            ("maliny", "maliny"),
            ("mandle", "mandle"),
            ("nudle", "nudle"),
            ("okurka", "okurky"),
            ("olivy", "olivy"),
            ("paprika", "papriky"),
            ("rozinky", "rozinky"),
            ("ryba", "ryby"),
            ("ředkvičky", "ředkvičky"),
            ("řepa", "řepy"),
            ("sardinky", "sardinky"),
            ("špagety", "špagety"),
            ("švestky", "švestky"),
            ("těstoviny", "těstoviny"),
            ("tortilla", "tortilly"),
            ("třešně", "třešně"),
            ("višně", "višně"),
            ("vločky", "vločky"),
        ],
    ),
    (
        N,
        &[
            ("jablko", "jablka"),
            ("játra", "játra"),
            ("kuře", "kuřata"),
            ("křídla", "křídla"),
            ("povidla", "povidla"),
            ("prsa", "prsa"),
            ("rajče", "rajčata"),
            ("semínka", "semínka"),
            ("stehno", "stehna"),
            ("vejce", "vejce"),
            ("žebra", "žebra"),
        ],
    ),
];

/// They end as adjectives do.
const NO_ADJECTIVES: &[&str] = &[
    "balení", "droždí", "filé", "koření", "listí", "pyré", "zelí",
];
/// They stand before a noun or its adjective and do not change.
const UNCHANGED: &[&str] = &["baby", "bio", "cherry", "kešu", "čerstvě", "hrubě", "jemně"];

/// A noun in the form to be shown.
struct Noun {
    form: &'static str,
    gender: Gender,
    is_plural: bool,
}

impl Noun {
    /// The ending of an adjective next to it, unless that is a soft one.
    fn ending(&self) -> &'static str {
        match (self.gender, self.is_plural) {
            (M, false) => "ý",
            (F, false) | (N, true) => "á",
            _ => "é",
        }
    }
}

/// The name in its basic form: "mleté maso" for "mletého masa", "smetana ke šlehání" for
/// "smetany ke šlehání". One that is not known stays as it is.
pub fn basic_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let is_preposition = |word: &&str| PREPOSITIONS.contains(&fold(word).as_str());
    let end = words.iter().position(is_preposition);
    let (thing, tail) = words.split_at(end.unwrap_or(words.len()));
    let foods = thing.split(|word| *word == AND);
    let Some(foods) = foods.map(basic).collect::<Option<Vec<String>>>() else {
        return name.to_owned();
    };
    let mut shown = vec![foods.join(" a ")];
    shown.extend(tail.iter().map(|word| (*word).to_owned()));
    shown.join(" ")
}

/// The noun a name of one food ends with, in its basic form.
pub(super) fn noun_of(name: &str) -> Option<&'static str> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let (noun, _) = known_noun(&words)?;
    noun.form.split(' ').next_back()
}

/// Of the words of one food, none when it is not known.
fn basic(words: &[&str]) -> Option<String> {
    let (noun, length) = known_noun(words)?;
    let (before, last) = words.split_at(words.len() - length);
    let is_nominative = fold(&last.join(" ")) == fold(noun.form);
    let mut shown = Vec::new();
    for word in before {
        if UNCHANGED.contains(&word.to_lowercase().as_str()) {
            shown.push((*word).to_owned());
        } else {
            shown.push(adjective(word, &noun, is_nominative)?);
        }
    }
    shown.push(match is_nominative {
        true => last.join(" "),
        false => like(last[0], noun.form),
    });
    Some(shown.join(" "))
}

/// The stems of the words of every form in `ONE`, and of the first ones in `MANY`: they are
/// compared with every word of a recipe.
static ONE_STEMS: LazyLock<Vec<(Vec<String>, Gender, &str)>> = LazyLock::new(|| {
    let one = ONE.iter();
    one.flat_map(|(gender, forms)| forms.iter().map(|form| (stems_of(form), *gender, *form)))
        .collect()
});
type OneAndMore = (&'static str, &'static str);
static MANY_STEMS: LazyLock<Vec<(Vec<String>, Gender, OneAndMore)>> = LazyLock::new(|| {
    let many = MANY.iter();
    many.flat_map(|(gender, forms)| {
        forms
            .iter()
            .map(|forms| (stems_of(forms.0), *gender, *forms))
    })
    .collect()
});

fn stems_of(form: &str) -> Vec<String> {
    form.split(' ').map(|word| stem(&fold(word))).collect()
}

/// The noun at the end, in the number it is written in, and how many words it has.
fn known_noun(words: &[&str]) -> Option<(Noun, usize)> {
    let stems: Vec<String> = words.iter().map(|word| stem(&fold(word))).collect();
    let one = ONE_STEMS.iter().filter(|(form, ..)| stems.ends_with(form));
    let one = one.max_by_key(|(form, ..)| form.len());
    let last = words.last()?.to_lowercase();
    if let Some((form_stems, gender, form)) = one {
        let (gender, form) = (*gender, *form);
        // "uzený losos" is not what "uzené" alone is.
        let is_adjective = form.ends_with(['é', 'í']) && gender == N;
        let is_its_form = fold(&last) == fold(form) || last.ends_with("ho");
        let noun = Noun {
            form,
            gender,
            is_plural: false,
        };
        return (!is_adjective || is_its_form).then_some((noun, form_stems.len()));
    }
    let mut many = MANY_STEMS.iter();
    let (_, gender, (one, more)) = many.find(|(form, ..)| stems.ends_with(form))?;
    let (gender, one, more) = (*gender, *one, *more);
    let is_genitive_of_more = split_ending(&fold(&last)).1.is_empty()
        || last.ends_with('ů')
        || (gender == F && last.ends_with('í'));
    let is_plural = one == more
        || (fold(&last) != fold(one) && (fold(&last) == fold(more) || is_genitive_of_more));
    let noun = Noun {
        form: if is_plural { more } else { one },
        gender,
        is_plural,
    };
    Some((noun, 1))
}

/// An adjective as it stands next to the noun; none for a word that is not one of its
/// adjectives in the form the noun is written in.
fn adjective(word: &str, noun: &Noun, is_nominative: bool) -> Option<String> {
    let lower = word.to_lowercase();
    if NO_ADJECTIVES.contains(&lower.as_str()) {
        return None;
    }
    let is_one_feminine = noun.gender == F && !noun.is_plural;
    let mut hard = vec!["ého", "ých"];
    let mut soft = vec!["ího", "ích"];
    if is_one_feminine {
        hard.extend(["é", "ou"]);
        soft.push("í");
    }
    if is_nominative {
        hard.push(noun.ending());
        soft.push("í");
    }
    let without = |endings: &[&str]| {
        let mut endings = endings.iter();
        endings.find_map(|ending| word.strip_suffix(ending).filter(|stem| stem.len() > 1))
    };
    let hard = without(&hard).map(|stem| format!("{stem}{}", noun.ending()));
    hard.or_else(|| without(&soft).map(|stem| format!("{stem}í")))
}

/// `form` with a capital letter where `word` has one.
fn like(word: &str, form: &str) -> String {
    let mut letters = form.chars();
    match letters.next() {
        Some(first) if word.starts_with(char::is_uppercase) => {
            first.to_uppercase().chain(letters).collect()
        }
        _ => form.to_owned(),
    }
}

#[cfg(test)]
mod tests;
