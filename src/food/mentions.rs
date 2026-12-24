//! Which foods of a list a sentence speaks of. Rather none than a wrong one: when two of
//! them could be meant, or another one than those in the list, it is none.

use std::ops::Range;

use super::forms::noun_of;
use super::{AND, IGNORED, NOT_IGNORED_WITH, basic_name, head, is_preposition, plain_words, stem};
use crate::text::fold;

/// Nouns that also mean what comes out of the pot, a cut or many kinds of food. They count
/// only with the word that tells which: "sójovou omáčku".
const VAGUE: &[&str] = &[
    "bok", "bylin", "bylink", "hovez", "koreni", "krem", "list", "mlet", "omack", "ovoc", "prask",
    "pyr", "salat", "sirup", "smes", "stav", "telec", "test", "tuk", "uzen", "veprov", "vod",
    "zelenin",
];
/// Nouns for more kinds of food, and stems of those kinds. Next to one of them in the list
/// nobody knows which is meant.
const KINDS_OF: &[(&str, &[&str])] = &[
    (
        "mas",
        &[
            "biftek",
            "bok",
            "buck",
            "file",
            "filet",
            "hovez",
            "jatr",
            "jehnec",
            "kachn",
            "kapr",
            "klobas",
            "kotlet",
            "kralic",
            "kralik",
            "krkovic",
            "krkovick",
            "krevet",
            "kridl",
            "krocan",
            "krut",
            "kure",
            "kurec",
            "kyt",
            "losos",
            "mlet",
            "panenk",
            "park",
            "plec",
            "prs",
            "pstruh",
            "rizk",
            "roastbeef",
            "ryb",
            "salam",
            "slanin",
            "spek",
            "steak",
            "stehn",
            "sunk",
            "spekack",
            "svickov",
            "telec",
            "tresk",
            "tunak",
            "uzen",
            "veprov",
            "zebr",
            "uzenin",
            "vurt",
            "drubez",
            "zverin",
        ],
    ),
    (
        "ryb",
        &[
            "candat", "file", "filet", "kapr", "losos", "makrel", "pstruh", "sardink", "tresk",
            "tunak",
        ],
    ),
    (
        "syr",
        &[
            "brynz",
            "cedar",
            "cheddar",
            "eidam",
            "emental",
            "fet",
            "goud",
            "gorgonzol",
            "hermelin",
            "mascarpon",
            "mozzarell",
            "niv",
            "parmazan",
            "parmezan",
            "pecorin",
            "ricott",
            "tvaroh",
            "zerv",
        ],
    ),
    (
        "houb",
        &["bedl", "hliv", "hrib", "lisk", "sitak", "zampion"],
    ),
    (
        "orech",
        &["arasid", "kes", "mandl", "orisk", "pekan", "pistaci"],
    ),
    (
        "testovin",
        &[
            "farfall",
            "fusill",
            "kolink",
            "lasagn",
            "makaron",
            "nudl",
            "penn",
            "spaget",
            "tagliatell",
            "vretenk",
        ],
    ),
    ("smetan", &["slehack"]),
    ("vyvar", &["bujon"]),
    ("cibul", &["salotk"]),
    ("chleb", &["baget", "toast"]),
];
/// "Kuřecí vývar" is no meat.
const MADE_OF: &[&str] = &["bujon", "koreni", "omack", "past", "vyvar"];
/// What was done with a food; it is still the same one.
const HARMLESS: &[&str] = &[
    "horic",
    "hork",
    "namocen",
    "nakladan",
    "namlet",
    "obalen",
    "ocisten",
    "odkapan",
    "ohrat",
    "okapan",
    "omyt",
    "opecen",
    "oprazen",
    "opran",
    "orestovan",
    "osmahnut",
    "osmazen",
    "osolen",
    "osusen",
    "povolen",
    "predvaren",
    "pripraven",
    "prolisovan",
    "prosat",
    "rozehrat",
    "rozemlet",
    "rozmixovan",
    "rozpalen",
    "rozpusten",
    "rozslehan",
    "scezen",
    "slehan",
    "sparen",
    "studen",
    "tepl",
    "utren",
    "uvaren",
    "vlazn",
    "vychladl",
    "zchladl",
    "zmekl",
];
/// Fresh yeast is not the dry one.
const FRESH: &str = "cerstv";
const NOT_FRESH: &[&str] = &["mrazen", "susen"];
/// "Nakrájejte na nudle" is how it is cut.
const CUTS: &[&str] = &["nudl", "rizk", "spaget"];
/// Endings of adjectives as they are written.
const ADJECTIVES: &[&str] = &[
    "ou", "é", "ý", "á", "í", "ého", "ém", "ému", "ých", "ým", "ými", "ího", "ím", "ímu", "ích",
    "ími",
];

const COMMA: &str = ",";
/// "Z": there may be a part of it before.
const OUT_OF: &[&str] = &["od", "z", "ze"];
/// Next to a food they do not say how much of it, nor do prepositions and verbs.
const SMALL: &[&str] = &[
    AND,
    "aby",
    "chvili",
    "dohladka",
    "dokud",
    "domekka",
    "dopredu",
    "dozlatova",
    "hned",
    "ho",
    "i",
    "ihned",
    "jakmile",
    "je",
    "ji",
    "kdyz",
    "kratce",
    "mezitim",
    "nadrobno",
    "nahrubo",
    "najemno",
    "nakonec",
    "nalij",
    "nasucho",
    "nasyp",
    "natvrdo",
    "navrch",
    "nej",
    "nejdriv",
    "nejprve",
    "ni",
    "nich",
    "nim",
    "pak",
    "pomalu",
    "postupne",
    "potom",
    "prudce",
    "rozpust",
    "si",
    "spolecne",
    "skoro",
    "take",
    "vlij",
    "vsyp",
    "zalij",
    "zprudka",
];

/// The foods that a text may name.
pub struct Named(Vec<Thing>);

/// Where a sentence speaks of a food.
pub struct Place {
    /// Which of the names it is.
    pub index: usize,
    pub how: How,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Surely this food and all of it.
    Whole,
    /// By a word for more foods, which may be this one: "maso".
    Alluded,
    /// Maybe a part of it, or another food.
    Unclear,
}

impl Place {
    fn new(thing: &Thing, how: How) -> Self {
        let index = thing.index;
        Self { index, how }
    }
}

struct Thing {
    /// Which of the names it is.
    index: usize,
    /// None when it is not sure what it is called; its words still make others unsure.
    noun: Option<String>,
    /// Stems of all its words.
    words: Vec<String>,
}

impl Thing {
    fn new(name: &str, index: usize) -> Self {
        let plain = plain_words(head(name));
        let mut words: Vec<String> = plain.iter().map(|word| stem(word)).collect();
        let noun = noun(head(name), &words);
        // "filet z lososa" is a salmon, too.
        let all = plain_words(name);
        if let Some(at) = all
            .iter()
            .position(|word| ["z", "ze"].contains(&word.as_str()))
        {
            words.extend(all[at + 1..].iter().map(|word| stem(word)));
        }
        Self { index, noun, words }
    }

    fn is_dried(&self) -> bool {
        has(NOT_FRESH, &self.words)
    }

    fn has_any(&self, stems: &[String]) -> bool {
        self.words.iter().any(|word| stems.contains(word))
    }

    /// Could somebody call it by one of these nouns with these adjectives?
    fn may_be(&self, nouns: &[String], kind: &[String]) -> bool {
        let is_made_of_it = self
            .noun
            .as_ref()
            .is_some_and(|noun| MADE_OF.contains(&noun.as_str()));
        let is_kind = |noun: &String| {
            let mut kinds = KINDS_OF.iter().filter(|(all, _)| all == noun);
            kinds.any(|(_, kinds)| self.words.iter().any(|word| kinds.contains(&word.as_str())))
        };
        (self.has_any(nouns) || (!is_made_of_it && nouns.iter().any(is_kind)))
            && kind.iter().all(|word| self.words.contains(word))
    }
}

/// The stem of the noun of a name: the last word in "hladká mouka", the first one in
/// "mouka hladká" and "cukr krupice".
fn noun(name: &str, stems: &[String]) -> Option<String> {
    if stems.iter().any(|word| word == AND) {
        return None;
    }
    let first = name.split_whitespace().next()?;
    let is_adjective = is_adjective(first) && stems.len() > 1;
    let known = noun_of(first).filter(|_| !is_adjective);
    if let Some(noun) = known.or_else(|| noun_of(name)) {
        return Some(stem(&fold(noun)));
    }
    match stems {
        [one] if one.chars().count() >= 4 => Some(one.clone()),
        _ => None,
    }
}

impl Named {
    pub fn new(names: &[&str]) -> Self {
        let things = names.iter().enumerate();
        Self(
            things
                .map(|(index, name)| Thing::new(name, index))
                .collect(),
        )
    }

    /// Every place in a sentence where one of the names is, or may be.
    pub fn places(&self, sentence: &str) -> Vec<Place> {
        let tokens = tokens(sentence);
        let mut places = Vec::new();
        // Words that belong to a food that is sure: "moučkovým" in "moučkovým cukrem".
        let mut taken = 0;
        for at in 0..tokens.len() {
            let nouns = self.nouns(tokens[at]);
            if !nouns.is_empty() || is_kind(tokens[at]) {
                let phrase = self.phrase(&tokens, at);
                places.retain(|(from, _)| *from < phrase.start);
                let found = self.meant(&tokens, at, &phrase, &nouns);
                places.extend(found.into_iter().map(|place| (at, place)));
                taken = phrase.end;
            } else if at >= taken {
                let alike = self
                    .0
                    .iter()
                    .filter(|thing| self.is_alike(thing, tokens[at]));
                places.extend(alike.map(|thing| (at, Place::new(thing, How::Unclear))));
            }
        }
        places.into_iter().map(|(_, place)| place).collect()
    }

    /// The nouns of things that a word is a form of.
    fn nouns(&self, word: &str) -> Vec<String> {
        let mut stems = stems_of(&fold(word));
        stems.retain(|stem| self.0.iter().any(|thing| thing.noun.as_ref() == Some(stem)));
        stems
    }

    fn is_adjective(&self, word: &str) -> bool {
        is_adjective(word) && self.nouns(word).is_empty()
    }

    /// The noun with the words that say which one it is: "mouku hladkou", "cukru krupice"
    fn phrase(&self, tokens: &[&str], at: usize) -> Range<usize> {
        let nouns = self.nouns(tokens[at]);
        let is_about_it = |word: &&&str| {
            let stem = [stem(&fold(word))];
            let mut same = self.0.iter().filter(|thing| thing.has_any(&nouns));
            self.is_adjective(word)
                || (self.nouns(word).is_empty() && same.any(|thing| thing.has_any(&stem)))
        };
        let before = tokens[..at].iter().rev().take_while(is_about_it).count();
        let after = tokens[at + 1..].iter().take_while(is_about_it).count();
        at - before..at + 1 + after
    }

    /// The foods that a noun in its phrase may mean.
    fn meant(
        &self,
        tokens: &[&str],
        at: usize,
        phrase: &Range<usize>,
        nouns: &[String],
    ) -> Vec<Place> {
        let said = phrase.clone().filter(|other| *other != at);
        let said: Vec<String> = said.map(|at| stem(&fold(tokens[at]))).collect();
        let kind: Vec<String> = said
            .iter()
            .filter(|word| tells(word, nouns))
            .cloned()
            .collect();
        let is_whole = self.is_free(tokens, phrase.start)
            && is_closed(tokens, phrase.end)
            && !self.is_measured_later(tokens, phrase);
        let stems = stems_of(&fold(tokens[at]));
        let mut fitting = self.0.iter().filter(|thing| thing.may_be(&stems, &kind));
        let is_cut = at > 0 && fold(tokens[at - 1]) == "na" && has(CUTS, nouns);
        let is_vague = kind.is_empty() && has(VAGUE, nouns);
        if let (Some(thing), None) = (fitting.next(), fitting.next())
            && thing.noun.as_ref().is_some_and(|noun| nouns.contains(noun))
            && !(is_cut || is_vague || thing.is_dried() && said.iter().any(|word| word == FRESH))
        {
            let how = if is_whole { How::Whole } else { How::Unclear };
            return vec![Place::new(thing, how)];
        }
        let any = self.0.iter().filter(|thing| thing.may_be(&stems, &[]));
        any.map(|thing| {
            let is_kind_only = !thing.has_any(nouns) && thing.may_be(&stems, &kind);
            let how = if is_kind_only && is_whole {
                How::Alluded
            } else {
                How::Unclear
            };
            Place::new(thing, how)
        })
        .collect()
    }

    /// Does nothing before a food say that it is only some of it? Only words that surely do
    /// not are let through, so one that nobody has thought of makes it unclear.
    fn is_free(&self, tokens: &[&str], start: usize) -> bool {
        let Some(at) = start.checked_sub(1) else {
            return true;
        };
        let word = fold(tokens[at]);
        let is_list = [COMMA, AND, "i"].contains(&word.as_str());
        if is_list {
            let Some(before) = at.checked_sub(1) else {
                return true;
            };
            let is_food = noun_of(tokens[before]).is_some()
                || !self.nouns(tokens[before]).is_empty()
                || has(VAGUE, &stems_of(&fold(tokens[before])));
            if !is_food {
                return word == COMMA || is_small(tokens[before]);
            }
            // "kouskem mouky a másla"
            let phrase = self.phrase(tokens, before);
            let is_known = |word: &&str| {
                let stem = stem(&fold(word));
                !tells(&stem, &[]) || self.0.iter().any(|thing| thing.words.contains(&stem))
            };
            return tokens[phrase.start..before].iter().all(is_known)
                && self.is_free(tokens, phrase.start);
        }
        // "kousek z másla"
        is_small(tokens[at]) && (!OUT_OF.contains(&word.as_str()) || self.is_free(tokens, at))
    }

    /// "Másla přidejte flaksnu": may the word after the verb be a measure of the food
    /// before it? Not in "na másle osmahněte zeleninu".
    fn is_measured_later(&self, tokens: &[&str], phrase: &Range<usize>) -> bool {
        let is_food =
            |word: &str| noun_of(word).is_some() || !self.nouns(word).is_empty() || is_kind(word);
        let is_joint = |word: &str| [COMMA, AND].contains(&word);
        let mut before = tokens[..phrase.start].iter().rev();
        let lead = before.find(|word| !(is_joint(word) || is_food(word) || is_adjective(word)));
        if lead.is_some_and(|word| is_preposition(word)) {
            return false;
        }
        let mut clause = tokens[phrase.end..]
            .iter()
            .take_while(|word| !is_joint(word));
        let next = clause.find(|word| !is_small(word) || is_preposition(word));
        next.is_some_and(|word| {
            let is_number = word.starts_with(|c: char| c.is_ascii_digit());
            !(is_preposition(word) || is_food(word) || is_number)
        })
    }

    /// Does a word only remind of the food? "Vajíčko", "másílko"
    fn is_alike(&self, thing: &Thing, word: &str) -> bool {
        let Some(noun) = &thing.noun else {
            return false;
        };
        let word = fold(word);
        let root = noun.trim_end_matches(['a', 'e', 'i', 'o', 'u', 'y']);
        // In letters: "è" takes two bytes.
        let length = root.chars().count();
        let left_out = match length {
            0..=3 => 0,
            4..=5 => 1,
            _ => 2,
        };
        let kept: String = root.chars().take(length - left_out).collect();
        let starts = word.starts_with(&kept) || (noun == "vejce" && word.starts_with("vaj"));
        if length < 3 || !starts {
            return false;
        }
        let own = stem(&word);
        let is_of_other = self.0.iter().any(|thing| thing.words.contains(&own));
        !is_of_other && noun_of(&word).is_none_or(|other| stem(&fold(other)) == *noun)
    }
}

/// Words and commas; any sign between words is one.
fn tokens(sentence: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    for (at, phrase) in sentence
        .split(|c: char| !c.is_alphanumeric() && !c.is_whitespace())
        .enumerate()
    {
        if at > 0 && tokens.last() != Some(&COMMA) {
            tokens.push(COMMA);
        }
        tokens.extend(phrase.split_whitespace());
    }
    tokens
}

fn has(list: &[&str], nouns: &[String]) -> bool {
    nouns.iter().any(|noun| list.contains(&noun.as_str()))
}

fn is_kind(word: &str) -> bool {
    let stems = stems_of(&fold(word));
    KINDS_OF
        .iter()
        .any(|(all, _)| stems.iter().any(|stem| stem == all))
}

/// Surely no measure and no part of anything: "přidejte", "do", "nakonec".
fn is_small(word: &str) -> bool {
    is_verb(word) || is_preposition(word) || SMALL.contains(&fold(word).as_str())
}

/// "Přidejte", "přidáme", "přidej", "přidat", and "nezhořkla". Only by endings that no
/// measure has in any case.
pub fn is_verb(word: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "te", "áme", "eme", "íme", "ejme", "ej", "at", "ít", "it", "out",
    ];
    const PAST: &[&str] = &["l", "la", "lo", "li", "ly"];
    let word = word.to_lowercase();
    let has = |endings: &[&str]| endings.iter().any(|end| word.ends_with(end));
    has(ENDINGS) || (word.starts_with("ne") && has(PAST))
}

/// The same for what stands after a food: "másla kousek" is not all of it.
fn is_closed(tokens: &[&str], end: usize) -> bool {
    tokens
        .get(end)
        .is_none_or(|word| *word == COMMA || is_small(word))
}

/// Does the word tell one kind of the food from another?
fn tells(word: &str, nouns: &[String]) -> bool {
    let mut with = NOT_IGNORED_WITH.iter();
    let matters = with.any(|(ignored, food)| *ignored == word && nouns.iter().any(|n| n == food));
    matters || !(IGNORED.contains(&word) || HARMLESS.contains(&word))
}

fn is_adjective(word: &str) -> bool {
    let word = word.to_lowercase();
    ADJECTIVES.iter().any(|end| word.ends_with(end)) && noun_of(&word).is_none()
}

/// The name of a food without what it is for, in its basic form.
pub fn short_name(name: &str) -> String {
    basic_name(head(name).trim())
}

/// More forms than a list of ingredients has: "s bramborami", "v mouce", "s rajčaty".
fn stems_of(word: &str) -> Vec<String> {
    const MORE: &[&str] = &["ami", "emi", "ach", "ech", "ich", "am", "im", "um"];
    let mut stems = vec![stem(word)];
    let without = MORE.iter().filter_map(|ending| word.strip_suffix(ending));
    stems.extend(without.filter(|stem| stem.chars().count() >= 3).map(stem));
    if let Some(start) = word.strip_suffix("ce") {
        stems.push(format!("{start}k"));
    }
    let irregular = |stem: &str| match stem {
        "rajcat" => Some("rajce"),
        "kuret" | "kurat" => Some("kure"),
        "vejc" => Some("vejce"),
        "sol" => Some("sul"),
        // What is chopped is mostly called that.
        "cibulk" => Some("cibul"),
        "petrzelk" => Some("petrzel"),
        "petrzel" => Some("petrzelk"),
        _ => None,
    };
    let others: Vec<&str> = stems.iter().filter_map(|stem| irregular(stem)).collect();
    let others: Vec<String> = others.into_iter().map(str::to_owned).collect();
    stems.extend(others);
    stems
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &[&str] = &[
        "hladké mouky",
        "brambor",
        "zakysaná smetana",
        "sójová omáčka",
        "česneku",
        "cibule",
        "rajčata",
        "sladká paprika",
        "červená paprika",
        "vejce",
        "oleje na smažení",
        "cukru krupice",
        "hrášek",
    ];

    fn found(text: &str) -> Vec<&'static str> {
        let places = Named::new(NAMES).places(text).into_iter();
        let whole = places.filter(|place| place.how == How::Whole);
        whole.map(|place| NAMES[place.index]).collect()
    }

    #[test]
    fn forms_of_words_in_a_sentence_are_known() {
        for (text, name) in [
            ("Zaprašte moukou.", "hladké mouky"),
            ("Obalte v mouce", "hladké mouky"),
            ("Vsypte hladkou mouku", "hladké mouky"),
            ("Vsypte mouku hladkou", "hladké mouky"),
            ("Promíchejte s bramborami", "brambor"),
            ("Brambory oloupejte", "brambor"),
            ("nakrájené brambory", "brambor"),
            ("Zjemněte smetanou", "zakysaná smetana"),
            ("Osmahněte cibulku", "cibule"),
            ("Podlijte rajčaty", "rajčata"),
            ("s vejcem", "vejce"),
            ("Na rozpáleném oleji", "oleje na smažení"),
            ("Přidejte sójovou omáčku", "sójová omáčka"),
            ("červenou papriku", "červená paprika"),
            ("Utřete česnek", "česneku"),
            ("s česnekem", "česneku"),
            ("Vsypte cukr krupici", "cukru krupice"),
        ] {
            assert_eq!(found(text), [name], "{text}");
        }
    }

    #[test]
    fn what_is_not_sure_is_left_out() {
        for text in [
            // It may be either of them.
            "Přidejte papriku",
            // Another one than in the list.
            "Zahustěte kukuřičnou moukou",
            "Zahustěte moukou kukuřičnou",
            "zelenou smetanu",
            // The sauce that is being cooked.
            "Omáčku přiveďte k varu",
            "Osolte a opepřete.",
            "Pečte 20 minut.",
            "",
        ] {
            assert_eq!(found(text), [""; 0], "{text}");
        }
        // A comma ends the name.
        assert_eq!(found("Přidejte sladkou, mouku"), ["hladké mouky"]);
    }

    #[test]
    fn a_short_name_is_the_food_alone() {
        assert_eq!(short_name("oleje na smažení"), "olej");
        assert_eq!(short_name("hladké mouky"), "hladká mouka");
    }
}
