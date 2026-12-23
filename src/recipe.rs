//! A recipe counted for the people who will eat it.

use serde::Serialize;

use crate::ingredient::parse_lines;
use crate::store::Meal;

#[derive(Debug, Serialize)]
pub struct Recipe {
    #[serde(flatten)]
    pub meal: Meal,
    /// Portions `scaled` is counted for.
    pub portions: u32,
    pub scaled: Vec<Line>,
}

#[derive(Debug, Serialize)]
pub struct Line {
    pub quantity: Option<String>,
    pub name: String,
    pub note: Option<String>,
    pub at_home: bool,
}

pub fn recipe(meal: Meal, portions: Option<u32>, stocked: &[Vec<String>]) -> Recipe {
    let portions = portions
        .filter(|portions| *portions > 0)
        .unwrap_or(meal.data.servings);
    let factor = f64::from(portions) / f64::from(meal.data.servings);
    let scaled = parse_lines(&meal.data.ingredients)
        .into_iter()
        .map(|ingredient| {
            let at_home = ingredient.is_covered_by(stocked);
            let ingredient = ingredient.scaled(factor);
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
    }
}
