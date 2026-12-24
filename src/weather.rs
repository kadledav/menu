//! Which dishes are rather for the cold months and which for the hot ones: a goulash in
//! January, a salad in July. In spring and in autumn it makes no difference, and no dish
//! ever goes away because of it.
//!
//! Only what the name says, or that it cooks for hours. Whatever is not sure is for any
//! weather.

use jiff::civil::Date;

use crate::text::fold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    Cold,
    Hot,
}

/// Starts of words, without diacritics: soups, stews and what else warms.
const WARMS: &[&str] = &[
    "borsc",
    "bramborack",
    "burgund",
    "carne",
    "cesneck",
    "dusen",
    "fondue",
    "frankfurtsk",
    "gulas",
    "hrstkov",
    "kapustnic",
    "kotlik",
    "kulajd",
    "kyselic",
    "minestron",
    "paprikas",
    "perkelt",
    "polevk",
    "ragu",
    "ramen",
    "segedin",
    "strogan",
    "svickov",
    "tazin",
    "vyvar",
    "zelnack",
];
/// The same as whole words, which start others.
const WARMS_WHOLE: &[&str] = &["krem", "pho"];
/// What is eaten cold or cooked outside.
const COOLS: &[&str] = &[
    "barbecue", "caprese", "gazpach", "gril", "letni", "salat", "spiz", "studen",
];
/// Salads that are there all year, next to a schnitzel or on Christmas Eve.
const NO_SUMMER_SALADS: &[&str] = &["bramborov", "zimni"];
const ROAST: &str = "pecen";
/// Baked fish is done sooner than that.
const ROAST_MINUTES: u32 = 75;
/// The oven or the stove is on for so long that nobody wants it in a heat wave.
const LONG_MINUTES: u32 = 120;
/// How much sooner it comes in its weather, and how much later in the other one. In
/// the weeks that come out of it a dish for the cold is then in January about one and a
/// half times as often as in July.
const WELCOME: f64 = 1.35;

impl Weather {
    /// The one that a dish is for; none for any.
    pub fn of(name: &str, minutes: Option<u32>) -> Option<Self> {
        let name = fold(name);
        let words: Vec<&str> = name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let has = |starts: &[&str]| {
            let mut words = words.iter();
            words.any(|word| starts.iter().any(|start| word.starts_with(start)))
        };
        let takes = |least| minutes.is_some_and(|minutes| minutes >= least);
        let warms = has(WARMS)
            || words.iter().any(|word| WARMS_WHOLE.contains(word))
            || (has(&[ROAST]) && takes(ROAST_MINUTES))
            || takes(LONG_MINUTES);
        let cools = has(COOLS) && !(has(&["salat"]) && has(NO_SUMMER_SALADS));
        match (warms, cools) {
            (true, false) => Some(Self::Cold),
            (false, true) => Some(Self::Hot),
            _ => None,
        }
    }

    fn on(date: Date) -> Option<Self> {
        match date.month() {
            12 | 1 | 2 => Some(Self::Cold),
            6..=8 => Some(Self::Hot),
            _ => None,
        }
    }
}

/// How many times more likely such a dish is on that day than in spring.
pub fn lean(dish: Option<Weather>, date: Date) -> f64 {
    match (dish, Weather::on(date)) {
        (Some(dish), Some(now)) if dish == now => WELCOME,
        (Some(_), Some(_)) => 1.0 / WELCOME,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_name_says_what_weather_a_dish_is_for() {
        for (name, minutes) in [
            ("Hovězí guláš", 60),
            ("Čočková polévka", 40),
            ("Dýňový krém", 40),
            ("Kuřecí vývar s nudlemi", 90),
            ("Svíčková na smetaně", 150),
            ("Chili con carne", 45),
            ("Dušené hovězí na mrkvi", 100),
            ("Pečené kuře", 80),
            ("Vepřo knedlo zelo", 150),
        ] {
            assert_eq!(
                Weather::of(name, Some(minutes)),
                Some(Weather::Cold),
                "{name}"
            );
        }
        for name in [
            "Řecký salát",
            "Kuřecí prsa se salátem",
            "Grilovaná zelenina",
            "Špízy s rýží",
            "Letní závitky",
        ] {
            assert_eq!(Weather::of(name, Some(30)), Some(Weather::Hot), "{name}");
        }
        for (name, minutes) in [
            ("Špagety carbonara", Some(25)),
            ("Řízek s bramborovým salátem", Some(60)),
            ("Pečený losos s brokolicí", Some(35)),
            ("Krémové rizoto", Some(40)),
            // Nobody knows.
            ("Pečené kuře", None),
            ("Studená polévka", Some(20)),
            ("Grilovaná krkovice přes noc", Some(600)),
            ("", None),
        ] {
            assert_eq!(Weather::of(name, minutes), None, "{name}");
        }
    }

    #[test]
    fn it_matters_only_in_winter_and_in_summer() {
        let on = |month| {
            let day = date(2027, month, 1);
            [Some(Weather::Cold), Some(Weather::Hot), None].map(|dish| lean(dish, day))
        };
        for month in 1..=12 {
            let expected = match month {
                12 | 1 | 2 => [WELCOME, 1.0 / WELCOME, 1.0],
                6..=8 => [1.0 / WELCOME, WELCOME, 1.0],
                _ => [1.0; 3],
            };
            assert_eq!(on(month), expected, "{month}");
        }
    }
}
