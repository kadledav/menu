//! What the steps of a recipe say of its ingredients, so that the amounts for tonight can
//! stand under a step. A wrong amount is much worse than none: a sentence that says itself
//! how much, or that may speak of another food, gets nothing.

use serde::Serialize;

use crate::food::{How, Named, Place, short_name};
use crate::text::fold;

/// Nobody writes more than this, and it would take long to go through.
const MOST_FOODS: usize = 200;
const LONGEST_STEPS: usize = 20_000;
const LONGEST_SENTENCE: usize = 1_000;

/// A sentence that names some of the ingredients.
#[derive(Debug, Serialize)]
pub struct Spoken {
    /// With single spaces and without the number of the step.
    pub text: String,
    pub foods: Vec<Meant>,
}

#[derive(Debug, Serialize)]
pub struct Meant {
    /// Which of the ingredients.
    pub line: usize,
    /// A short one for next to the step: "mouka".
    pub name: String,
    /// The steps speak of it more than once, so this is not all for one of them.
    pub is_total: bool,
}

/// Words of an amount or a part, and those after which it is not this food or not all of it.
const AMOUNTS: &[&str] = &[
    "nemalo",
    "akorat",
    "anebo",
    "bez",
    "chuti",
    "ci",
    "cl",
    "ctyr",
    "ctyrech",
    "ctyri",
    "ctyrmi",
    "dalsi",
    "dalsich",
    "dalsim",
    "deka",
    "deset",
    "deseti",
    "devet",
    "deviti",
    "dkg",
    "dl",
    "dost",
    "dva",
    "dve",
    "dvema",
    "dvou",
    "g",
    "jako",
    "jeden",
    "jeste",
    "kg",
    "kila",
    "kilo",
    "kolik",
    "l",
    "malo",
    "mene",
    "min",
    "misto",
    "ml",
    "mnoho",
    "napul",
    "nebo",
    "neco",
    "nikoli",
    "nikoliv",
    "oba",
    "obe",
    "obema",
    "obou",
    "opet",
    "osm",
    "osmi",
    "par",
    "pet",
    "peti",
    "potreby",
    "pripadne",
    "sedm",
    "sedmi",
    "sest",
    "sesti",
    "sto",
    "tolik",
    "trech",
    "trem",
    "tremi",
    "tri",
    "velikost",
    "velikosti",
    "vic",
    "vice",
    "znovu",
];
/// The same by how they start.
const AMOUNT_STARTS: &[&str] = &[
    "balen", "balic", "cast", "cel", "ctvrt", "davk", "deci", "dil", "dvoj", "gram", "hrnecek",
    "hrneck", "hrnek", "hrnk", "hrst", "jedn", "kap", "kazd", "kelim", "konzerv", "kostk", "kous",
    "litr", "lzic", "lzick", "mensin", "mnozstv", "naber", "nekolik", "nesetr", "odeb", "odlev",
    "odlij", "odsyp", "ostatn", "petin", "platek", "platk", "plechov", "polovi", "porc", "pul",
    "sacek", "sack", "salek", "salk", "sber", "sklenic", "sklenk", "snitk", "spet", "strouz",
    "svaz", "tretin", "troch", "troj", "trosk", "tuc", "vetsin", "zbyl", "zbyt", "zbyv",
];
/// They start as an amount and are none.
const NO_AMOUNTS: &[&str] = &["casto", "casteji", "celer", "kapar", "kapr", "kapust"];
/// "Na kostky" is how it is cut.
const CUTS: &[&str] = &["ctvrt", "dil", "kostk", "kous", "platk", "pulk", "pulmes"];
/// After a number they make it a time, a temperature or a size.
const MEASURES: &[&str] = &[
    "centimetr",
    "cm",
    "h",
    "hod",
    "hodin",
    "krat",
    "min",
    "minut",
    "mm",
    "sekund",
    "stup",
    "vterin",
    "°",
];
/// Numbers in words and what joins them: "dvě a půl hodiny", "10 až 15 minut".
const JOINTS: &[&str] = &["a", "asi", "az", "cca", "dalsi", "dalsich", "do", "jeste"];
/// They start a sentence about a part of the food in the one before.
const PARTS: &[&str] = &["cast", "ctvrt", "jedn", "polov", "pul", "tretin", "zby"];
/// They stand for a food of the sentence before.
const ITS: &[&str] = &["ho", "ji", "je", "jich", "nej", "ni", "nich"];
/// What is said about the tin takes only a bit of the butter.
const GREASED: &[&str] = &["podsyp", "vymast", "vymaz", "vysyp"];
const TINS: &[&str] = &["form", "pekac", "plech"];

/// The sentences that name some of the ingredients called `names`, in their order.
pub fn spoken(steps: &str, names: &[&str]) -> Vec<Spoken> {
    // "Hladke" does not look like an adjective, and where "suroviny" go in, there may go a
    // part of any of them.
    let folded = fold(steps);
    if steps.is_ascii() || folded.contains("surovin") || folded.contains("ingredienc") {
        return Vec::new();
    }
    let is_too_long = |sentence: &String| sentence.len() > LONGEST_SENTENCE;
    if names.len() > MOST_FOODS
        || steps.len() > LONGEST_STEPS
        || steps
            .lines()
            .flat_map(sentences)
            .any(|sentence| is_too_long(&sentence))
    {
        return Vec::new();
    }
    let named = Named::new(names);
    // Every place counts, also those that nobody understands: they silence the food, so a
    // word that nobody has thought of cannot lead to a wrong amount.
    let mut places = vec![0; names.len()];
    let mut is_silent = vec![false; names.len()];
    let mut is_known = vec![false; names.len()];
    let mut found: Vec<(String, Vec<usize>)> = Vec::new();
    for text in steps.lines().flat_map(sentences) {
        let words = words(&text);
        let is_amount = says_amount(&words);
        let is_plain = !is_amount && !is_about_tin(&words);
        let mut lines = Vec::new();
        let named_here = named.places(&text);
        if is_amount
            && is_part_of_last(&words, named_here.is_empty())
            && let Some((_, before)) = found.last()
        {
            before.iter().for_each(|line| is_silent[*line] = true);
        }
        for Place { index, how } in named_here {
            places[index] += 1;
            if !is_plain || how == How::Unclear {
                is_silent[index] = true;
            } else if how == How::Whole && !lines.contains(&index) {
                lines.push(index);
            }
        }
        // "Podávejte s rýží": cooked long ago, nobody weighs it now.
        if words.iter().any(|word| word.starts_with("podav")) {
            lines.retain(|line| !is_known[*line]);
        }
        lines.iter().for_each(|line| is_known[*line] = true);
        found.push((text, lines));
    }
    let meant = |line: usize| Meant {
        line,
        name: short_name(names[line]),
        is_total: places[line] > 1,
    };
    let spoken = found.into_iter().map(|(text, lines)| Spoken {
        text,
        foods: lines
            .into_iter()
            .filter(|line| !is_silent[*line])
            .map(meant)
            .collect(),
    });
    spoken.filter(|spoken| !spoken.foods.is_empty()).collect()
}

/// "Polovinu ho odložte", "Polovinu z něj": of what the sentence before was about. When
/// this one names no food, "Polovinu odložte" is enough.
fn is_part_of_last(words: &[String], names_none: bool) -> bool {
    let is_part = |word: &String| starts_with_any(word, PARTS);
    let is_its = |word: &String| ITS.contains(&word.as_str());
    // "V půlce je otočte" is a time.
    let starts = (0..words.len()).filter(|at| *at == 0 || words[at - 1] != "v");
    let mut rest = starts.map(|at| &words[at..]);
    rest.any(|rest| match rest {
        [part, of, its, ..] if of == "z" => is_part(part) && is_its(its),
        [part, its, ..] => is_part(part) && is_its(its),
        _ => false,
    }) || (names_none && words.first().is_some_and(is_part))
}

/// Of one line of the steps, without its number or bullet.
fn sentences(line: &str) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    let mut is_open = false;
    for word in line.split_whitespace() {
        if is_open && let Some(last) = sentences.last_mut() {
            *last = format!("{last} {word}");
        } else if word.contains(char::is_alphabetic) && fold(word) != "krok" {
            sentences.push(word.to_owned());
            is_open = true;
        }
        if word.ends_with(['.', '!', '?', ';']) {
            is_open = false;
        }
    }
    sentences
}

/// Folded words; numbers and "°" are words of their own.
fn words(text: &str) -> Vec<String> {
    let folded = fold(text);
    let kind = |c: char| match c {
        '°' => 3,
        _ if c.is_alphabetic() => 1,
        _ if c.is_numeric() => 2,
        _ => 0,
    };
    let mut words: Vec<String> = Vec::new();
    let mut before = 0;
    for c in folded.chars() {
        let now = kind(c);
        match words.last_mut() {
            _ if now == 0 => {}
            Some(word) if now == before => word.push(c),
            _ => words.push(c.to_string()),
        }
        before = now;
    }
    words
}

fn starts_with_any(word: &str, starts: &[&str]) -> bool {
    starts.iter().any(|start| word.starts_with(start))
}

fn is_number(word: &str) -> bool {
    word.starts_with(char::is_numeric)
}

fn is_amount(word: &str) -> bool {
    is_number(word)
        // "Dvanáct", "dvaceti", "padesát"
        || ["nact", "dcet", "desat"].iter().any(|tens| word.contains(tens))
        || AMOUNTS.contains(&word)
        || (starts_with_any(word, AMOUNT_STARTS) && !starts_with_any(word, NO_AMOUNTS))
}

/// Does it say how much, other than of time?
fn says_amount(words: &[String]) -> bool {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        // "půlhodinu"
        if word.contains("hodin") || word.contains("minut") {
            // "hodinu a půl"
            let has_part = words.get(at + 1).is_some_and(|word| word == "a")
                && words
                    .get(at + 2)
                    .is_some_and(|word| ["pul", "ctvrt"].contains(&word.as_str()));
            at += if has_part { 3 } else { 1 };
        } else if word.starts_with("kazd")
            && words
                .get(at + 1)
                .is_some_and(|word| word.starts_with("stran"))
        {
            // "Z každé strany"
            at += 2;
        } else if let Some(length) = measure(&words[at..]) {
            at += length;
        } else if word == "na"
            && let Some(cut) =
                (at + 1..words.len().min(at + 3)).find(|at| starts_with_any(&words[*at], CUTS))
            && !words[at + 1..cut].iter().any(|word| is_amount(word))
        {
            at = cut + 1;
        } else if is_amount(word) {
            return true;
        } else {
            at += 1;
        }
    }
    false
}

/// How many words a time or a temperature takes, when there is one at the start.
fn measure(words: &[String]) -> Option<usize> {
    let is_part_of_it = |word: &String| is_amount(word) || JOINTS.contains(&word.as_str());
    let length = words.iter().take_while(|word| is_part_of_it(word)).count();
    let numbers = 0..=length;
    // "min" is both a minute and less.
    numbers
        .into_iter()
        .find(|at| {
            *at > 0
                && words.get(*at).is_some_and(|word| {
                    MEASURES.contains(&word.as_str())
                        || starts_with_any(word, &["hodin", "minut", "sekund", "stup", "vterin"])
                })
        })
        .map(|at| at + 1)
}

fn is_about_tin(words: &[String]) -> bool {
    let any = |starts: &[&str]| words.iter().any(|word| starts_with_any(word, starts));
    // "Do vymazaného pekáče"
    let is_greased = |word: &String| {
        starts_with_any(word, GREASED) && !starts_with_any(word, &["vymazan", "vysypan"])
    };
    words.iter().any(is_greased) || (any(TINS) && any(&["natr", "potr"]))
}

#[cfg(test)]
mod tests;
