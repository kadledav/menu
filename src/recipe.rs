//! A recipe counted for the people who will eat it.

use std::collections::{HashMap, HashSet};

use jiff::civil::Date;
use serde::Serialize;

use crate::food::Food;
use crate::ingredient::{Ingredient, Row, rows};
use crate::need::{Need, asked_for};
use crate::offers::is_for_weekend;
use crate::spoken::{Spoken, spoken};
use crate::stock::Stock;
use crate::store::Meal;
use crate::twice::is_worth_it;

#[derive(Debug, Serialize)]
pub struct Recipe {
    #[serde(flatten)]
    pub meal: Meal,
    /// Portions `scaled` is counted for.
    pub portions: f64,
    pub scaled: Vec<Line>,
    /// Where the steps speak of those lines that have an amount.
    pub spoken: Vec<Spoken>,
    /// Names of the other meals of its group.
    pub alike: Vec<String>,
    /// It takes long for a working day.
    pub for_weekend: bool,
    /// It is worth cooking for two evenings.
    pub for_two_evenings: bool,
    /// Names of what still has to be bought, when it is for dinner today. It is up
    /// to the shopping list, so whoever shows that dinner adds it.
    pub missing: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Line {
    pub quantity: Option<String>,
    pub name: String,
    pub note: Option<String>,
    pub at_home: bool,
    /// "Na omáčku:" is the title of the lines after it, not one of them.
    pub is_title: bool,
}

/// Lines without an amount are looked for as well: a word may be about them.
fn amounts_in(steps: &str, lines: &[Line]) -> Vec<Spoken> {
    let foods: Vec<usize> = (0..lines.len()).filter(|at| !lines[*at].is_title).collect();
    let names: Vec<&str> = foods.iter().map(|at| lines[*at].name.as_str()).collect();
    let mut sentences = spoken(steps, &names);
    for sentence in &mut sentences {
        for food in &mut sentence.foods {
            food.line = foods[food.line];
        }
        sentence
            .foods
            .retain(|food| lines[food.line].quantity.is_some());
    }
    sentences.retain(|sentence| !sentence.foods.is_empty());
    sentences
}

/// What the kitchen has for the dinner a recipe is opened for.
pub struct Kitchen<'a> {
    pub stock: &'a Stock,
    /// The day of the dinner.
    pub date: Date,
    /// What the dinner of that day needs, when it is planned.
    pub needs: &'a [Need],
    /// Is the recipe counted for as many portions as are planned?
    pub is_as_planned: bool,
}

impl Kitchen<'_> {
    /// Is there enough of an ingredient of a recipe? `lines` are all those about the food,
    /// for the meat and for the sauce, as they were counted for the portions.
    fn has(&self, food: &Food, key: &str, lines: &[&Ingredient]) -> bool {
        let need = self.needs.iter().find(|need| need.key == key);
        match need.map(|need| self.stock.share(need)) {
            Some(share) if self.is_as_planned => share.rest.is_none(),
            // They have it for this dinner whatever it needs.
            Some(share) if share.had.is_some() => true,
            _ => {
                let asked = asked_for(lines.iter().copied());
                self.stock.would_do(food, &asked, self.date)
            }
        }
    }

    /// The keys of those foods that are at home.
    fn at_home(&self, recipe: &[Ingredient]) -> HashSet<String> {
        let mut lines: HashMap<String, Vec<&Ingredient>> = HashMap::new();
        for ingredient in recipe {
            lines.entry(ingredient.key()).or_default().push(ingredient);
        }
        let is_here = |(key, lines): &(String, Vec<&Ingredient>)| {
            let food = lines.iter().find_map(|line| line.food());
            food.is_some_and(|food| self.has(&food, key, lines))
        };
        let here = lines.into_iter().filter(is_here);
        here.map(|(key, _)| key).collect()
    }
}

pub fn recipe(
    meal: Meal,
    portions: Option<f64>,
    alike: Vec<String>,
    kitchen: &Kitchen<'_>,
) -> Recipe {
    let portions = portions
        .filter(|portions| *portions > 0.0)
        .unwrap_or(f64::from(meal.data.servings));
    let mut rows = rows(&meal.data.ingredients);
    for row in &mut rows {
        if let Row::Food(ingredient) = row {
            *ingredient = ingredient
                .clone()
                .for_portions(portions, meal.data.servings);
        }
    }
    let foods = rows.iter().filter_map(|row| match row {
        Row::Food(ingredient) => Some(ingredient.clone()),
        Row::Title(_) => None,
    });
    let ingredients: Vec<Ingredient> = foods.collect();
    let at_home = kitchen.at_home(&ingredients);
    let line = |row: &Row| match row {
        Row::Title(title) => Line {
            quantity: None,
            name: title.clone(),
            note: None,
            at_home: false,
            is_title: true,
        },
        Row::Food(ingredient) => Line {
            quantity: ingredient.quantity.map(|quantity| quantity.to_string()),
            name: ingredient.name.clone(),
            note: ingredient.note.clone(),
            at_home: at_home.contains(&ingredient.key()),
            is_title: false,
        },
    };
    let scaled: Vec<Line> = rows.iter().map(line).collect();
    Recipe {
        for_weekend: is_for_weekend(&meal),
        for_two_evenings: is_worth_it(&meal),
        spoken: amounts_in(&meal.data.steps, &scaled),
        meal,
        portions,
        scaled,
        alike,
        missing: Vec::new(),
    }
}
