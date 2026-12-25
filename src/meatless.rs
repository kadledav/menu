//! What has meat in it. "Without meat" is without fish and all that lives in the sea, too,
//! and without what is made of the bones and the fat: broth, gelatine and lard.
//!
//! A meal with a piece of meat must never pass for one without it. The other mistake only
//! leaves out a dinner, and a person can put it right in the meal.

use std::cell::RefCell;
use std::collections::HashMap;

use jiff::civil::Date;
use serde::Serialize;

use crate::department::Department;
use crate::error::AppError;
use crate::food::{Asked, key_of};
use crate::ingredient::{Ingredient, parse_lines};
use crate::planner::refuse_past;
use crate::store::{Meal, Store};
use crate::text::fold;

mod phrase;
mod words;

use self::phrase::Phrase;

/// Words that people look for, and what they mean by them besides: see `Meat` and
/// `is_from_water`.
pub const MEAT: &str = "maso";
pub const FISH: &str = "ryba";

/// Besides what is sold as meat and is no fish.
pub const KINDS_OF_MEAT: &[&str] = &[
    "dog",
    "gothaj",
    "hotdog",
    "chorizo",
    "jaternice",
    "jitrnice",
    "klobása",
    "pancetta",
    "párek",
    "paštika",
    "prosciutto",
    "salám",
    "slanina",
    "škvarky",
    "šunka",
    "špek",
    "tlačenka",
    "vysočina",
];
pub const KINDS_OF_FISH: &[&str] = &[
    "ančovičky",
    "candát",
    "kapr",
    "losos",
    "makrela",
    "matjes",
    "vlk",
    "pražma",
    "pstruh",
    "sardinka",
    "sleď",
    "štika",
    "treska",
    "tuňák",
    "zavináč",
];

/// Is there meat in a meal?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HasMeat {
    No,
    Yes,
    /// It does not say what it is made of.
    Unknown,
}

/// Is there meat in this one? For more of them ask one `Meat`, which remembers the foods.
pub fn has_meat(meal: &Meal, placements: &HashMap<String, String>) -> HasMeat {
    Meat::new(placements).is_in(meal)
}

/// Is it something that is no meat for sure? Whatever nobody has heard of may be some.
fn is_known(food: &Ingredient) -> bool {
    let whole = match &food.note {
        Some(note) => format!("{}, {note}", food.name),
        None => food.name.clone(),
    };
    Phrase::new(&whole).is_known()
}

/// The foods of a meal that nobody knows to be without meat, when that is all there is
/// against it.
pub fn unsure_foods(meal: &Meal, placements: &HashMap<String, String>) -> Vec<String> {
    if has_meat(meal, placements) != HasMeat::Unknown {
        return Vec::new();
    }
    let foods = parse_lines(&meal.data.ingredients).into_iter();
    let unsure = foods.filter(|food| !is_known(food));
    unsure.map(|food| food.name).collect()
}

/// What is the matter with a dinner on an evening: it was to be without meat, and this one
/// has some, or nobody knows. None when it is all right.
pub fn clash(store: &Store, meal: &Meal, date: Date) -> Result<Option<HasMeat>, AppError> {
    if !store.is_meatless_evening(date)? {
        return Ok(None);
    }
    let has = has_meat(meal, &store.placements()?);
    Ok(Some(has).filter(|has| *has != HasMeat::No))
}

/// Somebody said whether dinner is to be without meat on an evening. The dinner that is
/// planned for it stays, and so does what they said when the dinner goes elsewhere.
pub fn say(store: &Store, date: Date, is_on: bool, today: Date) -> Result<(), AppError> {
    refuse_past(date, today)?;
    store.set_meatless_evening(date, is_on)
}

/// The text without "bez masa", and whether it was there.
pub fn without_words_for_it(text: &str) -> (String, bool) {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let is_meat = |word: &str| Asked::words(word).first().is_some_and(is_word_for_meat);
    let at = words
        .windows(2)
        .position(|pair| fold(pair[0]) == "bez" && is_meat(pair[1]));
    if let Some(at) = at {
        words.drain(at..at + 2);
    }
    (words.join(" "), at.is_some())
}

/// "mas" may still become "máslo".
pub fn is_word_for_meat(word: &Asked) -> bool {
    word.means(MEAT) && !word.is_in("máslo")
}

/// Is it a fish or another animal of the sea, by its name?
pub fn is_from_water(name: &str) -> bool {
    Phrase::new(name).has_fish()
}

/// The name without "čočkové karbanátky", "rostlinná šunka" and "uzené tofu".
pub fn without_meatless(name: &str) -> String {
    Phrase::new(name).without_imitations()
}

/// Finds what is sold as meat, in a household that keeps its foods in these departments.
pub struct Meat<'a> {
    placements: &'a HashMap<String, String>,
    /// Foods that somebody asked about: most of them are in many meals.
    sold: RefCell<HashMap<String, bool>>,
}

impl<'a> Meat<'a> {
    pub fn new(placements: &'a HashMap<String, String>) -> Self {
        Self {
            placements,
            sold: RefCell::default(),
        }
    }

    /// As a person said, else by the name and the ingredients.
    pub fn is_in(&self, meal: &Meal) -> HasMeat {
        if let Some(is_meatless) = meal.meatless {
            return match is_meatless {
                true => HasMeat::No,
                false => HasMeat::Yes,
            };
        }
        let name = &meal.data.name;
        let ingredients = parse_lines(&meal.data.ingredients);
        if self.is_any_in(name) || ingredients.iter().any(|item| self.is_any_in_food(item)) {
            return HasMeat::Yes;
        }
        let (_, says_so) = without_words_for_it(name);
        let is_known = !ingredients.is_empty() && ingredients.iter().all(is_known);
        match says_so || is_known {
            true => HasMeat::No,
            false => HasMeat::Unknown,
        }
    }

    /// Is it sold as meat and is no fish?
    pub fn is_sold_as(&self, name: &str) -> bool {
        Department::is_meat(self.placements, &key_of(name), name) && !is_from_water(name)
    }

    fn is_any_in_food(&self, food: &Ingredient) -> bool {
        let Some(note) = &food.note else {
            return self.is_any_in(&food.name);
        };
        // "vývar (zeleninový)" is "zeleninový vývar". The other notes only add to the name:
        // "vývar, nejlépe hovězí".
        match Phrase::new(note).is_of_plants() {
            true => self.is_any_in(&format!("{note} {}", food.name)),
            false => self.is_any_in(&format!("{}, {note}", food.name)),
        }
    }

    /// Meat, fish or what is made of them.
    fn is_any_in(&self, name: &str) -> bool {
        let phrase = Phrase::new(name);
        phrase.has_meat() || self.is_from_there(phrase.without_imitations())
    }

    /// Is it in the department for meat, here or in any shop? The household may have put it
    /// among what is frozen.
    fn is_from_there(&self, name: String) -> bool {
        if let Some(is_meat) = self.sold.borrow().get(&name) {
            return *is_meat;
        }
        let key = key_of(&name);
        let is_meat = Department::is_meat(&HashMap::new(), &key, &name)
            || !self.placements.is_empty() && Department::is_meat(self.placements, &key, &name);
        self.sold.borrow_mut().insert(name, is_meat);
        is_meat
    }
}

#[cfg(test)]
mod tests;
