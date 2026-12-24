//! Lines of a recipe that are no food: titles of its parts, for how many people it is and
//! how long it takes. The ways of Czech recipe pages.

use crate::text::fold;

/// What a title begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Ingredients,
    Steps,
    /// What stands under a recipe on a page and does not belong to it.
    Rest,
}

const INGREDIENTS: &[&str] = &[
    "ingredience",
    "ingredients",
    "prisady",
    "suroviny",
    "potrebne ingredience",
    "potrebne suroviny",
    "rozpis surovin",
    "seznam surovin",
    "potrebujeme",
    "potrebujete",
    "co potrebujeme",
    "co potrebujete",
    "budeme potrebovat",
    "budete potrebovat",
    "co budeme potrebovat",
    "co budete potrebovat",
];
const STEPS: &[&str] = &[
    "directions",
    "instructions",
    "jak na to",
    "navod",
    "postup",
    "postup krok za krokem",
    "postup prace",
    "postup pripravy",
    "postup pripravy receptu",
    "postup receptu",
    "postup vareni",
    "pracovni postup",
    "priprava",
    "priprava jidla",
    "priprava receptu",
    "zpusob pripravy",
];
const REST: &[&str] = &[
    "dalsi recepty",
    "diskuse",
    "diskuze",
    "hodnoceni",
    "hodnoceni receptu",
    "kategorie",
    "komentare",
    "mohlo by vas zajimat",
    "nutricni hodnoty",
    "podobne recepty",
    "souvisejici recepty",
    "stitky",
    "vyzivove hodnoty",
];
/// Parts of a dish, as titles in capital letters.
const PARTS_OF_DISH: &[&str] = &[
    "dresink", "krem", "marinada", "nadivka", "napln", "obloha", "omacka", "poleva", "priloha",
    "smes", "testo", "zalivka",
];
/// May stand around the number of portions.
const AROUND_SERVINGS: &[&str] = &[
    "asi", "cca", "davka", "je", "mnozstvi", "na", "pocet", "pro", "recept", "vystaci",
];
const SERVED: &[&str] = &["jedlik", "lidi", "osob", "porc", "stravni"];
const NUMBERS: &[(&str, u32)] = &[
    ("jednu", 1),
    ("jednoho", 1),
    ("dva", 2),
    ("dve", 2),
    ("tri", 3),
    ("ctyri", 4),
    ("pet", 5),
    ("sest", 6),
    ("osm", 8),
];
const MOST_SERVINGS: u32 = 50;

/// Without the signs a page or a person puts around a title or before a line: "🛒 Suroviny".
pub fn bare(line: &str) -> &str {
    let is_mark = |c: char| "-–—•*·●◦▪▢☐□✓✔#_=".contains(c) || c.is_whitespace();
    let is_picture = |c: char| !(c.is_ascii() || c.is_alphanumeric() || "…“”‘’»°".contains(c));
    let line = line.trim_start_matches("[ ]").trim_matches(is_mark);
    // "1️⃣ 500 g hovězího": the number is a picture, too.
    let is_key =
        |sign: &str| sign.starts_with(|c: char| c.is_ascii_digit()) && sign.chars().count() <= 2;
    let line = match line.split_once('\u{20e3}') {
        Some((sign, rest)) if is_key(sign) => rest.trim_start(),
        _ => line,
    };
    let said = line
        .trim_start_matches(|c: char| !(c.is_alphanumeric() || "([".contains(c)))
        .trim_end_matches(|c| is_mark(c) || is_picture(c));
    // Somebody who writes only a sign means something by it.
    if said.is_empty() { line } else { said }
}

/// The words before a colon or a bracket.
fn title(line: &str) -> String {
    let title = line.split([':', '(']).next().unwrap_or(line);
    fold(title.trim_end_matches(['.', ' ']))
}

/// The part that starts with this line, and what the line says after its colon.
pub fn part(line: &str) -> Option<(Part, &str)> {
    let line = bare(line);
    let rest = line.split_once(':').map_or("", |(_, rest)| rest.trim());
    let title = title(line);
    let is_one_of = |titles: &[&str]| titles.contains(&title.as_str());
    let part = if is_one_of(STEPS) {
        // "Příprava: 20 minut" is how long it takes.
        minutes(rest).is_none().then_some(Part::Steps)
    } else if is_one_of(INGREDIENTS) || servings_of_ingredients(&title) {
        Some(Part::Ingredients)
    } else {
        is_one_of(REST).then_some(Part::Rest)
    };
    // What is said of the portions is no food.
    let rest = if servings(rest).is_some() { "" } else { rest };
    Some((part?, rest))
}

/// "Suroviny na 4 porce", "Ingredience pro těsto"
fn servings_of_ingredients(title: &str) -> bool {
    let words: Vec<&str> = title.split(' ').collect();
    let starts = INGREDIENTS.contains(&words[0]);
    let names_a_part = match words[1..] {
        ["na" | "pro", _] => true,
        ["na" | "pro", which, _] => which.ends_with("ou"),
        _ => false,
    };
    starts && (servings(title).is_some() || names_a_part)
}

/// Is it a title among the ingredients, not one of them? "Na směs:", "4 porce"
pub fn is_title(line: &str) -> bool {
    let line = bare(line);
    let is_named = line.ends_with(':') && !line.starts_with(|c: char| c.is_numeric());
    if is_named || servings(line).is_some() {
        return true;
    }
    if let Some((_, rest)) = part(line) {
        // The foods after the colon are not to be lost.
        return rest.is_empty();
    }
    let folded = fold(line);
    let words: Vec<&str> = folded.split(' ').collect();
    match words[..] {
        [one] => PARTS_OF_DISH.contains(&one) && !line.contains(char::is_lowercase),
        // Nobody buys "na omáčku", unlike "na smažení olej".
        ["na" | "do" | "pro", what] => !what.contains(|c: char| c.is_numeric()),
        ["na" | "do" | "pro", which, _] => which.ends_with("ou"),
        _ => false,
    }
}

/// For how many it is, when the line says only that. The lower of two numbers: then there
/// is enough of everything.
pub fn servings(line: &str) -> Option<u32> {
    let folded = fold(line);
    let words = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let mut number = None;
    let mut is_served = false;
    for word in words {
        let named = NUMBERS.iter().find(|(name, _)| *name == word);
        if let Some(found) = word.parse().ok().or(named.map(|(_, number)| *number)) {
            number = number.or(Some(found));
        } else if SERVED.iter().any(|served| word.starts_with(served)) {
            is_served = true;
        } else if !AROUND_SERVINGS.contains(&word) && !INGREDIENTS.contains(&word) {
            return None;
        }
    }
    number.filter(|number| is_served && (1..=MOST_SERVINGS).contains(number))
}

/// What a line about time says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Time {
    /// The whole time.
    Total(u32),
    /// Of one part of the work, to be added up.
    Partial(u32),
}

/// "Doba přípravy: 45 minut", "Vaření: 1 h 30 min"
pub fn time(line: &str) -> Option<Time> {
    const ABOUT_TIME: &[&str] = &[
        "cas",
        "chlazeni",
        "doba",
        "duseni",
        "kynuti",
        "marinovani",
        "odlezeni",
        "odpocivani",
        "peceni",
        "priprava",
        "tuhnuti",
        "vareni",
    ];
    let line = bare(line);
    let at = line.find(|c: char| c.is_ascii_digit() || c == ':')?;
    let (name, value) = (fold(&line[..at]), line[at..].trim_start_matches(':'));
    let minutes = minutes(value)?;
    if name.starts_with("celk") {
        return Some(Time::Total(minutes));
    }
    let mut words = name.split(' ');
    words
        .next()
        .is_some_and(|word| ABOUT_TIME.contains(&word))
        .then_some(match name.as_str() {
            "cas" | "doba" => Time::Total(minutes),
            _ => Time::Partial(minutes),
        })
        .filter(|_| words.count() <= 2)
}

/// "1 h 30 min", "1,5 hodiny", "45 minut", when the text says nothing else.
fn minutes(text: &str) -> Option<u32> {
    let folded = fold(text).replace(',', ".");
    let mut spaced = String::new();
    let mut before = ' ';
    for c in folded.chars() {
        if c.is_alphabetic() && before.is_ascii_digit() {
            spaced.push(' ');
        }
        spaced.push(c);
        before = c;
    }
    let mut total = 0.0;
    let mut number: Option<f64> = None;
    for word in spaced.split_whitespace() {
        // Of "30–40" the longer one.
        let word = word.trim_end_matches('.').rsplit(['-', '–', '—']).next()?;
        if let Ok(value) = word.parse::<f64>() {
            if number.replace(value).is_some() {
                return None;
            }
        } else if word == "h" || word.starts_with("hod") {
            total += 60.0 * number.take()?;
        } else if word.starts_with("min") {
            total += number.take()?;
        } else if !["cca", "asi", "a"].contains(&word) {
            return None;
        }
    }
    let is_whole = number.is_none() && (1.0..=1440.0).contains(&total);
    is_whole.then_some(total.round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_no_food() {
        for title in [
            "Ingredience (4 porce)",
            "Ingredience",
            "SUROVINY:",
            "Suroviny na 4 porce",
            "Ingredience pro těsto",
            "Na směs:",
            "• Na přílohu:",
            "**Těsto:**",
            "## Na omáčku",
            "na rajčatovou omáčku",
            "Na ozdobu",
            "TĚSTO",
            "Omáčka:",
            "Těsto (na 2 plechy):",
            "Pro 4 osoby",
            "4 porce",
            "Počet porcí: 4",
            "Postup:",
            "🛒 Suroviny:",
            "✅ Suroviny 🛒",
            "Prísady:",
            "Ingredients",
            "👩‍🍳 Instructions",
        ] {
            assert!(is_title(title), "{title}");
        }
        for food in [
            "sůl",
            "těsto",
            "listové těsto",
            "na smažení olej",
            "4 porce rýže",
            "omáčka na špagety",
            "Suroviny: 500 g mouky, 3 vejce",
            "4 vejce",
            "máslo na pánev",
            "SŮL",
        ] {
            assert!(!is_title(food), "{food}");
        }
    }

    #[test]
    fn portions_are_read_when_nothing_else_is_said() {
        for (line, number) in [
            ("Ingredience (4 porce)", Some(4)),
            ("Pro 4 osoby", Some(4)),
            ("pro čtyři osoby", Some(4)),
            ("Počet porcí: 6", Some(6)),
            ("Porce: 2", Some(2)),
            ("4–6 porcí", Some(4)),
            ("Na 3 porce:", Some(3)),
            ("Rozdělte na 4 porce.", None),
            ("4 porce rýže", None),
            ("4 vejce", None),
            ("porce", None),
            ("400 porcí", None),
        ] {
            assert_eq!(servings(line), number, "{line}");
        }
    }

    #[test]
    fn a_line_about_time_is_no_part_of_the_steps() {
        for (line, expected) in [
            ("Doba přípravy: 45 minut", Some(Time::Partial(45))),
            ("Příprava: 20 min", Some(Time::Partial(20))),
            ("Vaření 1 h 30 min", Some(Time::Partial(90))),
            ("Celkem: 1,5 hodiny", Some(Time::Total(90))),
            ("Celková doba: 50min", Some(Time::Total(50))),
            ("Čas: 30 minut", Some(Time::Total(30))),
            ("Kynutí: 60 min", Some(Time::Partial(60))),
            ("Vaření: 30–40 minut", Some(Time::Partial(40))),
            ("Vařte 20 minut.", None),
            ("Příprava:", None),
            ("Pečení trvá asi 20 minut při 180 °C", None),
        ] {
            assert_eq!(time(line), expected, "{line}");
        }
        assert_eq!(part("Příprava: 20 min"), None);
        assert_eq!(part("Příprava:"), Some((Part::Steps, "")));
        assert_eq!(
            part("Postup: Cibuli nakrájejte."),
            Some((Part::Steps, "Cibuli nakrájejte."))
        );
        assert_eq!(part("Suroviny smíchejte v míse."), None);
        assert_eq!(part("Komentáře (12)"), Some((Part::Rest, "")));
    }
}
