//! A recipe counted for the people who will eat it.

use jiff::civil::Date;
use serde::Serialize;

use crate::ingredient::parse_lines;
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

/// `date` is the day of the dinner, for what is at home then.
pub fn recipe(
    meal: Meal,
    portions: Option<f64>,
    alike: Vec<String>,
    stock: &Stock,
    date: Date,
) -> Recipe {
    let portions = portions
        .filter(|portions| *portions > 0.0)
        .unwrap_or(f64::from(meal.data.servings));
    let factor = portions / f64::from(meal.data.servings);
    let scaled = parse_lines(&meal.data.ingredients)
        .into_iter()
        .map(|ingredient| {
            let at_home = ingredient
                .food()
                .is_some_and(|food| stock.covers(&food, date));
            // As it was written, unless it is for other people.
            let ingredient = if factor == 1.0 {
                ingredient
            } else {
                ingredient.scaled(factor).measurable()
            };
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
