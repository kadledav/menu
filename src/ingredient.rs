//! Ingredient lines as people write them: "500 g mleté hovězí", "cibule 2 ks",
//! "2 stroužky česneku, nadrobno", "sůl".

use crate::text::{fold, stems};

/// A unit that is counted, with its Czech forms: 1, 2–4, 5+, and a fraction.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Counted {
    forms: [&'static str; 4],
}

const COUNTED: &[Counted] = &[
    Counted {
        forms: ["lžíce", "lžíce", "lžic", "lžíce"],
    },
    Counted {
        forms: ["lžička", "lžičky", "lžiček", "lžičky"],
    },
    Counted {
        forms: ["hrnek", "hrnky", "hrnků", "hrnku"],
    },
    Counted {
        forms: ["stroužek", "stroužky", "stroužků", "stroužku"],
    },
    Counted {
        forms: ["plechovka", "plechovky", "plechovek", "plechovky"],
    },
    Counted {
        forms: ["konzerva", "konzervy", "konzerv", "konzervy"],
    },
    Counted {
        forms: ["balení", "balení", "balení", "balení"],
    },
    Counted {
        forms: ["svazek", "svazky", "svazků", "svazku"],
    },
    Counted {
        forms: ["plátek", "plátky", "plátků", "plátku"],
    },
    Counted {
        forms: ["kostka", "kostky", "kostek", "kostky"],
    },
    Counted {
        forms: ["špetka", "špetky", "špetek", "špetky"],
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
    let split = first.find(char::is_alphabetic).unwrap_or(first.len());
    let mut amount = number(&first[..split])?;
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
        "ks" | "kus" | "kusy" | "kusu" => (Unit::Piece, 1.0),
        "lzici" | "pl" => (Unit::Counted(&COUNTED[0]), 1.0),
        "lzicku" => (Unit::Counted(&COUNTED[1]), 1.0),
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
        let stems = stems(&self.name);
        if stems.is_empty() {
            // Nothing but signs, such as an emoji.
            return fold(&self.name);
        }
        stems.join(" ")
    }

    /// Is the food covered by something at home? Every word of the stocked
    /// name must be in the ingredient: "rýže" covers "rýže basmati".
    pub fn is_covered_by(&self, stocked: &[Vec<String>]) -> bool {
        let words = stems(&self.name);
        stocked
            .iter()
            .any(|item| !item.is_empty() && item.iter().all(|word| words.contains(word)))
    }

    pub fn scaled(mut self, factor: f64) -> Self {
        if let Some(quantity) = &mut self.quantity {
            quantity.amount *= factor;
        }
        self
    }
}

impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.unit {
            Unit::Piece => write!(f, "{}×", decimal(self.amount)),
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
                write!(f, "{} {}", decimal(self.amount), counted.forms[form])
            }
        }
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
            ("1/2 lžičky kmín", "0,5 lžičky", "kmín"),
            ("1 1/2 hrnku rýže", "1,5 hrnku", "rýže"),
            ("½ citron", "0,5×", "citron"),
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
        ];
        for (line, quantity, name) in cases {
            assert_eq!(show(line), (quantity.into(), name.into(), None), "{line}");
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
            ("máslo 1 1/2 lžíce, změklé", "1,5 lžíce", "máslo", "změklé"),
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
        assert_eq!(scaled(0.75).as_deref(), Some("1,5 stroužku"));
    }

    #[test]
    fn stocked_food_covers_its_variants() {
        let rice = parse_line("200 g rýže basmati").expect("parsed");
        assert!(rice.is_covered_by(&[stems("rýži")]));
        assert!(!rice.is_covered_by(&[stems("rýže jasmínová")]));
    }
}
