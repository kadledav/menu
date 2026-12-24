//! A meal with the foods it needs, and which of them are not at home.

use std::collections::HashSet;

use jiff::civil::Date;

use crate::food::{Food, shown_name};
use crate::ingredient::{Ingredient, parse_lines};
use crate::need::{Need, asked_for};
use crate::stock::Stock;
use crate::store::Meal;

pub struct Dish {
    pub meal: Meal,
    needed: Vec<Needed>,
    /// Those of `needed`.
    foods: Vec<Food>,
    /// How many of them are no basics.
    deciding: usize,
}

/// A food with all the lines of the recipe about it: for the meat and for the sauce.
struct Needed {
    food: Food,
    is_basic: bool,
    lines: Vec<Ingredient>,
}

/// Names of foods that are not at home.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// Those that say whether it is worth cooking.
    pub deciding: Vec<String>,
    /// Salt, oil and the like: most kitchens have them all the time.
    pub basics: Vec<Basic>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Basic {
    /// As in `Store::asked_staples`.
    key: String,
    name: String,
}

impl Missing {
    /// All to be told to a household. Basics that it was not `asked` about yet would only
    /// puzzle it: most likely they are there.
    pub fn names(self, asked: &HashSet<String>) -> Vec<String> {
        let known = self.basics.into_iter();
        let known = known.filter(|basic| asked.contains(&basic.key));
        let mut names = self.deciding;
        names.extend(known.map(|basic| basic.name));
        names
    }

    fn add<'a>(&mut self, food: &Food, is_basic: bool, names: impl Iterator<Item = &'a String>) {
        let Some(name) = shown_name(names.map(String::as_str)) else {
            return;
        };
        if is_basic {
            let key = food.plain().key();
            self.basics.push(Basic { key, name });
        } else {
            self.deciding.push(name);
        }
    }
}

impl Dish {
    pub fn new(meal: Meal) -> Self {
        let mut needed: Vec<Needed> = Vec::new();
        for line in parse_lines(&meal.data.ingredients) {
            let Some(food) = line.food().filter(|_| line.is_needed()) else {
                continue;
            };
            match needed.iter_mut().find(|needed| needed.food == food) {
                Some(same) => same.lines.push(line),
                None => needed.push(Needed {
                    is_basic: food.is_staple(),
                    food,
                    lines: vec![line],
                }),
            }
        }
        Self {
            deciding: needed.iter().filter(|needed| !needed.is_basic).count(),
            foods: needed.iter().map(|needed| needed.food.clone()).collect(),
            meal,
            needed,
        }
    }

    pub fn foods(&self) -> &[Food] {
        &self.foods
    }

    /// How many foods it needs besides the basics.
    pub fn deciding(&self) -> usize {
        self.deciding
    }

    /// What there is not enough of when it is cooked that day for so many portions.
    pub fn missing(&self, stock: &Stock, date: Date, portions: f64) -> Missing {
        let mut missing = Missing::default();
        for Needed {
            food,
            is_basic,
            lines,
        } in &self.needed
        {
            let for_all =
                |line: &Ingredient| line.clone().for_portions(portions, self.meal.data.servings);
            let counted: Vec<Ingredient> = lines.iter().map(for_all).collect();
            if !stock.would_do(food, &asked_for(counted.iter()), date) {
                missing.add(food, *is_basic, lines.iter().map(|line| &line.name));
            }
        }
        missing
    }
}

/// What a planned dinner with these `needs` still lacks, also when a part of it is in the
/// basket.
pub fn missing_of(needs: &[Need], stock: &Stock) -> Missing {
    let mut missing = Missing::default();
    for need in needs {
        if stock.share(need).lacks.is_some() {
            let food = Food::from_key(&need.key);
            missing.add(&food, food.is_staple(), need.names.iter());
        }
    }
    missing
}
