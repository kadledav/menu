//! A recipe counted for the people who will eat it.

use jiff::civil::Date;
use serde::Serialize;

use crate::ingredient::{Ingredient, parse_lines};
use crate::need::{Need, asked_for};
use crate::offers::is_for_weekend;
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
    /// It takes long for a working day.
    pub for_weekend: bool,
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
    /// Is there enough of an ingredient of a recipe, given as it was counted for the
    /// portions? All lines about the food together: for the meat and for the sauce.
    fn has(&self, ingredient: &Ingredient, recipe: &[Ingredient]) -> bool {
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
                let same = recipe.iter().filter(|other| other.key() == key);
                let asked = asked_for(same);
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
    let ingredients: Vec<Ingredient> = parse_lines(&meal.data.ingredients)
        .into_iter()
        .map(|ingredient| ingredient.for_portions(portions, meal.data.servings))
        .collect();
    let line = |ingredient: &Ingredient| Line {
        quantity: ingredient.quantity.map(|quantity| quantity.to_string()),
        name: ingredient.name.clone(),
        note: ingredient.note.clone(),
        at_home: kitchen.has(ingredient, &ingredients),
    };
    let scaled = ingredients.iter().map(line).collect();
    Recipe {
        for_weekend: is_for_weekend(&meal),
        meal,
        portions,
        scaled,
        alike,
        missing: Vec::new(),
    }
}
