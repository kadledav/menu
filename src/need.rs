//! What the planned dinners need, counted for the people who eat.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use jiff::civil::Date;

use crate::amounts::{Amounts, add, less};
use crate::error::AppError;
use crate::ingredient::{Ingredient, Unit, parse_lines};
use crate::store::{Meal, PlanDay, Store, Twice};
use crate::supply::SOME;

/// All that one dinner needs of a food, also when its recipe has it twice: for
/// the meat and for the sauce.
#[derive(Debug, Clone)]
pub struct Need {
    pub date: Date,
    pub meal_id: i64,
    pub meal: String,
    /// The key of the food.
    pub key: String,
    /// What the recipe calls it, a name for each of its lines.
    pub names: Vec<String>,
    pub amounts: Amounts,
    /// What those need of it who eat on the day it is cooked, by what anybody buys it. Less
    /// than all of it when it is cooked for another evening, too.
    pub evening: Amounts,
    /// Does a line of the recipe say no amount that anybody buys by?
    is_vague: bool,
}

impl Need {
    /// So much of the food with this key, by what anybody buys it, for no meal of the plan.
    pub fn of_food(date: Date, key: &str, amounts: Amounts) -> Self {
        Self {
            date,
            meal_id: 0,
            meal: String::new(),
            key: key.to_owned(),
            names: Vec::new(),
            evening: amounts.clone(),
            amounts,
            is_vague: false,
        }
    }

    /// Does it need just some of the food, maybe next to an amount?
    pub fn is_vague(&self) -> bool {
        self.is_vague
    }

    /// What of it is for the other evening that it is cooked for, by what anybody buys it.
    pub fn again(&self) -> Amounts {
        let mut again = less(&self.amounts, &self.evening);
        again.retain(|unit, _| is_sold(unit));
        again
    }

    /// The same dinner when it needs no more than this.
    pub fn at_most(&self, amounts: &Amounts) -> Self {
        let amounts = less(&self.amounts, &less(&self.amounts, amounts));
        Self {
            is_vague: self.is_vague && amounts.keys().any(|unit| !is_sold(unit)),
            amounts,
            ..self.clone()
        }
    }

    /// What to ask a `Supply` for.
    pub fn asked(&self) -> Amounts {
        asked(&self.amounts, self.is_vague)
    }

    /// The part of the amounts that `given`, what a `Supply` gave, stands for.
    pub fn part(&self, given: &Amounts) -> Amounts {
        let part = |(unit, amount): (&String, &f64)| match is_sold(unit) {
            true => Some((unit.clone(), given.get(unit)?.min(*amount))),
            false => given.contains_key(SOME).then(|| (unit.clone(), *amount)),
        };
        self.amounts.iter().filter_map(part).collect()
    }
}

/// Is it a unit that somebody buys by, unlike a spoon?
pub fn is_sold(unit: &str) -> bool {
    Unit::from_code(unit).is_some_and(|unit| !unit.is_spoon())
}

/// What to ask a `Supply` for the lines of a recipe about one food, counted for the
/// portions.
pub fn asked_for<'a>(lines: impl Iterator<Item = &'a Ingredient>) -> Amounts {
    let mut all = Amounts::new();
    let mut is_any_vague = false;
    for amounts in lines.map(amounts_of) {
        is_any_vague |= is_vague(&amounts);
        add(&mut all, &amounts);
    }
    asked(&all, is_any_vague)
}

fn asked(amounts: &Amounts, is_vague: bool) -> Amounts {
    let mut asked = amounts.clone();
    asked.retain(|unit, _| is_sold(unit));
    if is_vague {
        asked.insert(SOME.to_owned(), 1.0);
    }
    asked
}

/// The amount of one line of a recipe, when it says any.
fn amounts_of(ingredient: &Ingredient) -> Amounts {
    let quantity = ingredient.quantity.iter();
    quantity
        .map(|quantity| (quantity.unit.code().to_owned(), quantity.amount))
        .collect()
}

fn is_vague(line: &Amounts) -> bool {
    !line.keys().any(|unit| is_sold(unit))
}

/// The needs of the dinners of these days, one day after another. A dish for two evenings
/// is needed once, on the day it is cooked.
pub fn needs_of<'a>(
    store: &Store,
    days: impl Iterator<Item = &'a PlanDay>,
) -> Result<Vec<Need>, AppError> {
    let settings = store.settings()?;
    let mut meals: HashMap<i64, Meal> = HashMap::new();
    let mut needs = Vec::new();
    for day in days {
        let is_cooked = !matches!(day.twice, Twice::Again(_));
        let Some(id) = day.meal_id.filter(|_| is_cooked) else {
            continue;
        };
        let meal = match meals.entry(id) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(store.meal(id)?),
        };
        let portions = settings.portions_on(day);
        let that_evening = settings.portions_that_evening(day);
        let mut of_dinner: Vec<Need> = Vec::new();
        let ingredients = parse_lines(&meal.data.ingredients);
        for ingredient in ingredients.into_iter().filter(Ingredient::is_needed) {
            let key = ingredient.key();
            let mut evening = amounts_of(
                &ingredient
                    .clone()
                    .for_portions(that_evening, meal.data.servings),
            );
            evening.retain(|unit, _| is_sold(unit));
            let ingredient = ingredient.for_portions(portions, meal.data.servings);
            let amounts = amounts_of(&ingredient);
            let is_vague = is_vague(&amounts);
            match of_dinner.iter_mut().find(|need| need.key == key) {
                Some(same) => {
                    add(&mut same.amounts, &amounts);
                    add(&mut same.evening, &evening);
                    same.names.push(ingredient.name);
                    same.is_vague |= is_vague;
                }
                None => of_dinner.push(Need {
                    date: day.date,
                    meal_id: id,
                    meal: meal.data.name.clone(),
                    key,
                    names: vec![ingredient.name],
                    amounts,
                    evening,
                    is_vague,
                }),
            }
        }
        needs.append(&mut of_dinner);
    }
    Ok(needs)
}
