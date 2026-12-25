//! Is there meat in a line of a recipe or in the name of a dish?
//!
//! Every word that may be meat is, unless something next to it says that this one is not.
//! What says so counts for that one word only. And a food has to be known to be none: a word
//! that nobody here has heard of may be a sausage.

use std::borrow::Cow;

use super::words::{
    ANIMALS, BREADS, DISHES, EITHER, EITHER_OF_ANY, FISH, FOODS, IMITATIONS, JELLIES, MADE_OF_MEAT,
    OF_PLANT_FOODS, OF_PLANTS, OTHERS, PLANT_FOODS, PLANTS, QUALITIES, READY, READY_DISHES, SNAILS,
    VAGUE, WHOLE_ANIMALS, WHOLE_FISH, WHOLE_FOODS, WHOLE_JELLIES, WHOLE_MADE_OF_MEAT, WHOLE_OTHERS,
    WHOLE_QUALITIES,
};
use crate::department::Department;
use crate::text::fold;

/// How a part of a phrase follows from what stands before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// Another food: "s", "a", "nebo", a slash.
    Food,
    /// What it is made of: "z".
    Of,
    /// What it is for: "na", "do", "pro".
    For,
    Without,
    /// Where it is, or how it is done: "ve vlastní šťávě", "podle chuti", a comma.
    Aside,
}

struct Word<'a> {
    written: &'a str,
    plain: String,
}

struct Part<'a> {
    link: Link,
    words: Vec<Word<'a>>,
}

/// What a word says when nothing stands next to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Animal,
    Fish,
    MadeOfMeat,
    Dish,
    /// Meat, unless one of these is there.
    Either(&'static [&'static str]),
    EitherOfAny,
    None,
}

fn starts(word: &str, with: &[&str]) -> bool {
    with.iter().any(|start| word.starts_with(start))
}

fn is_imitation(word: &str) -> bool {
    // "Vegeta" is a spice.
    word == "vege" || starts(word, IMITATIONS)
}

/// Does it say what something else is made of, and is no food itself?
fn is_quality(word: &str) -> bool {
    !starts(word, PLANT_FOODS) || starts(word, OF_PLANT_FOODS)
}

impl Kind {
    fn of(word: &str) -> Self {
        let is = |all: &[&str], whole: &[&str]| starts(word, all) || whole.contains(&word);
        if is(OTHERS, WHOLE_OTHERS) {
            Self::None
        } else if is(FISH, WHOLE_FISH) || starts(word, SNAILS) {
            Self::Fish
        } else if is(MADE_OF_MEAT, WHOLE_MADE_OF_MEAT) {
            Self::MadeOfMeat
        } else if starts(word, DISHES) || word.contains("burger") {
            Self::Dish
        } else if is(ANIMALS, WHOLE_ANIMALS) {
            Self::Animal
        } else if let Some((_, others)) = EITHER.iter().find(|(it, _)| word.starts_with(it)) {
            Self::Either(others)
        } else if starts(word, EITHER_OF_ANY) {
            Self::EitherOfAny
        } else {
            Self::None
        }
    }
}

/// What a word that is no meat says about a food.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Says {
    /// What it is.
    Food,
    /// How it is, or how much of it.
    Nothing,
    /// A word of some food, which is no food alone.
    PartOfFood,
    Unknown,
}

fn says(word: &str) -> Says {
    if starts(word, JELLIES) || WHOLE_JELLIES.contains(&word) {
        return Says::Unknown;
    }
    let is_nothing = word.len() < 2
        || word.starts_with(|c: char| c.is_ascii_digit())
        || starts(word, VAGUE)
        || starts(word, QUALITIES)
        || WHOLE_QUALITIES.contains(&word)
        || starts(word, EITHER_OF_ANY);
    let is_food = starts(word, FOODS)
        || WHOLE_FOODS.contains(&word)
        || starts(word, OF_PLANTS)
        || is_imitation(word);
    if is_food {
        Says::Food
    } else if is_nothing {
        Says::Nothing
    } else if Kind::of(word) != Kind::None {
        Says::Food
    } else {
        match Department::word_of_food(&with_what(word)) {
            Some(true) => Says::Food,
            Some(false) => Says::PartOfFood,
            None => Says::Unknown,
        }
    }
}

/// "Švestky" of "plněné švestkami".
fn with_what(word: &str) -> Cow<'_, str> {
    if let Some(stem) = word.strip_suffix("ami") {
        format!("{stem}y").into()
    } else if let Some(stem) = word.strip_suffix("emi") {
        format!("{stem}e").into()
    } else {
        word.into()
    }
}

fn link_of(word: &str) -> Option<Link> {
    match word {
        "s" | "se" | "a" | "i" | "nebo" | "anebo" | "ci" | "plus" => Some(Link::Food),
        "z" | "ze" => Some(Link::Of),
        "na" | "do" | "pro" | "k" | "ke" => Some(Link::For),
        "bez" | "sin" | "senza" => Some(Link::Without),
        "v" | "ve" | "dle" | "podle" | "od" | "po" => Some(Link::Aside),
        _ => None,
    }
}

/// A phrase with what each of its words means there. Its parts end where another thing starts.
pub struct Phrase<'a> {
    parts: Vec<Part<'a>>,
}

impl<'a> Phrase<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut phrase = Self { parts: Vec::new() };
        phrase.start(Link::Food);
        let is_part = |c: char| c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c);
        let mut rest = text;
        let mut is_after_space = false;
        while let Some(first) = rest.chars().next() {
            let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
            if end == 0 {
                // "Slanina - tofu", but "T-bone".
                let is_dash = first == '-' && (is_after_space || rest[1..].starts_with(' '));
                is_after_space = first.is_whitespace();
                rest = &rest[first.len_utf8()..];
                match first {
                    '-' if is_dash => phrase.start(Link::Aside),
                    '/' | '+' | '&' => phrase.start(Link::Food),
                    '-' | '\'' | '’' | '.' | '%' => {}
                    sign if sign.is_whitespace() => {}
                    _ => phrase.start(Link::Aside),
                }
                continue;
            }
            is_after_space = false;
            let (written, after) = rest.split_at(end);
            rest = after;
            let plain = fold(written);
            match link_of(&plain) {
                Some(link) => phrase.start(link),
                None => phrase.add(Word { written, plain }),
            }
        }
        phrase
    }

    fn start(&mut self, link: Link) {
        self.parts.push(Part {
            link,
            words: Vec::new(),
        });
    }

    fn add(&mut self, word: Word<'a>) {
        if let Some(part) = self.parts.last_mut() {
            part.words.push(word);
        }
    }

    /// Is any of the words meat? What it is without is not there.
    pub fn has_meat(&self) -> bool {
        let words = self.parts.iter().flat_map(|part| &part.words);
        let all: String = words.map(|word| word.plain.as_str()).collect();
        all.contains("demigla") || self.has(|_| true)
    }

    /// The same for what lives in the water.
    pub fn has_fish(&self) -> bool {
        self.has(|kind| kind == Kind::Fish)
    }

    /// A note that says only what a food is made of, or that it is an imitation:
    /// "zeleninový". Not one that lets people choose, "nebo veganské".
    pub fn is_of_plants(&self) -> bool {
        let is_said = |word: &Word| {
            let word = word.plain.as_str();
            is_quality(word) && (starts(word, OF_PLANTS) || is_imitation(word))
        };
        let is_aside = |part: &Part| {
            let mut words = part.words.iter();
            part.link != Link::Food && words.all(|word| says(&word.plain) == Says::Nothing)
        };
        let mut parts = self.parts.iter();
        (parts.next()).is_some_and(|part| !part.words.is_empty() && part.words.iter().all(is_said))
            && parts.all(is_aside)
    }

    fn has(&self, is_wanted: impl Fn(Kind) -> bool) -> bool {
        self.places()
            .filter(|(at, _)| self.parts[*at].link != Link::Without)
            .any(|(at, index)| {
                is_wanted(Kind::of(&self.parts[at].words[index].plain)) && self.is_meat(at, index)
            })
    }

    fn places(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let parts = self.parts.iter().enumerate();
        parts.flat_map(|(at, part)| (0..part.words.len()).map(move |index| (at, index)))
    }

    /// What is left without what it is without, the words that only sound like meat, and those
    /// that say so: nothing of "čočkové karbanátky".
    pub fn without_imitations(&self) -> String {
        let is_excused = |at: usize, index: usize| {
            let word = self.parts[at].words.get(index);
            word.is_some_and(|word| Kind::of(&word.plain) != Kind::None) && !self.is_meat(at, index)
        };
        let left = self.places().filter(|(at, index)| {
            let word = &self.parts[*at].words[*index];
            let is_sign = is_imitation(&word.plain) || starts(&word.plain, OF_PLANTS);
            let is_beside = is_excused(*at, index + 1)
                || index
                    .checked_sub(1)
                    .is_some_and(|before| is_excused(*at, before));
            let is_there = self.parts[*at].link != Link::Without;
            is_there && !is_excused(*at, *index) && !(is_sign && is_beside)
        });
        let left: Vec<&str> = left
            .map(|(at, index)| self.parts[at].words[index].written)
            .collect();
        left.join(" ")
    }

    /// Does it name some food, and only what is known to be no meat? It is asked about what
    /// has none by `has_meat`. "Omáčka" or "směs" alone may be of anything, and a note only
    /// says how: "nadrobno", "na plátky".
    pub fn is_known(&self) -> bool {
        let mut words = self.parts.iter().flat_map(|part| &part.words);
        // "Chlazené lasagne pláty" are the dough alone.
        let is_ready = words.clone().any(|word| starts(&word.plain, READY))
            && !words.any(|word| ["plat", "platy", "platu"].contains(&word.plain.as_str()));
        let said = self.places().map(|(at, index)| {
            let is_aside = matches!(self.parts[at].link, Link::For | Link::Without | Link::Aside);
            let word = self.parts[at].words[index].plain.as_str();
            match says(word) {
                Says::Unknown if is_aside => Says::Nothing,
                _ if is_ready && starts(word, READY_DISHES) => Says::Nothing,
                _ if word.starts_with("nudlick") && !self.is_said_of_what(at) => Says::Unknown,
                said => said,
            }
        });
        let said: Vec<Says> = said.collect();
        let is_long_name = || {
            let words = self.parts.iter().flat_map(|part| &part.words);
            let words: Vec<&str> = words.map(|word| word.written).collect();
            Department::is_food_of_words(&words.join(" "))
        };
        !said.contains(&Says::Unknown)
            && (said.contains(&Says::Food) || is_long_name())
            && self.is_filling_known()
    }

    /// "Rýžové nudličky", but "nudličky s rýží" are of something else.
    fn is_said_of_what(&self, at: usize) -> bool {
        let mut words = self.parts[at].words.iter();
        words.any(|word| says(&word.plain) == Says::Food)
    }

    /// "Knedlíky plněné švestkami" say with what, "plněné knedlíky" do not.
    fn is_filling_known(&self) -> bool {
        let filled = self.places().find(|(at, index)| {
            let word = &self.parts[*at].words[*index].plain;
            word.starts_with("plnen")
        });
        let Some(filled) = filled else {
            return true;
        };
        let is_food = |(at, index): &(usize, usize)| {
            let word = self.parts[*at].words[*index].plain.as_str();
            says(word) == Says::Food && !starts(word, OF_PLANTS)
        };
        let is_named = self
            .places()
            .take_while(|place| *place != filled)
            .any(|it| is_food(&it));
        let after = self.places().skip_while(|place| *place != filled).skip(1);
        let is_of_it = |(at, _): &(usize, usize)| {
            *at == filled.0 || matches!(self.parts[*at].link, Link::Food | Link::Of)
        };
        after.filter(is_of_it).filter(is_food).count() > usize::from(!is_named)
    }

    /// Is this word meat, next to the others?
    fn is_meat(&self, at: usize, index: usize) -> bool {
        let part = &self.parts[at];
        let beside = Beside::new(part, index);
        let word = part.words[index].plain.as_str();
        match Kind::of(word) {
            Kind::None => self.is_meat_in_one_form(at, index),
            _ if self.is_for_another(at) => false,
            // "Beraní rohy" are peppers.
            Kind::Animal => !(word == "berani" && beside.next == Some("rohy")),
            Kind::Fish if word.starts_with("morsk") => {
                part.words.iter().any(|word| word.plain.starts_with("plod"))
            }
            Kind::Fish => !beside.is_imitation(is_quality),
            Kind::MadeOfMeat => !beside.is_imitation(|_| true) && !self.is_without_meat(at, index),
            Kind::Dish => {
                let is_last = index + 2 >= part.words.len();
                let is_of_plants = beside.is_after(OF_PLANTS)
                    || beside.is_imitation(|_| true)
                    || is_last
                        && beside.is_before(OF_PLANTS)
                        && beside.next.is_some_and(is_quality)
                    || beside.next.is_none() && self.is_made_of_plants(at);
                let is_bread = word.contains("burger") && beside.is_before(BREADS);
                let is_broth = starts(word, &["bujon", "vyvar"]);
                !is_of_plants
                    && !is_bread
                    && !beside.is_before(&["koreni"])
                    && (is_broth || !self.is_without_meat(at, index))
            }
            Kind::Either(others) => !part.words.iter().any(|it| starts(&it.plain, others)),
            Kind::EitherOfAny => !part.words.iter().any(|other| {
                is_imitation(&other.plain)
                    || Kind::of(&other.plain) == Kind::None
                        && !starts(&other.plain, VAGUE)
                        && Department::word_of_food(&other.plain).is_some()
            }),
        }
    }

    /// Words that are meat in one form or company only.
    fn is_meat_in_one_form(&self, at: usize, index: usize) -> bool {
        let part = &self.parts[at];
        let beside = Beside::new(part, index);
        let Word { written, plain } = &part.words[index];
        match plain.as_str() {
            // The roast, not something roasted.
            "pecene" => written.to_lowercase().ends_with('ě'),
            "bok" | "boku" | "bokem" => !beside.is_before(&["choy", "choi"]),
            word if word.starts_with("perlick") => {
                !beside.is_after(&["cokolad", "cukr", "sagov", "tapiok"])
                    && !beside.is_before(&["cibul"])
            }
            // One of them is of a pig, more of them are pasta, unless they say something else.
            "kolinko" | "kolinku" | "kolinkem" => {
                !(part.words.iter()).any(|word| word.plain.starts_with("testovin"))
            }
            word if starts(word, &["kolink", "kolinek"]) => {
                beside.is_after(&["uzen", "pecen"]) || beside.is_before(&["uzen"])
            }
            _ => false,
        }
    }

    /// "Koření na kuře" and "bulky na burgery" are none themselves.
    fn is_for_another(&self, at: usize) -> bool {
        let mut before = self.parts[..at].iter().rev();
        let thing = before.find_map(|part| part.words.last());
        self.parts[at].link == Link::For
            && thing
                .is_some_and(|word| starts(&word.plain, &["koreni"]) || starts(&word.plain, BREADS))
    }

    /// "Karbanátky bez masa".
    fn is_without_meat(&self, at: usize, index: usize) -> bool {
        let is_last = index + 1 == self.parts[at].words.len();
        is_last
            && self.parts.get(at + 1).is_some_and(|part| {
                let without = part.words.first();
                part.link == Link::Without && without.is_some_and(|word| word.plain == "masa")
            })
    }

    /// "Burger z červené řepy": one word may come before the vegetable.
    fn is_made_of_plants(&self, at: usize) -> bool {
        self.parts.get(at + 1).is_some_and(|part| {
            let mut words = part.words.iter().take(2);
            part.link == Link::Of && words.any(|word| starts(&word.plain, PLANTS))
        })
    }
}

/// The words before and after one, in the same part.
struct Beside<'a> {
    before: Option<&'a str>,
    next: Option<&'a str>,
}

impl<'a> Beside<'a> {
    fn new(part: &'a Part, index: usize) -> Self {
        let word = |index: usize| part.words.get(index).map(|word| word.plain.as_str());
        Self {
            before: index.checked_sub(1).and_then(word),
            next: word(index + 1),
        }
    }

    fn is_after(&self, with: &[&str]) -> bool {
        self.before.is_some_and(|word| starts(word, with))
    }

    fn is_before(&self, with: &[&str]) -> bool {
        self.next.is_some_and(|word| starts(word, with))
    }

    /// "Sójové párky", "párky sójové" and, when a word before `may` be a food, "tofu párky".
    fn is_imitation(&self, may: impl Fn(&str) -> bool) -> bool {
        self.before
            .is_some_and(|word| is_imitation(word) && may(word))
            || self
                .next
                .is_some_and(|word| is_imitation(word) && is_quality(word))
    }
}
