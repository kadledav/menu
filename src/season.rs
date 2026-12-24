//! The few foods that Czech shops have fresh only for a part of the year, or only then worth
//! eating. A dish made of one of them waits for its months: one with the food in its name, or
//! with no more of any other vegetable. A cob of corn next to the potatoes can be left out,
//! and so can whatever a dish of meat is only served "with" or "on".
//!
//! A closed list on purpose, as in `food`. What is sold all year is not here, be it tomatoes
//! or courgettes, nor is what another food stands in for without anybody minding: new
//! potatoes.

use std::sync::LazyLock;

use jiff::civil::Date;

use crate::department::Department;
use crate::food::{Asked, Food};
use crate::ingredient::{Ingredient, Quantity, Unit};
use crate::text::fold;

/// Months from the first to the last one, both included. It may go over the New Year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Season {
    first: i8,
    last: i8,
}

/// How much of a food makes a dish wait for it when it is its main vegetable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Much {
    Any,
    /// Only a lot of it: a few strawberries on pancakes may be left out or frozen.
    Main,
}

use Much::{Any, Main};

const fn months(first: i8, last: i8) -> Season {
    Season { first, last }
}

type Known = (&'static str, Much, Season);
const SEASONS: &[Known] = &[
    ("bedly", Any, months(7, 10)),
    ("blumy", Main, months(7, 9)),
    ("dýně", Any, months(9, 1)),
    ("hokaido", Any, months(9, 1)),
    ("hokkaidó", Any, months(9, 1)),
    ("hřiby", Any, months(6, 10)),
    ("hříbky", Any, months(6, 10)),
    ("chřest", Any, months(4, 6)),
    ("jahody", Main, months(5, 7)),
    ("jarní zelí", Any, months(5, 7)),
    (COB, Any, months(7, 10)),
    ("lesní houby", Any, months(6, 10)),
    ("lišky", Any, months(6, 10)),
    ("medvědí česnek", Any, months(3, 5)),
    ("meruňky", Main, months(6, 8)),
    ("mladé zelí", Any, months(5, 7)),
    ("rané zelí", Any, months(5, 7)),
    ("rebarbora", Any, months(4, 6)),
    ("růžičková kapusta", Any, months(10, 2)),
    ("švestky", Main, months(8, 10)),
    ("třešně", Main, months(6, 7)),
    ("vodní meloun", Main, months(6, 9)),
];
/// Corn is mostly in a tin. By the piece it is on the cob.
const CORN: &str = "kukuřice";
const COB: &str = "klas";
const CORN_PIECES: f64 = 2.0;
/// What stands after these words in the name of a dish goes with it.
const BESIDE: &[&str] = &["s", "se", "na"];
/// Kinds that are there all year, in stems.
const ALL_YEAR: &[&str] = &["maslov", "muskatov", "predvaren", "vakuovan"];
/// Starts of words that say that the dish does without it, or with another food.
const NOT_NEEDED: &[&str] = &[
    "nebo", "nemusi", "nepovinn", "nutn", "ozdob", "podavan", "pripadn", "volitel", "zdoben",
];
/// A lot of it for a portion.
const MAIN_GRAMS: f64 = 75.0;
const MAIN_PIECES: f64 = 2.0;
/// About how many grams a piece has, a bunch or a head, and a spoon or a clove.
const PIECE_GRAMS: f64 = 100.0;
const BUNCH_GRAMS: f64 = 300.0;
const SPOON_GRAMS: f64 = 10.0;
/// Pumpkins are heavier.
const PUMPKINS: &[&str] = &["dýně", "hokaido", "hokkaidó"];
const PUMPKIN_GRAMS: f64 = 1000.0;

/// Names are compared for every line of every meal, so they are taken apart once.
static FOODS: LazyLock<Vec<(Food, &Known)>> = LazyLock::new(|| {
    let foods = SEASONS.iter();
    foods
        .filter_map(|season| Some((Food::named(season.0)?, season)))
        .collect()
});

/// A dish as it is written.
#[derive(Clone, Copy)]
pub struct Written<'a> {
    pub name: &'a str,
    pub servings: u32,
    pub ingredients: &'a [Ingredient],
}

impl Season {
    /// The season that the dish has to wait for because of one of its ingredients.
    pub fn of(ingredient: &Ingredient, dish: Written) -> Option<Self> {
        let food = ingredient.food()?;
        let words = fold(&whole_text(ingredient));
        let mut words = words.split(|c: char| !c.is_alphanumeric());
        if words.any(|word| starts_with_any(word, NOT_NEEDED) || starts_with_any(word, ALL_YEAR)) {
            return None;
        }
        let is_main = |name: &str| {
            !is_beside_meat(name, dish)
                && (is_in(name, dish.name) || is_largest(ingredient, &food, dish))
        };
        if is_corn_on_the_cob(ingredient, &food) {
            return Self::named(COB).filter(|_| is_main(CORN));
        }
        let mut known = FOODS.iter();
        let (_, (name, much, season)) =
            known.find(|(known, _)| known.words_within(&food).is_some())?;
        let is_waited_for = is_fresh(ingredient)
            && match (*name, much) {
                (COB, _) => is_main(CORN),
                (name, Any) => is_main(name),
                (name, Main) => {
                    !is_beside_meat(name, dish)
                        && is_a_lot(ingredient, is_in(name, dish.name), dish.servings)
                }
            };
        is_waited_for.then_some(*season)
    }

    fn named(name: &str) -> Option<Self> {
        let mut seasons = SEASONS.iter();
        seasons
            .find(|(known, ..)| *known == name)
            .map(|(.., season)| *season)
    }

    pub fn is_on(self, date: Date) -> bool {
        let month = date.month();
        match self.first <= self.last {
            true => (self.first..=self.last).contains(&month),
            false => month >= self.first || month <= self.last,
        }
    }
}

fn starts_with_any(word: &str, starts: &[&str]) -> bool {
    starts.iter().any(|start| word.starts_with(start))
}

fn whole_text(ingredient: &Ingredient) -> String {
    let note = ingredient.note.as_deref().unwrap_or_default();
    format!("{} {note}", ingredient.name)
}

/// Frozen, tinned, dried and pickled ones are in other parts of the shop.
fn is_fresh(ingredient: &Ingredient) -> bool {
    let is_kept = ingredient.quantity.is_some_and(|quantity| {
        ["konzerva", "plechovka", "sklenice"].contains(&quantity.unit.code())
    });
    !is_kept && Department::of(&whole_text(ingredient)) == Department::Produce
}

fn is_corn_on_the_cob(ingredient: &Ingredient, food: &Food) -> bool {
    let is_many = ingredient
        .quantity
        .is_some_and(|quantity| quantity.unit == Unit::Piece && quantity.amount >= CORN_PIECES);
    is_many && ingredient.note.is_none() && Food::named(CORN).as_ref() == Some(food)
}

fn is_in(food: &str, name: &str) -> bool {
    Asked::words(food).iter().all(|word| word.is_in(name))
}

/// Ribs with corn are ribs, whatever they have with them that month.
fn is_beside_meat(food: &str, dish: Written) -> bool {
    let words = dish.name.split_whitespace();
    let before = words.take_while(|word| !BESIDE.contains(&fold(word).as_str()));
    let dish_itself: Vec<&str> = before.collect();
    is_in(food, dish.name)
        && !is_in(food, &dish_itself.join(" "))
        && dish
            .ingredients
            .iter()
            .any(|other| is_meat_for_all(other, dish.servings))
}

/// Not just a few pieces of it for the taste.
fn is_meat_for_all(ingredient: &Ingredient, servings: u32) -> bool {
    Department::of(&ingredient.name) == Department::Meat
        && ingredient.quantity.is_none_or(|quantity| {
            quantity.unit != Unit::Gram || quantity.amount >= MAIN_GRAMS * f64::from(servings)
        })
}

/// Is there more of it than of any other fresh vegetable? When nobody can tell, it is not.
fn is_largest(ingredient: &Ingredient, food: &Food, dish: Written) -> bool {
    let others = dish.ingredients.iter().filter(|other| {
        let other_food = other.food();
        other_food.is_some_and(|other| other != *food) && is_fresh(other)
    });
    let most = others.map(grams).max_by(f64::total_cmp);
    most.is_none_or(|most| grams(ingredient) > most)
}

/// Roughly, only to tell a side from the main thing.
fn grams(ingredient: &Ingredient) -> f64 {
    let Some(Quantity { amount, unit }) = ingredient.quantity else {
        return 0.0;
    };
    let is_pumpkin = || {
        let mut pumpkins = PUMPKINS.iter().filter_map(|name| Food::named(name));
        let food = ingredient.food();
        pumpkins.any(|pumpkin| {
            food.as_ref()
                .is_some_and(|food| pumpkin.words_within(food).is_some())
        })
    };
    let one = match unit {
        Unit::Gram | Unit::Millilitre => 1.0,
        Unit::Piece if is_pumpkin() => PUMPKIN_GRAMS,
        Unit::Piece => PIECE_GRAMS,
        unit if unit.is_spoon() || unit.code() == "stroužek" => SPOON_GRAMS,
        Unit::Counted(_) => BUNCH_GRAMS,
    };
    amount * one
}

/// Without an amount it is a lot when the dish has its name.
fn is_a_lot(ingredient: &Ingredient, is_named: bool, servings: u32) -> bool {
    let Some(quantity) = ingredient.quantity else {
        return is_named;
    };
    let least = match quantity.unit {
        Unit::Gram => MAIN_GRAMS,
        Unit::Piece => MAIN_PIECES,
        Unit::Millilitre | Unit::Counted(_) => return false,
    };
    quantity.amount >= least * f64::from(servings)
}

#[cfg(test)]
mod tests;
