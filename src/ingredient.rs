//! Ingredient lines as people write them: "500 g mleté hovězí", "cibule 2 ks",
//! "2 stroužky česneku, nadrobno", "sůl".

use crate::food::{Food, is_tap_water, key_of};
use crate::text::fold;

/// A unit that is counted, with its Czech forms: 1, 2–4, 5+, and a fraction.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Counted {
    forms: [&'static str; 4],
    /// See `Unit::is_spoon`.
    spoon: bool,
}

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

/// All ingredients of a recipe, one per non-empty line.
pub fn parse_lines(text: &str) -> Vec<Ingredient> {
    text.lines().filter_map(parse_line).collect()
}

/// The foods a recipe needs, without water from the tap.
pub fn needed_foods(text: &str) -> Vec<Food> {
    parse_lines(text)
        .iter()
        .filter(|ingredient| ingredient.is_needed())
        .filter_map(Ingredient::food)
        .collect()
}

fn parse_line(line: &str) -> Option<Ingredient> {
    let line = line.trim().trim_start_matches(['-', '•', '*', '–']).trim();
    if line.is_empty() {
        return None;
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
    (1..=3)
        .rev()
        .filter(|tail| *tail < words.len())
        .find_map(|tail| {
            let (name, end) = words.split_at(words.len() - tail);
            let (quantity, used) = leading_quantity(end)?;
            (used == tail).then(|| (quantity, name.join(" ")))
        })
}

/// A quantity at the start of `words` and how many words it takes.
fn leading_quantity(words: &[&str]) -> Option<(Quantity, usize)> {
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
        .filter(|word| word.contains(['/', '½', '¼', '¾']))
        && let Some(extra) = number(fraction)
        && extra < 1.0
    {
        amount += extra;
        used = 2;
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

/// "špetka soli": nobody writes that it is one.
fn lone_pinch(word: &str) -> Option<(Quantity, usize)> {
    let (unit, amount) = unit(word)?;
    let one = Quantity { amount, unit };
    one.is_pinch().then_some((one, 1))
}

fn number(text: &str) -> Option<f64> {
    let value = match text {
        "½" => 0.5,
        "¼" => 0.25,
        "¾" => 0.75,
        _ => {
            if !text.starts_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            let decimal = |part: &str| part.replace(',', ".").parse::<f64>().ok();
            match text.split_once('/') {
                Some((top, bottom)) => decimal(top)? / decimal(bottom)?,
                None => decimal(text)?,
            }
        }
    };
    (value.is_finite() && value > 0.0 && value < 100_000.0).then_some(value)
}

/// The unit a word names and the factor to its base (kg → 1000 g).
fn unit(word: &str) -> Option<(Unit, f64)> {
    let word = word.trim_end_matches('.');
    // Without the diacritics a teaspoon would be a centilitre.
    if ["čl", "c\u{30c}l"].contains(&word.to_lowercase().as_str()) {
        return Some((Unit::Counted(&COUNTED[1]), 1.0));
    }
    let word = fold(word);
    Some(match word.as_str() {
        "g" | "gramu" => (Unit::Gram, 1.0),
        "dkg" | "dag" | "deka" => (Unit::Gram, 10.0),
        "kg" | "kilo" | "kila" => (Unit::Gram, 1000.0),
        "ml" => (Unit::Millilitre, 1.0),
        "cl" => (Unit::Millilitre, 10.0),
        "dl" => (Unit::Millilitre, 100.0),
        "l" | "litr" | "litry" | "litru" => (Unit::Millilitre, 1000.0),
        "ks" | "kus" | "kusy" | "kusu" | "x" | "×" => (Unit::Piece, 1.0),
        "lzici" | "pl" => (Unit::Counted(&COUNTED[0]), 1.0),
        "lzicku" => (Unit::Counted(&COUNTED[1]), 1.0),
        "spetku" => (Unit::Counted(&COUNTED[10]), 1.0),
        "bal" => (Unit::Counted(&COUNTED[6]), 1.0),
        _ => {
            let found = COUNTED
                .iter()
                .find(|counted| counted.forms.iter().any(|form| fold(form) == word))?;
            (Unit::Counted(found), 1.0)
        }
    })
}

impl Ingredient {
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

/// "1½" where there is such a sign, otherwise a decimal number.
fn fraction(value: f64) -> String {
    const SIGNS: [(f64, char); 5] = [
        (0.25, '¼'),
        (1.0 / 3.0, '⅓'),
        (0.5, '½'),
        (2.0 / 3.0, '⅔'),
        (0.75, '¾'),
    ];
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
    fn unclear_amounts_stay_as_text() {
        assert_eq!(show("2-3 cibule").1, "2-3 cibule");
        assert_eq!(show("500 g").1, "500 g");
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
}
