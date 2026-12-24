//! A recipe counted for the people who will eat it.

use jiff::civil::Date;
use serde::Serialize;

use crate::ingredient::{Ingredient, parse_lines};
use crate::need::{Need, asked_for};
use crate::stock::Stock;
use crate::store::Meal;

#[derive(Debug, Serialize)]
pub struct Recipe {
    #[serde(flatten)]
    pub meal: Meal,
    /// Portions `scaled` is counted for.
    pub portions: f64,
    pub scaled: Vec<Line>,
    /// Names of the other meals of its group.
    pub alike: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Line {
    pub quantity: Option<String>,
    pub name: String,
    pub note: Option<String>,
    pub at_home: bool,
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
    /// Is there enough of an ingredient, given as it was counted for the portions?
    fn has(&self, ingredient: &Ingredient) -> bool {
        let Some(food) = ingredient.food() else {
            return false;
        };
        let key = ingredient.key();
        let need = self.needs.iter().find(|need| need.key == key);
        match need.map(|need| self.stock.share(need)) {
            Some(share) if self.is_as_planned => share.rest.is_none(),
            // They have it for this dinner whatever it needs.
            Some(share) if share.had.is_some() => true,
            _ => {
                let asked = asked_for(ingredient);
                self.stock.would_do(&food, &asked, self.date)
            }
        }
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
    let scaled = parse_lines(&meal.data.ingredients)
        .into_iter()
        .map(|ingredient| {
            let ingredient = ingredient.for_portions(portions, meal.data.servings);
            let at_home = kitchen.has(&ingredient);
            Line {
                quantity: ingredient.quantity.map(|quantity| quantity.to_string()),
                name: ingredient.name,
                note: ingredient.note,
                at_home,
            }
        })
        .collect();
    Recipe {
        meal,
        portions,
        scaled,
        alike,
    }
}
