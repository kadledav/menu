//! Ingredient lines as people write them: "500 g mleté hovězí", "cibule 2 ks",
//! "2 stroužky česneku, nadrobno", "sůl".

use std::sync::LazyLock;

use crate::food::{Food, is_preposition, is_tap_water, key_of};
use crate::heading;
use crate::text::fold;

/// A unit that is counted, with its Czech forms: 1, 2–4, 5+, and a fraction.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Counted {
    forms: [&'static str; 4],
    /// See `Unit::is_spoon`.
    spoon: bool,
}

/// In bytes.
const LONGEST_LINE: usize = 500;
const PINCH: &str = "špetka";
const COUNTED: &[Counted] = &[
    Counted {
        forms: ["lžíce", "lžíce", "lžic", "lžíce"],
        spoon: true,
    },
    Counted {
        forms: ["lžička", "lžičky", "lžiček", "lžičky"],
        spoon: true,
    },
    Counted {
        forms: ["hrnek", "hrnky", "hrnků", "hrnku"],
        spoon: false,
    },
    Counted {
        forms: ["stroužek", "stroužky", "stroužků", "stroužku"],
        spoon: false,
    },
    Counted {
        forms: ["plechovka", "plechovky", "plechovek", "plechovky"],
        spoon: false,
    },
    Counted {
        forms: ["konzerva", "konzervy", "konzerv", "konzervy"],
        spoon: false,
    },
    Counted {
        forms: ["balení", "balení", "balení", "balení"],
        spoon: false,
    },
    Counted {
        forms: ["svazek", "svazky", "svazků", "svazku"],
        spoon: false,
    },
    Counted {
        forms: ["plátek", "plátky", "plátků", "plátku"],
        spoon: false,
    },
    Counted {
        forms: ["kostka", "kostky", "kostek", "kostky"],
        spoon: false,
    },
    Counted {
        forms: [PINCH, "špetky", "špetek", "špetky"],
        spoon: true,
    },
    Counted {
        forms: ["hrst", "hrsti", "hrstí", "hrsti"],
        spoon: false,
    },
    Counted {
        forms: ["kapka", "kapky", "kapek", "kapky"],
        spoon: false,
    },
    Counted {
        forms: ["snítka", "snítky", "snítek", "snítky"],
        spoon: false,
    },
    Counted {
        forms: ["větvička", "větvičky", "větviček", "větvičky"],
        spoon: false,
    },
    Counted {
        forms: ["lístek", "lístky", "lístků", "lístku"],
        spoon: false,
    },
    Counted {
        forms: ["kousek", "kousky", "kousků", "kousku"],
        spoon: false,
    },
    Counted {
        forms: ["sáček", "sáčky", "sáčků", "sáčku"],
        spoon: false,
    },
    Counted {
        forms: ["kelímek", "kelímky", "kelímků", "kelímku"],
        spoon: false,
    },
    Counted {
        forms: ["sklenice", "sklenice", "sklenic", "sklenice"],
        spoon: false,
    },
    Counted {
        forms: ["hlávka", "hlávky", "hlávek", "hlávky"],
        spoon: false,
    },
    Counted {
        forms: ["palička", "paličky", "paliček", "paličky"],
        spoon: false,
    },
    Counted {
        forms: ["šálek", "šálky", "šálků", "šálku"],
        spoon: false,
    },
    Counted {
        forms: ["cm", "cm", "cm", "cm"],
        spoon: false,
    },
];
/// "2 polévkové lžíce": the usual spoons, in stems.
const SPOON_KINDS: &[&str] = &["cajov", "kavov", "polevkov", "vrchovat", "zarovnan"];

/// Stands before an amount that nobody measures exactly.
const ABOUT: &[&str] = &["asi", "ca", "cca", "priblizne", "zhruba"];
/// Amounts in words, only where a line starts with them.
const NUMBERS: &[(&str, &str)] = &[
    ("ctvrt", "1/4"),
    ("dva", "2"),
    ("dve", "2"),
    ("jeden", "1"),
    ("jedna", "1"),
    ("jedno", "1"),
    ("pul", "1/2"),
    ("tri", "3"),
    ("ctyri", "4"),
    ("pet", "5"),
];
/// Stands in place of an amount.
const SOME: &[&str] = &["nekolik", "par", "trochu", "troska", "trosku"];
/// What a food is for, after "na" or "k"; the same food is bought all the same. Closed: cream
/// "na vaření" and chocolate "na vaření" are foods of their own.
const PURPOSES: &[&str] = &[
    "dochuceni",
    "dozdobeni",
    "obaleni",
    "obalovani",
    "ochuceni",
    "opeceni",
    "orestovani",
    "osmazeni",
    "ozdobeni",
    "ozdobu",
    "podavani",
    "podliti",
    "podlevani",
    "podsypani",
    "pokapani",
    "politi",
    "popraseni",
    "posyp",
    "posypani",
    "potreni",
    "restovani",
    "servirovani",
    "smazeni",
    "vymazani",
    "vysypani",
    "zahusteni",
    "zakapnuti",
    "zapraseni",
    "zdobeni",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unit {
    /// Whole pieces: "2 cibule".
    Piece,
    Gram,
    Millilitre,
    Counted(&'static Counted),
}

impl Unit {
    /// A short name, different for every unit.
    pub fn code(self) -> &'static str {
        match self {
            Self::Piece => "ks",
            Self::Gram => "g",
            Self::Millilitre => "ml",
            Self::Counted(counted) => counted.forms[0],
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let counted = || COUNTED.iter().find(|counted| counted.forms[0] == code);
        match code {
            "ks" => Some(Self::Piece),
            "g" => Some(Self::Gram),
            "ml" => Some(Self::Millilitre),
            _ => counted().map(Self::Counted),
        }
    }

    /// Does what is counted so come from a shelf, whatever it was when it was fresh?
    pub fn is_tin(self) -> bool {
        matches!(self.code(), "plechovka" | "konzerva" | "sklenice")
    }

    /// A spoon or a pinch: nobody buys food by it.
    pub fn is_spoon(self) -> bool {
        matches!(self, Self::Counted(Counted { spoon: true, .. }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    pub amount: f64,
    pub unit: Unit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ingredient {
    pub quantity: Option<Quantity>,
    pub name: String,
    /// What follows the first comma or stands in brackets: "nadrobno".
    pub note: Option<String>,
}

/// A line of a recipe as it is shown.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// "Na omáčku:", for the ingredients after it.
    Title(String),
    Food(Ingredient),
}

/// The ingredients of a recipe with the titles between them, one or more for a line.
pub fn rows(text: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for line in text.lines().map(heading::bare) {
        if line.is_empty() {
            continue;
        }
        if heading::is_title(line) {
            rows.push(Row::Title(line.to_owned()));
        } else {
            rows.extend(foods_of(line).into_iter().map(Row::Food));
        }
    }
    rows
}

/// All ingredients of a recipe.
pub fn parse_lines(text: &str) -> Vec<Ingredient> {
    let food = |row| match row {
        Row::Food(ingredient) => Some(ingredient),
        Row::Title(_) => None,
    };
    rows(text).into_iter().filter_map(food).collect()
}

/// A thing that somebody typed for the shopping. All of it is about the thing: a mug for
/// coffee is no mugful, and "na grilování:" is no title.
pub fn typed(line: &str) -> Option<Ingredient> {
    parse_line(line)
}

/// The foods of a line in a recipe. Mostly one, but "sůl, pepř" are two, and so are
/// "1 vejce + 1 žloutek".
fn foods_of(line: &str) -> Vec<Ingredient> {
    if is_too_long(line) {
        return parse_line(line).into_iter().collect();
    }
    let mut parts: Vec<String> = Vec::new();
    for part in line.split(" + ") {
        match parts.last_mut().filter(|_| !starts_with_amount(part)) {
            // "300 g mouky + na vysypání"
            Some(last) => {
                let is_and = !part.split(' ').next().is_some_and(is_preposition);
                *last = [last, part]
                    .map(|part| part)
                    .join(if is_and { " a " } else { " " });
            }
            None => parts.push(part.to_owned()),
        }
    }
    let mut foods: Vec<Ingredient> = Vec::new();
    for (at, part) in parts.iter().enumerate() {
        for mut food in foods_of_part(part) {
            // "500 g mouky + 100 g na podsypání" is more of the same food.
            let first = food.name.split(' ').next().unwrap_or_default();
            if at > 0
                && is_preposition(first)
                && let Some(last) = foods.last()
            {
                let what_for = std::mem::replace(&mut food.name, last.name.clone());
                food.add_note(&what_for);
            }
            foods.push(food);
        }
    }
    foods
}

fn starts_with_amount(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    leading_quantity(&words).is_some()
}

fn foods_of_part(part: &str) -> Vec<Ingredient> {
    let mut line = part;
    let mut titles = Vec::new();
    // "Na smažení 200 ml oleje"
    if let Some((title, food)) = after_purpose(line).filter(|(_, food)| starts_with_amount(food)) {
        titles.push(title);
        line = food;
    }
    // "Na posypání: 50 g sýra"
    while let Some((title, food)) = line.split_once(':')
        && !title.contains(|c: char| c.is_numeric())
        && (starts_with_amount(food) || fold(title).starts_with("na "))
        && !is_only_amount(food)
    {
        titles.push(title.trim());
        line = food.trim();
    }
    let parts: Vec<Ingredient> = line.split(", ").filter_map(recipe_line).collect();
    let is_basic = |part: &Ingredient| {
        part.quantity.is_none() && part.food().is_some_and(|food| food.is_staple())
    };
    let mut foods = match parts.len() > 1 && parts.iter().all(is_basic) {
        true => parts,
        false => recipe_line(line).into_iter().collect(),
    };
    for food in &mut foods {
        titles.iter().rev().for_each(|title| food.add_note(title));
    }
    foods
}

/// "Na smažení" and what follows it.
fn after_purpose(line: &str) -> Option<(&str, &str)> {
    let (at, _) = line.match_indices(' ').nth(1)?;
    let (title, food) = line.split_at(at);
    let title_words = fold(title);
    let (preposition, purpose) = title_words.split_once(' ')?;
    let is_purpose = ["na", "k"].contains(&preposition) && PURPOSES.contains(&purpose);
    is_purpose.then_some((title, food.trim_start()))
}

/// No line about a food is that long, so it is not taken apart.
fn is_too_long(line: &str) -> bool {
    line.len() > LONGEST_LINE
}

/// Does it say how much and not of what?
pub fn is_only_amount(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    !is_too_long(text) && leading_quantity(&words).is_some_and(|(_, used)| used == words.len())
}

/// Does the line start or end with an amount?
pub fn has_amount(line: &str) -> bool {
    parse_line(heading::bare(line)).is_some_and(|line| line.quantity.is_some())
}

/// One food as recipes write it, without what does not belong to its name.
fn recipe_line(line: &str) -> Option<Ingredient> {
    let mut words: Vec<&str> = line.split_whitespace().collect();
    // "Tři čtvrtě kila brambor"
    if let [three, quarters, _, ..] = words[..]
        && fold(three) == "tri"
        && ["ctvrte", "ctvrtiny"].contains(&fold(quarters).as_str())
    {
        words.splice(..2, ["¾"]);
    }
    for word in words.iter_mut().take(2) {
        let folded = fold(word);
        if let Some((_, number)) = NUMBERS.iter().find(|(name, _)| *name == folded) {
            *word = number;
        } else if !ABOUT.contains(&folded.trim_end_matches('.')) {
            break;
        }
    }
    let mut food = parse_line(&words.join(" "))?;
    let name = std::mem::take(&mut food.name);
    let (name, remark) = split_remark(&name);
    food.name = name;
    if let Some(remark) = remark {
        food.add_note(&remark);
    }
    if food.quantity.is_none() {
        food.find_amount();
    }
    Some(food)
}

/// The name and what is only said about it: "podle chuti", "na ozdobu", "trochu".
fn split_remark(name: &str) -> (String, Option<String>) {
    let words: Vec<&str> = name.split_whitespace().collect();
    let plain: Vec<String> = words
        .iter()
        .map(|word| fold(word.trim_matches(|c: char| !c.is_alphanumeric())))
        .collect();
    let word = |at: usize| plain.get(at).map_or("", String::as_str);
    let is_remark = |at: usize| match word(at) {
        "podle" | "dle" => true,
        "na" | "k" => PURPOSES.contains(&word(at + 1)),
        "neni" => ["nutna", "nutne", "nutno", "nutny"].contains(&word(at + 1)),
        "nemusi" => word(at + 1) == "byt",
        "volitelne" | "nepovinne" => true,
        _ => false,
    };
    let start = match word(0) {
        first if words.len() > 1 && SOME.contains(&first) => {
            // "pár lístků šalvěje": what it is counted by is no part of the food.
            let is_counted = words.len() > 2 && unit(words[1]).is_some();
            1 + usize::from(is_counted)
        }
        _ if words.len() > 2 && is_remark(0) => 2,
        _ => 0,
    };
    let end = (start + 1..words.len())
        .find(|at| is_remark(*at))
        .unwrap_or(words.len());
    let remark = [&words[..start], &words[end..]].concat().join(" ");
    let name = words[start..end].join(" ");
    let name = name.trim_end_matches(|c: char| ".;:+–- ".contains(c));
    (name.to_owned(), (!remark.is_empty()).then_some(remark))
}

fn parse_line(line: &str) -> Option<Ingredient> {
    let line = line.trim().trim_start_matches(['-', '•', '*', '–']).trim();
    if line.is_empty() {
        return None;
    }
    if is_too_long(line) {
        return Some(Ingredient {
            quantity: None,
            name: line.to_owned(),
            note: None,
        });
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    if let Some((quantity, used)) = leading_quantity(&words)
        && used < words.len()
    {
        return Some(named(Some(quantity), &words[used..].join(" ")));
    }
    // "cibule 2 ks, nadrobno": a number in the note is not the quantity.
    let (food, note) = split_note(line);
    if let Some((quantity, name)) = trailing_quantity(food) {
        return Some(Ingredient {
            quantity: Some(quantity),
            name,
            note,
        });
    }
    // "rýže (basmati) 200 g", but not "brambory, krájené na 8": without a unit
    // the number belongs to the note.
    if line.trim_end_matches('.').ends_with(char::is_alphabetic)
        && let Some((quantity, rest)) = trailing_quantity(line)
    {
        return Some(named(Some(quantity), &rest));
    }
    Some(named(None, line))
}

fn named(quantity: Option<Quantity>, text: &str) -> Ingredient {
    let (name, note) = split_note(text);
    Ingredient {
        quantity,
        name: name.to_owned(),
        note,
    }
}

/// The food and what follows its first comma or bracket. The comma of
/// "mléko 1,5 l" is a decimal one.
fn split_note(text: &str) -> (&str, Option<String>) {
    let is_digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let start = text.match_indices([',', '(']).find(|(at, sign)| {
        *sign == "("
            || !is_digit(text[..*at].chars().next_back())
            || !is_digit(text[at + 1..].chars().next())
    });
    match start {
        // "200 ml (1 kelímek) smetany"
        Some((0, "("))
            if let Some((inside, rest)) = text[1..].split_once(')')
                && !rest.trim().is_empty() =>
        {
            (rest.trim(), Some(inside.trim().to_owned()))
        }
        Some((at, sign)) if !text[..at].trim().is_empty() => {
            let note = match (sign, text[at + 1..].split_once(')')) {
                // More may follow the brackets: "rýže (basmati) z Indie".
                ("(", Some((inside, rest))) => format!("{inside}{rest}"),
                _ => text[at + 1..].to_owned(),
            };
            let note = note.trim().trim_end_matches(')').trim();
            (
                text[..at].trim(),
                Some(note.to_owned()).filter(|note| !note.is_empty()),
            )
        }
        _ => (text.trim(), None),
    }
}

/// A quantity at the end, as in "cibule 2 ks", "mléko 500 ml" or "vejce 3",
/// and the words before it.
fn trailing_quantity(text: &str) -> Option<(Quantity, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    (1..=6)
        .rev()
        .filter(|tail| *tail < words.len())
        .find_map(|tail| {
            let (name, end) = words.split_at(words.len() - tail);
            let (quantity, used) = leading_quantity(end)?;
            let name = name.join(" ");
            let name = name.trim_end_matches(|c: char| ":.–- ".contains(c));
            (used == tail && !name.is_empty()).then(|| (quantity, name.to_owned()))
        })
}

/// A quantity at the start of `words` and how many words it takes. Of a range the larger
/// one: what is bought has to be enough.
fn leading_quantity(words: &[&str]) -> Option<(Quantity, usize)> {
    let mut start = 0;
    let mut range = None;
    loop {
        match words.get(start..)? {
            [about, ..] if ABOUT.contains(&fold(about.trim_end_matches('.')).as_str()) => {
                start += 1;
            }
            // "2 – 3 stroužky", "2 až 3 stroužky"
            [from, dash, ..] if ["-", "–", "—", "až"].contains(dash) && number(from).is_some() =>
            {
                range = Some(start);
                start += 2;
            }
            _ => break,
        }
    }
    let quantity_at = |start: usize| {
        let (quantity, used) = quantity(&words[start..])?;
        Some((quantity, start + used))
    };
    quantity_at(start).or_else(|| quantity_at(range?))
}

/// The same without "asi" and without a range.
fn quantity(words: &[&str]) -> Option<(Quantity, usize)> {
    let first = words.first()?;
    // "500g": the number ends where the letters start.
    let split = first
        .find(|c: char| c.is_alphabetic() || c == '×')
        .unwrap_or(first.len());
    let Some(mut amount) = number(&first[..split]) else {
        return lone_pinch(first);
    };
    if split < first.len() {
        let (unit, factor) = unit(&first[split..])?;
        return Some((
            Quantity {
                amount: amount * factor,
                unit,
            },
            1,
        ));
    }
    let mut used = 1;
    // "1 1/2 hrnku"
    if let Some(fraction) = words
        .get(1)
        .filter(|word| word.contains(['/', '½', '¼', '¾', '⅓', '⅔']))
        && let Some(extra) = number(fraction)
        && extra < 1.0
    {
        amount += extra;
        used = 2;
    }
    if let [kind, spoon, ..] = &words[used..]
        && is_spoon_kind(kind)
        && unit(spoon).is_some_and(|(unit, _)| unit.is_spoon())
    {
        used += 1;
    }
    let quantity = match words.get(used).and_then(|word| unit(word)) {
        Some((unit, factor)) => {
            used += 1;
            Quantity {
                amount: amount * factor,
                unit,
            }
        }
        None => Quantity {
            amount,
            unit: Unit::Piece,
        },
    };
    Some((quantity, used))
}

fn is_spoon_kind(word: &str) -> bool {
    let word = fold(word);
    let mut kinds = SPOON_KINDS.iter();
    kinds.any(|kind| {
        word.strip_prefix(kind)
            .is_some_and(|end| end.chars().count() <= 3)
    })
}

/// "špetka soli": nobody writes that it is one.
fn lone_pinch(word: &str) -> Option<(Quantity, usize)> {
    let (unit, amount) = unit(word)?;
    let one = Quantity { amount, unit };
    one.is_pinch().then_some((one, 1))
}

/// Of "2-3" the larger one.
fn number(text: &str) -> Option<f64> {
    let mut parts = text.split(['-', '–', '—']).map(one_number);
    parts.try_fold(0.0, |_, part| part)
}

fn one_number(text: &str) -> Option<f64> {
    // "½" and "1½"
    if let Some((at, sign)) = text.char_indices().next_back()
        && let Some(part) = sign_value(sign)
    {
        let whole = match &text[..at] {
            "" => 0,
            whole => whole.parse::<u32>().ok()?,
        };
        return Some(f64::from(whole) + part);
    }
    let decimal = |part: &str| part.replace(',', ".").parse::<f64>().ok();
    let value = match text.split_once('/') {
        _ if !text.starts_with(|c: char| c.is_ascii_digit()) => return None,
        Some((top, bottom)) => decimal(top)? / decimal(bottom)?,
        None => decimal(text)?,
    };
    (value.is_finite() && value > 0.0 && value < 100_000.0).then_some(value)
}

fn sign_value(sign: char) -> Option<f64> {
    let known = SIGNS.iter().find(|(_, known)| *known == sign);
    known.map(|(value, _)| *value)
}

/// Folded, as every word of a recipe is compared with them.
static COUNTED_FORMS: LazyLock<Vec<(String, &Counted)>> = LazyLock::new(|| {
    let all = COUNTED.iter();
    all.flat_map(|counted| counted.forms.iter().map(move |form| (fold(form), counted)))
        .collect()
});

/// The unit a word names and the factor to its base (kg → 1000 g).
fn unit(word: &str) -> Option<(Unit, f64)> {
    let word = word.trim_end_matches('.');
    // Without the diacritics a teaspoon would be a centilitre.
    if ["čl", "c\u{30c}l"].contains(&word.to_lowercase().as_str()) {
        return Some((Unit::Counted(&COUNTED[1]), 1.0));
    }
    let word = fold(word);
    Some(match word.as_str() {
        "g" | "gr" | "gram" | "gramy" | "gramu" => (Unit::Gram, 1.0),
        "dkg" | "dag" | "deka" => (Unit::Gram, 10.0),
        "kg" | "kilo" | "kila" => (Unit::Gram, 1000.0),
        "ml" | "mililitr" | "mililitry" | "mililitru" => (Unit::Millilitre, 1.0),
        "cl" => (Unit::Millilitre, 10.0),
        "dl" | "dcl" => (Unit::Millilitre, 100.0),
        "l" | "litr" | "litry" | "litru" => (Unit::Millilitre, 1000.0),
        "ks" | "kus" | "kusy" | "kusu" | "x" | "×" => (Unit::Piece, 1.0),
        "lzici" | "pl" => (Unit::Counted(&COUNTED[0]), 1.0),
        "lzicku" => (Unit::Counted(&COUNTED[1]), 1.0),
        "spetku" => (Unit::Counted(&COUNTED[10]), 1.0),
        "bal" | "balicek" | "balicky" | "balicku" => (Unit::Counted(&COUNTED[6]), 1.0),
        _ => {
            let (_, found) = COUNTED_FORMS.iter().find(|(form, _)| *form == word)?;
            (Unit::Counted(found), 1.0)
        }
    })
}

impl Ingredient {
    fn add_note(&mut self, more: &str) {
        self.note = Some(match self.note.take() {
            Some(note) => format!("{note}, {more}"),
            None => more.to_owned(),
        });
    }

    /// An amount that is not written before or after the name: "cibule (2 ks)", or
    /// "lžíce oleje", which is one.
    fn find_amount(&mut self) {
        // "Kousek zázvoru (2 cm)" says how big it is.
        let is_size = |note: &str| note.ends_with("cm");
        if let Some(note) = self
            .note
            .as_deref()
            .filter(|note| is_only_amount(note) && !is_size(note))
        {
            let words: Vec<&str> = note.split_whitespace().collect();
            self.quantity = leading_quantity(&words).map(|(quantity, _)| quantity);
            self.note = None;
            return;
        }
        if let Some((first, food)) = self.name.split_once(' ')
            && let Some((unit @ Unit::Counted(counted), amount)) = unit(first)
            && fold(first) == fold(counted.forms[0])
            && !is_preposition(food.split(' ').next().unwrap_or_default())
        {
            self.quantity = Some(Quantity { amount, unit });
            self.name = food.to_owned();
        }
    }

    /// Equal for the same food in different recipes.
    pub fn key(&self) -> String {
        key_of(&self.name)
    }

    /// `None` when the name has no word in it.
    pub fn food(&self) -> Option<Food> {
        Food::named(&self.name)
    }

    /// Does it have to be bought or be at home?
    pub fn is_needed(&self) -> bool {
        !is_tap_water(&self.name)
    }

    /// What a dinner for `portions` takes of an ingredient written for `servings`:
    /// as it was written, unless it is for other people. The recipe shows it and
    /// the shopping list adds it up, so that what is bought is enough to cook.
    pub fn for_portions(self, portions: f64, servings: u32) -> Self {
        let factor = portions / f64::from(servings);
        if factor == 1.0 {
            self
        } else {
            self.scaled(factor).measurable()
        }
    }

    fn measurable(mut self) -> Self {
        let whole = self.food().is_some_and(|food| food.is_never_halved());
        self.quantity = self.quantity.map(|quantity| quantity.measurable(whole));
        self
    }

    fn scaled(mut self, factor: f64) -> Self {
        if let Some(quantity) = &mut self.quantity {
            quantity.amount *= factor;
        }
        self
    }
}

impl Quantity {
    /// What a cook can measure: halves of pieces, quarters of the smallest
    /// spoons and round numbers of grams. Never nothing. `whole` for what nobody
    /// halves.
    fn measurable(self, whole: bool) -> Self {
        // One lying in the middle goes to a whole number.
        let to_half = |amount: f64| match amount.fract() {
            part if part <= 0.25 + 1e-6 => amount.trunc(),
            part if part < 0.75 - 1e-6 => amount.trunc() + 0.5,
            _ => amount.trunc() + 1.0,
        };
        let to = |step: f64| (self.amount / step).round().max(1.0) * step;
        let amount = match self.unit {
            _ if whole || self.is_pinch() => to(1.0),
            _ if self.is_spoons() && self.amount < 0.375 => 0.25,
            Unit::Piece | Unit::Counted(_) => to_half(self.amount).max(0.5),
            Unit::Gram | Unit::Millilitre => to(match self.amount {
                amount if amount < 5.0 => 0.5,
                amount if amount < 10.0 => 1.0,
                amount if amount < 100.0 => 5.0,
                amount if amount < 1000.0 => 10.0,
                _ => 50.0,
            }),
        };
        Self { amount, ..self }
    }

    /// How much of it can be bought: whole pieces and tens of grams. Spoons and
    /// pinches stay as they are.
    pub fn buyable(self) -> Self {
        let up_to = |step: f64| {
            // A sum may be a hair above the number it stands for.
            (self.amount / step - 1e-6).ceil().max(1.0) * step
        };
        let amount = match self.unit {
            // What ran out does not come back.
            _ if self.is_spoons() || self.amount <= 0.0 => self.amount,
            Unit::Piece | Unit::Counted(_) => up_to(1.0),
            Unit::Gram | Unit::Millilitre if self.amount < 10.0 => self.amount,
            Unit::Gram | Unit::Millilitre => up_to(10.0),
        };
        Self { amount, ..self }
    }

    /// An amount that somebody can pick up in a shop, never less: litres by
    /// halves, not "2,15 l". For what two different needs add up to.
    pub fn handy(self) -> Self {
        let step = match self.unit {
            _ if self.is_spoons() => return self,
            Unit::Piece | Unit::Counted(_) => 1.0,
            Unit::Millilitre if self.amount > 1000.0 => 500.0,
            Unit::Gram if self.amount > 1000.0 => 100.0,
            Unit::Gram | Unit::Millilitre if self.amount > 100.0 => 50.0,
            Unit::Gram | Unit::Millilitre => 10.0,
        };
        let amount = (self.amount / step - 1e-6).ceil() * step;
        Self { amount, ..self }
    }

    /// As somebody would write it, to be read again from that.
    pub fn typed(self) -> String {
        match self.unit {
            Unit::Piece => format!("{} ks", decimal(self.amount)),
            // With a decimal number: "1½ hrnku" is not read back.
            Unit::Counted(_) => {
                let shown = self.to_string();
                let unit = shown.split_once(' ').map_or(&*shown, |(_, unit)| unit);
                format!("{} {unit}", decimal(self.amount))
            }
            Unit::Gram | Unit::Millilitre => self.to_string(),
        }
    }

    /// The same in words. `None` for spoons and pinches.
    pub fn to_buy(self) -> Option<String> {
        (!self.is_spoons()).then(|| self.buyable().to_string())
    }

    fn is_pinch(&self) -> bool {
        matches!(self.unit, Unit::Counted(counted) if counted.forms[0] == PINCH)
    }

    fn is_spoons(&self) -> bool {
        self.unit.is_spoon()
    }

    /// Is it less than the least that `buyable` can have rounded up by?
    pub fn is_scrap(&self) -> bool {
        self.amount
            < match self.unit {
                Unit::Piece | Unit::Counted(_) => 1.0,
                Unit::Gram | Unit::Millilitre => 10.0,
            }
    }
}

/// As exact as a cook can read it.
impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.unit {
            Unit::Piece => write!(f, "{}×", fraction(self.amount)),
            Unit::Gram => metric(f, self.amount, "g", "kg"),
            Unit::Millilitre => metric(f, self.amount, "ml", "l"),
            Unit::Counted(counted) => {
                let rounded = (self.amount * 100.0).round() / 100.0;
                let form = if rounded.fract() != 0.0 {
                    3
                } else if rounded == 1.0 {
                    0
                } else if (2.0..5.0).contains(&rounded) {
                    1
                } else {
                    2
                };
                if form == 0 && self.is_pinch() {
                    return f.write_str(PINCH);
                }
                write!(f, "{} {}", fraction(self.amount), counted.forms[form])
            }
        }
    }
}

const SIGNS: [(f64, char); 5] = [
    (0.25, '¼'),
    (1.0 / 3.0, '⅓'),
    (0.5, '½'),
    (2.0 / 3.0, '⅔'),
    (0.75, '¾'),
];

/// "1½" where there is such a sign, otherwise a decimal number.
fn fraction(value: f64) -> String {
    let sign = SIGNS
        .iter()
        .find(|(part, _)| (value.fract() - part).abs() < 0.005);
    match sign {
        Some((_, sign)) if value < 1.0 => sign.to_string(),
        Some((_, sign)) => format!("{}{sign}", value.trunc()),
        None => decimal(value),
    }
}

fn metric(
    f: &mut std::fmt::Formatter<'_>,
    amount: f64,
    small: &str,
    large: &str,
) -> std::fmt::Result {
    if amount.round() >= 1000.0 {
        write!(f, "{} {large}", decimal(amount / 1000.0))
    } else if amount >= 10.0 {
        write!(f, "{} {small}", amount.round())
    } else {
        write!(f, "{} {small}", decimal(amount))
    }
}

/// At most two decimals, with a comma.
fn decimal(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    rounded.max(0.01).to_string().replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(line: &str) -> (String, String, Option<String>) {
        let parsed = parse_line(line).expect("a line with text");
        (
            parsed.quantity.map(|q| q.to_string()).unwrap_or_default(),
            parsed.name,
            parsed.note,
        )
    }

    #[test]
    fn reads_usual_ways_of_writing() {
        let cases = [
            ("500 g mleté hovězí", "500 g", "mleté hovězí"),
            ("500g mouka", "500 g", "mouka"),
            ("1,5 kg brambory", "1,5 kg", "brambory"),
            ("20 dkg šunka", "200 g", "šunka"),
            ("mléko 2 l", "2 l", "mléko"),
            ("cibule 2 ks", "2×", "cibule"),
            ("3 vejce", "3×", "vejce"),
            ("1/2 lžičky kmín", "½ lžičky", "kmín"),
            ("1 1/2 hrnku rýže", "1½ hrnku", "rýže"),
            ("½ citron", "½×", "citron"),
            ("5 stroužků česnek", "5 stroužků", "česnek"),
            ("- sůl", "", "sůl"),
            ("1 ČL cukru", "1 lžička", "cukru"),
            ("1ČL cukru", "1 lžička", "cukru"),
            ("cukr 2 čl.", "2 lžičky", "cukr"),
            ("cukr 2 c\u{30c}l", "2 lžičky", "cukr"),
            ("2 cl rum", "20 ml", "rum"),
            ("rum 4 CL", "40 ml", "rum"),
            ("1 PL olej", "1 lžíce", "olej"),
            ("olej 2 pl", "2 lžíce", "olej"),
            ("1 lžička kmín", "1 lžička", "kmín"),
            ("5 lžic olej", "5 lžic", "olej"),
            ("špetka soli", "špetka", "soli"),
            (
                "- Špetka muškátového oříšku",
                "špetka",
                "muškátového oříšku",
            ),
            ("špetku soli", "špetka", "soli"),
            ("sůl špetka", "špetka", "sůl"),
            ("2 špetky soli", "2 špetky", "soli"),
            ("špetka", "", "špetka"),
        ];
        for (line, quantity, name) in cases {
            assert_eq!(show(line), (quantity.into(), name.into(), None), "{line}");
        }
    }

    #[test]
    fn a_recipe_for_other_people_has_amounts_a_cook_can_measure() {
        let cases = [
            ("cibule 1 ks", 0.75, "1×"),
            ("cibule 2 ks", 0.75, "1½×"),
            ("cibule 1 ks", 0.5, "½×"),
            ("cibule 1 ks", 0.1, "½×"),
            ("vejce 3 ks", 0.75, "2×"),
            ("vejce 2 ks", 0.75, "2×"),
            ("vejce 1 ks", 0.25, "1×"),
            ("máslo 50 g", 0.75, "40 g"),
            ("máslo 51 g", 0.75, "40 g"),
            ("mouka 250 g", 0.75, "190 g"),
            ("sůl 1 g", 0.1, "0,5 g"),
            ("maso 1,5 kg", 0.75, "1,15 kg"),
            ("olej 1 lžíce", 0.75, "1 lžíce"),
            ("kmín 1 lžička", 0.25, "¼ lžičky"),
            ("sůl 1 špetka", 0.75, "špetka"),
            ("česnek 3 stroužky", 0.75, "2 stroužky"),
        ];
        for (line, factor, expected) in cases {
            let ingredient = parse_line(line).expect("an ingredient");
            let scaled = ingredient.scaled(factor).measurable();
            let quantity = scaled.quantity.expect("an amount").to_string();
            assert_eq!(quantity, expected, "{line} × {factor}");
        }
    }

    #[test]
    fn notes_stay_out_of_the_name() {
        assert_eq!(
            show("2 cibule, nadrobno"),
            ("2×".into(), "cibule".into(), Some("nadrobno".into()))
        );
        assert_eq!(show("smetana (12%)").2, Some("12%".into()));
    }

    #[test]
    fn the_quantity_may_stand_between_the_name_and_the_note() {
        let cases = [
            ("cibule 2 ks, nadrobno", "2×", "cibule", "nadrobno"),
            ("cibule 2 ks (nadrobno)", "2×", "cibule", "nadrobno"),
            ("mléko 1,5 l, plnotučné", "1,5 l", "mléko", "plnotučné"),
            ("mléko 1,5 l (plnotučné)", "1,5 l", "mléko", "plnotučné"),
            ("máslo 1 1/2 lžíce, změklé", "1½ lžíce", "máslo", "změklé"),
            ("vejce 3, velká", "3×", "vejce", "velká"),
            (
                "brambory 4 ks, krájené na 8",
                "4×",
                "brambory",
                "krájené na 8",
            ),
            ("mouka 500 g, hladká", "500 g", "mouka", "hladká"),
            ("mouka, hladká 500 g", "500 g", "mouka", "hladká"),
            ("mléko 250 ml, polotučné", "250 ml", "mléko", "polotučné"),
            ("mléko 1,5 l, čerstvé", "1,5 l", "mléko", "čerstvé"),
            ("rýže (basmati) 200 g", "200 g", "rýže", "basmati"),
            ("vejce (velká) 3 ks.", "3×", "vejce", "velká"),
            ("brambory, krájené na 8", "", "brambory", "krájené na 8"),
            ("vejce (velká) 3", "", "vejce", "velká 3"),
            (
                "1,5 kg brambory, varný typ B",
                "1,5 kg",
                "brambory",
                "varný typ B",
            ),
        ];
        for (line, quantity, name, note) in cases {
            let expected = (quantity.into(), name.into(), Some(note.into()));
            assert_eq!(show(line), expected, "{line}");
        }
        assert_eq!(show("mléko 1,5 l"), ("1,5 l".into(), "mléko".into(), None));
        assert_eq!(show("vejce 3"), ("3×".into(), "vejce".into(), None));
    }

    #[test]
    fn there_is_enough_when_the_amount_is_not_sure() {
        for (line, quantity, name) in [
            ("2-3 cibule", "3×", "cibule"),
            ("2 – 3 stroužky česnek", "3 stroužky", "česnek"),
            ("cibule 2–3 ks", "3×", "cibule"),
            ("cca 200 g mouka", "200 g", "mouka"),
            ("brambory cca 1 kg", "1 kg", "brambory"),
        ] {
            assert_eq!(show(line), (quantity.into(), name.into(), None), "{line}");
        }
        assert_eq!(show("500 g").1, "500 g");
    }

    #[test]
    fn a_name_is_only_the_food() {
        let foods = |line: &str| -> Vec<String> {
            let foods = parse_lines(line).into_iter();
            foods.map(|food| food.name).collect()
        };
        for (line, name) in [
            ("sůl a pepř podle chuti", "sůl a pepř"),
            ("petrželka na ozdobu", "petrželka"),
            ("na smažení olej", "olej"),
            ("podle chuti chilli", "chilli"),
            ("parmazán není nutný", "parmazán"),
            ("trochu cukru", "cukru"),
            ("dvě vejce", "vejce"),
            // These say what is bought.
            ("smetana na vaření", "smetana na vaření"),
            ("smetana ke šlehání", "smetana ke šlehání"),
            ("maso na guláš", "maso na guláš"),
            ("omáčka na špagety", "omáčka na špagety"),
        ] {
            assert_eq!(foods(line), [name], "{line}");
        }
        assert_eq!(foods("sůl, pepř"), ["sůl", "pepř"]);
        assert_eq!(foods("cibule, nakrájená nadrobno"), ["cibule"]);
        let text = "Ingredience (4 porce)\nNa směs:\n500 g masa\nPro 4 osoby\nNa přílohu:\nrýže";
        assert_eq!(foods(text), ["masa", "rýže"]);
        // The remark is still to be read.
        assert_eq!(show("sůl podle chuti").1, "sůl podle chuti");
        let salt = parse_lines("sůl podle chuti").remove(0);
        assert_eq!(salt.note.as_deref(), Some("podle chuti"));
    }

    /// Version 0.6.0 had a number on the shopping list for all of these. A spoon and a
    /// pinch never had one.
    #[test]
    fn a_counted_food_is_bought_with_its_number() {
        for (one, two, five) in [
            ("kousek", "kousky", "kousků"),
            ("plátek", "plátky", "plátků"),
            ("stroužek", "stroužky", "stroužků"),
            ("svazek", "svazky", "svazků"),
            ("snítka", "snítky", "snítek"),
            ("větvička", "větvičky", "větviček"),
            ("lístek", "lístky", "lístků"),
            ("hrst", "hrsti", "hrstí"),
            ("kapka", "kapky", "kapek"),
            ("plechovka", "plechovky", "plechovek"),
            ("konzerva", "konzervy", "konzerv"),
            ("balení", "balení", "balení"),
            ("kostka", "kostky", "kostek"),
            ("sáček", "sáčky", "sáčků"),
            ("kelímek", "kelímky", "kelímků"),
            ("sklenice", "sklenice", "sklenic"),
            ("hlávka", "hlávky", "hlávek"),
            ("palička", "paličky", "paliček"),
            ("hrnek", "hrnky", "hrnků"),
            ("šálek", "šálky", "šálků"),
        ] {
            for (count, word) in [
                ("1", one),
                ("2", two),
                ("4", two),
                ("5", five),
                ("12", five),
            ] {
                for line in [
                    format!("{count} {word} lososa"),
                    format!("lososa {count} {word}"),
                ] {
                    let food = parse_lines(&line).remove(0);
                    let bought = food.quantity.and_then(Quantity::to_buy);
                    assert_eq!(bought, Some(format!("{count} {word}")), "{line}");
                    assert_eq!(food.name, "lososa", "{line}");
                }
            }
        }
        // Known by no form, they stay in the name.
        for (line, name) in [
            ("3 stonky celeru", "stonky celeru"),
            ("5 kuliček pepře", "kuliček pepře"),
            ("2 bobkové listy", "bobkové listy"),
        ] {
            let food = parse_lines(line).remove(0);
            assert_eq!(food.name, name);
            let number = line.split(' ').next().expect("a number");
            assert_eq!(
                food.quantity.and_then(Quantity::to_buy),
                Some(format!("{number}×"))
            );
        }
        for (line, unit, name) in [
            ("2 balíčky droždí", "2 balení", "droždí"),
            ("20 gramů másla", "20 g", "másla"),
            ("50 mililitrů mléka", "50 ml", "mléka"),
        ] {
            let foods = parse_lines(line);
            assert_eq!(foods.len(), 1, "{line}");
            let bought = foods[0].quantity.and_then(Quantity::to_buy);
            assert_eq!((bought.as_deref(), &*foods[0].name), (Some(unit), name));
        }
        for (line, amount, name) in [
            ("Tři čtvrtě kila brambor", "750 g", "brambor"),
            ("tři brambory", "3×", "brambory"),
            ("Na smažení 200 ml oleje", "200 ml", "oleje"),
            ("3 cm zázvoru", "3 cm", "zázvoru"),
            (
                "Kousek čerstvého zázvoru (2 cm)",
                "1 kousek",
                "čerstvého zázvoru",
            ),
        ] {
            let food = parse_lines(line).remove(0);
            let bought = food.quantity.and_then(Quantity::to_buy);
            assert_eq!((bought.as_deref(), &*food.name), (Some(amount), name));
        }
        // It would get lost in a note, which the list does not show.
        let foods = parse_lines("500 g mouky + 100 g na podsypání");
        let bought = |food: &Ingredient| food.quantity.and_then(Quantity::to_buy);
        let amounts: Vec<_> = foods.iter().filter_map(bought).collect();
        assert_eq!(amounts, ["500 g", "100 g"]);
        assert!(foods.iter().all(|food| food.name == "mouky"));
        assert_eq!(foods[1].note.as_deref(), Some("na podsypání"));
    }

    #[test]
    fn a_line_that_nobody_would_write_is_left_as_it_is() {
        for part in ["asi ", "1 a + ", "1-", "2 – ", "na a: ", "1 a, ", "("] {
            let line = format!("{}1 b", part.repeat(20_000 / part.len()));
            assert_eq!(parse_lines(&line).len(), 1, "{part}");
            assert_eq!(typed(&line).expect("a food").quantity, None, "{part}");
            assert!(!is_only_amount(&line), "{part}");
        }
        // A long one still is taken apart, at any depth.
        let foods = parse_lines(&"1 a + ".repeat(80));
        assert_eq!(foods.len(), 80);
        let line = format!("{}5 g soli", "asi ".repeat(100));
        assert_eq!(parse_lines(&line)[0].name, "soli");
        assert_eq!(
            parse_lines("2-3-4 vejce")[0].quantity.map(|q| q.amount),
            Some(4.0)
        );
        assert_eq!(
            parse_lines("2 – 3 – 4 vejce")[0].quantity.map(|q| q.amount),
            Some(4.0)
        );
    }

    #[test]
    fn a_thing_to_buy_is_no_title() {
        let name = |line| typed(line).map(|item| item.name);
        assert_eq!(name("Na grilování:").as_deref(), Some("Na grilování:"));
        assert_eq!(name("půl chleba").as_deref(), Some("půl chleba"));
    }

    #[test]
    fn scaling_picks_the_right_plural() {
        let garlic = parse_line("2 stroužky česnek").expect("parsed");
        let scaled = |factor| {
            garlic
                .clone()
                .scaled(factor)
                .quantity
                .map(|q| q.to_string())
        };
        assert_eq!(scaled(0.5).as_deref(), Some("1 stroužek"));
        assert_eq!(scaled(2.0).as_deref(), Some("4 stroužky"));
        assert_eq!(scaled(3.0).as_deref(), Some("6 stroužků"));
        assert_eq!(scaled(0.75).as_deref(), Some("1½ stroužku"));
    }

    #[test]
    fn the_shop_gets_whole_pieces_and_tens_of_grams() {
        let cases = [
            ("1/2 brokolice", Some("1×")),
            ("1,2 citron", Some("2×")),
            ("3 vejce", Some("3×")),
            ("1/4 svazek pažitka", Some("1 svazek")),
            ("1,5 plechovky cizrna", Some("2 plechovky")),
            ("4,5 stroužku česnek", Some("5 stroužků")),
            ("1,5 hrnku rýže", Some("2 hrnky")),
            ("2 lžíce olej", None),
            ("1/2 lžičky kmín", None),
            ("1 špetka sůl", None),
            ("333,3 g mouka", Some("340 g")),
            ("500 g mouka", Some("500 g")),
            ("12,5 g droždí", Some("20 g")),
            ("7,5 g droždí", Some("7,5 g")),
            ("991 ml mléko", Some("1 l")),
            ("1,333 l mléko", Some("1,34 l")),
        ];
        for (line, expected) in cases {
            let quantity = parse_line(line).and_then(|i| i.quantity).expect(line);
            assert_eq!(quantity.to_buy().as_deref(), expected, "{line}");
        }
        // Three times 0.1 is more than 0.3 for a computer.
        let sum = Quantity {
            amount: (0.1 + 0.2) * 10.0,
            unit: Unit::Piece,
        };
        assert_eq!(sum.to_buy().as_deref(), Some("3×"));
    }

    #[test]
    fn a_recipe_shows_usual_fractions() {
        for (amount, shown) in [
            (0.25, "¼×"),
            (0.5, "½×"),
            (1.75, "1¾×"),
            (4.0 / 6.0, "⅔×"),
            (2.0 + 1.0 / 3.0, "2⅓×"),
            (0.1, "0,1×"),
            (0.999, "1×"),
            (3.0, "3×"),
        ] {
            let unit = Unit::Piece;
            assert_eq!(Quantity { amount, unit }.to_string(), shown);
        }
    }

    #[test]
    fn a_few_leaves_are_no_part_of_the_name() {
        for (line, name, note) in [
            ("pár lístků šalvěje", "šalvěje", "pár lístků"),
            (
                "Několik snítek čerstvého tymiánu",
                "čerstvého tymiánu",
                "Několik snítek",
            ),
            (
                "pár stroužků česneku, nadrobno",
                "česneku",
                "nadrobno, pár stroužků",
            ),
            ("pár lístků", "lístků", "pár"),
            ("pár rajčat", "rajčat", "pár"),
        ] {
            let food = &parse_lines(line)[0];
            assert_eq!(
                (food.name.as_str(), food.note.as_deref()),
                (name, Some(note))
            );
            assert_eq!(food.quantity, None);
        }
    }
}
